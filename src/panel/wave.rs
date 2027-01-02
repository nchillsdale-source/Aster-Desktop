//! A passive overlay across the inner edge of the Dock. Buttons stay in
//! their original slots. Only nearby icons are lifted, with a single frame
//! callback while the wave is moving and no idle polling.
mod curve;
mod icon;

use super::{Panel, Settings};
pub(super) use curve::shape;
use curve::Motion;
use gtk::prelude::*;
pub(crate) use icon::Icon;
use icon::Lift;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct Wave {
    canvas: gtk::DrawingArea,
    scale: Cell<f64>,
    caption: Cell<f64>,
    headroom: Cell<i32>,
    target: Cell<Option<f64>>,
    motion: Cell<Motion>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    icons: RefCell<Vec<Lift>>,
}

impl Wave {
    pub fn new() -> Self {
        let canvas = gtk::DrawingArea::new();
        canvas.set_no_show_all(true);
        canvas.set_has_window(false);
        canvas.set_widget_name("dock-wave");
        if let Some(accessible) = canvas.accessible() {
            accessible.set_role(gtk::atk::Role::RedundantObject);
        }
        Self {
            canvas,
            scale: Cell::new(0.),
            caption: Cell::new(0.),
            headroom: Cell::new(0),
            target: Cell::new(None),
            motion: Cell::default(),
            tick: RefCell::default(),
            icons: RefCell::default(),
        }
    }

    pub fn stop(&self) {
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        self.target.set(None);
        self.motion.set(Motion::default());
        for icon in self.icons.take() {
            icon.damage(&self.canvas);
        }
    }
}

impl Panel {
    pub(super) fn configure_wave(
        &self,
        enabled: bool,
        settings: &Settings,
        size: i32,
        labels: bool,
    ) {
        self.wave.stop();
        let scale = if enabled {
            f64::from(settings.style().wave_size) / 100.
        } else {
            0.
        };
        self.wave.scale.set(scale);
        self.wave.canvas.set_visible(enabled);
        let caption = if labels && enabled {
            f64::from(crate::accessibility::font_pixels(
                settings.style().font_size,
            )) * 0.8
                + 5.
        } else {
            0.
        };
        self.wave.caption.set(caption);

        // The preview already has a full-window overlay. A Wayland layer
        // needs extra drawing room only on the side facing the desktop.
        let room = curve::headroom(size, scale, caption, settings.style().height);
        self.wave.headroom.set(room);
        let margin = if self.shell.upgrade().is_some_and(|shell| shell.nested) {
            room
        } else {
            0
        };
        self.root
            .set_margin_top(if settings.top { 0 } else { margin });
        self.root
            .set_margin_bottom(if settings.top { margin } else { 0 });
    }

    /// Place delayed hints and live previews beyond the moving icons.
    /// This is paint clearance only, never an application work-area inset.
    pub(crate) fn hint_inset(&self) -> i32 {
        let room = if self.wave.icons.borrow().is_empty() {
            0
        } else {
            self.wave.headroom.get()
        };
        self.height() + room
    }

    pub(crate) fn attach_wave(self: &Rc<Self>, overlay: &gtk::Overlay) {
        let canvas = &self.wave.canvas;
        overlay.add_overlay(canvas);
        overlay.set_overlay_pass_through(canvas, true);
        canvas.connect_draw(glib::clone!(@weak self as panel => @default-return glib::Propagation::Stop, move |_, cr| {
            for icon in panel.wave.icons.borrow().iter() {
                let _ = icon.draw(cr);
            }
            glib::Propagation::Stop
        }));
        // Listen before the button or scroller consumes motion, without
        // claiming any gestures or forwarding a synthetic click.
        let pointer = gtk::EventControllerMotion::new(&self.root);
        pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
        let moved = glib::clone!(@weak self as panel => move |_: &gtk::EventControllerMotion, x: f64, _| {
            if panel.wave.scale.get() == 0. || panel.navigating.get() {
                return;
            }
            if gtk::current_event_state().is_some_and(|state| state.intersects(
                gdk::ModifierType::BUTTON1_MASK | gdk::ModifierType::BUTTON2_MASK | gdk::ModifierType::BUTTON3_MASK
            )) {
                panel.wave.stop();
                return;
            }
            panel.follow_wave(Some(x));
        });
        pointer.connect_enter(moved.clone());
        pointer.connect_motion(moved);
        let controller = Cell::new(Some(pointer));
        self.root.connect_destroy(move |_| drop(controller.take()));
        self.root.connect_leave_notify_event(glib::clone!(@weak self as panel => @default-return glib::Propagation::Proceed, move |_, event| {
            if event.detail() != gdk::NotifyType::Inferior {
                panel.follow_wave(None);
            }
            glib::Propagation::Proceed
        }));
        self.revealer.connect_reveal_child_notify(
            glib::clone!(@weak self as panel => move |_| panel.wave.stop()),
        );
        self.root
            .connect_unmap(glib::clone!(@weak self as panel => move |_| panel.wave.stop()));
        self.tasks
            .viewport()
            .hadjustment()
            .connect_value_changed(glib::clone!(@weak self as panel => move |_| panel.wave.stop()));
        // GTK can reallocate an image on hover without moving it. Clear
        // only stale positions after a real reorder or strip rebuild.
        self.row.connect_size_allocate(glib::clone!(@weak self as panel => move |_, _| {
            let wave = &panel.wave;
            let stale = wave.icons.borrow().iter().any(|lift| {
                let widget = &lift.icon.widget;
                !widget.is_mapped() || widget.translate_coordinates(&wave.canvas, 0, 0) != Some(lift.origin)
            });
            if stale {
                wave.stop();
            }
        }));
    }

    fn follow_wave(self: &Rc<Self>, target: Option<f64>) {
        let wave = &self.wave;
        if !wave.canvas.is_mapped()
            || !self.revealer.is_child_revealed()
            || !self.revealer.reveals_child()
            || wave.target.replace(target) == target
            || wave.tick.borrow().is_some()
        {
            return;
        }
        let tick = wave.canvas.add_tick_callback(glib::clone!(@weak self as panel => @default-return glib::ControlFlow::Break, move |_, clock| {
            let wave = &panel.wave;
            let mut motion = wave.motion.get();
            let settled = motion.step(wave.target.get(), clock.frame_time());
            wave.motion.set(motion);
            panel.paint_wave(motion);
            if settled {
                wave.tick.take();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        }));
        wave.tick.replace(Some(tick));
    }

    fn paint_wave(&self, motion: Motion) {
        let wave = &self.wave;
        let canvas = &wave.canvas;
        let mut previous = wave.icons.take();
        for lift in &previous {
            lift.damage(canvas);
        }
        if motion.strength == 0. {
            return;
        }
        let Some((root_x, _)) = self.root.translate_coordinates(canvas, 0, 0) else {
            return;
        };
        let x = f64::from(root_x) + motion.x;
        let top = self.top();
        let screen = f64::from(canvas.allocated_width());
        let height = f64::from(self.row.allocated_height());
        let scroll = self.tasks.viewport();
        let mut next = Vec::with_capacity(6);
        let mut place = |icon: &Icon| {
            let widget = &icon.widget;
            if !widget.is_mapped() {
                return;
            }
            let Some((left, up)) = widget.translate_coordinates(canvas, 0, 0) else {
                return;
            };
            let side = widget.width_request();
            let center = f64::from(left) + f64::from(widget.allocated_width()) * 0.5;
            if side <= 0 {
                return;
            }
            if widget.is_ancestor(scroll) {
                let Some((at, _)) = widget.translate_coordinates(scroll, 0, 0) else {
                    return;
                };
                // Do not bring clipped or off-page apps out of a scroller.
                if at < 0 || at + widget.allocated_width() > scroll.allocated_width() {
                    return;
                }
            }
            // Use the allocated slot. This includes compact padding,
            // optional labels and the actual spacing of application tiles.
            let Some(button) = widget.ancestor(gtk::Button::static_type()) else {
                return;
            };
            let pitch = f64::from(button.allocated_width() + self.row.spacing());
            let mut shape = shape(
                center - x,
                pitch,
                f64::from(side),
                height,
                wave.scale.get(),
                motion.strength,
            );
            if wave.caption.get() > 0. && !widget.is_ancestor(&self.tray) {
                shape.clear_caption(f64::from(side), wave.caption.get());
            }
            if shape.lift < 0.05 && shape.dx.abs() < 0.05 {
                return;
            }
            let mut lift =
                if let Some(index) = previous.iter().position(|l| l.icon.widget == *widget) {
                    previous.swap_remove(index)
                } else if let Some(lift) = icon.lift(side, wave.scale.get()) {
                    lift
                } else {
                    return;
                };
            lift.origin = (left, up);
            lift.size = shape.size.min(2. * center.min(screen - center)).max(1.);
            lift.x = (center + shape.dx - lift.size * 0.5).clamp(0., (screen - lift.size).max(0.));
            lift.y = f64::from(up)
                + (f64::from(widget.allocated_height()) - lift.size) * 0.5
                + if top { shape.lift } else { -shape.lift };
            lift.damage(canvas);
            next.push(lift);
        };
        for tool in &self.tools {
            place(&tool.wave);
        }
        self.tasks.wave_icons(place);
        wave.icons.replace(next);
    }
}
