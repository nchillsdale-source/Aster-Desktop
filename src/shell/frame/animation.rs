//! The Plasma preview shares one GTK surface with all its tool windows.
//! Native session tools have separate Wayland toplevels and use the
//! compositor's texture-based effects instead of these preview snapshots.
//!
//! Keep real layout, focus and input on the original widget. We draw just
//! the tool once (no screen readback or files), then transform that small
//! surface on GTK frame ticks. A minimize unmaps the real controls at once.
//! A fresh interaction discards the old painting before handling the event.
use super::{Rect, Shell};
use crate::effects::{self, ease, resize_spring, Effects, Maximize, Spring, TaskStyle};
use gtk::prelude::*;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum Motion {
    Drag {
        spring: Spring,
        pointer: (f64, f64),
        released: bool,
    },
    Minimize {
        restoring: bool,
    },
    Resize,
}

#[derive(Clone, Copy)]
struct Pose {
    rect: Rect,
    alpha: f64,
    bend: (f64, f64),
}

/// At most one tool is foreground. Its temporary canvas ignores pointer
/// events and has no focusable or accessible controls of its own.
pub(in crate::shell) struct Flight {
    canvas: gtk::DrawingArea,
    surface: glib::WeakRef<gtk::Box>,
    texture: cairo::ImageSurface,
    prefs: Effects,
    start: Instant,
    from: Rect,
    to: Rect,
    motion: Cell<Motion>,
    pose: Cell<Pose>,
}

impl Rect {
    fn mix(self, other: Self, amount: f64) -> Self {
        let mix = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * amount).round() as i32;
        Self {
            x: mix(self.x, other.x),
            y: mix(self.y, other.y),
            w: mix(self.w, other.w).max(1),
            h: mix(self.h, other.h).max(1),
        }
    }
}

impl Flight {
    fn paint(&self, cr: &cairo::Context) -> Result<(), cairo::Error> {
        let Pose {
            rect,
            alpha,
            bend: (dx, dy),
        } = self.pose.get();
        if alpha <= 0.0 {
            return Ok(());
        }
        let (w, h) = (f64::from(rect.w), f64::from(rect.h));
        // Match the compositor's free edge. The title stays under the
        // pointer. Bend in continuous sheared strips sharing a common
        // integer clip boundary to avoid seams when alpha is fractional.
        let stretch = (dy / h).clamp(-0.14, 0.14);
        let height = (h * (1.0 + stretch)).round().max(1.);
        let bands = (dx.abs() * 0.5).ceil().clamp(1., 18.) as i32;
        let boundary = |i| (f64::from(i) * height / f64::from(bands)).round();
        let offset = |y: f64| dx * ease((y - 24.) / (height - 24.).max(1.));
        for i in 0..bands {
            let (top, bottom) = (boundary(i), boundary(i + 1));
            if top >= bottom {
                continue;
            }
            cr.save()?;
            cr.translate(f64::from(rect.x), f64::from(rect.y));
            cr.rectangle(-50., top, w + 100., bottom - top);
            cr.clip();
            let slope = (offset(bottom) - offset(top)) / (bottom - top);
            cr.transform(cairo::Matrix::new(
                w / f64::from(self.from.w),
                0.,
                slope * height / f64::from(self.from.h),
                height / f64::from(self.from.h),
                offset(top) - top * slope,
                0.,
            ));
            cr.set_source_surface(&self.texture, 0., 0.)?;
            cr.source().set_filter(cairo::Filter::Bilinear);
            cr.paint_with_alpha(alpha)?;
            cr.restore()?;
        }
        Ok(())
    }

    fn damage(&self, rect: Rect) {
        // Include both the old and new displaced bounds. GTK clips against
        // the output. No full-desktop redraw on every animation frame.
        self.canvas
            .queue_draw_area(rect.x - 52, rect.y - 2, rect.w + 104, rect.h + 54);
    }

    fn update(&self, now: Instant) -> bool {
        let mut pose = self.pose.get();
        let t = (now.saturating_duration_since(self.start).as_secs_f64()
            / Duration::from_millis(self.prefs.duration_ms.into()).as_secs_f64())
        .min(1.);
        let surface = self.surface.upgrade();
        if self.prefs != effects::current() {
            return false;
        }
        match self.motion.get() {
            Motion::Drag {
                mut spring,
                pointer,
                released,
            } => {
                let Some(tool) = surface else {
                    return false;
                };
                if !tool.is_mapped() {
                    return false;
                }
                pose.bend = spring.step(now, pointer, self.prefs);
                self.motion.set(Motion::Drag {
                    spring,
                    pointer,
                    released,
                });
                if !spring.active() {
                    return false;
                }
                pose.alpha = if released {
                    1.
                } else {
                    f64::from(self.prefs.opacity) / 100.
                };
            }
            Motion::Minimize { restoring } => {
                if t >= 1. {
                    return false;
                }
                let visible = ease(if restoring { t } else { 1. - t });
                let frame = self.prefs.task_style(restoring).sample(visible);
                let (x, w) = frame.axis((self.to.x, self.to.w), (self.from.x, self.from.w));
                let (y, h) = frame.axis((self.to.y, self.to.h), (self.from.y, self.from.h));
                pose.rect = Rect { x, y, w, h };
                pose.alpha = frame.alpha;
            }
            Motion::Resize => {
                let Some(surface) = surface else {
                    return false;
                };
                if !surface.is_mapped() || t >= 1. {
                    return false;
                }
                // Fade swaps directly between layouts. Zoom and Spring
                // reveal the final, reflowed controls as the edges settle.
                let (progress, reveal) = match self.prefs.maximize {
                    Maximize::Fade => (0., ease(t)),
                    Maximize::Spring => (
                        resize_spring(t, (self.from.w, self.from.h), (self.to.w, self.to.h)),
                        ease((t - 0.75) / 0.25),
                    ),
                    _ => (ease(t), ease((t - 0.75) / 0.25)),
                };
                pose.rect = self.from.mix(self.to, progress);
                pose.alpha = 1. - reveal;
                if reveal > 0. {
                    surface.set_opacity(reveal);
                }
            }
        }
        self.damage(self.pose.replace(pose).rect);
        self.damage(pose.rect);
        true
    }
}

impl Shell {
    /// While a preview tool is animating, its *real* buttons already
    /// occupy the final layout. Consume a press on either the snapshot
    /// or that invisible layout and reveal the real controls. A second
    /// press can then activate one. Keep the rest of the desktop usable.
    pub(in crate::shell) fn protect_transition_input(self: &Rc<Self>) {
        let clicks = gtk::GestureMultiPress::new(&self.stage);
        clicks.set_button(0);
        clicks.set_propagation_phase(gtk::PropagationPhase::Capture);
        clicks.connect_pressed(
            glib::clone!(@weak self as shell => move |gesture, _, x, y| {
                let inside = |rect: Rect| {
                    x >= f64::from(rect.x) && x < f64::from(rect.x + rect.w)
                        && y >= f64::from(rect.y) && y < f64::from(rect.y + rect.h)
                };
                let intercept = shell.flight.borrow().as_ref().is_some_and(|run| {
                    let live = match run.motion.get() {
                        // Do not interrupt a drag's existing pointer grab.
                        Motion::Drag { released: false, .. } => return false,
                        Motion::Minimize { restoring: true } => inside(run.from),
                        Motion::Minimize { restoring: false } => false,
                        _ => inside(run.to),
                    };
                    live || inside(run.pose.get().rect)
                });
                if intercept {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    shell.cancel_flight();
                }
            }),
        );
        let observer = Cell::new(Some(clicks));
        self.stage.connect_destroy(move |_| drop(observer.take()));
    }

    pub(in crate::shell) fn cancel_flight(&self) {
        if let Some(old) = self.flight.take() {
            if let Some(tool) = old.surface.upgrade() {
                tool.set_opacity(1.);
            }
            if old.canvas.parent().is_some() {
                self.stage.remove(&old.canvas);
            }
        }
    }

    fn start_flight(self: &Rc<Self>, surface: &gtk::Box, from: Rect, to: Rect, motion: Motion) {
        self.cancel_flight();
        if !surface.is_mapped() || from.w <= 1 || from.h <= 1 {
            return;
        }
        // Bound storage even on a very large HiDPI desktop. Prefer a
        // native-resolution picture for small tools. A failed allocation
        // must never prevent the underlying window operation.
        let pixels = f64::from(from.w) * f64::from(from.h);
        let scale = (3_000_000. / pixels)
            .sqrt()
            .min(f64::from(surface.scale_factor()));
        let Ok(texture) = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            (f64::from(from.w) * scale).ceil() as i32,
            (f64::from(from.h) * scale).ceil() as i32,
        ) else {
            return;
        };
        texture.set_device_scale(scale, scale);
        let Ok(cr) = cairo::Context::new(&texture) else {
            return;
        };
        // A title button can have queued a size request during activation.
        // Satisfy it before gtk_widget_draw, without recursively pumping events.
        self.controls().check_resize();
        surface.draw(&cr);
        if cr.status().is_err() {
            return;
        }
        drop(cr);
        let canvas = gtk::DrawingArea::new();
        canvas.set_widget_name("aster-window-effect");
        canvas.set_can_focus(false);
        if let Some(a) = canvas.accessible() {
            a.set_role(gtk::atk::Role::RedundantObject);
        }
        let prefs = effects::current();
        let pose = Pose {
            rect: from,
            alpha: 1.,
            bend: (0., 0.),
        };
        let run = Rc::new(Flight {
            canvas: canvas.clone(),
            surface: surface.downgrade(),
            texture,
            from,
            to,
            prefs,
            start: Instant::now(),
            motion: Cell::new(motion),
            pose: Cell::new(pose),
        });
        if !run.update(run.start) {
            return;
        }
        canvas.connect_draw(
            glib::clone!(@weak run => @default-return glib::Propagation::Proceed, move |_, cr| {
                let _ = run.paint(cr);
                glib::Propagation::Stop
            }),
        );
        canvas.add_tick_callback(glib::clone!(@weak self as shell, @weak run => @default-return glib::ControlFlow::Break, move |_,_| {
            if run.update(Instant::now()) {
                return glib::ControlFlow::Continue;
            }
            let held = matches!(run.motion.get(), Motion::Drag {released:false,..});
            shell.cancel_flight();
            if held {
                if let Some(tool)=run.surface.upgrade().filter(|s|s.is_mapped()) {
                    tool.set_opacity(f64::from(effects::current().opacity)/100.);
                }
            }
            glib::ControlFlow::Break
        }));
        surface.set_opacity(0.);
        self.stage.add_overlay(&canvas);
        self.stage.set_overlay_pass_through(&canvas, true);
        self.flight.replace(Some(run));
        canvas.show();
    }

    pub(super) fn drag_flight(self: &Rc<Self>, tool: &gtk::Box, from: Rect, to: Rect) {
        let prefs = effects::current();
        let pointer = (f64::from(to.x), f64::from(to.y));
        if let Some(run) = self.flight.borrow().as_ref() {
            if let Motion::Drag { spring, .. } = run.motion.get() {
                run.damage(run.pose.get().rect);
                run.pose.set(Pose {
                    rect: to,
                    ..run.pose.get()
                });
                run.motion.set(Motion::Drag {
                    spring,
                    pointer,
                    released: false,
                });
                return;
            }
        }
        if !prefs.wobble || (from.w, from.h) != (to.w, to.h) {
            tool.set_opacity(f64::from(prefs.opacity) / 100.);
            return;
        }
        // An idle drag uses the live widget at its chosen opacity. Start a
        // new transient image only when the pointer moves again.
        tool.set_opacity(1.);
        let mut spring = Spring::default();
        spring.step(
            Instant::now(),
            (f64::from(from.x), f64::from(from.y)),
            prefs,
        );
        self.start_flight(
            tool,
            from,
            to,
            Motion::Drag {
                spring,
                pointer,
                released: false,
            },
        );
        if let Some(run) = self.flight.borrow().as_ref() {
            run.pose.set(Pose {
                rect: to,
                ..run.pose.get()
            });
        } else {
            tool.set_opacity(f64::from(prefs.opacity) / 100.);
        }
    }

    pub(super) fn drop_flight(&self, surface: &gtk::Box, snap: bool) {
        if !snap {
            if let Some(run) = self.flight.borrow().as_ref() {
                if let Motion::Drag {
                    spring, pointer, ..
                } = run.motion.get()
                {
                    run.motion.set(Motion::Drag {
                        spring,
                        pointer,
                        released: true,
                    });
                    return;
                }
            }
        }
        self.cancel_flight();
        surface.set_opacity(1.);
    }

    pub(super) fn resize_flight(self: &Rc<Self>, surface: &gtk::Box, from: Rect, to: Rect) {
        if effects::current().maximize != Maximize::Off && from != to {
            self.start_flight(surface, from, to, Motion::Resize);
        }
    }

    pub(super) fn minimize_flight(self: &Rc<Self>, surface: &gtk::Box, restoring: bool) {
        let style = effects::current().task_style(restoring);
        if style == TaskStyle::Off {
            return;
        }
        self.cancel_flight();
        self.controls().check_resize();
        let Some((x, y)) = surface.translate_coordinates(&self.stage, 0, 0) else {
            return;
        };
        let from = Rect {
            x,
            y,
            w: surface.allocated_width(),
            h: surface.allocated_height(),
        };
        let top = self.taskbar().top();
        let edge = if top {
            0
        } else {
            self.stage.allocated_height()
        };
        let to = match style {
            TaskStyle::Slide => Rect {
                y: from.y + (from.h / 4).clamp(16, 96) * if top { -1 } else { 1 },
                ..from
            },
            TaskStyle::Zoom | TaskStyle::Spring => {
                let x = self
                    .taskbar()
                    .restore_anchor()
                    .unwrap_or(self.stage.allocated_width() / 2);
                // Fit the panel target without squeezing wide windows.
                let scale = (48. / f64::from(from.w)).min(32. / f64::from(from.h));
                let w = (f64::from(from.w) * scale).round() as i32;
                let h = (f64::from(from.h) * scale).round() as i32;
                Rect {
                    x: x - w / 2,
                    y: if top { edge } else { edge - h },
                    w,
                    h,
                }
            }
            _ => from,
        };
        self.start_flight(surface, from, to, Motion::Minimize { restoring });
    }
}
