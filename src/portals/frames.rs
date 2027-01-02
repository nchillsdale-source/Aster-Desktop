//! Capture the selected Aster output or window over a private Wayland
//! connection. Listing targets does not create a capture session. The worker
//! opens the exact selected ID after confirmation and owns all its buffers.
//! No screenshot or intermediate frame is written to a filesystem.
mod buffer;
mod sources;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::{guest as test_guest, sample_region};

use buffer::{Buffer, Constraints};
use sources::Targets;
use std::{
    io,
    os::fd::{AsFd, AsRawFd},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use wayland_client::{
    backend::WaylandError,
    delegate_noop,
    protocol::{
        wl_buffer::WlBuffer, wl_callback, wl_output::Transform, wl_shm::WlShm,
        wl_shm_pool::WlShmPool,
    },
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self as image, ExtImageCopyCaptureFrameV1 as Image},
    ext_image_copy_capture_manager_v1::{self as manager, ExtImageCopyCaptureManagerV1 as Manager},
    ext_image_copy_capture_session_v1::{self as session, ExtImageCopyCaptureSessionV1 as Session},
};

type Result<T> = std::result::Result<T, &'static str>;

const UNAVAILABLE: &str = "Desktop capture is unavailable in this session.";
const MISSING: &str = "The selected screen or window is no longer available.";
const LOST: &str = "The desktop stopped responding to capture requests.";
const CANCELLED: &str = "Capture cancelled.";
const FAILED: &str = "Could not capture this screen or window.";
pub(super) const CHANGED: &str = "The capture size changed. Start a new recording.";
const UNSUPPORTED: &str = "This screen or window has an unsupported size or pixel format.";
const FIRST_FRAME: Duration = Duration::from_secs(4);

#[derive(Clone, Debug)]
pub(super) struct Source {
    pub id: String,
    pub title: String,
    pub window: bool,
    /// Only displays advertise their oriented pixel dimensions before
    /// confirmation. Never open a window stream to populate the chooser.
    pub size: Option<(u32, u32)>,
}

pub(super) struct Frame {
    pub width: u32,
    pub height: u32,
    /// RGBA8, tightly packed rows in desktop orientation.
    pub rgba: Vec<u8>,
}

/// Selected rectangle and the oriented pixel grid it was selected on.
pub(super) type Region = ((u32, u32, u32, u32), (u32, u32));

fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(CANCELLED)
    } else {
        Ok(())
    }
}

// Even an explicitly requested test cannot open a live login's display.
#[cfg(test)]
fn connection() -> Result<Connection> {
    if !test_guest() {
        return Err(UNAVAILABLE);
    }
    Connection::connect_to_env().map_err(|_| UNAVAILABLE)
}

/// The shell checks the login at launch. Check the peer on this new
/// connection as well. Neither GTK's display nor a host fallback is used.
#[cfg(not(test))]
fn connection() -> Result<Connection> {
    use gio::prelude::*;
    use std::{
        env,
        os::{fd::BorrowedFd, unix::net::UnixStream},
    };
    let var = |key| env::var(key).map_err(|_| UNAVAILABLE);
    if !crate::session::standalone() {
        return Err(UNAVAILABLE);
    }
    let pid = var("ASTER_COMPOSITOR_PID")?
        .parse::<i32>()
        .map_err(|_| UNAVAILABLE)?;
    let socket = gio::Socket::new(
        gio::SocketFamily::Unix,
        gio::SocketType::Stream,
        gio::SocketProtocol::Default,
    )
    .map_err(|_| UNAVAILABLE)?;
    socket.set_blocking(false);
    let path = std::path::PathBuf::from(var("XDG_RUNTIME_DIR")?).join(var("WAYLAND_DISPLAY")?);
    SocketExt::connect(
        &socket,
        &gio::UnixSocketAddress::new(&path),
        gio::Cancellable::NONE,
    )
    .map_err(|_| UNAVAILABLE)?;
    let peer = socket.credentials().map_err(|_| UNAVAILABLE)?;
    // SAFETY: geteuid has no arguments or preconditions.
    if peer.unix_pid().ok() != Some(pid)
        || peer.unix_user().ok() != Some(unsafe { libc::geteuid() })
    {
        return Err(UNAVAILABLE);
    }
    // SAFETY: socket owns this live descriptor for the duration of the
    // borrow. The Wayland connection takes ownership of a fresh duplicate.
    let fd = unsafe { BorrowedFd::borrow_raw(socket.as_raw_fd()) }
        .try_clone_to_owned()
        .map_err(|_| UNAVAILABLE)?;
    Connection::from_socket(UnixStream::from(fd)).map_err(|_| UNAVAILABLE)
}

#[derive(Default)]
struct Model {
    targets: Targets,
    sync_done: bool,
    error: Option<&'static str>,
    batch: Constraints,
    constraints: Option<Constraints>,
    ready: bool,
    damaged: bool,
    transform: Option<Transform>,
}

struct Wire {
    queue: EventQueue<Model>,
    model: Model,
}

impl Wire {
    fn discover(cancel: &AtomicBool, windows: bool) -> Result<Self> {
        check(cancel)?;
        let conn = connection()?;
        let mut wire = Self {
            queue: conn.new_event_queue(),
            model: Model::default(),
        };
        // A recording of an output needs no ongoing list of window titles.
        wire.model.targets.list_windows = windows;
        let qh = wire.queue.handle();
        let deadline = Instant::now() + FIRST_FRAME;
        conn.display().get_registry(&qh, ());
        // Unlike a blocking roundtrip(), these barriers remain cancellable
        // during compositor startup and when a session is being locked.
        for _ in 0..2 {
            wire.model.sync_done = false;
            conn.display().sync(&qh, ());
            if !wire.wait(cancel, deadline, |model| model.sync_done)? {
                return Err(LOST);
            }
        }
        Ok(wire)
    }

    fn wait(
        &mut self,
        cancel: &AtomicBool,
        deadline: Instant,
        done: impl Fn(&Model) -> bool,
    ) -> Result<bool> {
        loop {
            check(cancel)?;
            self.queue
                .dispatch_pending(&mut self.model)
                .map_err(|_| LOST)?;
            if let Some(error) = self.model.error {
                return Err(error);
            }
            if done(&self.model) {
                return Ok(true);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(false);
            }
            let writable = match self.queue.flush() {
                Ok(()) => false,
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => true,
                Err(_) => return Err(LOST),
            };
            let Some(read) = self.queue.prepare_read() else {
                continue;
            };
            let mut fd = libc::pollfd {
                fd: self.queue.as_fd().as_raw_fd(),
                events: libc::POLLIN | if writable { libc::POLLOUT } else { 0 },
                revents: 0,
            };
            let ms = remaining.as_millis().clamp(1, 16) as i32;
            // SAFETY: one initialized descriptor, owned by this worker.
            if unsafe { libc::poll(&mut fd, 1, ms) } < 0 {
                if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(LOST);
            }
            if fd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(LOST);
            }
            if fd.revents & libc::POLLIN != 0 {
                match read.read() {
                    Ok(_) => (),
                    Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => (),
                    Err(_) => return Err(LOST),
                }
            }
        }
    }
}

pub(super) fn sources(cancel: &AtomicBool) -> Result<Vec<Source>> {
    let wire = Wire::discover(cancel, true)?;
    wire.model.targets.list()
}

pub(super) fn open(id: &str, cursor: bool, cancel: &AtomicBool) -> Result<Stream> {
    open_limited(id, cursor, cancel, u64::MAX)
}

/// A group can preview three windows at once. Allow up to a 4K window
/// with decorations on each, falling back to an icon for larger sources.
pub(super) fn thumbnail(id: &str, cancel: &AtomicBool) -> Result<Stream> {
    // A thumbnail request is never allowed to fall through to a display.
    if !id
        .strip_prefix("window:")
        .is_some_and(|name| !name.is_empty())
    {
        return Err(UNAVAILABLE);
    }
    open_limited(id, false, cancel, 10 * 1024 * 1024)
}

fn open_limited(id: &str, cursor: bool, cancel: &AtomicBool, max_pixels: u64) -> Result<Stream> {
    let mut wire = Wire::discover(cancel, id.starts_with("window:"))?;
    let qh = wire.queue.handle();
    let targets = &mut wire.model.targets;
    let manager = targets.manager.as_ref().ok_or(UNAVAILABLE)?.clone();
    let source = targets.select(id, &qh)?;
    let options = if cursor {
        manager::Options::PaintCursors
    } else {
        manager::Options::empty()
    };
    let session = manager.create_session(&source, options, &qh, ());
    source.destroy();
    if !wire.wait(cancel, Instant::now() + FIRST_FRAME, |m| {
        m.constraints.is_some()
    })? {
        return Err(LOST);
    }
    let params = wire.model.constraints.ok_or(UNSUPPORTED)?;
    if u64::from(params.size.0) * u64::from(params.size.1) > max_pixels {
        return Err(UNSUPPORTED);
    }
    let shm = wire.model.targets.shm.as_ref().ok_or(UNAVAILABLE)?;
    let buffer = Buffer::new(shm, params, &qh)?;
    Ok(Stream {
        wire,
        session,
        buffer,
        pending: None,
        previous: None,
        unchanged: false,
    })
}

pub(super) struct Stream {
    wire: Wire,
    session: Session,
    buffer: Buffer,
    pending: Option<Image>,
    previous: Option<Transform>,
    unchanged: bool,
}

impl Stream {
    pub(super) fn next(&mut self, cancel: &AtomicBool) -> Result<Frame> {
        self.capture(cancel, None, None)
    }

    pub(super) fn unchanged(&self) -> bool {
        self.unchanged
    }

    /// The encoder retains the last image for timing. Hand its spare
    /// storage back untouched on unchanged() so static frames need no copy.
    /// Only a changed frame has fresh pixels.
    pub(super) fn next_reuse(
        &mut self,
        cancel: &AtomicBool,
        storage: Vec<u8>,
        region: Option<Region>,
    ) -> Result<Frame> {
        self.capture(cancel, Some(storage), region)
    }

    fn capture(
        &mut self,
        cancel: &AtomicBool,
        storage: Option<Vec<u8>>,
        region: Option<Region>,
    ) -> Result<Frame> {
        let transform = self.wait_frame(cancel, storage.is_some())?;
        self.buffer.reader.read(
            transform,
            region,
            storage.unwrap_or_default(),
            cancel,
            self.unchanged,
        )
    }

    fn wait_frame(&mut self, cancel: &AtomicBool, reuse: bool) -> Result<Transform> {
        check(cancel)?;
        let previous = self.previous.filter(|_| reuse);
        if self.pending.is_none() {
            let model = &mut self.wire.model;
            model.ready = false;
            model.damaged = false;
            model.transform = None;
            let request = self.session.create_frame(&self.wire.queue.handle(), ());
            self.buffer
                .attach(&request, self.previous.is_none() || !reuse);
            request.capture();
            self.pending = Some(request);
        }
        // After the first successful capture the compositor is allowed
        // to defer the next reply indefinitely. Keep just one request in
        // flight. Never read a buffer before its ready event.
        let budget = if previous.is_some() {
            Duration::from_millis(33)
        } else {
            FIRST_FRAME
        };
        let ready = self
            .wire
            .wait(cancel, Instant::now() + budget, |m| m.ready)?;
        if !ready {
            let transform = previous.ok_or(LOST)?;
            self.unchanged = true;
            return Ok(transform);
        }
        if let Some(frame) = self.pending.take() {
            frame.destroy();
        }
        let transform = self.wire.model.transform.ok_or(UNSUPPORTED)?;
        if self.previous.is_some_and(|last| last != transform) {
            return Err(CHANGED);
        }
        self.previous = Some(transform);
        self.unchanged = previous.is_some() && !self.wire.model.damaged;
        Ok(transform)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(frame) = self.pending.take() {
            frame.destroy();
        }
        self.session.destroy();
        self.buffer.object.destroy();
        // Dropping the dedicated connection also releases the session
        // if this final nonblocking flush fails.
        let _ = self.wire.queue.flush();
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Model {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.sync_done = true;
    }
}

impl Dispatch<Session, ()> for Model {
    fn event(
        state: &mut Self,
        _: &Session,
        event: session::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use session::Event::*;
        match event {
            BufferSize { width, height } => state.batch.size = (width, height),
            ShmFormat {
                format: WEnum::Value(format),
            } => state.batch.advertise(format),
            Done => {
                let next = std::mem::take(&mut state.batch);
                if state.constraints.is_some_and(|old| old != next) {
                    state.error = Some(CHANGED);
                }
                state.constraints = Some(next);
            }
            Stopped => state.error = Some(MISSING),
            _ => (),
        }
    }
}

impl Dispatch<Image, ()> for Model {
    fn event(
        state: &mut Self,
        _: &Image,
        event: image::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use image::Event::*;
        match event {
            Transform {
                transform: WEnum::Value(value),
            } => state.transform = Some(value),
            Damage { width, height, .. } if width > 0 && height > 0 => state.damaged = true,
            #[cfg(test)]
            PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                // Static as well as changed frames use CLOCK_MONOTONIC,
                // never seconds since the Unix epoch.
                let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
                let now = glib::monotonic_time() as u64 / 1_000_000;
                assert!(seconds <= now && tv_nsec < 1_000_000_000);
            }
            Ready => state.ready = true,
            Failed { reason } => {
                state.error = Some(match reason {
                    WEnum::Value(image::FailureReason::Stopped) => MISSING,
                    WEnum::Value(image::FailureReason::BufferConstraints) => CHANGED,
                    _ => FAILED,
                })
            }
            _ => (),
        }
    }
}

delegate_noop!(Model: ignore WlShm);
delegate_noop!(Model: ignore WlShmPool);
delegate_noop!(Model: ignore WlBuffer);
delegate_noop!(Model: ignore Manager);
