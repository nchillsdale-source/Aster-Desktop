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
    layers::Cache,
    scene::Scene,
    Playback, Prepared,
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

/// Bound CPU rendering cost on large or scaled displays. Cached layers have
/// a separate texture budget and use the actual output geometry at draw time.
pub fn canvas_size(widget: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let w = widget.allocated_width().max(1) as f64;
    let h = widget.allocated_height().max(1) as f64;
    let scale = (2_073_600. / (w * h))
        .sqrt()
        .min(widget.scale_factor().max(1) as f64);
    (
        (w * scale).floor().max(1.) as i32,
        (h * scale).floor().max(1.) as i32,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Measuring,
    Playing { fps: u32, accelerated: bool },
    Paused,
    Finished,
    Stopped,
}

pub struct Player {
    pub view: gtk::Stack,
    cpu: gtk::DrawingArea,
    accelerated: glib::WeakRef<gtk::GLArea>,
    scene: Arc<Scene>,
    cache: Option<Cache>,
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
        report: impl Fn(&str) + 'static,
    ) -> Rc<Self> {
        let cache = prepared.layers.map(|layers| layers.into_cache());
        let frames = cache
            .is_none()
            .then(|| Frames::new(prepared.first.into_inner()));
        let player = Rc::new(Self {
            view: gtk::Stack::new(),
            cpu: gtk::DrawingArea::new(),
            accelerated: glib::WeakRef::new(),
            scene: prepared.scene,
            cache,
            frames: RefCell::new(frames),
            playback: Cell::new(playback.normalized()),
            started: Cell::new(glib::monotonic_time()),
            offset: Cell::new(0.),
            displayed: Cell::new(0.),
            last_tick: Cell::new(0),
            period: Cell::new(1. / 60.),
            busy: Cell::new(false),
            dirty: Cell::new(false),
            failed: Cell::new(false),
            tick: RefCell::new(None),
            report: Box::new(report),
        });
        player.view.set_widget_name("svg-wallpaper");
        player.view.set_hexpand(true);
        player.view.set_vexpand(true);
        player.cpu.connect_draw(glib::clone!(@weak player => @default-return glib::Propagation::Proceed, move |area,cr| {
            let (w,h) = (area.allocated_width(),area.allocated_height());
            let time = player.displayed.get();
            let result = if let Some(cache) = &player.cache {
                cache.paint(cr, time, w, h, player.playback.get().fit)
            } else if let Some(frames) = &*player.frames.borrow() {
                frames.paint(cr,w,h,time)
            } else {Ok(())};
            if let Err(err) = result {
                if !player.failed.replace(true) { eprintln!("SVG drawing failed: {err}"); }
            }
            glib::Propagation::Stop
        }));
        player.view.add(&player.cpu);
        player.cpu.show();
        // Only layer-based scenes need a GL context. Cairo uses the very
        // same image buffers if the driver is unavailable or software-only.
        let allow_gl = std::env::var("ASTER_WALLPAPER_RENDERER").as_deref() != Ok("cairo");
        if let Some(cache) = player.cache.as_ref().filter(|_| allow_gl) {
            let area = gpu::area(
                cache.images.clone(),
                glib::clone!(@weak player => @default-return Vec::new(), move |w,h| {
                    player.cache.as_ref().unwrap().poses(player.displayed.get(),w,h,player.playback.get().fit)
                }),
                glib::clone!(@weak player => move |reason| {
                    if std::env::var_os("ASTER_DEBUG_WALLPAPER").is_some() {
                        eprintln!("Using Cairo wallpaper layers: {reason}");
                    }
                    player.view.set_visible_child(&player.cpu);
                    if let Some(area) = player.accelerated.upgrade() {
                        player.accelerated.set(None);
                        player.view.remove(&area);
                    }
                    player.cpu.queue_draw();
                }),
            );
            player.accelerated.set(Some(&area));
            player.view.add(&area);
            area.show();
            player.view.set_visible_child(&area);
        }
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
                        accelerated: player.accelerated.upgrade().is_some(),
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
        self.stop();
        // Freeze the frame that is actually on screen. Restart from that
        // exact timestamp even if the animation was paused for an hour.
        self.offset.set(self.displayed.get());
        self.started.set(glib::monotonic_time());
        self.playback.set(next);
        self.failed.set(false);
        if self.cache.is_none() {
            self.reset_frames();
        } else {
            self.redraw();
        }
        self.start();
    }

    fn resize(self: &Rc<Self>) {
        if !self.view.is_mapped() {
            return;
        }
        let size = canvas_size(&self.view);
        if self
            .frames
            .borrow()
            .as_ref()
            .is_some_and(|frames| frames.size() != size)
            || (self.dirty.get() && !self.busy.get())
        {
            self.reset_frames();
        }
    }

    fn redraw(&self) {
        if let Some(area) = self.accelerated.upgrade() {
            area.queue_render();
        } else {
            self.cpu.queue_draw();
        }
    }

    fn stop(&self) {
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
        if !self.view.is_mapped() || self.busy.get() {
            self.dirty.set(true);
            return;
        }
        self.dirty.set(false);
        if let Some(frames) = self.frames.borrow_mut().as_mut() {
            frames.reset(canvas_size(&self.view));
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
            let result = gio::spawn_blocking(move || scene.render(time, size, fit))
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
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}
