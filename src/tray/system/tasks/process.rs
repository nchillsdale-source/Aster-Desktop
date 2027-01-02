//! A short, user-requested sample of the current account's process leaders.
//! No command lines or environment variables. Name groups in the overview
//! are never targets. A review holds exactly one kernel process handle.
use super::super::readings::displayable;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LIMIT: usize = 4096;
const CHANGED: &str = "Task closed or changed. Refresh and try again.";
const DENIED: &str = "Permission denied. No request was sent.";
const PROTECTED: &str = "Aster protects this session task.";
const UNVERIFIED: &str = "Couldn’t verify this task. No request was sent.";

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::tray::system) struct Identity {
    pub pid: i32,
    pub name: String,
    start: u64,
    inode: u64,
}

pub(super) struct Task {
    pub id: Identity,
    pub bytes: u64,
    pub cpu: Option<u32>,
    pub protected: bool,
}

impl Task {
    pub fn matches(&self, term: &str) -> bool {
        term.is_empty()
            || self.id.name.to_lowercase().contains(term)
            || self.id.pid.to_string().contains(term)
    }
}

#[derive(Default)]
pub(super) struct Snapshot {
    pub tasks: Vec<Task>,
    pub limited: bool,
    pub read_only: bool,
}

impl Snapshot {
    // A restricted /proc can expose the user's own tasks while hiding
    // a root-owned session ancestor. Preserve the list, never guess which
    // targets are safe. verify() checks the chain again before any signal.
    fn protect_session(&mut self, session: Option<HashSet<i32>>) {
        self.read_only = session.is_none();
        for task in &mut self.tasks {
            task.protected |= session
                .as_ref()
                .is_none_or(|ids| ids.contains(&task.id.pid));
        }
    }
}

struct Stat {
    name: String,
    parent: i32,
    start: u64,
    ticks: u64,
    resident: u64,
}

fn read(path: &Path) -> Option<String> {
    let mut data = String::new();
    File::open(path)
        .ok()?
        .take(8192)
        .read_to_string(&mut data)
        .ok()?;
    Some(data)
}

// Field 2 can include spaces and parentheses. Parse the numeric fields
// relative to the last closing parenthesis. Never display control text.
fn stat(line: &str, pid: i32) -> Option<Stat> {
    let (number, rest) = line.split_once(" (")?;
    let (name, fields) = rest.rsplit_once(") ")?;
    if number.parse::<i32>().ok()? != pid || !displayable(name) {
        return None;
    }
    let mut fields = fields.split_ascii_whitespace();
    if matches!(fields.next()?, "Z" | "X" | "x") {
        return None;
    }
    let parent = fields.next()?.parse().ok()?; // field 4
    let user = fields.nth(9)?.parse::<u64>().ok()?; // field 14
    let system = fields.next()?.parse().ok()?;
    let start = fields.nth(6)?.parse().ok()?; // field 22
    let resident = fields.nth(1)?.parse().ok()?; // field 24, in pages
    Some(Stat {
        name: name.to_owned(),
        parent,
        start,
        ticks: user.checked_add(system)?,
        resident,
    })
}

fn same_user(status: &str, uid: u32) -> bool {
    // Require real, effective, saved and filesystem UIDs to agree. In
    // particular, a setuid helper is not ours to manage.
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .is_some_and(|line| {
            line.split_ascii_whitespace()
                .map(|s| s.parse::<u32>().ok())
                .eq([Some(uid); 4])
        })
}

fn process(pid: i32) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}"))
}

fn sample(pid: i32, uid: u32) -> Option<(Identity, Stat)> {
    sample_at(&process(pid), pid, uid)
}

fn sample_at(path: &Path, pid: i32, uid: u32) -> Option<(Identity, Stat)> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() || meta.uid() != uid || !same_user(&read(&path.join("status"))?, uid) {
        return None;
    }
    let mut data = stat(&read(&path.join("stat"))?, pid)?;
    let id = Identity {
        pid,
        name: std::mem::take(&mut data.name),
        start: data.start,
        inode: meta.ino(),
    };
    Some((id, data))
}

/// Startup Insights uses the same ownership, zombie, text and process
/// identity checks as Tasks. No pidfd or task-control privileges here.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ProcessInfo {
    pub name: String,
    pub parent: i32,
    pub started: u64,
    pub inode: u64,
}

pub(crate) fn process_info(directory: &Path, pid: i32, uid: u32) -> Option<ProcessInfo> {
    let (id, data) = sample_at(directory, pid, uid)?;
    Some(ProcessInfo {
        name: id.name,
        parent: data.parent,
        started: id.start,
        inode: id.inode,
    })
}

// The shell, its supervisor and all ancestors, and the compositor (a
// sibling process, not a parent) must survive. Fail closed on a broken chain.
fn session_pids() -> Option<HashSet<i32>> {
    let mut ids = HashSet::new();
    let mut pid = std::process::id() as i32;
    while pid > 1 {
        if !ids.insert(pid) || ids.len() > 64 {
            return None;
        }
        pid = stat(&read(&process(pid).join("stat"))?, pid)?.parent;
    }
    if let Ok(value) = std::env::var("ASTER_COMPOSITOR_PID") {
        ids.insert(value.parse().ok()?);
    }
    Some(ids)
}

fn essential(name: &str) -> bool {
    // comm is often truncated to 15 bytes. Also check the executable
    // basename when the user requests an action.
    matches!(
        name,
        "aster-desktop"
            | "aster-comp"
            | "start-aster"
            | "systemd"
            | "(sd-pam)"
            | "aster-swaylock"
            | "session-lock"
            | "session-idle"
            | "xfce-polkit"
            | "swaylock"
            | "swayidle"
            | "Xwayland"
            | "pipewire"
            | "pipewire-pulse"
            | "wireplumber"
            | "gnome-shell"
            | "kwin_wayland"
            | "plasmashell"
            | "gpg-agent"
            | "ssh-agent"
            | "sddm-helper"
    ) || [
        "dbus-",
        "xdg-desktop-por",
        "xdg-document-po",
        "polkit-",
        "at-spi-",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

fn cpu(start: u64, now: u64, hz: i64, elapsed: Duration) -> Option<u32> {
    if hz <= 0 || elapsed.is_zero() {
        return None;
    }
    let ticks = now.checked_sub(start)?;
    Some((ticks as f64 * 100.0 / (hz as f64 * elapsed.as_secs_f64())).round() as u32)
}

/// A single bounded pass shared by Tasks and the performance recorder.
/// A counter is valid only for this user and this exact process instance.
pub(in crate::tray::system) struct Counters {
    uid: u32,
    page: u64,
    hz: i64,
    pub limited: bool,
    rows: HashMap<Identity, Counter>,
}

struct Counter {
    at: Instant,
    ticks: u64,
    bytes: u64,
}

impl Counters {
    pub fn read() -> Result<Self, &'static str> {
        if cfg!(test) || std::env::var_os("ASTER_TEST_MODE").is_some() {
            return Err("User tasks are unavailable.");
        }
        // SAFETY: These calls only query the current user and system constants.
        let (uid, page, hz) = unsafe {
            (
                libc::geteuid(),
                libc::sysconf(libc::_SC_PAGESIZE),
                libc::sysconf(libc::_SC_CLK_TCK),
            )
        };
        if page <= 0 || uid == 0 {
            return Err("User tasks are unavailable.");
        }
        let mut limited = false;
        let mut rows = HashMap::new();
        let entries = fs::read_dir("/proc").map_err(|_| "Can’t read the process list.")?;
        for (n, pid) in entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
            .filter(|pid| *pid > 1)
            .enumerate()
        {
            if n >= LIMIT {
                limited = true;
                break;
            }
            if let Some((id, data)) = sample(pid, uid) {
                rows.insert(
                    id,
                    Counter {
                        at: Instant::now(),
                        ticks: data.ticks,
                        bytes: data.resident.saturating_mul(page as u64),
                    },
                );
            }
        }
        Ok(Self {
            uid,
            page: page as u64,
            hz,
            limited,
            rows,
        })
    }

    /// Resident memory is instantaneous. CPU needs two matching snapshots.
    pub fn usage<'a>(
        &'a self,
        last: Option<&'a Self>,
    ) -> impl Iterator<Item = (&'a Identity, Option<u32>, u64)> + 'a {
        self.rows.iter().map(move |(id, current)| {
            let load = last.and_then(|prev| prev.rows.get(id)).and_then(|prior| {
                cpu(
                    prior.ticks,
                    current.ticks,
                    self.hz,
                    current.at.saturating_duration_since(prior.at),
                )
            });
            (id, load, current.bytes)
        })
    }
}

/// Read on a GIO worker only when opened or refreshed. All tests get
/// inert fixtures, even if invoked from an actual login.
pub(super) fn snapshot() -> Result<Snapshot, &'static str> {
    if cfg!(test) || std::env::var_os("ASTER_TEST_MODE").is_some() {
        return Ok(fixture());
    }
    let began = Instant::now();
    let first = Counters::read()?;
    let mut list = Snapshot {
        limited: first.limited,
        ..Snapshot::default()
    };
    if let Some(remaining) = Duration::from_millis(200).checked_sub(began.elapsed()) {
        std::thread::sleep(remaining);
    }
    for (id, Counter { ticks, at, .. }) in first.rows {
        let Some((current, data)) = sample(id.pid, first.uid) else {
            continue;
        };
        if id != current {
            continue;
        }
        list.tasks.push(Task {
            protected: essential(&id.name),
            id,
            bytes: data.resident.saturating_mul(first.page),
            cpu: cpu(ticks, data.ticks, first.hz, at.elapsed()),
        });
    }
    list.protect_session(session_pids());
    Ok(list)
}

fn fixture() -> Snapshot {
    let tasks = [
        "Editor",
        "Browser",
        "aster-comp",
        "Terminal",
        "Editor",
        "Audio",
        "Files",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| Task {
        id: Identity {
            pid: 800 + i as i32,
            name: name.into(),
            inode: 0,
            start: 0,
        },
        bytes: (i as u64 + 1) * 19 * 1024 * 1024,
        cpu: Some(i as u32 * 4),
        protected: essential(name),
    })
    .collect();
    Snapshot {
        tasks,
        limited: false,
        read_only: false,
    }
}

pub(super) fn allowed() -> bool {
    !cfg!(test) && std::env::var_os("ASTER_TEST_MODE").is_none() && crate::session::standalone()
}

fn failure(error: io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(libc::ESRCH | libc::ENOENT) => CHANGED,
        Some(libc::EPERM | libc::EACCES) => DENIED,
        Some(libc::ENOSYS) => "This kernel doesn’t support safe task control.",
        _ => "Couldn’t request an end to this task.",
    }
}

pub(super) struct Review {
    pub id: Identity,
    fd: OwnedFd,
    image: (u64, u64),
}

fn verify(id: &Identity) -> Result<(u64, u64), &'static str> {
    // SAFETY: UID queries do not take pointers or change credentials.
    let (uid, real) = unsafe { (libc::geteuid(), libc::getuid()) };
    if uid == 0
        || uid != real
        || id.pid <= 1
        || essential(&id.name)
        || session_pids().ok_or(UNVERIFIED)?.contains(&id.pid)
    {
        return Err(PROTECTED);
    }
    if sample(id.pid, uid).is_none_or(|(current, _)| current != *id) {
        return Err(CHANGED);
    }
    // An exec can change the program without changing its PID or start
    // time. Only inspect this link for the explicitly selected user task.
    let exe = process(id.pid).join("exe");
    let link = fs::read_link(&exe).map_err(failure)?;
    let program = link
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(UNVERIFIED)?;
    if essential(program.trim_end_matches(" (deleted)")) {
        return Err(PROTECTED);
    }
    let image = exe.metadata().map_err(failure)?;
    Ok((image.dev(), image.ino()))
}

impl Review {
    pub fn prepare(id: Identity) -> Result<Self, &'static str> {
        if !allowed() {
            return Err(DENIED);
        }
        Self::pin(id)
    }

    fn pin(id: Identity) -> Result<Self, &'static str> {
        if id.pid <= 1 {
            return Err(PROTECTED);
        }
        // SAFETY: pidfd_open takes two integer arguments. The successful
        // result is a new close-on-exec file descriptor owned by this review.
        let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, id.pid, 0u32) };
        if raw < 0 {
            return Err(failure(io::Error::last_os_error()));
        }
        // SAFETY: The successful descriptor is transferred exactly once.
        let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
        let image = verify(&id)?;
        Ok(Self { id, fd, image })
    }

    pub fn end(self) -> Result<&'static str, &'static str> {
        if !allowed() {
            return Err(DENIED);
        }
        self.request()
    }

    fn request(self) -> Result<&'static str, &'static str> {
        if verify(&self.id)? != self.image {
            return Err(CHANGED);
        }
        // SAFETY: The live pidfd refers to one process only, even after
        // numeric PID reuse. Null siginfo and zero flags use the standard
        // SIGTERM semantics. Never fall back to kill(pid) or signal a group.
        let sent = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.fd.as_raw_fd(),
                libc::SIGTERM,
                std::ptr::null::<libc::siginfo_t>(),
                0u32,
            )
        };
        if sent < 0 {
            return Err(failure(io::Error::last_os_error()));
        }
        // The application can ignore or delay termination. Report an exit
        // only when the kernel confirms it, off the GTK thread.
        let mut event = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: Exactly one initialized pollfd is valid for this call.
        let ready = unsafe { libc::poll(&mut event, 1, 350) };
        if ready > 0 && event.revents & libc::POLLIN != 0 {
            Ok("Task ended.")
        } else {
            Ok("End requested. Refresh to check.")
        }
    }
}

#[cfg(test)]
#[test]
fn unavailable_ancestors_keep_the_list_but_disable_all_actions() {
    let mut data = fixture();
    let count = data.tasks.len();
    assert!(count > 0);
    data.protect_session(Some(HashSet::from([800])));
    assert!(!data.read_only);
    assert!(data.tasks[0].protected && !data.tasks[1].protected);
    data.protect_session(None);
    assert!(data.read_only);
    assert_eq!(data.tasks.len(), count);
    assert!(data.tasks.iter().all(|task| task.protected));
}

#[cfg(test)]
mod tests;
