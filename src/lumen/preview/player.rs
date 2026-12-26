//! The GTK side owns a single cancel token. Pause, seek, mute or leaving
//! the pane retires it. A worker owns the decoder processes and shares at
//! most one pending frame with GTK, even if the window isn't repainting.
use super::{
    clock,
    decode::{self, Pixels},
    inspect::Clip,
    process::{self, Guard},
    stage::Poster,
    Cancel, Result,
};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) struct Transport {
    pub root: gtk::Box,
    clip: Clip,
    image: Option<Poster>,
    play: gtk::Button,
    elapsed: gtk::Label,
    seek: gtk::Scale,
    error: gtk::Label,
    session: Cell<Cancel>,
    position: Cell<f64>,
    playing: Cell<bool>,
    muted: Cell<bool>,
}

fn button(name: &str, icon: &str, hint: &str) -> gtk::Button {
    let button = ui::icon_button(icon, tr(hint));
    button.set_widget_name(name);
    button
}

fn icon(button: &gtk::Button, name: &str, hint: &str) {
    if let Some(image) = button
        .child()
        .and_then(|child| child.downcast::<gtk::Image>().ok())
    {
        image.set_from_icon_name(Some(name), gtk::IconSize::Button);
    }
    button.set_tooltip_text(Some(tr(hint)));
    ui::accessible_name(button, tr(hint));
}

impl Transport {
    pub fn new(clip: Clip, image: Option<Poster>) -> Rc<Self> {
        let root = ui::vbox(3);
        let row = ui::hbox(7);
        let play = button(
            "lumen-preview-play",
            "media-playback-start-symbolic",
            "Play Preview",
        );
        let elapsed = ui::label("", "lumen-preview-clock");
        let seek = gtk::Scale::with_range(
            gtk::Orientation::Horizontal,
            0.,
            clip.duration.unwrap_or(decode::CLIP).min(decode::CLIP),
            0.1,
        );
        seek.set_draw_value(false);
        seek.set_widget_name("lumen-preview-seek");
        seek.set_sensitive(clip.duration.is_some());
        let hint = if clip.duration.is_some() {
            tr("Seek Preview")
        } else {
            tr("Duration unavailable")
        };
        seek.set_tooltip_text(Some(hint));
        ui::accessible_name(&seek, hint);
        let error = ui::paragraph("", "warning");
        error.set_no_show_all(true);
        row.add(&play);
        row.add(&elapsed);
        root.add(&row);
        root.add(&seek);
        root.add(&error);
        let player = Rc::new(Self {
            root,
            clip,
            image,
            play,
            elapsed,
            seek,
            error,
            session: Cell::default(),
            position: Cell::new(0.),
            playing: Cell::new(false),
            muted: Cell::new(false),
        });
        player.update(0.);
        player
            .play
            .connect_clicked(glib::clone!(@weak player => move |_| {
                if player.playing.get() { player.pause(); } else { player.start(); }
            }));
        // change-value only reports input gestures. Programmatic progress
        // updates use set_value and therefore cannot restart the player.
        player.seek.connect_change_value(glib::clone!(@weak player => @default-return glib::Propagation::Stop, move |_, _, target| {
            player.scrub(target);
            glib::Propagation::Stop
        }));
        if player.clip.video && player.clip.sound {
            // A silent first play also lets a machine without an audio
            // server watch a movie. Unmuting starts from the current frame.
            player.muted.set(true);
            let sound = button(
                "lumen-preview-sound",
                "audio-volume-muted-symbolic",
                "Enable Sound",
            );
            sound.connect_clicked(glib::clone!(@weak player => move |sound| {
                let muted = !player.muted.get();
                player.muted.set(muted);
                if muted { icon(sound, "audio-volume-muted-symbolic", "Enable Sound"); }
                else { icon(sound, "audio-volume-high-symbolic", "Mute Sound"); }
                if player.playing.get() { player.start(); }
            }));
            row.pack_end(&sound, false, false, 0);
        }
        player
    }

    fn limit(&self) -> f64 {
        self.clip.duration.unwrap_or(decode::CLIP).min(decode::CLIP)
    }

    fn update(&self, position: f64) {
        let position = position.clamp(0., self.limit());
        self.position.set(position);
        self.seek.set_value(position);
        let mut label = clock(position);
        if self.clip.duration.is_some() {
            label.push_str(&format!(" / {}", clock(self.limit())));
        }
        if self.elapsed.text().as_str() != label {
            self.elapsed.set_text(&label);
        }
    }

    fn begin(&self) -> Cancel {
        self.error.hide();
        let token = Cancel::default();
        self.session.replace(token.clone()).stop();
        token
    }

    fn pause(&self) {
        self.session.take().stop();
        self.playing.set(false);
        icon(&self.play, "media-playback-start-symbolic", "Play Preview");
    }

    fn failure(&self, message: &str) {
        self.pause();
        self.error.set_text(tr(message));
        self.error.show();
    }

    fn scrub(self: &Rc<Self>, target: f64) {
        if !target.is_finite() || self.clip.duration.is_none() {
            return;
        }
        let token = self.begin();
        self.update(target);
        let weak = Rc::downgrade(self);
        // During a drag, move only the scale. Decode one settled poster
        // while paused or start a fresh synchronized pair while playing.
        glib::timeout_add_local_once(Duration::from_millis(135), move || {
            if token.stopped() {
                return;
            }
            let Some(player) = weak.upgrade() else { return };
            if player.playing.get() {
                player.start();
            } else if player.clip.video {
                let file = player.clip.file.clone();
                let time = player.position.get().min((player.limit() - 0.1).max(0.));
                glib::MainContext::default().spawn_local(async move {
                    let check = token.clone();
                    let frame =
                        gio::spawn_blocking(move || decode::frame(&file, false, time, &check))
                            .await;
                    if token.stopped() {
                        return;
                    }
                    let Some(player) = weak.upgrade() else { return };
                    match (&player.image, frame) {
                        (Some(poster), Ok(Ok(frame))) => poster.set(frame),
                        _ => player.failure("Cannot seek to this frame."),
                    }
                });
            }
        });
    }

    fn start(self: &Rc<Self>) {
        let token = self.begin();
        self.playing.set(true);
        icon(&self.play, "media-playback-pause-symbolic", "Pause Preview");
        if self.position.get() >= self.limit() {
            self.update(0.);
        }
        let offset = self.position.get();
        let state = Arc::new(Mutex::new(Progress::default()));
        let output = state.clone();
        let sink = state.clone();
        let cancel = token.clone();
        let mut clip = self.clip.clone();
        clip.sound &= !self.muted.get();
        let interval = if clip.video { 20 } else { 80 };
        let worker = gio::spawn_blocking(move || play(clip, offset, &cancel, &sink));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = worker.await.unwrap_or(Err("Unable to play this preview."));
            state.lock().unwrap().finished = Some(result);
        });
        glib::timeout_add_local(Duration::from_millis(interval), move || {
            let Some(player) = weak.upgrade().filter(|_| !token.stopped()) else {
                return glib::ControlFlow::Break;
            };
            let (start, frame, done) = {
                let mut state = output.lock().unwrap();
                (state.start, state.frame.take(), state.finished.take())
            };
            if let (Some(poster), Some(frame)) = (&player.image, frame) {
                poster.set(frame);
            }
            if let Some(start) = start {
                player.update(offset + start.elapsed().as_secs_f64());
            }
            if let Some(done) = done {
                match done {
                    Ok(()) => {
                        player.pause();
                        player.update(0.);
                    }
                    Err(error) => player.failure(error),
                }
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.session.take().stop();
    }
}

#[derive(Default)]
struct Progress {
    start: Option<Instant>,
    frame: Option<Pixels>,
    finished: Option<Result<()>>,
}

const AUDIO: &str = "Sound needs paplay and a local PulseAudio or PipeWire session.";
const STOPPED: &str = "Playback stopped.";

fn play(clip: Clip, offset: f64, cancel: &Cancel, state: &Mutex<Progress>) -> Result<()> {
    // A queued worker may not run until after the selection has changed.
    if cancel.stopped() {
        return Err(STOPPED);
    }
    let mut video = if clip.video {
        Some(decode::stream(&clip.file, offset, true)?)
    } else {
        None
    };
    let mut input = video
        .as_mut()
        .map(|child| process::output(child, cancel, Duration::from_secs(130)))
        .transpose()?;
    let mut first = if let Some(reader) = input.as_mut() {
        Some(Pixels::next(reader)?.ok_or("No video frames available.")?)
    } else {
        None
    };
    if cancel.stopped() {
        return Err(STOPPED);
    }
    // No document, metadata or decoder gets an audio connection. A separate
    // trusted sink consumes fixed-format raw PCM from an anonymous pipe.
    let mut audio = if clip.sound {
        let mut source = decode::stream(&clip.file, offset, false)?;
        let sink = process::listen(&mut source).map_err(|_| AUDIO)?;
        Some((source, sink))
    } else {
        None
    };
    let start = Instant::now();
    state.lock().unwrap().start = Some(start);
    let mut number = 0;
    let mut sound_done = false;
    loop {
        if cancel.stopped() || start.elapsed().as_secs_f64() > decode::CLIP + 4. {
            return Err(STOPPED);
        }
        if let Some((source, Guard(sink))) = &mut audio {
            if !sound_done {
                if let Some(status) = sink.try_wait().map_err(|_| AUDIO)? {
                    if !status.success() {
                        return Err(AUDIO);
                    }
                    process::finish(source, cancel)?;
                    sound_done = true;
                }
            }
            if sound_done && !clip.video {
                return Ok(());
            }
        }
        if let Some(reader) = input.as_mut() {
            if start.elapsed().as_secs_f64() >= number as f64 / decode::FPS {
                let frame = if let Some(frame) = first.take() {
                    frame
                } else {
                    let Some(next) = Pixels::next(reader)? else {
                        break;
                    };
                    next
                };
                state.lock().unwrap().frame = Some(frame);
                number += 1;
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(if clip.video { 6 } else { 25 }));
    }
    if let Some(child) = video.as_mut() {
        process::finish(child, cancel)?;
    }
    Ok(())
}
