//! Change project data and widgets immediately. Only the outgoing wallpaper
//! can survive the switch, on its own output and below the new widgets.
//! Nothing here observes a client, a note, the panel or a compositor buffer.
use super::*;
use crate::effects::{self, SwitchStyle, Switching};
use cairo::{Context, ImageSurface};

const NAME: &str = "workspace-transition";
const LOAD_MS: u64 = 400;
const MAX_PIXELS: f64 = 8_388_608.; // 32 MiB across all outputs.

// The view owns its pixels. Weak handles let a new shortcut pick up from
// the last displayed frame without keeping a finished animation alive.
#[derive(Default)]
pub(in crate::shell) struct Transitions(RefCell<Vec<Layer>>);

struct Layer {
    view: glib::WeakRef<gtk::DrawingArea>,
    frame: Weak<Frame>,
    primary: Option<Option<gdk::Monitor>>,
}

struct Frame {
    image: ImageSurface,
    motion: Motion,
    forward: bool,
    displayed: Cell<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Play(SwitchStyle),
    Settle,
}

impl Motion {
    fn next(style: SwitchStyle, prior: Option<&Frame>) -> Self {
        // Repeatedly sliding or zooming a partially composed frame would
        // copy its seams across the desktop. Keep the exact visible frame,
        // then dissolve it in place without a second transform or dimmer.
        if prior.is_some_and(|frame| frame.motion == Self::Settle || frame.displayed.get() > 0.) {
            Self::Settle
        } else {
            Self::Play(style)
        }
    }

    fn duration(self, preferred: u16) -> u16 {
        match self {
            Self::Play(_) => preferred,
            Self::Settle => preferred.min(140),
        }
    }
}

impl Layer {
    fn detach(&self) -> Option<(gtk::Overlay, Rc<Frame>)> {
        let view = self.view.upgrade()?;
        let canvas = view.parent()?.downcast::<gtk::Overlay>().ok()?;
        let frame = self.frame.upgrade();
        remove(&canvas, &view);
        if self
            .primary
            .as_ref()
            .is_some_and(|original| *original != crate::nested::panel_monitor())
        {
            return None;
        }
        Some((canvas, frame?))
    }
}

fn density(sizes: &[(i32, i32, i32)]) -> f64 {
    let mut total = 0.;
    let mut edge: f64 = 1.;
    for &(w, h, scale) in sizes {
        let width = f64::from(w) * f64::from(scale);
        let height = f64::from(h) * f64::from(scale);
        total += width * height;
        edge = edge.max(width).max(height);
    }
    (MAX_PIXELS / total.max(1.))
        .sqrt()
        .min(8192. / edge)
        .min(1.)
}

fn wallpaper(
    board: &Board,
    canvas: &gtk::Overlay,
    scale: f64,
    prior: Option<Rc<Frame>>,
) -> Option<ImageSurface> {
    let child = canvas.child()?;
    let (w, h) = (child.allocated_width(), child.allocated_height());
    if !child.is_mapped() || w < 2 || h < 2 {
        return None;
    }
    snapshot(
        (w, h),
        scale,
        board.wallpaper_pending(canvas),
        prior,
        |cr| {
            if let Some(player) = board.wallpaper_player(canvas) {
                player.paint_frame(cr, w, h).ok()?;
            } else {
                // Only the built-in, leaf drawing area is eligible. Never draw
                // the overlay itself or fall back to a screen capture.
                child.downcast::<gtk::DrawingArea>().ok()?.draw(cr);
            }
            Some(())
        },
    )
}

fn snapshot(
    (w, h): (i32, i32),
    scale: f64,
    pending: bool,
    prior: Option<Rc<Frame>>,
    background: impl FnOnce(&Context) -> Option<()>,
) -> Option<ImageSurface> {
    let width = (f64::from(w) * scale) as i32;
    let height = (f64::from(h) * scale) as i32;
    if width < 2 || height < 2 || f64::from(width) * f64::from(height) > MAX_PIXELS {
        return None;
    }
    let prior =
        prior.filter(|frame| frame.image.width() == width && frame.image.height() == height);
    if pending
        || prior
            .as_ref()
            .is_some_and(|frame| frame.displayed.get() == 0.)
    {
        // A loading gradient must never become the outgoing image.
        // Cairo clones only the handle, so an immediate repeat is free.
        return prior.map(|frame| frame.image.clone());
    }
    let image = ImageSurface::create(cairo::Format::Rgb24, width, height).ok()?;
    let cr = Context::new(&image).ok()?;
    cr.scale(
        f64::from(width) / f64::from(w),
        f64::from(height) / f64::from(h),
    );
    cr.save().ok()?;
    background(&cr)?;
    cr.restore().ok()?;
    if let Some(frame) = prior {
        // During A → B → C the screen can still contain part of A. Bake
        // it into B's snapshot, then release A before the next output.
        paint(
            &cr,
            &frame.image,
            (w, h),
            frame.motion,
            frame.forward,
            frame.displayed.get(),
        )
        .ok()?;
    }
    cr.status().ok()?;
    Some(image)
}

impl Shell {
    /// A lock or power request should drop all outgoing pixels and
    /// the switcher title immediately, even while frame clocks pause.
    pub(crate) fn end_transitions(&self) {
        self.pending_handoff.take();
        self.end_cycle();
        for layer in self.transitions.0.take() {
            layer.detach();
        }
    }

    pub(super) fn transition_workspace(&self, forward: bool) {
        let prefs = effects::effective_switching(self.gaming_active());
        let mut canvases = vec![self.board.canvas.clone()];
        crate::nested::for_each_background(|canvas| canvases.push(canvas.clone()));
        let mut previous: Vec<_> = self
            .transitions
            .0
            .take()
            .iter()
            .filter_map(Layer::detach)
            .filter(|(canvas, _)| canvas.is_mapped())
            .collect();
        if prefs.workspace == SwitchStyle::Off {
            return;
        }
        canvases.retain(|canvas| canvas.is_mapped());
        let sizes: Vec<_> = canvases
            .iter()
            .map(|canvas| {
                // A second shortcut can arrive before GTK has allocated the
                // wallpaper from the previous one. Flush only layout, never pump
                // the main loop in the middle of a workspace transaction.
                if let Some(window) = canvas
                    .toplevel()
                    .and_then(|w| w.downcast::<gtk::Window>().ok())
                {
                    window.check_resize();
                }
                let size = canvas.child().map_or((0, 0), |child| {
                    (child.allocated_width(), child.allocated_height())
                });
                (size.0, size.1, canvas.scale_factor())
            })
            .collect();
        let ratio = density(&sizes);
        for (canvas, (_, _, scale)) in canvases.iter().zip(sizes) {
            let prior = previous
                .iter()
                .position(|(output, _)| output == canvas)
                .map(|i| previous.swap_remove(i).1);
            let motion = Motion::next(prefs.workspace, prior.as_deref());
            if let Some(image) = wallpaper(&self.board, canvas, ratio * f64::from(scale), prior) {
                self.animate_background(canvas, prefs, motion, forward, image);
            }
        }
    }

    fn animate_background(
        &self,
        canvas: &gtk::Overlay,
        prefs: Switching,
        motion: Motion,
        forward: bool,
        image: ImageSurface,
    ) {
        let view = gtk::DrawingArea::new();
        view.set_has_window(false);
        view.set_widget_name(NAME);
        if let Some(info) = view.accessible() {
            info.set_role(gtk::atk::Role::RedundantObject);
        }
        let primary = (*canvas == self.board.canvas).then(crate::nested::panel_monitor);
        let frame = Rc::new(Frame {
            image,
            motion,
            forward,
            displayed: Cell::new(0.),
        });
        self.transitions.0.borrow_mut().push(Layer {
            view: view.downgrade(),
            frame: Rc::downgrade(&frame),
            primary: primary.clone(),
        });
        let progress = Rc::new(Cell::new(0.));
        view.connect_draw(glib::clone!(@strong progress => move |area, cr| {
            let size = (area.allocated_width(), area.allocated_height());
            let t = progress.get();
            if paint(cr, &frame.image, size, frame.motion, frame.forward, t).is_ok() {
                frame.displayed.set(t);
            }
            glib::Propagation::Stop
        }));
        canvas.add_overlay(&view);
        canvas.reorder_overlay(&view, 0);
        canvas.set_overlay_pass_through(&view, true);
        view.show();

        let owner = self.owner.clone();
        let start = Cell::new(None);
        let duration = motion.duration(prefs.duration_ms);
        let deadline = glib::monotonic_time() + (LOAD_MS * 1000) as i64;
        let output = canvas.downgrade();
        // GTK can move the persistent primary canvas during a transition.
        // Never carry one monitor's old picture onto another connector.
        view.add_tick_callback(move |view, clock| {
            let Some(canvas) = output.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(shell) = owner.upgrade().filter(|shell| {
                primary
                    .as_ref()
                    .is_none_or(|original| *original == crate::nested::panel_monitor())
                    && effects::effective_switching(shell.gaming_active()).workspace
                        == prefs.workspace
            }) else {
                remove(&canvas, view);
                return glib::ControlFlow::Break;
            };
            // Give an incoming SVG a short grace period to replace its
            // loading backdrop. The new desktop already receives input.
            let now = clock.frame_time();
            if start.get().is_none() && now < deadline && shell.board.wallpaper_pending(&canvas) {
                return glib::ControlFlow::Continue;
            }
            let then = start.get().unwrap_or(now);
            start.set(Some(then));
            let t = (now - then) as f64 / (f64::from(duration) * 1000.);
            if t >= 1. {
                remove(&canvas, view);
                return glib::ControlFlow::Break;
            }
            progress.set(effects::ease(t));
            view.queue_draw();
            glib::ControlFlow::Continue
        });
        // A hidden surface may stop receiving frames before the last tick.
        // Only weak references survive a completed or superseded switch.
        glib::timeout_add_local_once(
            Duration::from_millis(LOAD_MS + u64::from(duration) + 100),
            glib::clone!(@weak canvas, @weak view => move || remove(&canvas, &view)),
        );
    }
}

fn remove(canvas: &gtk::Overlay, view: &gtk::DrawingArea) {
    if view.parent().as_ref() == Some(canvas.upcast_ref()) {
        canvas.remove(view);
        canvas.queue_draw();
    }
}

fn paint(
    cr: &Context,
    image: &ImageSurface,
    size: (i32, i32),
    motion: Motion,
    forward: bool,
    t: f64,
) -> Result<(), cairo::Error> {
    if motion == Motion::Play(SwitchStyle::Off) || t >= 1. || size.0 <= 0 || size.1 <= 0 {
        return Ok(());
    }
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let direction = if forward { -1. } else { 1. };
    let slide = motion == Motion::Play(SwitchStyle::Slide);
    let shift = if slide {
        (direction * w * t).round()
    } else {
        0.
    };
    let scale = if motion == Motion::Play(SwitchStyle::Zoom) {
        1. - direction * 0.18 * t
    } else {
        1.
    };
    cr.save()?;
    cr.translate(shift + (1. - scale) * w / 2., (1. - scale) * h / 2.);
    cr.rectangle(0., 0., w * scale, h * scale);
    cr.clip();
    cr.scale(
        scale * w / f64::from(image.width()),
        scale * h / f64::from(image.height()),
    );
    cr.set_source_surface(image, 0., 0.)?;
    cr.source().set_extend(cairo::Extend::Pad);
    cr.source().set_filter(cairo::Filter::Bilinear);
    cr.paint_with_alpha(if slide { 1. } else { 1. - t })?;
    cr.restore()?;
    if slide {
        let edge = if forward { w + shift } else { shift };
        let shade = cairo::LinearGradient::new(edge, 0., edge - direction * 24., 0.);
        shade.add_color_stop_rgba(0., 0., 0., 0., 0.24);
        shade.add_color_stop_rgba(1., 0., 0., 0., 0.);
        cr.set_source(&shade)?;
        cr.rectangle(edge, 0., -direction * 24., h);
        cr.fill()?;
    } else if motion == Motion::Play(SwitchStyle::Fade) {
        // Two projects can share exactly the same wallpaper. A slight
        // dip in brightness keeps the change perceptible in that case.
        cr.set_source_rgba(0., 0., 0., 0.48 * t * (1. - t));
        cr.paint()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_backdrops_respect_output_density_and_shared_budget() {
        assert_eq!(density(&[(3440, 1440, 1), (1920, 1080, 1)]), 1.);
        let displays = [(3840, 2160, 2), (1920, 1200, 2), (2560, 1440, 1)];
        let ratio = density(&displays);
        let pixels: i64 = displays
            .into_iter()
            .map(|(w, h, scale)| {
                (f64::from(w * scale) * ratio) as i64 * (f64::from(h * scale) * ratio) as i64
            })
            .sum();
        assert!(pixels as f64 <= MAX_PIXELS);
        assert!(pixels as f64 > MAX_PIXELS * 0.99);
        assert!(density(&[(i32::MAX, 1, 2)]) * 2. * f64::from(i32::MAX) <= 8192.);
    }

    #[test]
    fn interrupted_switch_reuses_pixels_without_painting_a_loading_backdrop() {
        let previous = Rc::new(Frame {
            image: ImageSurface::create(cairo::Format::Rgb24, 180, 100).unwrap(),
            motion: Motion::Play(SwitchStyle::Slide),
            forward: true,
            displayed: Cell::new(0.),
        });
        let capture = |scale, pending, prior| {
            snapshot((180, 100), scale, pending, prior, |_| {
                panic!("unexpected wallpaper draw")
            })
        };
        let original = previous.image.to_raw_none();
        let immediate = capture(1., false, Some(previous.clone())).unwrap();
        assert_eq!(immediate.to_raw_none(), original);
        previous.displayed.set(0.3);
        assert!(capture(1., true, None).is_none());
        assert!(capture(2., true, Some(previous.clone())).is_none());
        let pending = capture(1., true, Some(previous)).unwrap();
        assert_eq!(pending.to_raw_none(), original);
    }

    #[test]
    fn interrupted_switch_hands_off_the_visible_frame_and_releases_the_previous_one() {
        let size = (180, 100);
        let scale = 1.25;
        let fill = |red| {
            snapshot(size, scale, false, None, |cr| {
                cr.set_source_rgb(red, 0., 1. - red);
                cr.paint().ok()
            })
            .unwrap()
        };
        for style in [SwitchStyle::Slide, SwitchStyle::Fade, SwitchStyle::Zoom] {
            for forward in [false, true] {
                // Reference image of the actual A → B draw at the last
                // displayed position, including the slide shadow.
                let expected = fill(0.);
                let original = fill(1.);
                {
                    let cr = Context::new(&expected).unwrap();
                    cr.scale(scale, scale);
                    paint(&cr, &original, size, Motion::Play(style), forward, 0.42).unwrap();
                }
                let frame = Rc::new(Frame {
                    image: original,
                    motion: Motion::Play(style),
                    forward,
                    displayed: Cell::new(0.42),
                });
                let weak = Rc::downgrade(&frame);
                let actual = snapshot(size, scale, false, Some(frame), |cr| {
                    cr.set_source_rgb(0., 0., 1.);
                    cr.paint().ok()
                })
                .unwrap();
                assert!(weak.upgrade().is_none());
                assert!(
                    actual.take_data().unwrap().as_ref() == expected.take_data().unwrap().as_ref(),
                    "jump on {style:?} forward={forward}"
                );
            }
        }
    }

    #[test]
    fn repeated_reversals_never_slide_a_previous_seam_across_the_desktop() {
        let size = (256, 8);
        let style = SwitchStyle::Slide;
        let mut motion = Motion::next(style, None);
        assert_eq!(motion.duration(500), 500);
        let mut image = snapshot(size, 1., false, None, |cr| {
            cr.set_source_rgb(1., 0., 0.);
            cr.paint().ok()
        })
        .unwrap();
        for n in 0..16 {
            let frame = Rc::new(Frame {
                image,
                motion,
                forward: n % 2 == 0,
                displayed: Cell::new(if n == 0 { 0.5 } else { 0.125 }),
            });
            motion = Motion::next(style, Some(&frame));
            assert_eq!(motion, Motion::Settle);
            assert_eq!(motion.duration(500), 140);
            assert_eq!(motion.duration(80), 80);
            image = snapshot(size, 1., false, Some(frame), |cr| {
                let red = f64::from(n % 2);
                cr.set_source_rgb(red, 0., 1. - red);
                cr.paint().ok()
            })
            .unwrap();
            // Flat artwork must stay uniform on either side of the
            // original boundary. Exclude its 24 px shadow on the right.
            let pixels = image.data().unwrap();
            let row = &pixels[..256 * 4];
            for part in [&row[..128 * 4], &row[152 * 4..]] {
                assert!(
                    part.as_chunks::<4>().0.iter().all(|p| p == &part[..4]),
                    "strip at {n}"
                );
            }
            assert_ne!(row[..4], row[252 * 4..]);
        }
        assert_eq!(Motion::next(style, None), Motion::Play(style));
    }

    #[test]
    fn switching_workspace_paints_direction_and_releases_the_incoming_image() {
        // Opaque red artwork over the new blue workspace. Probe actual
        // Cairo output away from the sliding edge's shadow.
        let fill = |r, b| {
            let surface = ImageSurface::create(cairo::Format::Rgb24, 180, 100).unwrap();
            let cr = Context::new(&surface).unwrap();
            cr.set_source_rgb(r, 0., b);
            cr.paint().unwrap();
            surface
        };
        let previous = fill(1., 0.);
        let sample = |style, forward, t, x: usize| {
            let mut output = fill(0., 1.);
            paint(
                &Context::new(&output).unwrap(),
                &previous,
                (180, 100),
                Motion::Play(style),
                forward,
                t,
            )
            .unwrap();
            let i = 50 * output.stride() as usize + x * 4;
            let bytes = output.data().unwrap();
            u32::from_ne_bytes(bytes[i..i + 4].try_into().unwrap()) & 0xffffff
        };
        let (red, blue) = (0xff0000, 0x0000ff);
        for style in [SwitchStyle::Fade, SwitchStyle::Slide, SwitchStyle::Zoom] {
            assert_eq!(sample(style, true, 0., 80), red);
            assert_eq!(sample(style, true, 1., 80), blue);
        }
        assert_eq!(sample(SwitchStyle::Off, true, 0., 80), blue);
        assert_eq!(sample(SwitchStyle::Slide, true, 0.5, 30), red);
        assert_eq!(sample(SwitchStyle::Slide, true, 0.5, 150), blue);
        assert_eq!(sample(SwitchStyle::Slide, false, 0.5, 30), blue);
        assert_eq!(sample(SwitchStyle::Slide, false, 0.5, 150), red);
        assert_eq!(sample(SwitchStyle::Zoom, false, 0.5, 2), blue);
        assert_ne!(sample(SwitchStyle::Zoom, true, 0.5, 2), blue);
        let purple = sample(SwitchStyle::Fade, true, 0.5, 2);
        assert!(purple >> 16 > 80 && purple & 255 > 80);
    }
}
