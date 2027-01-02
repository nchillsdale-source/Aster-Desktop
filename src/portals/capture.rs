//! Print opens a local chooser. A separate confirmation starts the capture.
//! The chooser, selection and review all belong to the same revocable job.
//! No capture is started by listing sources, mapping Settings or pressing
//! Print again. A second Print stops a recording or cancels its countdown.
mod area;
mod chooser;
mod picture;
mod preferences;
mod studio;
#[cfg(test)]
mod tests;

use super::{frames, recording, Hub, Mode, LOGIN};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use chooser::Chooser;
pub(super) use preferences::settings;

type Notify = Box<dyn FnOnce(String)>;
type Bounds = (u32, u32, u32, u32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Choose,
    Wait,
    Read,
    Select,
    Review,
    Starting,
    Canceling,
    Record,
    Replay,
    Picture,
    Finish,
    Closed,
}

struct Selection {
    id: String,
    mode: Mode,
    area: bool,
    cursor: bool,
    delay: u32,
    video: recording::Options,
    studio: recording::Studio,
}

pub(super) struct Tool {
    hub: Weak<Hub>,
    chooser: Chooser,
    child: RefCell<Option<gtk::Window>>,
    picture: RefCell<Option<Rc<picture::Picture>>>,
    phase: Cell<Phase>,
    stop: Arc<AtomicBool>,
    discard: Arc<AtomicBool>,
    started: Cell<Option<Instant>>,
    studio: Cell<recording::Studio>,
    encoder: Cell<Option<&'static str>>,
    countdown: Cell<u32>,
    notify: RefCell<Option<Notify>>,
}

pub(super) fn open(hub: &Rc<Hub>, mode: Mode, notify: Notify) -> Result<(), &'static str> {
    if hub.address.is_none() {
        return Err(LOGIN);
    }
    if !hub.allowed.get() {
        return Err("Allow capture in Settings → Screen sharing to use this shortcut.");
    }
    if hub.current.borrow().is_some() {
        return Err("An Aster capture request is already in progress.");
    }
    let existing = hub.tool.borrow().clone();
    if let Some(tool) = existing {
        match tool.phase.get() {
            Phase::Choose if tool.child.borrow().is_none() => tool.chooser.window.present(),
            Phase::Choose | Phase::Select | Phase::Review | Phase::Replay => {
                if let Some(window) = tool.child.borrow().as_ref() {
                    window.present();
                }
            }
            _ => tool.stop(),
        }
        return Ok(());
    }
    hub.previews.revoke();
    let tool = Rc::new(Tool {
        hub: Rc::downgrade(hub),
        chooser: Chooser::new(mode),
        phase: Cell::new(Phase::Choose),
        child: RefCell::default(),
        picture: RefCell::default(),
        stop: Arc::default(),
        discard: Arc::default(),
        started: Cell::default(),
        studio: Cell::default(),
        encoder: Cell::default(),
        countdown: Cell::default(),
        notify: RefCell::new(Some(notify)),
    });
    hub.tool.replace(Some(tool.clone()));
    tool.chooser.connect(&tool);
    tool.list_sources();
    hub.update();
    Ok(())
}

fn destination(video: bool) -> PathBuf {
    let (kind, fallback, folder) = if video {
        (glib::UserDirectory::Videos, "Videos", "Screencasts")
    } else {
        (glib::UserDirectory::Pictures, "Pictures", "Screenshots")
    };
    glib::user_special_dir(kind)
        .unwrap_or_else(|| glib::home_dir().join(fallback))
        .join(folder)
}

fn elapsed(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(super) fn indicator(hub: &Rc<Hub>) -> gtk::Button {
    let button = ui::button("", "capture-stop");
    button.set_widget_name("panel-capture-stop");
    button.set_valign(gtk::Align::Center);
    button.set_no_show_all(true);
    let icon = ui::icon("media-playback-stop-symbolic", 16);
    icon.show();
    button.set_image(Some(&icon));
    button.set_always_show_image(true);
    button.connect_clicked(glib::clone!(@weak hub => move |_| {
        let tool = hub.tool.borrow().clone();
        if let Some(tool) = tool { tool.stop(); }
    }));
    hub.indicator.set(Some(&button));
    update_indicator(hub);
    button
}

pub(super) fn update_indicator(hub: &Hub) {
    let Some(button) = hub.indicator.upgrade() else {
        return;
    };
    let tool = hub.tool.borrow().clone();
    let Some(tool) = tool else {
        button.hide();
        return;
    };
    let phase = tool.phase.get();
    let (text, hint) = match phase {
        Phase::Wait if tool.countdown.get() > 0 => {
            (format!("{} s", tool.countdown.get()), "Cancel Capture")
        }
        Phase::Starting => (tr("Starting…").to_owned(), "Cancel Recording · Print"),
        Phase::Canceling => (tr("Canceling…").to_owned(), "Canceling…"),
        Phase::Record => (elapsed(tool.seconds()), "Stop Recording · Print"),
        Phase::Picture => ("PiP".into(), "Close Picture-in-Picture · Print"),
        Phase::Finish => ("…".to_string(), "Saving recording…"),
        _ => {
            button.hide();
            return;
        }
    };
    let mut text = text;
    let mut hint = tr(hint).to_owned();
    if matches!(phase, Phase::Starting | Phase::Record) {
        let options = tool.studio.get();
        let mut details = Vec::new();
        if options.replay() {
            text = format!("{} {text}", tr("Replay"));
            hint = tr(if phase == Phase::Starting {
                "Cancel Replay · Print"
            } else {
                "Stop Replay · Print"
            })
            .to_owned();
        }
        if options.audio() {
            let label = match (options.microphone, options.desktop_audio) {
                (true, true) => "Mic + audio",
                (true, false) => "Mic",
                _ => "Audio",
            };
            text = format!("{} · {text}", tr(label));
            details.push(tr(studio::sound(options)));
        }
        if let Some(encoder) = tool.encoder.get() {
            details.push(tr(encoder));
        }
        if phase == Phase::Starting {
            hint = format!("{} · {hint}", tr("Starting…"));
        }
        if !details.is_empty() {
            hint = format!("{hint}\n{}", details.join(" · "));
        }
    }
    if phase == Phase::Finish && tool.studio.get().replay() {
        hint = tr("Finishing replay…").to_owned();
    }
    button.set_label(&text);
    button.set_tooltip_text(Some(&hint));
    ui::accessible_name(&button, &hint);
    button.set_sensitive(!matches!(phase, Phase::Canceling | Phase::Finish));
    button.show();
}

impl Tool {
    fn update(&self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.update();
        }
    }

    fn seconds(&self) -> u64 {
        self.started
            .get()
            .map_or(0, |since| since.elapsed().as_secs())
    }

    pub(super) fn status(&self) -> (&'static str, &'static str) {
        match self.phase.get() {
            Phase::Replay => ("Save your replay or discard it.", "Discard"),
            Phase::Starting if self.studio.get().replay() => {
                ("Starting replay… Press Print to cancel.", "Cancel")
            }
            Phase::Starting => ("Starting recording… Press Print to cancel.", "Cancel"),
            Phase::Canceling => ("Canceling capture…", "Canceling…"),
            Phase::Finish if self.studio.get().replay() => ("Finishing replay…", "Saving…"),
            Phase::Record if self.studio.get().replay() => (
                "Replay active. Press Print to stop and review.",
                "Stop Replay",
            ),
            Phase::Record => (
                "Recording the selected source. Press Print to stop.",
                "Stop Recording",
            ),
            Phase::Finish => ("Saving recording…", "Saving…"),
            Phase::Picture => (
                "Picture-in-Picture is open. Press Print to close it.",
                "Close",
            ),
            Phase::Review => (
                "Review your screenshot before saving or copying it.",
                "Cancel",
            ),
            _ => ("Aster Studio is open.", "Cancel"),
        }
    }

    /// A lock, logout or permission change is not an explicit decision to
    /// retain a replay, even when its encoder or export is still draining.
    pub(super) fn revoke(&self) {
        if self.studio.get().replay()
            || matches!(self.phase.get(), Phase::Starting | Phase::Canceling)
        {
            self.discard.store(true, Ordering::Release);
            self.complete(String::new());
        } else {
            self.stop();
        }
    }

    pub(super) fn stop(&self) {
        match self.phase.get() {
            Phase::Closed | Phase::Finish | Phase::Canceling => (),
            Phase::Starting => {
                self.discard.store(true, Ordering::Release);
                self.stop.store(true, Ordering::Release);
                self.phase.set(Phase::Canceling);
                self.update();
            }
            Phase::Record => {
                // Stop the stream immediately. Give the encoder time to seal
                // the selected clip without blocking GTK or the lock service.
                self.stop.store(true, Ordering::Release);
                self.phase.set(Phase::Finish);
                self.update();
            }
            _ => self.complete(String::new()),
        }
    }

    fn complete(&self, message: String) {
        if self.phase.replace(Phase::Closed) == Phase::Closed {
            return;
        }
        self.stop.store(true, Ordering::Release);
        self.picture.take();
        self.child.take();
        // A hidden parent can ignore a delete request while a modal child
        // has the seat. A lock must still revoke the entire capture tree.
        // SAFETY: Closed invalidates the outstanding callbacks. Destruction
        // happens once, outside any child destroy signal, and no callback
        // subsequently accesses the GTK objects.
        let owner = self.chooser.window.clone();
        glib::idle_add_local_once(move || unsafe { owner.destroy() });
        if let Some(hub) = self.hub.upgrade() {
            hub.tool.take();
            hub.update();
        }
        if let Some(done) = self.notify.take() {
            done(message);
        }
    }

    fn list_sources(self: &Rc<Self>) {
        if self.phase.get() != Phase::Choose || self.chooser.loading.replace(true) {
            return;
        }
        self.chooser.update();
        let cancel = self.stop.clone();
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || frames::sources(&cancel))
                .await
                .unwrap_or(Err("Could not list screens and windows."));
            if let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Choose) {
                tool.chooser.loaded(result);
            }
        });
    }

    fn confirm(self: &Rc<Self>) {
        if self.phase.get() != Phase::Choose || self.child.borrow().is_some() {
            return;
        }
        let Some(choice) = self.chooser.selection() else {
            return;
        };
        if choice.mode == Mode::Video {
            self.studio.set(choice.studio);
        } else {
            self.studio.set(recording::Studio::default());
        }
        self.chooser.window.hide();
        let delay = if choice.mode == Mode::Video && choice.area {
            0
        } else {
            choice.delay
        };
        self.after_delay(delay, move |tool| match (choice.mode, choice.area) {
            (Mode::Video, false) => tool.record(choice, None),
            (Mode::Picture, false) => tool.float(choice, None),
            _ => tool.snapshot(choice),
        });
    }

    fn after_delay(self: &Rc<Self>, seconds: u32, run: impl FnOnce(Rc<Self>) + 'static) {
        self.phase.set(Phase::Wait);
        self.countdown.set(seconds);
        self.update();
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            for remaining in (0..seconds).rev() {
                glib::timeout_future(Duration::from_secs(1)).await;
                let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Wait) else {
                    return;
                };
                tool.countdown.set(remaining);
                tool.update();
            }
            // Unmap the chooser and any countdown indicator before sampling
            // the compositor. This also covers a zero-second delay.
            glib::timeout_future(Duration::from_millis(320)).await;
            if let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Wait) {
                run(tool);
            }
        });
    }

    fn snapshot(self: &Rc<Self>, choice: Selection) {
        self.phase.set(Phase::Read);
        let stop = self.stop.clone();
        let id = choice.id.clone();
        let cursor = choice.cursor && choice.mode == Mode::Photo;
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let pixels = gio::spawn_blocking(move || frames::open(&id, cursor, &stop)?.next(&stop))
                .await
                .unwrap_or(Err("Could not capture this screen or window."));
            let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Read) else {
                return;
            };
            let frame = match pixels {
                Ok(frame) => frame,
                Err(reason) => {
                    tool.retry(reason);
                    return;
                }
            };
            if choice.area {
                tool.select(choice, frame);
            } else {
                tool.review(frame);
            }
        });
    }

    fn retry(&self, reason: &'static str) {
        self.phase.set(Phase::Choose);
        self.chooser.window.show();
        self.chooser.window.present();
        self.chooser.warning(reason);
        self.update();
    }

    fn select(self: &Rc<Self>, choice: Selection, frame: frames::Frame) {
        self.phase.set(Phase::Select);
        let owner = Rc::downgrade(self);
        let window = area::choose(
            &self.chooser.window,
            frame,
            choice.mode,
            choice.video,
            choice.studio,
            move |frame, bounds| {
                let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Select) else {
                    return;
                };
                tool.child.take();
                let Some(bounds) = bounds else {
                    tool.phase.set(Phase::Choose);
                    tool.chooser.window.show();
                    tool.chooser.window.present();
                    return;
                };
                if choice.mode != Mode::Photo {
                    let region = Some((bounds, (frame.width, frame.height)));
                    tool.after_delay(choice.delay, move |tool| match choice.mode {
                        Mode::Picture => tool.float(choice, region),
                        _ => tool.record(choice, region),
                    });
                } else {
                    tool.review(area::crop(frame, bounds));
                }
            },
        );
        match window {
            Ok(window) => {
                self.child.replace(Some(window));
            }
            Err(reason) => self.retry(reason),
        }
    }

    fn float(self: &Rc<Self>, choice: Selection, region: Option<super::live::Region>) {
        self.phase.set(Phase::Picture);
        match picture::Picture::show(self, choice.id, region) {
            Ok(view) => {
                self.picture.replace(Some(view));
            }
            Err(error) => self.retry(error),
        }
        self.update();
    }

    fn review(self: &Rc<Self>, frame: frames::Frame) {
        self.phase.set(Phase::Review);
        let owner = Rc::downgrade(self);
        let window = crate::lumen::review_screenshot(
            &self.chooser.window,
            frame.width,
            frame.height,
            frame.rgba,
            destination(false),
            move |path| {
                let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Review) else {
                    return;
                };
                let message = path
                    .map(|p| format!("{}  {}", tr("Screenshot saved"), p.display()))
                    .unwrap_or_default();
                tool.complete(message);
            },
        );
        self.child.replace(Some(window));
        self.update();
    }

    fn record(self: &Rc<Self>, choice: Selection, region: Option<(Bounds, (u32, u32))>) {
        self.phase.set(Phase::Starting);
        self.update();
        let request = recording::Request {
            source: choice.id,
            cursor: choice.cursor,
            options: choice.video,
            studio: choice.studio,
            folder: destination(true),
            region,
        };
        let stop = self.stop.clone();
        let discard = self.discard.clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let owner = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Starting) else {
                return glib::ControlFlow::Break;
            };
            let Ok(backend) = receiver.try_recv() else {
                return glib::ControlFlow::Continue;
            };
            let backend: recording::Backend = backend;
            tool.encoder.set(Some(
                if tool.studio.get().hardware && backend == recording::Backend::Software {
                    "GPU unavailable · software VP8"
                } else {
                    backend.label()
                },
            ));
            tool.started.set(Some(Instant::now()));
            tool.phase.set(Phase::Record);
            tool.update();
            tool.tick();
            glib::ControlFlow::Break
        });
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                recording::run(request, stop, discard, move |backend| {
                    let _ = sender.send(backend);
                })
            })
            .await
            .unwrap_or(Err("The encoder stopped responding."));
            let Some(tool) = owner.upgrade() else {
                return;
            };
            if tool.phase.get() == Phase::Canceling
                && !matches!(result, Ok(recording::Report::Saved(..)))
            {
                let message = if tool.studio.get().replay() {
                    "Replay canceled."
                } else {
                    "Recording canceled."
                };
                tool.complete(tr(message).to_owned());
                return;
            }
            let message = match result {
                Ok(recording::Report::Saved(path, why, backend)) => {
                    let status =
                        if tool.studio.get().hardware && backend == recording::Backend::Software {
                            "GPU unavailable · saved with software VP8"
                        } else {
                            "Recording saved"
                        };
                    format!("{}  {}", tr(why.unwrap_or(status)), path.display())
                }
                Ok(recording::Report::Buffered(clip)) => {
                    tool.review_replay(clip);
                    return;
                }
                Err(_) if tool.discard.load(Ordering::Acquire) => String::new(),
                Err(error) => tr(error).to_owned(),
            };
            tool.complete(message);
        });
    }

    fn tick(self: &Rc<Self>) {
        let owner = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(tool) = owner.upgrade().filter(|t| t.phase.get() == Phase::Record) else {
                return glib::ControlFlow::Break;
            };
            tool.update();
            glib::ControlFlow::Continue
        });
    }
}
