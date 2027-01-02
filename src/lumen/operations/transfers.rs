//! One queue per Lumen application process, shared by all windows including
//! the optional dashboard. Workers own paths, cancellables and counters.
//! All scheduling, dialogs and GTK callbacks stay on the main context.

pub(super) mod conflict;
pub(super) mod flow;
mod history;
pub(super) mod journal;
mod manager;
mod prefs;
mod speed;

use super::{
    engine::{self, Action, Error, Planned, Result},
    Batch, Operations,
};
use crate::{
    locale::tr,
    lumen::{
        model::{basename, clean},
        thumbnail_settings, APP_ID, APP_PATH,
    },
};
use flow::{Budget, Flow, Progress};
use gtk::prelude::*;
use history::Outcome;
use journal::Record;
use prefs::Preferences;
use speed::Speed;
use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc, Mutex,
    },
    task::{Poll, Waker},
    time::{Duration, Instant},
};

pub(in crate::lumen) use manager::present;
pub(crate) use prefs::panel;

const MAX_JOBS: usize = 32;
const TICK: Duration = Duration::from_millis(260);

pub(super) fn wrap_button(button: &gtk::Button) {
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
        label.set_justify(gtk::Justification::Center);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Running,
    Queued,
    Paused,
    Waiting,
    Stopping,
}

struct Request {
    action: Action,
    source: PathBuf,
    target: PathBuf,
    count: usize,
    total: Option<u64>,
    recovery: Option<Record>,
}

impl Request {
    fn for_plans(plans: &[Planned]) -> Option<Self> {
        let first = plans.iter().find_map(|p| p.item.as_ref().ok())?;
        if !matches!(first.action, Action::Copy | Action::Move) {
            return None;
        }
        let total = plans
            .iter()
            .filter_map(|p| p.item.as_ref().ok())
            .try_fold(0_u64, |n, p| n.checked_add(p.size?));
        Some(Self {
            action: first.action,
            source: first.source.clone(),
            target: first.target.clone()?,
            count: plans.len(),
            total,
            recovery: None,
        })
    }

    fn resume(record: Record) -> Self {
        Self {
            action: Action::Copy,
            source: record.source.clone(),
            target: record.target.clone(),
            count: 1,
            total: Some(record.size),
            recovery: Some(record),
        }
    }

    fn name(&self) -> String {
        let name = basename(&self.source);
        if self.count > 1 {
            format!("{name}  +{}", self.count - 1)
        } else {
            name
        }
    }
}

pub(super) struct Job {
    request: Request,
    owner: Weak<Operations>,
    token: gio::Cancellable,
    bytes: Arc<AtomicU64>,
    pub flow: Arc<Flow>,
    state: Cell<State>,
    current: Cell<usize>,
    speed: RefCell<Speed>,
    waiting: RefCell<Option<Waker>>,
}

impl Job {
    pub fn schedule(
        owner: &Rc<Operations>,
        token: &gio::Cancellable,
        plans: &[Planned],
        bytes: Arc<AtomicU64>,
    ) -> Result<Option<Rc<Self>>> {
        let Some(request) = Request::for_plans(plans) else {
            return Ok(None);
        };
        queue()
            .add(request, Rc::downgrade(owner), token.clone(), bytes)
            .map(Some)
    }

    fn transferred(&self) -> u64 {
        self.bytes
            .load(Relaxed)
            .saturating_sub(self.flow.resumed.load(Relaxed))
    }

    fn total(&self) -> Option<u64> {
        self.request
            .total
            .filter(|&n| n >= self.bytes.load(Relaxed))
    }

    fn change(&self, state: State) {
        if self.state.replace(state) == state {
            return;
        }
        let running = state == State::Running;
        if running {
            self.speed
                .borrow_mut()
                .reset(self.transferred(), &self.flow);
        }
        self.flow.run(running);
        if running || state == State::Stopping {
            if let Some(waker) = self.waiting.take() {
                waker.wake();
            }
        }
    }

    fn prompt(&self) -> Option<gtk::Dialog> {
        self.owner
            .upgrade()?
            .prompt
            .borrow()
            .clone()
            .filter(|dialog| dialog.is_mapped())
    }

    fn toggle(&self) {
        if self.flow.retiring.load(Relaxed) {
            return;
        }
        match self.state.get() {
            State::Paused => self.change(State::Queued),
            State::Running | State::Queued => self.change(State::Paused),
            State::Waiting | State::Stopping => return,
        }
        queue().dispatch();
    }

    fn cancel(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.cancel_current();
        } else {
            self.token.cancel();
        }
        queue().dispatch();
    }

    pub fn review(&self, waiting: bool) {
        self.change(if waiting {
            State::Waiting
        } else {
            State::Queued
        });
        queue().dispatch();
    }

    pub fn item(&self, n: usize) {
        self.current.set(n);
    }

    pub fn finish(self: &Rc<Self>, batch: &Batch) {
        let result = Outcome::from_batch(batch, self.flow.disconnected.load(Relaxed));
        queue().finish(self, result);
    }

    pub(super) async fn ready(&self) -> Result<()> {
        std::future::poll_fn(|cx| {
            if self.token.is_cancelled() {
                return Poll::Ready(Err(Error::Cancelled));
            }
            if self.state.get() == State::Running {
                return Poll::Ready(Ok(()));
            }
            self.waiting.replace(Some(cx.waker().clone()));
            Poll::Pending
        })
        .await
    }
}

/// Ordinary rename/create/trash operations keep their existing GIO path.
/// A queued transfer has no worker until dispatched. A paused worker can
/// never starve a directory listing or clipboard reply in the GIO pool.
pub(super) async fn execute<T: Send + 'static>(
    job: Option<&Job>,
    token: &gio::Cancellable,
    bytes: &Arc<AtomicU64>,
    work: impl FnOnce(&Progress<'_>) -> Result<T> + Send + 'static,
) -> Result<T> {
    let token = token.clone();
    let bytes = bytes.clone();
    let flow = job.map(|job| job.flow.clone());
    let task = move || {
        work(&Progress {
            token: &token,
            bytes: &bytes,
            flow: flow.as_deref(),
        })
    };
    let result = if let Some(job) = job {
        job.ready().await?;
        let queue = queue();
        let pool = queue
            .pool
            .as_ref()
            .ok_or_else(|| engine::failed("Could not start the transfer worker."))?;
        pool.push_future(task)?.await
    } else {
        gio::spawn_blocking(task).await
    };
    result.map_err(|_| engine::failed("The file worker stopped."))?
}

type Summary = (u32, u32, u32, u32, u64, u64);

fn summary(jobs: &[Rc<Job>]) -> Summary {
    let mut active = 0;
    let mut queued = 0;
    let mut paused = 0;
    let mut waiting = 0;
    let mut bytes = 0_u64;
    let mut total = Some(0_u64);
    for job in jobs {
        match job.state.get() {
            State::Running | State::Stopping => active += 1,
            State::Queued => queued += 1,
            State::Paused => paused += 1,
            State::Waiting => waiting += 1,
        }
        bytes = bytes.saturating_add(job.bytes.load(Relaxed));
        total = total.and_then(|sum| sum.checked_add(job.total()?));
    }
    (active, queued, paused, waiting, bytes, total.unwrap_or(0))
}

fn signal(name: &str, payload: &glib::Variant) {
    let Some(bus) = gio::Application::default()
        .filter(|app| app.is_registered())
        .and_then(|app| app.dbus_connection())
    else {
        return;
    };
    let _ = bus.emit_signal(Some(crate::SHELL_ID), APP_PATH, APP_ID, name, Some(payload));
}

struct Queue {
    jobs: RefCell<Vec<Rc<Job>>>,
    pool: Option<glib::ThreadPool>,
    budget: Arc<Mutex<Budget>>,
    prefs: Cell<Preferences>,
    monitor: OnceCell<gio::FileMonitor>,
    ticking: Cell<bool>,
    // Keep a path-free hint even if the dashboard was closed on failure.
    // Already queued jobs finishing must not erase it.
    space_warning: Cell<bool>,
    sent: Cell<Option<(Instant, Summary)>>,
}

fn queue() -> Rc<Queue> {
    thread_local! {
        static INSTANCE: OnceCell<Rc<Queue>>=const{OnceCell::new()};
    }
    INSTANCE.with(|instance| instance.get_or_init(Queue::new).clone())
}

impl Queue {
    fn new() -> Rc<Self> {
        let queue = Rc::new(Self {
            jobs: RefCell::default(),
            pool: glib::ThreadPool::shared(Some(MAX_JOBS as u32)).ok(),
            budget: Default::default(),
            prefs: Default::default(),
            monitor: OnceCell::new(),
            ticking: Cell::new(false),
            space_warning: Cell::new(false),
            sent: Cell::new(None),
        });
        if let Some(monitor) = thumbnail_settings::observe(
            prefs::KEY,
            glib::clone!(@weak queue=>move ||queue.reload()),
        ) {
            let _ = queue.monitor.set(monitor);
        }
        let prefs = Preferences::load();
        queue.prefs.set(prefs);
        queue.budget.lock().unwrap().set(prefs.limit_mib);
        queue
    }

    fn reload(&self) {
        let prefs = Preferences::load();
        let old = self.prefs.replace(prefs);
        if old == prefs {
            return;
        }
        self.budget.lock().unwrap().set(prefs.limit_mib);
        self.dispatch();
        if old.history != prefs.history {
            manager::refresh_saved();
        }
    }

    fn add(
        self: &Rc<Self>,
        request: Request,
        owner: Weak<Operations>,
        token: gio::Cancellable,
        bytes: Arc<AtomicU64>,
    ) -> Result<Rc<Job>> {
        self.reload();
        if self.jobs.borrow().len() >= MAX_JOBS {
            return Err(engine::failed("The transfer queue is full."));
        }
        if request.recovery.is_some()
            && self
                .jobs
                .borrow()
                .iter()
                .any(|job| job.request.recovery == request.recovery)
        {
            return Err(engine::failed("This copy is already in the queue."));
        }
        let mut prefs = self.prefs.get();
        if request.recovery.is_some() {
            prefs.verify = true;
        }
        let job = Rc::new(Job {
            request,
            owner,
            token,
            bytes,
            flow: Arc::new(Flow::new(prefs, self.budget.clone())),
            state: Cell::new(State::Queued),
            current: Cell::new(0),
            speed: RefCell::default(),
            waiting: RefCell::default(),
        });
        self.jobs.borrow_mut().push(job.clone());
        self.space_warning.set(false);
        self.dispatch();
        if !self.ticking.replace(true) {
            self.emit();
            glib::timeout_add_local(
                TICK,
                glib::clone!(@weak self as queue=>@default-return glib::ControlFlow::Break,move ||queue.tick()),
            );
        }
        Ok(job)
    }

    fn dispatch(&self) {
        let jobs = self.jobs.borrow().clone();
        let mut available = self.prefs.get().concurrency;
        // A resume or conflict decision rejoins the queue without bumping
        // an unrelated running copy. Lowering concurrency parks excess jobs.
        for phase in [State::Running, State::Queued] {
            for job in &jobs {
                if job.token.is_cancelled() {
                    job.change(State::Stopping);
                } else if job.state.get() == phase {
                    if available > 0 {
                        available -= 1;
                        job.change(State::Running);
                    } else {
                        job.change(State::Queued);
                    }
                }
            }
        }
        manager::refresh();
    }

    fn reorder(&self, job: &Rc<Job>, up: bool) {
        let Some((from, to)) = self.neighbor(job, up) else {
            return;
        };
        self.jobs.borrow_mut().swap(from, to);
        manager::refresh();
    }

    fn neighbor(&self, job: &Rc<Job>, up: bool) -> Option<(usize, usize)> {
        let jobs = self.jobs.borrow();
        let queued = |n: usize| matches!(jobs[n].state.get(), State::Queued | State::Paused);
        let from = jobs.iter().position(|other| Rc::ptr_eq(job, other))?;
        if !queued(from) {
            return None;
        }
        let to = if up {
            (0..from).rev().find(|&i| queued(i))
        } else {
            (from + 1..jobs.len()).find(|&i| queued(i))
        }?;
        Some((from, to))
    }

    fn emit(&self) {
        let current = summary(&self.jobs.borrow());
        if let Some((sent, last)) = self.sent.get() {
            if sent.elapsed() < TICK || (current == last && sent.elapsed() < Duration::from_secs(3))
            {
                return;
            }
        }
        signal("TransfersChanged", &current.to_variant());
        self.sent.set(Some((Instant::now(), current)));
    }

    fn tick(&self) -> glib::ControlFlow {
        for job in self.jobs.borrow().iter() {
            if job.state.get() == State::Running {
                job.speed.borrow_mut().tick(job.transferred(), &job.flow);
            }
        }
        self.emit();
        manager::refresh_progress();
        if self.jobs.borrow().is_empty() {
            self.ticking.set(false);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    }

    fn finish(&self, job: &Rc<Job>, outcome: Outcome) {
        if job.flow.destination_full.load(Relaxed) {
            self.space_warning.set(true);
        }
        self.jobs
            .borrow_mut()
            .retain(|other| !Rc::ptr_eq(job, other));
        self.dispatch();
        let prefs = Preferences::load();
        if prefs.notify {
            if let Some(success) = outcome.notify() {
                signal("TransferFinished", &(success,).to_variant());
            }
        }
        if prefs.history {
            let entry = history::Entry::new(&job.request.name(), outcome, job.bytes.load(Relaxed));
            if history::record(entry).is_err() {
                manager::notice(tr("Could not save file history."));
            }
        }
        manager::refresh_saved();
    }

    fn resume(self: &Rc<Self>, record: Record) {
        let token = gio::Cancellable::new();
        let job = match self.add(
            Request::resume(record.clone()),
            Weak::new(),
            token.clone(),
            Default::default(),
        ) {
            Ok(job) => job,
            Err(error) => return failure(error, Some(&record)),
        };
        manager::resuming(&record);
        let hold = gio::Application::default()
            .filter(|app| app.is_registered())
            .map(|app| app.hold());
        glib::spawn_future_local(glib::clone!(@strong self as queue=>async move{
            let _hold=hold;
            let result=execute(Some(&job),&token,&job.bytes,move |progress|record.resume(progress)).await;
            let outcome=match result {
                Ok(())=>Outcome::Completed,
                Err(Error::Cancelled)=>Outcome::Cancelled,
                Err(_) if job.flow.destination_full.load(Relaxed)=>Outcome::Failed,
                Err(error)=>{failure(error,job.request.recovery.as_ref());Outcome::Failed}
            };
            queue.finish(&job,outcome);
        }));
    }
}

fn failure(error: Error, record: Option<&Record>) {
    let reason = match error {
        Error::Conflict => {
            tr("The destination is occupied. Keep the existing file or move it first.")
        }
        Error::Failed(ref reason) => tr(reason),
        _ => tr("Transfer failed"),
    };
    manager::show_notice(&clean(reason), record);
}
pub(super) fn cancelled() {
    queue().dispatch();
}
#[cfg(test)]
mod integration;
