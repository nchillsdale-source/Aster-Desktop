// SPDX-License-Identifier: GPL-3.0-only
//! Keep client buffers alive until the GPU has finished sampling them.
//! An input fence on the KMS plane protects the display's read of the
//! swapchain. It does not defer wl_buffer.release for the source textures.
use smithay::{
    backend::renderer::{sync::SyncPoint, utils::Buffer},
    reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic},
    wayland::dmabuf::get_dmabuf,
};
use std::{cell::RefCell, rc::Rc};

thread_local! {
    // Each output has its own render thread. Record the exact committed
    // buffers during scene construction, before clipping can hide their
    // underlying storage. A second lookup could see a newer commit.
    static COLLECTING: RefCell<Option<Vec<Buffer>>> = const { RefCell::new(None) };
}

pub(crate) fn record(buffer: &Buffer) {
    COLLECTING.with_borrow_mut(|slot| {
        if let Some(inputs) = slot
            && get_dmabuf(buffer).is_ok()
        {
            inputs.push(buffer.clone());
        }
    });
}

pub(crate) fn collect<R>(build: impl FnOnce() -> R) -> (R, Reads<Buffer>) {
    let previous = COLLECTING.replace(Some(Vec::new()));
    let result = build();
    let inputs = COLLECTING.replace(previous).unwrap_or_default();
    (result, Reads(Rc::new(inputs)))
}

// The cursor and scene can have separate reads during screen filtering.
// Each pending GPU operation owns a reference to this frame's inputs.
pub(crate) struct Reads<T>(Rc<Vec<T>>);

impl<T: 'static> Reads<T> {
    pub(crate) fn protect<S: 'static>(&self, sync: &SyncPoint, events: &LoopHandle<'static, S>) {
        if self.0.is_empty() || sync.is_reached() {
            return;
        }
        let mut pending = Pending {
            _inputs: self.0.clone(),
            fence: Some(sync.clone()),
        };
        let Some(fd) = sync.export() else {
            // Pending::drop handles the non-exportable fence.
            return;
        };
        let source = Generic::new(fd, Interest::READ, Mode::OneShot);
        let registration = events.insert_source(source, move |_, _, _| {
            pending.complete();
            Ok(PostAction::Remove)
        });
        if let Err(err) = registration {
            tracing::warn!(?err.error, "Could not watch the render fence");
        }
    }
}

struct Pending<T> {
    _inputs: Rc<Vec<T>>,
    fence: Option<SyncPoint>,
}

impl<T> Pending<T> {
    fn complete(&mut self) {
        self.fence = None;
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        // Registration failure, unsupported export, or output teardown
        // before the event arrived. Never block on the normal event path.
        if let Some(sync) = self.fence.take() {
            // Interrupted does not imply completion. Recheck and retry a
            // transient failure, but don't spin forever on a lost device.
            for _ in 0..3 {
                if sync.is_reached() || sync.wait().is_ok() {
                    return;
                }
            }
            tracing::warn!("Unable to verify a render fence during cleanup");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::{
        backend::renderer::sync::{Fence, Interrupted},
        reexports::calloop::EventLoop,
    };
    use std::{
        io::Write,
        os::{fd::OwnedFd, unix::net::UnixStream},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    #[derive(Debug)]
    struct TestFence(Option<UnixStream>, Arc<AtomicUsize>);

    impl Fence for TestFence {
        fn is_signaled(&self) -> bool {
            false
        }
        fn wait(&self) -> Result<(), Interrupted> {
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn is_exportable(&self) -> bool {
            self.0.is_some()
        }
        fn export(&self) -> Option<OwnedFd> {
            self.0.as_ref().map(|fd| fd.try_clone().unwrap().into())
        }
    }

    fn pending(waits: &Arc<AtomicUsize>) -> (SyncPoint, UnixStream) {
        let (rx, tx) = UnixStream::pair().unwrap();
        (TestFence(Some(rx), waits.clone()).into(), tx)
    }

    #[test]
    fn a_new_commit_cannot_release_a_previous_frame_until_both_reads_finish() {
        let mut events = EventLoop::try_new().unwrap();
        let waits = Arc::new(AtomicUsize::new(0));
        let (scene, mut scene_done) = pending(&waits);
        let (cursor, mut cursor_done) = pending(&waits);
        let inputs = Reads(Rc::new(vec![1]));
        let alive = Rc::downgrade(&inputs.0);
        inputs.protect(&scene, &events.handle());
        inputs.protect(&cursor, &events.handle());
        drop(inputs);
        events.dispatch(Duration::ZERO, &mut ()).unwrap();
        assert!(alive.upgrade().is_some());
        cursor_done.write_all(&[1]).unwrap();
        events.dispatch(Duration::ZERO, &mut ()).unwrap();
        assert!(alive.upgrade().is_some());
        scene_done.write_all(&[1]).unwrap();
        events.dispatch(Duration::ZERO, &mut ()).unwrap();
        assert!(alive.upgrade().is_none());
        assert_eq!(waits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn teardown_and_nonexportable_fences_wait_before_releasing() {
        let waits = Arc::new(AtomicUsize::new(0));
        let events = EventLoop::<()>::try_new().unwrap();
        let (sync, _signal) = pending(&waits);
        let inputs = Reads(Rc::new(vec![1]));
        inputs.protect(&sync, &events.handle());
        assert_eq!(waits.load(Ordering::SeqCst), 0);
        let private = TestFence(None, waits.clone()).into();
        inputs.protect(&private, &events.handle());
        assert_eq!(waits.load(Ordering::SeqCst), 1);
        drop(inputs);
        drop(events);
        assert_eq!(waits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn completed_and_empty_frames_do_not_retain_buffers_or_wait() {
        let waits = Arc::new(AtomicUsize::new(0));
        let events = EventLoop::<()>::try_new().unwrap();
        let private = TestFence(None, waits.clone()).into();
        Reads(Rc::new(Vec::<u8>::new())).protect(&private, &events.handle());
        let inputs = Reads(Rc::new(vec![1]));
        inputs.protect(&SyncPoint::signaled(), &events.handle());
        assert_eq!(Rc::strong_count(&inputs.0), 1);
        assert_eq!(waits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn failed_watch_retries_an_interrupted_wait_before_returning() {
        #[derive(Debug)]
        struct BadWatch(Arc<AtomicUsize>);
        impl Fence for BadWatch {
            fn is_signaled(&self) -> bool {
                false
            }
            fn wait(&self) -> Result<(), Interrupted> {
                match self.0.fetch_add(1, Ordering::SeqCst) {
                    0 => Err(Interrupted),
                    _ => Ok(()),
                }
            }
            fn is_exportable(&self) -> bool {
                true
            }
            fn export(&self) -> Option<OwnedFd> {
                // A regular file cannot be registered with epoll.
                Some(std::fs::File::open("/dev/null").unwrap().into())
            }
        }
        let events = EventLoop::<()>::try_new().unwrap();
        let waits = Arc::new(AtomicUsize::new(0));
        let sync = BadWatch(waits.clone()).into();
        let inputs = Reads(Rc::new(vec![1]));
        inputs.protect(&sync, &events.handle());
        assert_eq!(waits.load(Ordering::SeqCst), 2);
        assert_eq!(Rc::strong_count(&inputs.0), 1);
    }
}
