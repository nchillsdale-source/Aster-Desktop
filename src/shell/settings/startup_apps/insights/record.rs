//! One short, optional capture per verified normal login. The existing
//! Startup Manager claim covers shell restarts. Workers read only. Profile
//! changes and the final commit run on the GTK thread, so a clear or an
//! opt-out cannot race a late write.
use super::{
    history::{self, History, Sample, SignIn, SCHEDULE},
    process::{Context, Snapshot},
};
use crate::{config, ui};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Idle,
    Waiting,
    Saved,
    Interrupted,
    Failed,
}

thread_local! {
    static PENDING: RefCell<Option<glib::JoinHandle<()>>> = const { RefCell::new(None) };
    static PHASE: Cell<Phase> = const { Cell::new(Phase::Idle) };
    pub(super) static OBSERVERS: ui::preferences::Observers = ui::preferences::Observers::default();
}

pub(super) fn phase() -> Phase {
    PHASE.get()
}

pub(super) fn reset() {
    if let Some(task) = PENDING.take() {
        task.abort();
    }
    PHASE.set(Phase::Idle);
}

pub(super) fn start() {
    let root = config::directory();
    if !history::enabled(&root).unwrap_or(false) || Context::current().is_none() {
        return;
    }
    let now = Instant::now();
    let wall = SystemTime::now();
    PHASE.set(Phase::Waiting);
    let pending = glib::MainContext::default().spawn_local(async move {
        let outcome = capture(&root, now, wall)
            .await
            .unwrap_or(Phase::Interrupted);
        PENDING.take();
        PHASE.set(outcome);
        OBSERVERS.with(ui::preferences::Observers::notify);
    });
    PENDING.replace(Some(pending));
}

// The monotonic clock alone can miss a suspend. Drop a late or interrupted
// series instead of comparing a different part of the session.
fn on_time(target: Duration, elapsed: Duration, wall: Duration) -> bool {
    elapsed.abs_diff(target) <= Duration::from_secs(2)
        && wall.abs_diff(target) <= Duration::from_secs(2)
}

async fn capture(root: &Path, start: Instant, wall: SystemTime) -> Option<Phase> {
    let when = wall
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs()
        .try_into()
        .ok()?;
    let mut samples = [Sample::default(); 3];
    for (index, second) in SCHEDULE.into_iter().enumerate() {
        let target = Duration::from_secs(second);
        glib::timeout_future(target.saturating_sub(start.elapsed())).await;
        if !on_time(target, start.elapsed(), wall.elapsed().ok()?)
            || !history::enabled(root).ok()?
        {
            return None;
        }
        let context = Context::current()?;
        samples[index] = gio::spawn_blocking(move || Snapshot::measure(context))
            .await
            .ok()?
            .ok()?;
        if !on_time(target, start.elapsed(), wall.elapsed().ok()?) {
            return None;
        }
    }
    let summary = SignIn::summarize(when, samples)?;
    Some(if History::record(root, summary).is_ok() {
        Phase::Saved
    } else {
        Phase::Failed
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_a_pending_capture_revokes_its_commit_without_disabling_future_sign_ins() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        history::set_enabled(&root, true).unwrap();
        let context = glib::MainContext::new();
        let mut sample = Sample::default();
        sample.groups[0].add(Some(123));
        let summary = SignIn::summarize(10, [sample; 3]).unwrap();
        // A completed worker's callback is already queued for the UI.
        let callback = context.spawn_local(async move {
            History::record(&root, summary).unwrap();
        });
        PENDING.replace(Some(callback));
        PHASE.set(Phase::Waiting);
        reset();
        History::clear(dir.path()).unwrap();
        while context.pending() {
            context.iteration(false);
        }
        assert!(phase() == Phase::Idle);
        assert!(history::enabled(dir.path()).unwrap());
        assert!(!dir.path().join(history::RECORDS).exists());
        History::record(dir.path(), summary).unwrap();
        assert_eq!(History::load(dir.path()).unwrap().logins, [summary]);
    }

    #[test]
    fn late_or_suspended_samples_never_count_as_sign_in_readings() {
        let seconds = Duration::from_secs;
        assert!(on_time(seconds(20), seconds(20), seconds(21)));
        assert!(!on_time(seconds(20), seconds(20), seconds(101)));
        assert!(!on_time(seconds(25), seconds(30), seconds(30)));
        assert!(!on_time(seconds(30), seconds(25), seconds(30)));
    }
}
