//! Let active wallpaper draws finish before the graphics libraries shut down.
//! A detached GIO task can outlive its GTK view, even after the main loop
//! exits. Waiting for its UI callback here would deadlock the main thread.

use std::sync::{Arc, RwLock, RwLockReadGuard};

thread_local! {
    static OWNER: Owner = Owner::default();
}

#[derive(Default)]
struct Owner(Renderers);

#[derive(Clone, Default)]
pub(crate) struct Renderers {
    stopped: Arc<RwLock<bool>>,
}

/// Capture this on the GTK thread before dispatching the job.
pub(crate) fn current() -> Renderers {
    OWNER.with(|owner| owner.0.clone())
}

impl Renderers {
    /// Only hold the read lock for CPU drawing. Filesystem access, GTK
    /// callbacks and waiting for a free worker stay outside this interval.
    pub(crate) fn begin(&self) -> Option<RwLockReadGuard<'_, bool>> {
        let stopped = self.stopped.read().unwrap();
        if *stopped {
            return None;
        }
        Some(stopped)
    }

    fn stop(&self) {
        // Existing draws release their read locks on the workers themselves.
        // Queued jobs that start later see the flag and skip drawing.
        *self.stopped.write().unwrap() = true;
    }
}

pub(crate) fn shutdown() {
    OWNER.with(|owner| owner.0.stop());
}

impl Drop for Owner {
    fn drop(&mut self) {
        // A short-lived GTK thread can also exit without a GApplication.
        self.0.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_draws_hold_shutdown_until_the_last_frame_finishes() {
        let owner = Owner::default();
        let worker = owner.0.clone();
        let first = worker.begin().unwrap();
        let second = worker.begin().unwrap();
        drop(first);
        assert!(owner.0.stopped.try_write().is_err());
        drop(second);
        owner.0.stop();
        assert!(worker.begin().is_none());
        drop(owner);
    }

    #[test]
    fn queued_job_cannot_draw_after_its_ui_thread_exits() {
        let pending = std::thread::spawn(current).join().unwrap();
        assert!(pending.begin().is_none());
        // An independent UI thread still owns its own renderer.
        assert!(current().begin().is_some());
    }
}
