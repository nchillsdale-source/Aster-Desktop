//! One shared sampler. A second open view does not start a second timer.
//! Old workers can finish after Clear or Pause, but can't repopulate data.
use super::{
    model::{self, Baseline, Frame, History, SENSOR_STEP, STEP},
    Page,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::{Duration, Instant, SystemTime},
};

thread_local! {
    static SAMPLER: Rc<Recorder> = Rc::default();
}

pub(super) fn shared() -> Rc<Recorder> {
    SAMPLER.with(Rc::clone)
}

pub(super) fn poll_delay(elapsed: Duration) -> Duration {
    let remaining = STEP.saturating_sub(elapsed).max(Duration::from_millis(100));
    // GLib truncates to whole milliseconds. If three ticks finish just
    // shy of six seconds, the sensor check slips by a full extra tick.
    Duration::from_millis(remaining.as_nanos().div_ceil(1_000_000) as u64)
}

#[derive(Default)]
pub(super) struct Recorder {
    pub frames: RefCell<History>,
    pub paused: Cell<bool>,
    pub background: Cell<bool>,
    pub range: Cell<u32>,
    views: RefCell<Vec<Weak<Page>>>,
    active: Cell<bool>,
    busy: Cell<bool>,
    epoch: Cell<u64>,
    timer: RefCell<Option<glib::SourceId>>,
    baseline: RefCell<Baseline>,
    hardware: Cell<Option<Instant>>,
}

impl Recorder {
    pub fn watch(self: &Rc<Self>, page: &Rc<Page>, enabled: bool) {
        let weak = Rc::downgrade(page);
        self.views.borrow_mut().retain(|view| !view.ptr_eq(&weak));
        if enabled {
            self.views.borrow_mut().push(weak);
        }
        self.update();
    }

    pub fn clear(self: &Rc<Self>) {
        self.stop();
        self.frames.take();
        self.update();
    }

    fn stop(&self) {
        self.active.set(false);
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.baseline.take();
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    pub fn update(self: &Rc<Self>) {
        self.views
            .borrow_mut()
            .retain(|weak| weak.strong_count() != 0);
        let views: Vec<_> = self
            .views
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        let wanted = !self.paused.get() && (self.background.get() || !views.is_empty());
        if wanted && !self.active.get() {
            self.active.set(true);
            self.poll();
        } else if !wanted && self.active.get() {
            self.stop();
        }
        for page in views {
            page.refresh(self);
        }
    }

    fn poll(self: &Rc<Self>) {
        if !self.active.get() || self.busy.replace(true) {
            return;
        }
        let start = Instant::now();
        let epoch = self.epoch.get();
        // Rapidly switching tabs must not run a GPU helper on every map.
        let sensors = self
            .hardware
            .get()
            .is_none_or(|time| time.elapsed() >= SENSOR_STEP);
        if sensors {
            self.hardware.set(Some(start));
        }
        let old = self.baseline.take();
        let recorder = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || model::read(epoch, old, sensors)).await;
            recorder.busy.set(false);
            if !recorder.active.get() {
                return;
            }
            if epoch != recorder.epoch.get() {
                // A new view may already be waiting for a fresh baseline.
                recorder.poll();
                return;
            }
            let (frame, baseline) = result.unwrap_or_else(|_| {
                (
                    Frame {
                        at: SystemTime::now(),
                        epoch,
                        cpu: None,
                        ram: None,
                        sensors: sensors.then_some(super::super::hardware::Hardware {
                            cpu_temp: None,
                            gpus: Vec::new(),
                        }),
                    },
                    None,
                )
            });
            recorder.baseline.replace(baseline);
            recorder.frames.borrow_mut().push(frame);
            let delay = poll_delay(start.elapsed());
            let weak = Rc::downgrade(&recorder);
            recorder
                .timer
                .replace(Some(glib::timeout_add_local_once(delay, move || {
                    if let Some(recorder) = weak.upgrade() {
                        recorder.timer.take();
                        recorder.poll();
                    }
                })));
            recorder.update();
        });
    }

    #[cfg(test)]
    pub fn scheduled(&self) -> bool {
        self.timer.borrow().is_some()
    }
}
