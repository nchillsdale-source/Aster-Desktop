//! Drive wallpaper playback from the display's frame clock. Hidden, paused
//! and settled backgrounds need no active tick callbacks. Allow at most
//! one render job at a time.
//!
//! Track the time actually presented separately from work in progress.
//! Pausing should preserve the visible frame even when the renderer has
//! already prepared a later sample.

use super::{
    frames::{sample_time, Frames},
    gpu,
    layers::{Batch, Cache},
    scene::Scene,
    Pixels, Playback, Prepared,
};
use crate::landscape::workers;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// Size artwork in *device* pixels. GTK's allocation alone would give a
/// half-resolution texture on a 2× output. Bound very large outputs to the
/// area of UHD and independently limit pathological aspect ratios.
pub fn canvas_size(widget: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let scale = widget.scale_factor().max(1);
    bounded_size(
        (
            widget.allocated_width().saturating_mul(scale),
            widget.allocated_height().saturating_mul(scale),
        ),
        3840 * 2160,
    )
}

fn bounded_size((w, h): (i32, i32), pixels: u32) -> (i32, i32) {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let scale = (f64::from(pixels) / (w * h))
        .sqrt()
        .min(8192. / w.max(h))
        .min(1.);
    (
        (w * scale).floor().max(1.) as i32,
        (h * scale).floor().max(1.) as i32,
    )
}

/// An imported path animation may need three complete CPU frames. Keep
/// those samples bounded separately from a single still or a cached scene.
pub(super) fn frame_size(size: (i32, i32), animated: bool) -> (i32, i32) {
    if animated {
        bounded_size(size, 1920 * 1080)
    } else {
        size
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Measuring,
    Playing { fps: u32, accelerated: bool },
    Paused,
    Finished,
    Stopped,
}

/// Human-readable state of this wallpaper, independent of the Wayland
/// compositor's renderer. A successful capability probe alone never makes
/// the player's activity readout claim that it has drawn on the GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsStatus {
    pub accelerated: bool,
    pub summary: String,
    pub detail: String,
}

impl Default for GraphicsStatus {
    fn default() -> Self {
        Self {
            accelerated: false,
            summary: "Cached still image".into(),
            detail: "The wallpaper needs no animation loop or GPU textures.".into(),
        }
    }
}

impl GraphicsStatus {
    fn cpu(detail: impl Into<String>) -> Self {
        Self {
            accelerated: false,
            summary: "CPU rendering · Cairo".into(),
            detail: detail.into(),
        }
    }

    fn waiting() -> Self {
        Self {
            accelerated: false,
            summary: "Preparing graphics".into(),
            detail: "Waiting for the first wallpaper frame.".into(),
        }
    }
}

/// Keep the existing troubleshooting override authoritative, including
/// after switching workspaces or changing the saved preference.
pub fn forced_cairo() -> bool {
    std::env::var("ASTER_WALLPAPER_RENDERER").as_deref() == Ok("cairo")
}

/// A software GL context can retain a large driver and its thread pool even
/// after removing the GLArea. Honor explicit session overrides before GTK
/// creates one. Never infer capability from a vendor name or a missing device
/// file. With no override, try the real renderer as usual. The on-demand
/// Graphics check is independent and can still inspect the session's GL.
fn software_request(libgl: &str, gdk_gl: &str) -> Option<&'static str> {
    if ["1", "true", "yes", "on"]
        .iter()
        .any(|value| libgl.eq_ignore_ascii_case(value))
    {
        return Some("LIBGL_ALWAYS_SOFTWARE requests a software renderer for this session.");
    }
    if gdk_gl
        .split([':', ',', ' ', '\t', ';'])
        .any(|flag| flag.eq_ignore_ascii_case("disable"))
    {
        return Some("GDK_GL disables OpenGL for this session.");
    }
    None
}

struct Resize {
    timer: glib::SourceId,
    size: (i32, i32),
    fit: super::Fit,
}

pub struct Player {
    pub view: gtk::Stack,
    cpu: gtk::DrawingArea,
    accelerated: glib::WeakRef<gtk::GLArea>,
    graphics: RefCell<GraphicsStatus>,
    scene: Arc<Scene>,
    cache: Option<RefCell<Cache>>,
    resize_timer: RefCell<Option<Resize>>,
    frames: RefCell<Option<Frames>>,
    playback: Cell<Playback>,
    started: Cell<i64>,
    offset: Cell<f64>,
    displayed: Cell<f64>,
    last_tick: Cell<i64>,
    period: Cell<f64>,
    busy: Cell<bool>,
    dirty: Cell<bool>,
    failed: Cell<bool>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    report: Box<dyn Fn(&str)>,
}

impl Player {
    pub fn new(
        prepared: Prepared,
        playback: Playback,
        enabled: bool,
        report: impl Fn(&str) + 'static,
    ) -> Rc<Self> {
        let (cache, frames, dirty) = match prepared.pixels {
            Pixels::Layers(layers) => (Some(layers.into_cache()), None, false),
            // Another editor may change fit while the worker is drawing.
            // Recheck a baked bitmap on first map, even at the same size.
            Pixels::Frame(first, fit) => (
                None,
                Some(Frames::new(first.into_inner())),
                fit != playback.fit,
            ),
        };
        let player = Rc::new(Self {
            view: gtk::Stack::new(),
            cpu: gtk::DrawingArea::new(),
            accelerated: glib::WeakRef::new(),
            graphics: RefCell::new(GraphicsStatus::default()),
            scene: prepared.scene,
            cache: cache.map(RefCell::new),
            resize_timer: RefCell::default(),
            frames: RefCell::new(frames),
            playback: Cell::new(playback.normalized()),
            started: Cell::new(glib::monotonic_time()),
            offset: Cell::new(0.),
            displayed: Cell::new(0.),
            last_tick: Cell::new(0),
            period: Cell::new(1. / 60.),
            busy: Cell::new(false),
            dirty: Cell::new(dirty),
            failed: Cell::new(false),
            tick: RefCell::new(None),
            report: Box::new(report),
        });
        player.view.set_widget_name("svg-wallpaper");
        player.view.set_hexpand(true);
        player.view.set_vexpand(true);
        player.cpu.connect_draw(glib::clone!(@weak player => @default-return glib::Propagation::Proceed, move |area,cr| {
            player.draw_cairo(cr, area.allocated_width(), area.allocated_height());
            glib::Propagation::Stop
        }));
        player.view.add(&player.cpu);
        player.cpu.show();
        player.set_acceleration(enabled);
        player
            .view
            .connect_map(glib::clone!(@weak player => move |_| {
                player.resize();
                player.start();
            }));
        player
            .view
            .connect_unmap(glib::clone!(@weak player => move |_| player.stop()));
        player
            .view
            .connect_size_allocate(glib::clone!(@weak player => move |_,_|player.resize()));
        player
            .view
            .connect_scale_factor_notify(glib::clone!(@weak player => move |_|player.resize()));
        player
    }

    fn draw_cairo(&self, cr: &cairo::Context, width: i32, height: i32) {
        if let Err(err) = self.paint_frame(cr, width, height) {
            if !self.failed.replace(true) {
                eprintln!("SVG drawing failed: {err}");
            }
        }
    }

    /// Also used for the outgoing workspace backdrop. Hardware players
    /// already have CPU copies of the layers for context recovery. Reuse
    /// them at the displayed timestamp without a readback from OpenGL.
    pub(crate) fn paint_frame(
        &self,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) -> Result<(), cairo::Error> {
        let time = self.displayed.get();
        if let Some(cache) = &self.cache {
            cache
                .borrow()
                .paint(cr, time, width, height, self.playback.get().fit)
        } else if let Some(frames) = &*self.frames.borrow() {
            frames.paint(cr, width, height, time)
        } else {
            Ok(())
        }
    }

    /// Reuse validated scene data on another monitor. No screen capture,
    /// XML reparsing or per-monitor access to the original file is needed.
    pub(crate) fn snapshot(&self, fit: super::Fit) -> crate::landscape::Backdrop {
        let scene = self.scene.clone();
        let time = self.displayed.get();
        crate::landscape::snapshot(move |size| scene.render(time, size, fit).ok())
    }

    pub fn graphics(&self) -> GraphicsStatus {
        self.graphics.borrow().clone()
    }

    /// Change only the presentation backend. Both renderers share the
    /// current timestamp, cached artwork and any pending worker job.
    pub fn set_acceleration(self: &Rc<Self>, enabled: bool) {
        if !self.animated() {
            return;
        }
        if forced_cairo() {
            self.fallback("ASTER_WALLPAPER_RENDERER=cairo is set for this session.");
            return;
        }
        if !enabled {
            self.fallback("Software rendering is selected in Aster Settings.");
            return;
        }
        if let Some(reason) = software_request(
            &std::env::var("LIBGL_ALWAYS_SOFTWARE").unwrap_or_default(),
            &std::env::var("GDK_GL").unwrap_or_default(),
        ) {
            self.fallback(reason);
            return;
        }
        if self.accelerated.upgrade().is_some() {
            return;
        }
        self.graphics.replace(GraphicsStatus::waiting());
        let area = gpu::area(
            glib::clone!(@weak self as player => @default-return gpu::Sample::Layers(Rc::default(), Rc::default()), move |w, h| {
                let time = player.displayed.get();
                if let Some(cache) = &player.cache {
                    let cache = cache.borrow();
                    gpu::Sample::Layers(cache.images.clone(), cache.poses(time, w, h, player.playback.get().fit))
                } else {
                    // Players are created with exactly one source of pixels.
                    let frames = player.frames.borrow();
                    gpu::Sample::Frames(frames.as_ref().unwrap().blend(time))
                }
            }),
            glib::clone!(@weak self as player => move |area, state| {
                // A previous area's deferred failure must never tear down
                // a new one if the user switched backends before idle.
                if player.accelerated.upgrade().as_ref() != Some(area) {
                    return;
                }
                match state {
                    gpu::State::Waiting => {
                        player.graphics.replace(GraphicsStatus::waiting());
                    }
                    gpu::State::Active(detail) => {
                        if let Some(cache) = &player.cache {
                            cache.borrow().release_cpu_scratch();
                        }
                        if std::env::var_os("ASTER_DEBUG_WALLPAPER").is_some() {
                            eprintln!("Using GPU wallpaper rendering: {detail}");
                        }
                        let summary = if player.cache.is_some() {
                            "GPU rendering · Animated layers"
                        } else {
                            "GPU rendering · Frame blending"
                        };
                        player.graphics.replace(GraphicsStatus {
                            accelerated: true,
                            summary: summary.into(),
                            detail,
                        });
                    }
                    gpu::State::Failed(reason) => player.fallback(reason),
                }
            }),
            glib::clone!(@weak self as player => move |cr, w, h| player.draw_cairo(cr, w, h)),
        );
        self.accelerated.set(Some(&area));
        self.view.add(&area);
        area.show();
        self.view.set_visible_child(&area);
    }

    fn fallback(&self, reason: impl Into<String>) {
        let reason = reason.into();
        if std::env::var_os("ASTER_DEBUG_WALLPAPER").is_some() {
            eprintln!("Using Cairo wallpaper rendering: {reason}");
        }
        self.graphics.replace(GraphicsStatus::cpu(reason));
        if let Some(area) = self.accelerated.upgrade() {
            self.accelerated.set(None);
            self.view.set_visible_child(&self.cpu);
            self.view.remove(&area);
        }
        self.cpu.queue_draw();
    }

    fn time(&self, stamp: i64) -> f64 {
        let elapsed = if self.playback.get().paused {
            0
        } else {
            (stamp - self.started.get()).max(0)
        };
        self.offset.get() + elapsed as f64 / 1_000_000.
    }

    pub fn animated(&self) -> bool {
        !self.scene.finished(0.)
    }

    fn motion_state(&self) -> Motion {
        if self.failed.get() {
            Motion::Stopped
        } else if self.playback.get().paused {
            Motion::Paused
        } else if self.scene.finished(self.displayed.get()) {
            Motion::Finished
        } else {
            Motion::Measuring
        }
    }

    /// Watch existing draws only. Extra repaints triggered by a widget or
    /// by the settings panel itself must not count as new animation frames.
    /// The caller disconnects this signal when the readout leaves the screen.
    pub fn observe_rate(
        self: &Rc<Self>,
        report: impl Fn(Motion) + 'static,
    ) -> glib::SignalHandlerId {
        let sample = Cell::new((None, self.displayed.get(), 0_u32));
        let prefs = Cell::new(self.playback.get());
        let status = Cell::new(self.motion_state());
        report(status.get());
        let send = move |state| {
            if status.replace(state) != state {
                report(state);
            }
        };
        self.view.connect_draw(glib::clone!(@weak self as player => @default-return glib::Propagation::Proceed, move |_, _| {
            let (start, previous, count) = sample.get();
            let current = player.displayed.get();
            let playback = player.playback.get();
            let changed = playback != prefs.replace(playback);
            if changed || !player.running() {
                sample.set((None, current, 0));
                send(player.motion_state());
            } else if current != previous {
                let now = Instant::now();
                // Measure complete intervals. The first paint after opening
                // settings can be a fraction of a frame away.
                let Some(start) = start else {
                    sample.set((Some(now), current, 0));
                    return glib::Propagation::Proceed;
                };
                let elapsed = now.duration_since(start).as_secs_f64();
                if elapsed >= 1.0 {
                    send(Motion::Playing {
                        fps: (f64::from(count + 1) / elapsed).round() as u32,
                        accelerated: player.graphics.borrow().accelerated,
                    });
                    sample.set((Some(now), current, 0));
                } else {
                    sample.set((Some(start), current, count + 1));
                }
            }
            glib::Propagation::Proceed
        }))
    }

    pub fn configure(self: &Rc<Self>, next: Playback) {
        let before = self.playback.get();
        let next = next.normalized();
        if before == next {
            return;
        }
        // A fullscreen client or Reduce motion changes effective pause for
        // the whole desktop. A still SVG has no clock to suspend and can
        // keep its full-resolution bitmap until its geometry changes.
        if !self.animated() && before.fit == next.fit {
            self.playback.set(next);
            return;
        }
        self.stop();
        // Freeze the frame that is actually on screen. Restart from that
        // exact timestamp even if the animation was paused for an hour.
        self.offset.set(self.displayed.get());
        self.started.set(glib::monotonic_time());
        self.playback.set(next);
        let retry = self.failed.replace(false);
        if self.cache.is_none() {
            if retry
                || before.fit != next.fit
                || before.fps != next.fps
                || before.smooth != next.smooth
            {
                self.reset_frames();
            } else {
                // A pause can land between two rendered samples. Preserve
                // that exact blend and any pending next frame. Repaint the
                // status observer without queuing a new GL render.
                // stop() cancelled a pending resize. Recheck it even while
                // paused so the last viewport still gets a sharp image.
                self.resize();
                self.view.queue_draw();
            }
        } else {
            self.resize();
            self.redraw();
        }
        self.start();
    }

    fn resize(self: &Rc<Self>) {
        if self.view.is_mapped() {
            self.request_resize(canvas_size(&self.view));
        }
    }

    /// Keep painting the current layers or complete SVG frames during an
    /// interactive resize. A still import can need an entire UHD raster,
    /// so it needs the same coalescing as a multi-layer animation. GTK
    /// also emits size-allocate for unrelated layout changes. Only restart
    /// the delay when the actual physical target or fit has changed.
    fn request_resize(self: &Rc<Self>, size: (i32, i32)) {
        let fit = self.playback.get().fit;
        if self
            .resize_timer
            .borrow()
            .as_ref()
            .is_some_and(|r| r.size == size && r.fit == fit)
        {
            return;
        }
        self.cancel_resize();
        if let Some(cache) = &self.cache {
            // A layer worker rechecks the allocation before installing its
            // result. It will schedule another pass if that size is stale.
            if self.busy.get() || cache.borrow().matches(size, fit) {
                return;
            }
        } else {
            let target = frame_size(size, self.animated());
            let current = self.frames.borrow().as_ref().unwrap().size();
            if self.dirty.get() && !self.busy.get() {
                self.reset_frames();
                return;
            }
            if current == target {
                return;
            }
            // A provisional 1×1 startup frame is not usable during a drag.
            if current.0 <= 1 || current.1 <= 1 {
                self.reset_frames();
                return;
            }
        }
        let timer = glib::timeout_add_local_once(
            Duration::from_millis(180),
            glib::clone!(@weak self as player => move || {
                player.resize_timer.take();
                if player.cache.is_some() {
                    player.rebuild(size, fit);
                } else {
                    player.reset_frames();
                }
            }),
        );
        self.resize_timer.replace(Some(Resize { timer, size, fit }));
    }

    fn cancel_resize(&self) {
        if let Some(resize) = self.resize_timer.take() {
            resize.timer.remove();
        }
    }

    /// Reuse the validated scene in memory. Finish at most one rebuild
    /// before checking the latest output again, and never reset the clock
    /// or discard a working cache on a failed or superseded resize.
    fn rebuild(self: &Rc<Self>, size: (i32, i32), fit: super::Fit) {
        let scene = self.scene.clone();
        let owner = Rc::downgrade(self);
        self.busy.set(true);
        glib::MainContext::default().spawn_local(async move {
            let jobs = workers::current();
            let ready = gio::spawn_blocking(move || {
                let _drawing = jobs.begin()?;
                Batch::build(&scene.source, size, fit)
            })
            .await;
            let Some(player) = owner.upgrade() else {
                return;
            };
            player.busy.set(false);
            if !player.view.is_mapped() {
                return;
            }
            if canvas_size(&player.view) != size || player.playback.get().fit != fit {
                player.resize();
                return;
            }
            if let (Ok(Some(batch)), Some(cache)) = (ready, &player.cache) {
                cache.replace(batch.into_cache());
                player.redraw();
            }
        });
    }

    fn redraw(&self) {
        if let Some(area) = self.accelerated.upgrade() {
            area.queue_render();
        } else {
            self.cpu.queue_draw();
        }
    }

    fn stop(&self) {
        self.cancel_resize();
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        self.last_tick.set(0);
    }

    fn running(&self) -> bool {
        !self.playback.get().paused
            && !self.failed.get()
            && self.view.is_mapped()
            && !self.scene.finished(self.displayed.get())
    }

    fn start(self: &Rc<Self>) {
        if !self.running() || self.tick.borrow().is_some() {
            return;
        }
        let tick = self.view.add_tick_callback(glib::clone!(@weak self as player => @default-return glib::ControlFlow::Break, move |_,clock| {
            if player.running() {
                player.present(clock.frame_time());
                glib::ControlFlow::Continue
            } else {
                player.tick.take();
                glib::ControlFlow::Break
            }
        }));
        self.tick.replace(Some(tick));
    }

    fn present(self: &Rc<Self>, stamp: i64) {
        let prefs = self.playback.get();
        let elapsed = stamp - self.last_tick.replace(stamp);
        // Use observed frame intervals. A nested compositor may advertise a
        // nominal 60 Hz and still deliver a frame only every second refresh.
        if (2_000..=80_000).contains(&elapsed) {
            self.period
                .set(self.period.get() * 0.75 + elapsed as f64 / 4_000_000.);
        }
        let now = self.scene.clip_time(sample_time(self.time(stamp), prefs));
        let mut show = now;
        let mut next = None;
        if let Some(frames) = self.frames.borrow_mut().as_mut() {
            show = frames.advance(now, prefs.smooth);
            if !self.busy.get() && !self.scene.finished(frames.end()) {
                next = frames.next(now, self.period.get(), prefs.fps);
            }
        }
        if let Some(time) = next {
            self.request(self.scene.clip_time(time), false);
        }
        if show > self.displayed.get() {
            self.displayed.set(show);
            self.redraw();
        }
    }

    fn reset_frames(self: &Rc<Self>) {
        self.cancel_resize();
        if !self.view.is_mapped() || self.busy.get() {
            self.dirty.set(true);
            return;
        }
        self.dirty.set(false);
        if let Some(frames) = self.frames.borrow_mut().as_mut() {
            frames.reset(frame_size(canvas_size(&self.view), self.animated()));
        }
        self.request(self.displayed.get(), true);
    }

    /// Worker jobs return only a completed Cairo buffer. A resize or fit
    /// change invalidates the result without enqueuing a series of old sizes.
    fn request(self: &Rc<Self>, time: f64, replace: bool) {
        let size = self.frames.borrow().as_ref().unwrap().size();
        let scene = self.scene.clone();
        let fit = self.playback.get().fit;
        self.busy.set(true);
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let start = Instant::now();
            let jobs = workers::current();
            let result = gio::spawn_blocking(move || {
                let _drawing = jobs.begin().ok_or("The desktop is shutting down")?;
                scene.render(time, size, fit)
            })
            .await
            .unwrap_or_else(|_| Err("The SVG renderer stopped unexpectedly".into()));
            let Some(player) = owner.upgrade() else {
                return;
            };
            player.busy.set(false);
            if player.dirty.get() {
                player.reset_frames();
                return;
            }
            match result {
                Ok(pixels) => {
                    let mut ready = player.frames.borrow_mut();
                    let frames = ready.as_mut().unwrap();
                    if replace {
                        frames.replace(pixels.into_inner(), time);
                        player.redraw();
                    } else {
                        frames.push(pixels.into_inner(), time, start.elapsed().as_secs_f64());
                    }
                }
                Err(message) => {
                    player.failed.set(true);
                    (player.report)(&message);
                }
            }
        });
    }

    #[cfg(test)]
    pub fn state(&self) -> (f64, bool) {
        (
            self.displayed.get(),
            self.busy.get() || self.tick.borrow().is_some(),
        )
    }

    #[cfg(test)]
    pub(super) fn layers_current(&self) -> bool {
        self.cache.as_ref().is_some_and(|cache| {
            cache
                .borrow()
                .matches(canvas_size(&self.view), self.playback.get().fit)
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[test]
fn uhd_art_and_vector_frames_have_separate_bounds() {
    let physical = |w, h| bounded_size((w, h), 3840 * 2160);
    assert_eq!(physical(3440, 1440), (3440, 1440));
    assert_eq!(physical(7680, 4320), (3840, 2160));
    assert_eq!(physical(i32::MAX, 0), (8192, 1));
    assert_eq!(frame_size((3840, 2160), false), (3840, 2160));
    assert_eq!(frame_size((3840, 2160), true), (1920, 1080));
}

#[cfg(test)]
#[test]
fn explicit_software_requests_skip_automatic_gl_only() {
    for requested in ["1", "true", "YES", "on"] {
        assert!(software_request(requested, "").unwrap().contains("LIBGL"));
    }
    for flags in ["disable", "debug,disable", "disable:gles"] {
        assert!(software_request("", flags).unwrap().contains("GDK_GL"));
    }
    for unset in ["", "0", "FALSE", "off", "no", "unknown"] {
        assert_eq!(software_request(unset, "gles"), None);
    }
    assert_eq!(software_request("", "not-disabled"), None);
}

/// A burst of physical size changes should keep one intact full-frame
/// raster. The timer must survive incidental reallocations at the same
/// size and disappear if we return to the original size or unmap.
#[cfg(test)]
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_frame_resize_coalesces_before_rasterizing() {
    use super::Fit;
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(620, 480);
    let container = gtk::Fixed::new();
    window.add(&container);
    let wait = |ready: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !ready() {
            assert!(start.elapsed() < Duration::from_secs(5));
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    for effect in [
        "",
        r#"<animate attributeName="fill" values="red;blue" dur="2s"/>"#,
    ] {
        let source = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8">
            <rect width="8" height="8">{effect}</rect></svg>"#
        );
        let scene = Arc::new(Scene::load(&source).unwrap());
        let prepared = Prepared {
            pixels: Pixels::Frame(
                scene.render(0., (240, 160), Fit::Cover).unwrap(),
                Fit::Cover,
            ),
            scene,
            original: None,
        };
        let paused = Playback {
            paused: true,
            fit: Fit::Contain,
            ..Playback::default()
        };
        let player = Player::new(prepared, paused, false, |message| panic!("{message}"));
        player.view.set_size_request(240, 160);
        container.put(&player.view, 0, 0);
        window.show_all();
        let cached = || {
            let guard = player.frames.borrow();
            let frames = guard.as_ref().unwrap();
            (frames.size(), frames.blend(0.).first.serial)
        };
        let pending = || {
            player
                .resize_timer
                .borrow()
                .as_ref()
                .map(|r| r.timer.as_raw())
        };
        let settled = || {
            player.view.is_mapped()
                && player.view.allocated_width() >= 240
                && cached().0 == canvas_size(&player.view)
                && !player.busy.get()
                && pending().is_none()
        };
        wait(&settled);
        let original = cached();
        assert!(original.1 > 1, "the prepared fit was superseded before map");
        let (x, y) = original.0;
        for delta in 1..90 {
            let size = (x + delta, y);
            player.request_resize(size);
            let timer = pending().unwrap();
            player.request_resize(size);
            assert_eq!(pending(), Some(timer));
            assert!(!player.busy.get());
            assert_eq!(cached(), original);
        }
        player.request_resize((x, y));
        assert!(pending().is_none());
        player.view.set_size_request(380, 240);
        wait(&|| player.view.allocated_width() >= 380 && settled());
        assert_eq!(cached().1, original.1 + 1);
        assert_eq!(player.state(), (0., false));
        player.request_resize((x, y));
        assert!(pending().is_some());
        container.remove(&player.view);
        assert!(pending().is_none());
    }
    window.close();
}

/// Entering and leaving fullscreen calls configure with just the effective
/// pause flag changed. Check actual buffer identities, not only timestamps.
#[cfg(test)]
#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_pause_retains_static_and_blended_pixels() {
    use super::Fit;
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(360, 200);
    let paused = Playback {
        paused: true,
        fps: 12,
        ..Playback::default()
    };
    let running = Playback {
        paused: false,
        ..paused
    };
    for effect in [
        "",
        r#"<animate attributeName="fill" values="red;blue" dur="2s"/>"#,
    ] {
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8">
            <rect width="8" height="8">{effect}</rect></svg>"#
        );
        let scene = Arc::new(Scene::load(&xml).unwrap());
        let prepared = Prepared {
            pixels: Pixels::Frame(
                scene.render(0., (360, 200), Fit::Cover).unwrap(),
                Fit::Cover,
            ),
            scene,
            original: None,
        };
        let player = Player::new(prepared, paused, false, |message| panic!("{message}"));
        window.add(&player.view);
        window.show_all();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !player.view.is_mapped() || player.busy.get() || player.view.allocated_width() < 2 {
            assert!(Instant::now() < deadline);
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
        if !effect.is_empty() {
            let mut frames = player.frames.borrow_mut();
            let frames = frames.as_mut().unwrap();
            let end = player.scene.render(1., frames.size(), Fit::Cover).unwrap();
            frames.push(end.into_inner(), 1., 0.01);
            player.displayed.set(0.25);
        }
        let displayed = || {
            let time = player.displayed.get();
            let blend = player.frames.borrow().as_ref().unwrap().blend(time);
            (
                time,
                blend.first.serial,
                blend.next.map(|(image, amount)| (image.serial, amount)),
            )
        };
        let before = displayed();
        assert_eq!(before.2.is_some(), !effect.is_empty());
        for prefs in [running, paused, running, paused] {
            player.configure(prefs);
            assert!(!player.busy.get(), "pause must never request new pixels");
            assert_eq!(before, displayed());
            assert_eq!(player.state().1, !effect.is_empty() && !prefs.paused);
        }
        player.configure(Playback {
            fit: Fit::Contain,
            ..paused
        });
        assert!(player.busy.get(), "a new fit still needs new pixels");
        window.remove(&player.view);
    }
    window.close();
}
