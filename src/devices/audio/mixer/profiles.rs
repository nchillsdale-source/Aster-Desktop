//! Per-application profiles belong to this computer and user. Only an
//! explicit save opts an app in. A preview or recovery login never starts
//! a listener or changes the host desktop's audio.
mod editor;
mod restore;
mod store;
#[cfg(test)]
mod tests;
mod watch;

use super::{panel::WORKER, Job, Key, Result, Snapshot, UNAVAILABLE};
use crate::{config, devices::model::Session, session, ui::preferences::Observers};
use gio::prelude::*;
use glib::clone;
use restore::{Observation, Seen};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};
use store::{Profile, Settings};

pub(crate) struct AudioProfiles {
    path: PathBuf,
    allowed: bool,
    session: Session,
    invalid: Cell<Option<&'static str>>,
    prefs: RefCell<Settings>,
    observers: Observers,
    pages: Cell<u32>,
    // Keep actual playback observations only while Settings is mapped.
    data: RefCell<Option<Result<Snapshot>>>,
    failed: RefCell<Vec<Key>>,
    notice: Cell<Option<(&'static str, bool)>>,
    seen: RefCell<Seen>,
    watch: RefCell<Option<watch::Watch>>,
    timer: RefCell<Option<glib::SourceId>>,
    running: RefCell<Option<gio::Cancellable>>,
    // Finish an explicit Apply Now even if Settings closes immediately.
    // Never cancel a different application's in-flight restore to do so.
    manual: RefCell<Option<Key>>,
    pending: Cell<bool>,
    retry: Cell<u64>,
}

impl Drop for AudioProfiles {
    fn drop(&mut self) {
        self.stop();
    }
}

impl AudioProfiles {
    pub(crate) fn new() -> Rc<Self> {
        Self::open(
            config::directory().join("audio-profiles.json"),
            !cfg!(test) && session::standalone() && !session::recovery(),
            Session::default(),
        )
    }

    fn open(path: PathBuf, allowed: bool, session: Session) -> Rc<Self> {
        let settings = Settings::load(&path);
        let service = Rc::new(Self {
            path,
            allowed,
            session,
            invalid: Cell::new(settings.as_ref().err().copied()),
            prefs: RefCell::new(settings.unwrap_or_default()),
            observers: Observers::default(),
            pages: Cell::default(),
            data: RefCell::default(),
            failed: RefCell::default(),
            notice: Cell::default(),
            seen: RefCell::default(),
            watch: RefCell::default(),
            timer: RefCell::default(),
            running: RefCell::default(),
            manual: RefCell::default(),
            pending: Cell::default(),
            retry: Cell::new(2),
        });
        service.schedule(300);
        service
    }

    fn available(&self) -> bool {
        self.allowed && self.invalid.get().is_none()
    }

    fn active(&self) -> bool {
        let prefs = self.prefs.borrow();
        self.available()
            && (self.pages.get() > 0
                || self.manual.borrow().is_some()
                || (prefs.automatic && !prefs.profiles.is_empty()))
    }

    fn visibility(self: &Rc<Self>, visible: bool) {
        let pages = self.pages.get();
        if visible {
            self.pages.set(pages + 1);
            self.notice.set(None);
            self.request(None);
        } else {
            self.pages.set(pages.saturating_sub(1));
            if self.pages.get() == 0 {
                self.data.take();
            }
            if !self.active() {
                self.stop();
            }
        }
    }

    fn cancel(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(job) = self.running.take() {
            job.cancel();
        }
        self.manual.take();
        self.pending.set(false);
    }

    fn stop(&self) {
        self.cancel();
        if let Some(listener) = self.watch.take() {
            listener.0.remove();
        }
    }

    fn invalidate(&self, message: &'static str) {
        self.invalid.set(Some(message));
        self.stop();
        self.notice.set(None);
        self.data.take();
        self.seen.take();
        self.failed.take();
        self.observers.notify();
    }

    fn schedule(self: &Rc<Self>, millis: u64) {
        if !self.active() {
            return;
        }
        if self.running.borrow().is_some() {
            self.pending.set(true);
            return;
        }
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let timer = glib::timeout_add_local_once(
            Duration::from_millis(millis),
            clone!(@weak self as service => move || {
                service.timer.take();
                service.request(None);
            }),
        );
        self.timer.replace(Some(timer));
    }

    fn listen(self: &Rc<Self>) {
        if self.watch.borrow().is_some() || cfg!(test) {
            return;
        }
        let weak = Rc::downgrade(self);
        let watcher = watch::start(move |live| {
            let Some(service) = weak.upgrade() else {
                return;
            };
            if live {
                // Coalesce an insertion burst, not every frame of a volume
                // drag. The first event schedules a bounded refresh.
                if service.timer.borrow().is_none() {
                    service.schedule(150);
                }
            } else {
                service.watch.take();
                service.retry();
            }
        });
        self.watch.replace(watcher);
    }

    fn retry(self: &Rc<Self>) {
        let seconds = self.retry.get();
        self.retry.set((seconds * 2).min(30));
        self.schedule(seconds * 1000);
    }

    /// Serialize work with the Sound page. A queued operation checks the
    /// full current stream identity immediately before every numeric write.
    fn request(self: &Rc<Self>, explicit: Option<Key>) {
        if !self.active() {
            self.stop();
            return;
        }
        if let Some(key) = explicit {
            if self.manual.borrow().is_some() {
                return;
            }
            self.manual.replace(Some(key));
        }
        if self.running.borrow().is_some() {
            self.pending.set(true);
            return;
        }
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        self.listen();
        let cancel = gio::Cancellable::new();
        self.running.replace(Some(cancel.clone()));
        let job = Job::new(cancel.clone(), self.session.clone());
        let settings = self.prefs.borrow().clone();
        let path = self.path.clone();
        let seen = self.seen.borrow().clone();
        let explicit = self.manual.borrow().clone();
        let target = explicit.clone();
        let task = WORKER.as_ref().and_then(|pool| {
            pool.push_future(move || {
                // Read on the worker, after waiting for the Sound queue.
                // No idle polling and no writes under stale preferences.
                settings.unchanged(&path)?;
                Ok(restore::update(&job, &settings, seen, target.as_ref()))
            })
            .ok()
        });
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = match task {
                Some(future) => future.await.ok(),
                None => None,
            };
            let Some(service) = weak.upgrade().filter(|_| !cancel.is_cancelled()) else {
                return;
            };
            service.running.take();
            match result {
                Some(Err(reason)) => service.invalidate(reason),
                _ => service.complete(result.and_then(Result::ok), explicit),
            }
        });
    }

    fn complete(self: &Rc<Self>, result: Option<Observation>, explicit: Option<Key>) {
        if explicit.is_some() {
            self.manual.take();
        }
        let snapshot = if let Some(result) = result {
            self.seen.replace(result.seen);
            let mut failed = self.failed.borrow_mut();
            failed.retain(|key| !result.applied.contains(key));
            for key in result.failed {
                if !failed.contains(&key) {
                    failed.push(key);
                }
            }
            if let Some(key) = explicit {
                self.notice.set(Some(if result.applied.contains(&key) {
                    ("Audio profile applied.", false)
                } else {
                    ("Could not confirm playback. Review the app and output before applying again.", true)
                }));
            }
            result.snapshot
        } else {
            Err(UNAVAILABLE)
        };
        let retry = snapshot.is_err() || (!cfg!(test) && self.watch.borrow().is_none());
        if self.pages.get() > 0 {
            self.data.replace(Some(snapshot));
            self.observers.notify();
        }
        if !self.active() {
            self.stop();
        } else if self.manual.borrow().is_some() {
            self.pending.set(false);
            self.request(None);
        } else if retry {
            self.pending.set(false);
            self.retry();
        } else {
            self.retry.set(2);
            if self.pending.replace(false) {
                self.schedule(150);
            }
        }
    }

    fn commit(
        self: &Rc<Self>,
        prefs: Settings,
        changed: Option<&Key>,
        message: &'static str,
    ) -> Result<()> {
        if !self.available() {
            return Err(store::INVALID);
        }
        let unchanged = self.prefs.borrow().unchanged(&self.path);
        if let Err(reason) = unchanged {
            // A first save can fail transiently. Preserve the draft so the
            // user can retry while there are no saved profiles to replay.
            if reason == store::INVALID && self.prefs.borrow().profiles.is_empty() {
                return Err(store::FAILED);
            }
            self.invalidate(reason);
            return Err(reason);
        }
        prefs.save(&self.path)?;
        self.cancel();
        self.prefs.replace(prefs);
        if let Some(key) = changed {
            self.seen.borrow_mut().remove(key);
            self.failed.borrow_mut().retain(|k| k != key);
        } else {
            self.seen.take();
            self.failed.take();
        }
        self.notice.set(Some((message, false)));
        self.observers.notify();
        self.request(None);
        Ok(())
    }

    fn automatic(self: &Rc<Self>, on: bool) -> Result<()> {
        let mut prefs = self.prefs.borrow().clone();
        prefs.automatic = on;
        self.commit(
            prefs,
            None,
            if on {
                "Automatic restore is on."
            } else {
                "Automatic restore is paused. Current playback is unchanged."
            },
        )
    }

    fn forget(self: &Rc<Self>, key: &Key) -> Result<()> {
        let mut prefs = self.prefs.borrow().clone();
        prefs.profiles.retain(|profile| profile.key != *key);
        self.commit(
            prefs,
            Some(key),
            "Profile forgotten. Current playback is unchanged.",
        )
    }

    fn save(self: &Rc<Self>, profile: Profile) -> Result<()> {
        let key = profile.key.clone();
        let mut prefs = self.prefs.borrow().clone();
        prefs.set(profile)?;
        self.commit(prefs, Some(&key), "Audio profile saved.")
    }
}
