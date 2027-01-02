//! A short-lived copy of Aster owns the preview and its deadline. A stopped
//! GTK loop cannot postpone rollback. Closing the page or losing the parent
//! closes a private socket. There is no listener, D-Bus method or path that
//! another application can use to keep a pending layout.
use super::{
    layout::{Choice, Layout, Scope},
    profiles::Setup,
    wire::{Commit, Result, Wire},
};
use glib::{ControlFlow, IOCondition, SourceId};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    cell::RefCell,
    env, fs, io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{
            fs::{FileTypeExt, MetadataExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

pub(super) const SECONDS: u64 = 15;
const CLOSED: &str = "The display preview closed.";
const INVALID: &str = "This session cannot configure displays.";
const CHANGED: &str = "Displays changed. Check the current arrangement before applying.";

#[derive(Serialize, Deserialize)]
pub(super) enum Trial {
    Draft(Vec<Choice>),
    Saved(Setup),
}

impl Trial {
    fn prepare(&self, scope: Scope, old: &Layout) -> Result<Vec<Choice>> {
        match self {
            Self::Draft(choices) => {
                old.validate(scope, choices)?;
                Ok(choices.clone())
            }
            Self::Saved(setup) if scope == Scope::Login => setup.resolve(old),
            Self::Saved(_) => Err(INVALID),
        }
    }

    // A dormant screen's policy is not known when a profile is submitted.
    // Never offer Keep on a partial profile, even if the modeset succeeded.
    fn accepts(&self, actual: &Layout) -> bool {
        match self {
            Self::Draft(_) => true,
            Self::Saved(setup) => setup.matches(actual),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    Preview(u32, Trial),
    Keep(u32),
    Revert,
    Refresh,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Update {
    pub layout: Layout,
    /// GLib monotonic time is shared between processes on this machine.
    /// The UI can show the actual time left after a slow monitor resync.
    pub confirm_by_us: Option<i64>,
    pub message: String,
}

impl Update {
    pub fn repeats(&self, layout: &Layout) -> bool {
        self.confirm_by_us.is_none()
            && self.message == CHANGED
            && self.layout.outputs == layout.outputs
    }
}

fn private(path: &Path) -> bool {
    path.is_absolute()
        && path.canonicalize().as_deref().ok() == Some(path)
        && fs::symlink_metadata(path).is_ok_and(|m| {
            // SAFETY: geteuid has no arguments and cannot fail.
            m.is_dir() && m.mode() & 0o077 == 0 && m.uid() == unsafe { libc::geteuid() }
        })
}

/// The plain Plasma preview always stops here. Use the exact socket under
/// the launcher's private runtime, never WAYLAND_SOCKET or an absolute path
/// supplied as WAYLAND_DISPLAY. The child repeats these checks on its side.
pub(super) fn endpoint(nested: bool) -> Option<(Scope, PathBuf)> {
    if !nested
        || env::var("ASTER_NESTED").as_deref() != Ok("1")
        || env::var_os("ASTER_TEST_MODE").is_some()
        || env::var_os("WAYLAND_SOCKET").is_some()
    {
        return None;
    }
    let name = env::var("WAYLAND_DISPLAY").ok()?;
    let suffix = name.strip_prefix("wayland-")?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    if !private(&runtime) {
        return None;
    }
    let path = runtime.join(name);
    let socket = fs::symlink_metadata(&path).ok()?;
    // SAFETY: geteuid has no arguments and cannot fail.
    if !socket.file_type().is_socket() || socket.uid() != unsafe { libc::geteuid() } {
        return None;
    }
    if crate::session::standalone() {
        return Some((Scope::Login, path));
    }
    let host = PathBuf::from(env::var_os("ASTER_HOST_RUNTIME_DIR")?);
    let token = runtime.file_name()?.to_str()?.strip_prefix("aster.")?;
    (env::var("COSMIC_BACKEND").as_deref() == Ok("winit")
        && env::var_os("ASTER_LOGIN_SESSION").is_none()
        && runtime.parent() == Some(&host)
        && private(&host)
        && token.len() == 8
        && token.bytes().all(|c| c.is_ascii_alphanumeric()))
    .then_some((Scope::Virtual, path))
}

fn peer(fd: RawFd) -> Option<libc::pid_t> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: Linux writes SO_PEERCRED only to this correctly sized ucred.
    let ok = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    // SAFETY: geteuid has no arguments and cannot fail.
    (ok == 0
        && len as usize == size_of::<libc::ucred>()
        && cred.uid == unsafe { libc::geteuid() }
        && cred.pid > 0)
        .then_some(cred.pid)
}

pub(super) fn open(scope: Scope, path: &Path) -> Result<Wire> {
    let socket = UnixStream::connect(path).map_err(|_| INVALID)?;
    attach(scope, socket)
}

pub(super) fn attach(scope: Scope, socket: UnixStream) -> Result<Wire> {
    let pid = peer(socket.as_raw_fd()).ok_or(INVALID)?;
    let executable = fs::read_link(format!("/proc/{pid}/exe")).map_err(|_| INVALID)?;
    if executable
        .file_name()
        .is_none_or(|name| name != "aster-comp")
        || (scope == Scope::Login
            && env::var("ASTER_COMPOSITOR_PID").as_deref() != Ok(&pid.to_string()))
    {
        return Err(INVALID);
    }
    let wire = Wire::open(socket)?;
    // A launch marker alone is insufficient. In winit we additionally
    // require a single active WINIT-0 connector for every preview.
    if scope == Scope::Virtual {
        wire.snapshot().ok_or(INVALID)?.editable(scope)?;
    }
    Ok(wire)
}

const LIMIT: usize = 128 * 1024;
struct Channel(OwnedFd);

impl Channel {
    fn pair() -> io::Result<(Self, OwnedFd)> {
        let mut fds = [-1; 2];
        // SOCK_SEQPACKET preserves message boundaries and signals peer
        // death. Both ends stay nonblocking so a stalled parent can't
        // delay the watchdog by filling the reply queue.
        // SAFETY: on success socketpair supplies two new owned descriptors.
        unsafe {
            if libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                0,
                fds.as_mut_ptr(),
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok((
                Self(OwnedFd::from_raw_fd(fds[0])),
                OwnedFd::from_raw_fd(fds[1]),
            ))
        }
    }

    fn send<T: Serialize>(&self, msg: &T) -> Result<()> {
        let bytes = serde_json::to_vec(msg).map_err(|_| CLOSED)?;
        if bytes.len() > LIMIT {
            return Err(CLOSED);
        }
        // SAFETY: bytes stays live for this one bounded, nonblocking send.
        let n = unsafe {
            libc::send(
                self.0.as_raw_fd(),
                bytes.as_ptr().cast(),
                bytes.len(),
                libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
            )
        };
        if n as usize == bytes.len() {
            Ok(())
        } else {
            Err(CLOSED)
        }
    }

    fn receive<T: DeserializeOwned>(&self) -> Result<T> {
        let mut buf = vec![0u8; LIMIT];
        // SAFETY: the mutable byte array is writable for exactly LIMIT.
        let n = unsafe {
            libc::recv(
                self.0.as_raw_fd(),
                buf.as_mut_ptr().cast(),
                LIMIT,
                libc::MSG_DONTWAIT | libc::MSG_TRUNC,
            )
        };
        if n <= 0 || n as usize > LIMIT {
            return Err(CLOSED);
        }
        serde_json::from_slice(&buf[..n as usize]).map_err(|_| CLOSED)
    }

    fn update(&self, layout: &Layout, confirm_by_us: Option<i64>, message: &str) -> Result<()> {
        self.send(&Update {
            layout: layout.clone(),
            confirm_by_us,
            message: message.into(),
        })
    }

    fn stop(&self) {
        // SAFETY: this descriptor is owned by self. Repeated shutdown is OK.
        unsafe {
            libc::shutdown(self.0.as_raw_fd(), libc::SHUT_RDWR);
        }
    }
}

fn keep(wire: &mut Wire, parent: &Channel, trial: &Layout) -> Result<bool> {
    let confirm_by_us = glib::monotonic_time() + SECONDS as i64 * 1_000_000;
    let deadline = Instant::now() + Duration::from_secs(SECONDS);
    parent.update(trial, Some(confirm_by_us), "")?;
    while Instant::now() < deadline {
        let ready = wire.wait(parent.0.as_raw_fd(), Some(deadline))?;
        // KMS can reannounce an identical layout after a mode switch (for
        // example on a connector property change). A new serial alone is
        // not a new layout. Compare every head, including its connection
        // identity, modes and current settings, without resetting the timer.
        let current = wire.snapshot();
        if current
            .as_ref()
            .is_some_and(|now| now.outputs != trial.outputs)
        {
            return Ok(false);
        }
        if ready {
            // The UI replies to the original prompt. Keep sends no modeset.
            // A rollback still uses the latest complete compositor serial.
            let request = parent.receive::<Request>()?;
            if matches!(request, Request::Keep(id) if id == trial.serial)
                && Instant::now() < deadline
            {
                return wire.keep(current.ok_or(CHANGED)?.serial);
            }
            return Ok(false);
        }
    }
    Ok(false)
}

fn apply_recovery(wire: &mut Wire, serial: u32, values: &[Choice]) -> Result<Layout> {
    match wire.apply(serial, values)? {
        Commit::Confirmed(layout) => Ok(layout),
        Commit::Late => wire.snapshot().ok_or(CHANGED),
    }
}

/// A timeout, malformed message, EOF, canceled UI or changed topology all
/// reach the same rollback path. Remap only still-live head objects and
/// retry one racing serial. Never turn off the final remaining display.
fn restore(wire: &mut Wire, scope: Scope, old: &Layout, trial: &Layout) -> Result<&'static str> {
    let until = Instant::now() + Duration::from_secs(2);
    for _ in 0..2 {
        while wire.snapshot().is_none() && Instant::now() < until {
            wire.wait(-1, Some(until))?;
        }
        let now = wire.snapshot().ok_or(CHANGED)?;
        if now.outputs == old.outputs {
            return Ok("Previous layout restored.");
        }
        now.editable(scope)?;
        let Some(values) = now.rollback(scope, old, trial) else {
            return Ok("Displays changed. The previous layout could not be restored safely.");
        };
        let first = now.recovery_choices(&values);
        if now.matches(&first) {
            break;
        }
        if let Ok(mut actual) = apply_recovery(wire, now.serial, &first) {
            // Only finish a deferred policy change against the exact
            // result of our own rollback, on the same physical heads.
            if first != values
                && actual.same_heads(&now)
                && actual.matches(&first)
                && !actual.matches(&values)
            {
                actual.editable(scope)?;
                if actual.recovery_choices(&values) != values {
                    if actual
                        .outputs
                        .iter()
                        .zip(&values)
                        .any(|(o, v)| !o.can_restore_picture(*v))
                    {
                        return Err("The previous display mode was restored. Picture settings are unavailable.");
                    }
                    return Err(
                        "The previous display mode was restored. Adaptive Sync is unavailable.",
                    );
                }
                actual = apply_recovery(wire, actual.serial, &values)?;
            }
            if actual.same_heads(&now) && actual.matches(&values) {
                return Ok("Previous settings restored on connected displays.");
            }
            break;
        }
    }
    Err("Could not restore all displays. Check the current layout.")
}

/// Only a timely, matching commit gets a Keep prompt. A late or changed
/// commit goes to rollback. Propagate rejection before considering a write,
/// since an identical layout could have been applied by another client.
pub(super) fn confirmation(
    old: &Layout,
    values: &[Choice],
    commit: Result<Commit>,
) -> Result<Option<Layout>> {
    match commit? {
        Commit::Confirmed(trial)
            if trial.same_heads(old)
                && trial.matches(values)
                // A modeset can change capability. Offer Keep only if the
                // previous policy is still available for rollback.
                && trial.outputs.iter().zip(&old.outputs).all(|(now, before)| {
                    now.can_restore_sync(before.current) && now.can_restore_picture(before.current)
                }) =>
        {
            Ok(Some(trial))
        }
        Commit::Confirmed(_) | Commit::Late => Ok(None),
    }
}

fn preview(
    wire: &mut Wire,
    parent: &Channel,
    scope: Scope,
    serial: u32,
    request: Trial,
) -> Result<&'static str> {
    let old = wire
        .snapshot()
        .filter(|l| l.serial == serial)
        .ok_or(CHANGED)?;
    let values = request.prepare(scope, &old)?;
    if old.matches(&values) {
        return Ok("");
    }
    if let Some(trial) = confirmation(&old, &values, wire.preview(serial, &values))? {
        let exact = request.accepts(&trial);
        if exact && keep(wire, parent, &trial).unwrap_or(false) {
            return Ok("Display settings kept.");
        }
        // A newly enabled connector reported its policy only after Apply.
        // Compare against that snapshot so a later policy edit wins.
        let restored = restore(wire, scope, &old, &trial)?;
        return Ok(
            if !exact
                && wire
                    .snapshot()
                    .is_some_and(|now| now.same_heads(&old) && now.matches(&old.choices()))
            {
                "The profile could not be applied in full. Previous layout restored."
            } else {
                restored
            },
        );
    }
    // A replacement monitor, a concurrent external edit or a reordered
    // list must never become the baseline for overwriting another user's
    // choice. Restore only values we sent to the same original heads.
    let mut expected = old.clone();
    for (output, value) in expected.outputs.iter_mut().zip(values) {
        output.current = value;
    }
    restore(wire, scope, &old, &expected)
}

fn serve(parent: &Channel, scope: Scope, mut wire: Wire) -> Result<()> {
    let mut last = None;
    let mut message = "";
    loop {
        if let Some(current) = wire.snapshot() {
            if last.as_ref() != Some(&current) {
                parent.update(&current, None, message)?;
                last = Some(current);
                message = CHANGED;
            }
        }
        if wire.wait(parent.0.as_raw_fd(), None)? {
            match parent.receive::<Request>()? {
                Request::Preview(serial, request) => {
                    message =
                        preview(&mut wire, parent, scope, serial, request).unwrap_or_else(|e| e);
                }
                Request::Refresh => message = "",
                Request::Keep(_) | Request::Revert => continue,
            }
            last = None;
        }
    }
}

pub(super) fn worker() -> glib::ExitCode {
    // No configuration is accepted as a command line or via an ordinary
    // pipe. The socketpair must have been created by this exact executable
    // as our live parent. A user launching --display-preview by hand exits.
    let Some(pid) = peer(0) else {
        return glib::ExitCode::FAILURE;
    };
    // SAFETY: getppid is an argument-free process query.
    if pid != unsafe { libc::getppid() } || !same_binary(pid) {
        return glib::ExitCode::FAILURE;
    }
    // Registry discovery requires blocking round trips. Bound only this
    // read-only startup in the separate process, so a stalled compositor
    // can't leave the settings page waiting or an orphaned helper behind.
    // The alarm must be disarmed before accepting the first request. No
    // watchdog may kill the process that owns a live rollback deadline.
    // SAFETY: this branch is the dedicated helper, never the GTK process.
    unsafe { libc::alarm(8) };
    let Some((scope, wire)) =
        endpoint(true).and_then(|(scope, path)| open(scope, &path).ok().map(|wire| (scope, wire)))
    else {
        return glib::ExitCode::FAILURE;
    };
    // SAFETY: zero cancels this process's outstanding startup alarm.
    unsafe { libc::alarm(0) };
    // SAFETY: in the helper, stdin is exclusively the inherited socket.
    let parent = Channel(unsafe { OwnedFd::from_raw_fd(0) });
    let _ = serve(&parent, scope, wire);
    glib::ExitCode::SUCCESS
}

fn same_binary(pid: libc::pid_t) -> bool {
    let Ok(owner) = fs::metadata(format!("/proc/{pid}/exe")) else {
        return false;
    };
    fs::metadata("/proc/self/exe")
        .is_ok_and(|file| file.dev() == owner.dev() && file.ino() == owner.ino())
}

thread_local! {
    static CHILDREN: RefCell<Vec<(Child,Weak<Channel>)>>=const{RefCell::new(Vec::new())};
}

fn reap() -> bool {
    CHILDREN.with(|list| {
        let mut children = list.borrow_mut();
        children.retain_mut(|(process, _)| matches!(process.try_wait(), Ok(None)));
        children
            .iter()
            .any(|(_, socket)| socket.strong_count() == 0)
    })
}

/// A graceful logout gives the helper time to complete a rollback before
/// the compositor exits. The kernel closes all sockets on an abrupt exit.
pub(super) fn shutdown() {
    CHILDREN.with(|list| {
        for (_, channel) in list.borrow().iter() {
            if let Some(channel) = channel.upgrade() {
                channel.stop();
            }
        }
    });
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        reap();
        if CHILDREN.with(|v| v.borrow().is_empty()) || Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

pub(super) struct Client {
    socket: Rc<Channel>,
    watch: Option<SourceId>,
}
impl Client {
    /// Exercise the real request framing without starting a display worker
    /// or contacting a compositor in synthetic Settings tests.
    #[cfg(test)]
    pub(super) fn fixture() -> (Self, impl Fn() -> Result<Request>) {
        let (socket, fd) = Channel::pair().unwrap();
        let peer = Channel(fd);
        (
            Self {
                socket: Rc::new(socket),
                watch: None,
            },
            move || peer.receive(),
        )
    }

    pub fn start(callback: impl Fn(Result<Update>) + 'static) -> Option<Self> {
        let (socket, child) = Channel::pair().ok()?;
        let mut command = Command::new("/proc/self/exe");
        #[cfg(not(test))]
        command.arg("--display-preview");
        #[cfg(test)]
        command.args([
            "--exact",
            "displays::guard::worker_entry",
            "--test-threads=1",
        ]);
        command.env_clear();
        for var in [
            "ASTER_NESTED",
            "ASTER_HOST_RUNTIME_DIR",
            "ASTER_LOGIN_SESSION",
            "COSMIC_BACKEND",
            "XDG_RUNTIME_DIR",
            "WAYLAND_DISPLAY",
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
        ] {
            if let Some(value) = env::var_os(var) {
                command.env(var, value);
            }
        }
        // In the login session the child independently revalidates both
        // sockets and the exact supervisor-owned compositor process.
        if crate::session::standalone() {
            command
                .env(
                    "DBUS_SESSION_BUS_ADDRESS",
                    env::var_os("DBUS_SESSION_BUS_ADDRESS")?,
                )
                .env("ASTER_COMPOSITOR_PID", env::var_os("ASTER_COMPOSITOR_PID")?);
        }
        #[cfg(test)]
        command.env("ASTER_PRIVATE_DISPLAY_WORKER", "1");
        let process = command
            .stdin(Stdio::from(child))
            .stdout(Stdio::null())
            .spawn()
            .ok()?;
        let socket = Rc::new(socket);
        CHILDREN.with(|children| {
            children
                .borrow_mut()
                .push((process, Rc::downgrade(&socket)))
        });
        let weak = Rc::downgrade(&socket);
        let watch = glib::source::unix_fd_add_local(
            socket.0.as_raw_fd(),
            IOCondition::IN | IOCondition::HUP | IOCondition::ERR,
            move |_, _| {
                let Some(socket) = weak.upgrade() else {
                    return ControlFlow::Break;
                };
                callback(socket.receive());
                ControlFlow::Continue
            },
        );
        Some(Self {
            socket,
            watch: Some(watch),
        })
    }

    pub fn send(&self, command: Request) -> Result<()> {
        self.socket.send(&command)
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        if let Some(source) = self.watch.take() {
            source.remove();
        }
        self.socket.stop();
        glib::timeout_add_local(Duration::from_millis(80), || {
            if reap() {
                ControlFlow::Continue
            } else {
                ControlFlow::Break
            }
        });
    }
}

/// Feed a synthetic selection through the real worker's preview, confirmation
/// and recovery paths. Used only with an anonymous Wayland transcript.
#[cfg(test)]
pub(super) fn confirm_fixture_profile(wire: &mut Wire, wanted: &Layout) -> &'static str {
    let (shell, fd) = Channel::pair().unwrap();
    let worker = Channel(fd);
    let setup = Setup::capture(wanted).unwrap();
    let serial = wire.snapshot().unwrap().serial;
    let request = || Trial::Saved(setup.clone());
    assert_eq!(
        preview(wire, &worker, Scope::Login, serial + 1, request()),
        Err(CHANGED)
    );
    assert_eq!(
        preview(wire, &worker, Scope::Virtual, serial, request()),
        Err(INVALID)
    );
    assert!(shell.receive::<Update>().is_err());
    shell.send(&Request::Keep(serial + 1)).unwrap();
    let result = preview(wire, &worker, Scope::Login, serial, request()).unwrap();
    let prompt = shell.receive::<Update>().unwrap();
    assert!(prompt.confirm_by_us.is_some());
    assert!(setup.matches(&prompt.layout));
    assert_eq!(prompt.layout.serial, serial + 1);
    result
}

#[test]
fn worker_entry() {
    // libtest owns main in private GTK tests. All production-side socket,
    // parent, credentials, compositor and layout checks still apply.
    if env::var("ASTER_PRIVATE_DISPLAY_WORKER").as_deref() == Ok("1") {
        std::process::exit(i32::from(worker()));
    }
}
