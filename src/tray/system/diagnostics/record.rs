//! One explicit, time-limited check shared by both System Monitor surfaces.
//! Closing the popup leaves the worker running so another window can be
//! exercised. The GTK timer only measures its own scheduling delay.
use super::{
    super::tasks::process::Counters,
    model::{Delays, Report, Tasks, HEARTBEAT, SECONDS},
    Page,
};
use crate::shell;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    time::{Duration, Instant, SystemTime},
};

#[cfg(not(test))]
const STEP: Duration = Duration::from_secs(1);
#[cfg(test)]
const STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) enum State {
    #[default]
    Ready,
    Running {
        elapsed: usize,
        stop: Option<Sender<()>>,
    },
    Done(Box<Report>),
    Interrupted,
}

#[derive(Default)]
pub(super) struct Recorder {
    pub(super) state: RefCell<State>,
    views: RefCell<Vec<Weak<Page>>>,
}

thread_local! {
    static SHARED: Rc<Recorder> = Rc::default();
}

pub(super) fn shared() -> Rc<Recorder> {
    SHARED.with(Rc::clone)
}

impl Recorder {
    pub fn watch(&self, page: &Rc<Page>, visible: bool) {
        let weak = Rc::downgrade(page);
        self.views
            .borrow_mut()
            .retain(|v| !v.ptr_eq(&weak) && v.strong_count() > 0);
        if visible {
            self.views.borrow_mut().push(weak);
            page.update(&self.state.borrow());
        }
    }

    fn show(&self, state: State) {
        self.state.replace(state);
        let pages: Vec<_> = self
            .views
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for page in pages {
            page.update(&self.state.borrow());
        }
    }

    pub fn clear(&self) {
        if !matches!(*self.state.borrow(), State::Running { .. }) {
            self.show(State::Ready);
        }
    }

    pub fn toggle(self: &Rc<Self>) {
        if let State::Running { stop, .. } = &mut *self.state.borrow_mut() {
            // Dropping the only sender wakes the worker immediately. Finish
            // the old lease before allowing a second recording to start.
            stop.take();
            return;
        }
        let (stop, cancel) = mpsc::channel();
        let (return_to_ui, result) = mpsc::sync_channel(1);
        let began = Instant::now();
        let thread = std::thread::Builder::new()
            .name("aster-check".into())
            .spawn(move || {
                let report = measure(began, cancel);
                let _ = return_to_ui.send(report);
            });
        if thread.is_err() {
            self.show(State::Interrupted);
            return;
        }
        self.show(State::Running {
            elapsed: 0,
            stop: Some(stop),
        });
        let recorder = Rc::clone(self);
        let mut delays = Delays::default();
        let mut last = began;
        glib::timeout_add_local(HEARTBEAT, move || {
            let end = began + STEP * SECONDS as u32;
            let now = Instant::now().min(end);
            delays.observe(last.duration_since(began), now.duration_since(began), STEP);
            last = now;
            let elapsed = (began.elapsed().as_millis() / STEP.as_millis()) as usize;
            match result.try_recv() {
                Err(TryRecvError::Empty) => {
                    let changed = {
                        let mut state = recorder.state.borrow_mut();
                        if let State::Running { elapsed: value, .. } = &mut *state {
                            let different = *value != elapsed;
                            *value = elapsed;
                            different
                        } else {
                            false
                        }
                    };
                    if changed {
                        for page in recorder.views.borrow().iter().filter_map(Weak::upgrade) {
                            page.progress(elapsed.min(SECONDS));
                        }
                    }
                    return glib::ControlFlow::Continue;
                }
                answer => {
                    let cancelled =
                        matches!(*recorder.state.borrow(), State::Running { stop: None, .. });
                    recorder.show(match answer {
                        _ if cancelled => State::Ready,
                        Ok(Some(mut report)) => {
                            report.delays = std::mem::take(&mut delays);
                            State::Done(report)
                        }
                        _ => State::Interrupted,
                    });
                }
            }
            glib::ControlFlow::Break
        });
    }
}

fn measure(began: Instant, cancel: Receiver<()>) -> Option<Box<Report>> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = (u64::from(std::process::id()) << 32) | NEXT.fetch_add(1, Ordering::Relaxed);
    let wall = SystemTime::now();
    let mut report = Box::<Report>::default();
    let mut tasks = Tasks::default();
    let frames = !cfg!(test)
        && std::env::var_os("ASTER_TEST_MODE").is_none()
        && crate::session::standalone();
    let mut armed = frames && shell::frame_probe(id, false).is_some();
    tasks.collect(None, Counters::read().ok(), &mut report);
    for tick in 0..SECONDS {
        let until = began + STEP * (tick as u32 + 1);
        let wait = until.saturating_duration_since(Instant::now());
        // Suspend changes the wall clock but not CLOCK_MONOTONIC. Do not
        // join two different sessions of work into a single CPU reading.
        if !matches!(cancel.recv_timeout(wait), Err(RecvTimeoutError::Timeout))
            || until.elapsed() > STEP
            || wall
                .elapsed()
                .ok()
                .is_none_or(|elapsed| elapsed.abs_diff(began.elapsed()) > Duration::from_secs(2))
        {
            if frames {
                shell::frame_probe(id, true);
            }
            return None;
        }
        if frames {
            let sample = shell::frame_probe(id, tick + 1 == SECONDS);
            // A dropped reply can mean a lost request too. The next
            // response may arm the probe or span two different intervals.
            if let Some(frame) = sample.filter(|_| armed) {
                report.frames(tick, frame);
            }
            armed = sample.is_some();
        }
        tasks.collect(Some(tick), Counters::read().ok(), &mut report);
    }
    tasks.finish(&mut report);
    #[cfg(test)]
    super::model::fixture(&mut report);
    Some(report)
}
