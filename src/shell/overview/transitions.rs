//! One input-transparent view for the whole Tab burst. The compositor owns
//! activation. We animate the selection and briefly trace the destination
//! on the panel output once the matching focus event arrives.
use super::*;
use crate::{
    accessibility::font_pixels,
    effects::{self, SwitchStyle},
    ui::preferences::rounded,
};

type Rect = (i32, i32, i32, i32);

pub(super) struct Indicator {
    pub canvas: gtk::DrawingArea,
    label: pango::Layout,
    step: Cell<(usize, usize, usize)>, // previous index, current index, count
    motion: Cell<Motion>,
    outline: Cell<Option<(Rect, Motion)>>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Motion {
    offset: f64,
    scale: f64,
    opacity: f64,
    remaining: f64,
}

fn motion(style: SwitchStyle, reverse: bool, progress: f64) -> Motion {
    let remaining = if style == SwitchStyle::Off {
        0.
    } else {
        1. - effects::ease(progress)
    };
    let mut frame = Motion {
        offset: 0.,
        scale: 1.,
        opacity: 1.,
        remaining,
    };
    match style {
        SwitchStyle::Fade => frame.opacity -= remaining,
        SwitchStyle::Slide => frame.offset = (if reverse { -48. } else { 48. }) * remaining,
        SwitchStyle::Zoom => frame.scale -= 0.22 * remaining,
        SwitchStyle::Off => {}
    }
    frame
}

impl Indicator {
    pub fn new(shell: &Shell) -> Rc<Self> {
        let canvas = gtk::DrawingArea::new();
        canvas.set_has_window(false);
        canvas.set_widget_name("overview-step");
        canvas.style_context().add_class("overview-step");
        shell.stage.add_overlay(&canvas);
        shell.stage.set_overlay_pass_through(&canvas, true);
        if let Some(info) = canvas.accessible() {
            info.set_role(gtk::atk::Role::Notification);
        }
        let label = canvas.create_pango_layout(None);
        label.set_single_paragraph_mode(true);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_alignment(pango::Alignment::Center);
        let hint = Rc::new(Self {
            canvas,
            label,
            step: Cell::new((0, 0, 0)),
            motion: Cell::new(motion(SwitchStyle::Off, false, 1.)),
            outline: Cell::new(None),
            tick: RefCell::default(),
        });
        hint.canvas.connect_draw(
            glib::clone!(@weak hint => @default-return glib::Propagation::Stop, move |_, cr| {
                hint.draw(cr);
                glib::Propagation::Stop
            }),
        );
        hint
    }

    pub fn present(
        self: &Rc<Self>,
        shell: &Rc<Shell>,
        id: u32,
        index: usize,
        count: usize,
        reverse: bool,
        title: &str,
    ) {
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        self.set_outline(None);
        let (_, previous, old_count) = self.step.get();
        // Wrapping or closing a client shouldn't sweep the marker all the
        // way through the list of unrelated windows.
        let origin = if old_count == count && previous.abs_diff(index) == 1 {
            previous
        } else {
            index
        };
        self.step.set((origin, index, count));
        let text = format!("{} / {count}    ·    {title}", index + 1);
        self.label.set_text(&text);
        ui::accessible_name(&self.canvas, &text);

        let prefs = effects::effective_switching(shell.gaming_active());
        let style = prefs.alt_tab;
        let enter = move |t| {
            let mut frame = motion(style, reverse, t);
            // Never blink the title out on every repeat of a held shortcut.
            if old_count != 0 && style == SwitchStyle::Fade {
                frame.opacity = 0.7 + frame.opacity * 0.3;
            }
            frame
        };
        self.motion.set(enter(0.));
        self.canvas.show();
        self.redraw_card();
        if style == SwitchStyle::Off {
            return;
        }

        let start = glib::monotonic_time();
        let duration = f64::from(prefs.duration_ms) * 1000.;
        let activated = Cell::new(None);
        let tick = self.canvas.add_tick_callback(glib::clone!(
        @weak self as hint, @weak shell => @default-return glib::ControlFlow::Break,
        move |_, clock| {
            let now = clock.frame_time();
            let cancelled = effects::effective_switching(shell.gaming_active()).alt_tab != style;
            let t = if cancelled { 1. } else { (now - start) as f64 / duration };
            let frame = enter(t);
            if hint.motion.replace(frame) != frame {
                hint.redraw_card();
            }

            // COSMIC can report the focused toplevel several frames
            // after GTK delivers the first key to the destination.
            // Let the title animate immediately. Give the outline its
            // full interval after focus arrives, within the same burst.
            let mut waiting = !cancelled && activated.get().is_none() && now - start < 250_000;
            let outline = if !cancelled && (waiting || activated.get().is_some()) {
                destination(&shell, id).and_then(|rect| {
                    waiting = false;
                    let first = activated.get().unwrap_or(now);
                    activated.set(Some(first));
                    let elapsed = (now - first) as f64 / duration;
                    (elapsed < 1.).then(|| (rect, motion(style, reverse, elapsed)))
                })
            } else {
                None
            };
            hint.set_outline(outline);
            if t >= 1. && !waiting && outline.is_none() {
                hint.tick.take();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        }));
        self.tick.replace(Some(tick));
    }

    // Invalidate only the card and the old/new 2 px outline strips. Never
    // force a full output repaint for each step on a high refresh display.
    fn redraw_card(&self) {
        let (w, h) = (
            self.canvas.allocated_width(),
            self.canvas.allocated_height(),
        );
        let width = font_pixels(412) + 144;
        self.canvas
            .queue_draw_area((w - width) / 2, h / 2 - 76, width, 152);
    }

    fn set_outline(&self, next: Option<(Rect, Motion)>) {
        let old = self.outline.replace(next).map(|(r, _)| r);
        let next = next.map(|(r, _)| r);
        // A spanning window may have a negative origin. Clip only damage
        // so an off-screen edge never becomes a line on the monitor edge.
        let invalidate = |x: i32, y: i32, w, h| {
            let right = x.saturating_add(w).min(self.canvas.allocated_width());
            let bottom = y.saturating_add(h).min(self.canvas.allocated_height());
            let (x, y) = (x.max(0), y.max(0));
            if right > x && bottom > y {
                self.canvas.queue_draw_area(x, y, right - x, bottom - y);
            }
        };
        let redraw = |(x, y, w, h): Rect| {
            invalidate(x, y, w, 22);
            invalidate(x, y, 22, h);
            invalidate(x, y.saturating_add(h - 22), w, 22);
            invalidate(x.saturating_add(w - 22), y, 22, h);
        };
        if let Some(rect) = old {
            redraw(rect);
        }
        if let Some(rect) = next.filter(|r| Some(*r) != old) {
            redraw(rect);
        }
    }

    fn draw(&self, cr: &cairo::Context) {
        let style = self.canvas.style_context();
        let color = style.color(self.canvas.state_flags());
        let ink = |alpha| cr.set_source_rgba(color.red(), color.green(), color.blue(), alpha);
        let motion = self.motion.get();
        if let Some(((x, y, w, h), pulse)) = self.outline.get() {
            let inset = 4. + (1. - pulse.scale) * 60.;
            rounded(
                cr,
                f64::from(x) + inset,
                f64::from(y) + inset,
                f64::from(w) - 2. * inset,
                f64::from(h) - 2. * inset,
                10.,
            );
            ink(pulse.remaining * 0.92);
            cr.set_line_width(2.);
            let _ = cr.stroke();
        }

        let (w, h) = (
            self.canvas.allocated_width(),
            self.canvas.allocated_height(),
        );
        let width = (w - 32).min(font_pixels(412)).max(48);
        self.label.set_width((width - 36) * pango::SCALE);
        let (origin, index, count) = self.step.get();
        let height = f64::from(self.label.pixel_size().1 + if count > 1 { 44 } else { 28 });
        let width = f64::from(width);
        cr.translate(f64::from(w) / 2. + motion.offset, f64::from(h) / 2.);
        cr.scale(motion.scale, motion.scale);
        cr.translate(-width / 2., -height / 2.);
        if motion.opacity < 1. {
            cr.rectangle(-24., -24., width + 48., height + 48.);
            cr.clip();
            cr.push_group();
        }
        gtk::render_background(&style, cr, 0., 0., width, height);
        gtk::render_frame(&style, cr, 0., 0., width, height);
        gtk::render_layout(&style, cr, 18., 14., &self.label);
        if count > 1 {
            // Individual positions for a short list. For many windows
            // keep one legible marker and the exact count in the title.
            let track = ((count - 1).min(11) as f64 * 18.).min(width - 36.);
            let left = (width - track) / 2.;
            let gap = track / (count - 1) as f64;
            if gap >= 16. {
                for slot in 0..count {
                    rounded(cr, left + gap * slot as f64 - 2., height - 17., 4., 4., 2.);
                }
            } else {
                rounded(cr, left, height - 17., track, 4., 2.);
            }
            ink(0.38);
            let _ = cr.fill();
            let position = index as f64 + motion.remaining * (origin as f64 - index as f64);
            rounded(cr, left + gap * position - 7., height - 18., 14., 6., 3.);
            ink(1.);
            let _ = cr.fill();
        }
        if motion.opacity < 1. {
            let _ = cr.pop_group_to_source();
            let _ = cr.paint_with_alpha(motion.opacity);
        }
    }
}

fn destination(shell: &Shell, id: u32) -> Option<Rect> {
    let connector = crate::nested::current_connector();
    if connector.is_none() && shell.window.display().n_monitors() > 1 {
        return None;
    }
    let bounds = Cell::new(None);
    shell
        .taskbar()
        .windows()
        .covers(connector.as_deref(), |task, rect| {
            if task.id != id || !task.active || task.fullscreen || task.minimized {
                return false;
            }
            bounds.set(rect);
            true
        });
    bounds.get().filter(|&(_, _, w, h)| w > 44 && h > 44)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_indicator_uses_distinct_styles_and_reverses_direction() {
        let final_frame = motion(SwitchStyle::Off, false, 0.);
        for style in [
            SwitchStyle::Off,
            SwitchStyle::Fade,
            SwitchStyle::Zoom,
            SwitchStyle::Slide,
        ] {
            assert_eq!(motion(style, true, 1.), final_frame);
            assert_eq!(motion(style, false, 1.5), final_frame);
        }
        assert!(motion(SwitchStyle::Fade, false, 0.5).opacity < 1.);
        assert!(motion(SwitchStyle::Zoom, false, 0.5).scale < 1.);
        let offset = motion(SwitchStyle::Slide, false, 0.5).offset;
        assert!(offset > 0.);
        assert_eq!(motion(SwitchStyle::Slide, true, 0.5).offset, -offset);
    }
}
