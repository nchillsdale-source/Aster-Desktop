//! Aster's capture requests belong to a login, never a process-wide
//! default D-Bus connection. Neither preview mode inherits this authority.
//! The shell owns Print and calls stop() on lock and logout. Only Settings
//! can initiate a sharing test, so leaving that page always revokes it.
mod capture;
mod frames;
mod live;
pub(crate) mod previews;
mod protocol;
mod recording;
mod view;

pub(crate) use recording::ClipOutput;

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const LOGIN: &str = "Screen capture requires a verified Aster login.";
const TEST_SECONDS: u64 = 30;
const CHOOSER_SECONDS: u64 = 90;

thread_local! {
    #[cfg(not(test))]
    static HUB: Rc<Hub> = Hub::new(crate::session::bus().map(str::to_owned));
    #[cfg(test)]
    static GUEST_CAPTURE: Cell<bool> = const { Cell::new(false) };
    #[cfg(test)]
    static HUB: Rc<Hub> = Hub::new(GUEST_CAPTURE.get().then(||"private capture fixture".into()));
}

#[cfg(test)]
pub(crate) fn enable_guest_capture() {
    assert!(frames::test_guest());
    GUEST_CAPTURE.set(true);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Photo,
    Video,
    Picture,
}

pub(crate) fn panel(open: impl Fn(Mode) + 'static) -> gtk::Widget {
    HUB.with(|hub| view::page(hub.clone(), Some(Box::new(open))))
}

pub(crate) fn indicator() -> gtk::Button {
    HUB.with(capture::indicator)
}

/// Keep passive overlays off Aster's own captures, including a countdown
/// or portal sharing test. This subscription never requests a capture.
pub(crate) fn observe_capture(
    owner: &impl glib::prelude::IsA<gtk::Widget>,
    update: impl Fn(bool) + 'static,
) {
    HUB.with(|hub| {
        let weak = Rc::downgrade(hub);
        hub.observers.observe(owner, move || {
            if let Some(hub) = weak.upgrade() {
                let active = hub.current.borrow().is_some() || hub.tool.borrow().is_some();
                update(active);
            }
        });
    });
}

/// Only brings up controls. Even a programmatic activation of Print cannot
/// start reading pixels. A person must choose a target and confirm first.
pub(crate) fn open_capture(
    mode: Mode,
    notify: impl FnOnce(String) + 'static,
) -> Result<(), &'static str> {
    HUB.with(|hub| capture::open(hub, mode, Box::new(notify)))
}

pub(crate) fn stop() {
    HUB.with(|hub| hub.revoke());
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Screenshot,
    Test,
}

type Completion = Box<dyn FnOnce(Result<(), String>)>;

struct Job {
    id: u64,
    kind: Kind,
    started: Instant,
    live: Option<Instant>,
    task: glib::JoinHandle<()>,
    timer: glib::SourceId,
    disconnected: Arc<AtomicBool>,
    // Only Print supplies a completion. Page-owned work ends on unmap.
    done: Option<Completion>,
}

struct Hub {
    address: Option<String>,
    allowed: Cell<bool>,
    serial: Cell<u64>,
    previews: previews::State,
    current: RefCell<Option<Job>>,
    tool: RefCell<Option<Rc<capture::Tool>>>,
    indicator: glib::WeakRef<gtk::Button>,
    observers: crate::ui::preferences::Observers,
    notice: Cell<Option<&'static str>>,
    page: RefCell<Weak<view::Page>>,
}

impl Hub {
    fn new(address: Option<String>) -> Rc<Self> {
        Rc::new(Self {
            allowed: Cell::new(address.is_some()),
            address,
            serial: Cell::default(),
            previews: previews::State::default(),
            current: RefCell::default(),
            tool: RefCell::default(),
            indicator: glib::WeakRef::new(),
            observers: Default::default(),
            notice: Cell::default(),
            page: RefCell::default(),
        })
    }

    fn begin(self: &Rc<Self>, kind: Kind, done: Option<Completion>) -> Result<(), &'static str> {
        let address = self.address.clone().ok_or(LOGIN)?;
        if !self.allowed.get() {
            return Err("Allow capture in Settings → Screen sharing to use this shortcut.");
        }
        if self.current.borrow().is_some() || self.tool.borrow().is_some() {
            return Err("An Aster capture request is already in progress.");
        }
        self.previews.revoke();
        // Every async exit, even an old Session.Closed posted after a
        // user clicked Stop and started again, must present its own id.
        let id = self.serial.get().wrapping_add(1);
        self.serial.set(id);
        let owner = Rc::downgrade(self);
        let disconnected = Arc::new(AtomicBool::new(false));
        let lost = disconnected.clone();
        let task = glib::MainContext::default().spawn_local(async move {
            let result = protocol::run(&address, owner.clone(), id, kind, lost).await;
            if let Some(hub) = owner.upgrade() {
                hub.finish(id, result, false);
            }
        });
        // No idle polling. This timer exists only during a request and
        // doubles as the countdown and the bus-disconnection fallback.
        let owner = Rc::downgrade(self);
        let timer = glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(hub) = owner.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let expiry = {
                let job = hub.current.borrow();
                let Some(job) = job.as_ref().filter(|job| job.id == id) else {
                    return glib::ControlFlow::Break;
                };
                job.expiry()
            };
            if let Some(reason) = expiry {
                hub.interrupt(id, reason);
                return glib::ControlFlow::Break;
            }
            hub.update();
            glib::ControlFlow::Continue
        });
        self.current.replace(Some(Job {
            id,
            kind,
            started: Instant::now(),
            live: None,
            task,
            timer,
            disconnected,
            done,
        }));
        self.notice.set(None);
        self.update();
        Ok(())
    }

    fn mark_live(&self, id: u64) {
        if let Some(job) = self.current.borrow_mut().as_mut().filter(|j| j.id == id) {
            job.live = Some(Instant::now());
        }
        self.update();
    }

    fn update(&self) {
        self.observers.notify();
        capture::update_indicator(self);
        if let Some(page) = self.page.borrow().upgrade() {
            page.update();
        }
    }

    fn finish(&self, id: u64, result: Result<(), &'static str>, abort: bool) {
        if !self.current.borrow().as_ref().is_some_and(|j| j.id == id) {
            return;
        }
        let job = self.current.take().expect("checked current job");
        job.timer.remove();
        if abort {
            job.task.abort();
        }
        // Release the owned future (and any open audio/video transport)
        // before exposing an idle button or invoking a user callback.
        drop(job.task);
        self.notice.set(Some(
            result.err().unwrap_or("Screenshot request completed."),
        ));
        self.update();
        if let Some(done) = job.done {
            done(result.map_err(str::to_owned));
        }
    }

    fn interrupt(&self, id: u64, message: &'static str) {
        self.finish(id, Err(message), true);
    }

    fn revoke(&self) {
        crate::clip_editor::revoke();
        self.stop();
    }

    fn stop(&self) {
        self.previews.revoke();
        let tool = self.tool.borrow().clone();
        if let Some(tool) = tool {
            tool.revoke();
        }
        let id = self
            .current
            .borrow()
            .as_ref()
            .map(|j| (j.id, j.live.is_some()));
        if let Some((id, live)) = id {
            self.interrupt(
                id,
                if live {
                    "Sharing test stopped."
                } else {
                    "Request cancelled."
                },
            );
        }
    }
}

impl Job {
    fn expiry(&self) -> Option<&'static str> {
        if self.disconnected.load(Ordering::Acquire) {
            return Some("The session bus disconnected. Refresh to try again.");
        }
        match self.live {
            Some(since) if since.elapsed().as_secs() >= TEST_SECONDS => {
                Some("Sharing test finished.")
            }
            None if self.started.elapsed().as_secs() >= CHOOSER_SECONDS => {
                Some("The portal request timed out.")
            }
            _ => None,
        }
    }
}

/// The UI harness gets an isolated controller on its own disposable
/// daemon without changing the real shell's verified session state.
#[cfg(test)]
pub(crate) struct TestSession(Rc<Hub>);

#[cfg(test)]
impl TestSession {
    pub(crate) fn new(address: &str) -> Self {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(
            std::env::var("ASTER_TEST_OUTPUT").as_deref(),
            Ok("/case/results")
        );
        assert!(address.starts_with("unix:path=/tmp/dbus-"));
        Self(Hub::new(Some(address.into())))
    }

    pub(crate) fn panel(&self) -> gtk::Widget {
        view::page(self.0.clone(), None)
    }

    pub(crate) fn print(
        &self,
        done: impl FnOnce(Result<(), String>) + 'static,
    ) -> Result<(), &'static str> {
        self.0.begin(Kind::Screenshot, Some(Box::new(done)))
    }

    pub(crate) fn stop(&self) {
        self.0.stop();
    }

    pub(crate) fn expire(&self) {
        let mut current = self.0.current.borrow_mut();
        let job = current.as_mut().unwrap();
        job.started -= Duration::from_secs(CHOOSER_SECONDS);
        if let Some(live) = job.live.as_mut() {
            *live -= Duration::from_secs(TEST_SECONDS);
        }
    }
}
