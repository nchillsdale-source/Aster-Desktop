//! The PulseAudio-compatible API (including pipewire-pulse) provides device
//! and playback controls. Prefer JSON and numeric targets over parsing
//! untrusted display names. Native WirePlumber can control the defaults
//! even when a Pulse server is absent. Neither provider captures any audio.
pub(super) mod mixer;
pub(crate) mod quick;

use super::model::{clean, Action, Card, Job, Result, Row, STALE, TIMEOUT};
use serde_json::Value;
use std::{
    io::{ErrorKind, Read},
    os::{
        fd::{AsFd, AsRawFd, FromRawFd, OwnedFd},
        unix::{
            fs::{FileTypeExt, MetadataExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Child, Command as Process, Stdio},
    time::{Duration, Instant},
};

const MISSING: &str = "No local audio control service. Check pactl and PulseAudio or PipeWire, or install wpctl for default levels.";
const FAILED: &str = "Audio service did not respond. Refresh to check your devices.";
const UNVERIFIED: &str =
    "Could not identify the default audio device. Refresh to check its connection.";
const MAX: usize = 512 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pulse,
    Wire,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Output,
    Mic,
}

#[derive(Clone, PartialEq)]
struct Node {
    kind: Kind,
    target: Target,
    name: String,
    label: String,
    level: u16,
    muted: bool,
    selected: bool,
}

#[derive(Clone, PartialEq)]
enum Target {
    // Some Pulse servers report a stable name and index even when the
    // physical jack changes. Include every available generation marker
    // when checking a pending action such as a microphone unmute.
    Pulse {
        id: u32,
        serial: Option<u64>,
        port: Option<String>,
    },
    // PipeWire reuses numeric IDs. The serial changes on recreation.
    Wire {
        id: u32,
        serial: u64,
    },
}

#[derive(Clone)]
enum Change {
    Default,
    Volume(u8),
    Mute(bool),
}

#[derive(Clone)]
pub(super) struct Command(Node, Change);
impl Command {
    pub fn set_level(&mut self, value: u8) {
        if let Change::Volume(percent) = &mut self.1 {
            *percent = value.min(100);
        }
    }
}

// Keep stderr private and drain stdout while the tool runs. Waiting for
// exit before reading would deadlock on a JSON device list larger than
// the kernel pipe, which is common for multi-channel sound cards.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn collect(job: &Job, mut proc: Running) -> Result<String> {
    let mut pipe = proc.0.stdout.take().ok_or(FAILED)?;
    let fd = pipe.as_raw_fd();
    // SAFETY: pipe remains open for this entire scope. Only this worker
    // reads this end of the descriptor. No pointers cross the FFI boundary.
    unsafe {
        let old = libc::fcntl(fd, libc::F_GETFL);
        if old < 0 || libc::fcntl(fd, libc::F_SETFL, old | libc::O_NONBLOCK) < 0 {
            return Err(FAILED);
        }
    }
    let deadline = Instant::now() + Duration::from_millis(1800);
    let mut bytes = Vec::new();
    let mut buf = [0; 8192];
    loop {
        job.remaining()?;
        if Instant::now() >= deadline {
            return Err(TIMEOUT);
        }
        match pipe.read(&mut buf) {
            Ok(0) => {
                if let Some(status) = proc.0.try_wait().map_err(|_| FAILED)? {
                    if !status.success() {
                        return Err(FAILED);
                    }
                    return String::from_utf8(bytes).map_err(|_| FAILED);
                }
                // EOF often precedes exit by only a few microseconds. Never
                // spin on the hung-up pipe or block on an unbounded wait.
                // SAFETY: this worker alone reaps the child. pidfd_open takes
                // two integers and returns a new owned fd on success.
                let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, proc.0.id(), 0u32) };
                if raw >= 0 {
                    // SAFETY: the successful syscall transferred ownership.
                    let exit = unsafe { OwnedFd::from_raw_fd(raw as _) };
                    job.wait_until(deadline, Some(exit.as_fd()))?;
                } else {
                    // Older kernels and restricted sessions may lack pidfds.
                    job.pause(10)?;
                }
            }
            Ok(n) if bytes.len() + n <= MAX => {
                bytes.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                job.wait_until(deadline, Some(pipe.as_fd()))?;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            _ => return Err(FAILED),
        }
    }
}

fn run(job: &Job, tool: Tool, args: &[&str]) -> Result<String> {
    job.remaining()?;
    #[cfg(test)]
    if cfg!(test) {
        return job
            .session
            .fixture
            .lock()
            .unwrap()
            .audio(tool == Tool::Pulse, args);
    }
    let child = command(tool)?.args(args).spawn().map_err(|_| MISSING)?;
    collect(job, Running(child))
}

// audio_runtime has already checked the private runtime directory. The
// Pulse endpoint has one extra component which must not redirect outside it.
fn local_socket(root: &Path, tool: Tool) -> bool {
    // SAFETY: geteuid has no arguments and only returns our effective UID.
    let uid = unsafe { libc::geteuid() };
    let socket = match tool {
        Tool::Pulse => {
            let dir = root.join("pulse");
            if !dir
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && m.uid() == uid && m.mode() & 0o022 == 0)
            {
                return false;
            }
            dir.join("native")
        }
        Tool::Wire => root.join("pipewire-0"),
    };
    socket
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket() && m.uid() == uid)
}

// The optional subscription and all one-shot audio requests use exactly
// the same private local socket, clean environment and absolute executable.
fn command(tool: Tool) -> Result<Process> {
    if cfg!(test) || std::env::var_os("ASTER_TEST_MODE").is_some() {
        return Err(MISSING);
    }
    let root = crate::tray::system::audio_runtime().ok_or(MISSING)?;
    let binary = match tool {
        Tool::Pulse => "/usr/bin/pactl",
        Tool::Wire => "/usr/bin/wpctl",
    };
    if !local_socket(&root, tool) {
        return Err(MISSING);
    }
    let mut child = Process::new(binary);
    child
        .current_dir("/")
        .env_clear()
        .env("LC_ALL", "C.UTF-8")
        .env("HOME", "/nonexistent")
        .env("XDG_RUNTIME_DIR", &root)
        .env("PIPEWIRE_RUNTIME_DIR", &root)
        .env("PIPEWIRE_REMOTE", "pipewire-0")
        .env(
            "PULSE_SERVER",
            format!("unix:{}", root.join("pulse/native").display()),
        )
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    let owner = std::process::id();
    // SAFETY: only Linux process calls before exec, with no allocations or
    // locks. An unexpected shell exit must not leave even a pending helper.
    unsafe {
        child.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0
                || libc::getppid() as u32 != owner
            {
                return Err(std::io::Error::from_raw_os_error(libc::ECHILD));
            }
            Ok(())
        });
    }
    Ok(child)
}

fn levels(info: &Value) -> Option<Vec<u16>> {
    let channels = info.get("volume")?.as_object()?;
    if channels.is_empty() || channels.len() > 64 {
        return None;
    }
    channels
        .values()
        .map(|channel| {
            channel
                .get("value_percent")?
                .as_str()?
                .strip_suffix('%')?
                .parse()
                .ok()
        })
        .collect()
}

fn pulse_node(kind: Kind, default: &str, info: &Value) -> Option<Node> {
    let name = info.get("name")?.as_str()?;
    if name.is_empty() || name.len() > 512 {
        return None;
    }
    // pactl's source JSON calls the corresponding sink "monitor_source".
    // Hide loopback monitors rather than offer them as microphones.
    if kind == Kind::Mic
        && (name.ends_with(".monitor")
            || info["monitor_source"]
                .as_str()
                .is_some_and(|s| !matches!(s, "" | "n/a"))
            || info["properties"]["device.class"].as_str() == Some("monitor"))
    {
        return None;
    }
    let channels = levels(info)?;
    let sum = channels.iter().copied().map(u32::from).sum::<u32>();
    let level = (sum / channels.len() as u32) as u16;
    let index = u32::try_from(info["index"].as_u64()?).ok()?;
    if index == u32::MAX {
        return None;
    }
    let serial = match &info["properties"]["object.serial"] {
        Value::Null => None,
        Value::String(value) => Some(value.parse().ok()?),
        value => Some(value.as_u64()?),
    };
    let port = match &info["active_port"] {
        Value::Null => None,
        Value::String(name) if name.len() <= 512 => Some(name.clone()),
        _ => return None,
    };
    let label = clean(info["description"].as_str().unwrap_or(""));
    Some(Node {
        kind,
        target: Target::Pulse {
            id: index,
            serial,
            port,
        },
        name: name.into(),
        selected: name == default,
        label: if label.is_empty() {
            format!("Audio Device {index}")
        } else {
            label
        },
        muted: info["mute"].as_bool()?,
        level,
    })
}

fn pulse(job: &Job, kind: Kind) -> Result<Vec<Node>> {
    let (devices, read) = match kind {
        Kind::Output => ("sinks", "get-default-sink"),
        Kind::Mic => ("sources", "get-default-source"),
    };
    let text = run(job, Tool::Pulse, &["--format=json", "list", devices])?;
    let data: Value = serde_json::from_str(&text).map_err(|_| FAILED)?;
    let list = data.as_array().ok_or(FAILED)?;
    let default = run(job, Tool::Pulse, &[read])?;
    let mut ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    if list.iter().any(|info| {
        info["index"].as_u64().is_some_and(|id| !ids.insert(id))
            || info["name"]
                .as_str()
                .is_some_and(|name| !names.insert(name))
    }) {
        // A numeric command must resolve to one endpoint exclusively.
        return Err(UNVERIFIED);
    }
    let mut nodes = list
        .iter()
        .take(64)
        .filter_map(|info| pulse_node(kind, default.trim(), info))
        .collect::<Vec<_>>();
    nodes.sort_by_key(|n| !n.selected);
    nodes.truncate(12);
    Ok(nodes)
}

/// Resolve the default once. Display properties are never command arguments.
/// A missing or ambiguous identity leaves the controls unavailable.
fn wire_identity(text: &str, kind: Kind) -> Option<(u32, u64, String)> {
    let mut lines = text.lines();
    let id = lines
        .next()?
        .trim()
        .strip_prefix("id ")?
        .strip_suffix(", type PipeWire:Interface:Node")?
        .parse::<u32>()
        .ok()?;
    if id == 0 || id == u32::MAX {
        return None;
    }
    let field = |key: &str| {
        let mut values = lines.clone().filter_map(|line| {
            let (property, value) = line
                .trim_start()
                .trim_start_matches('*')
                .trim_start()
                .split_once(" = ")?;
            (property == key).then_some(value)
        });
        let value = values.next()?.strip_prefix('"')?.strip_suffix('"')?;
        (values.next().is_none() && !value.is_empty() && value.len() <= 512).then_some(value)
    };
    match (kind, field("media.class")?) {
        (Kind::Output, "Audio/Sink" | "Audio/Sink/Virtual")
        | (Kind::Mic, "Audio/Source" | "Audio/Source/Virtual") => {}
        _ => return None,
    }
    Some((
        id,
        field("object.serial")?.parse().ok()?,
        field("node.name")?.into(),
    ))
}

fn wire(job: &Job, kind: Kind) -> Result<Node> {
    let (alias, label) = match kind {
        Kind::Output => ("@DEFAULT_AUDIO_SINK@", "Default Output"),
        Kind::Mic => ("@DEFAULT_AUDIO_SOURCE@", "Default Input"),
    };
    let info = run(job, Tool::Wire, &["inspect", alias])?;
    let (id, serial, name) = wire_identity(&info, kind).ok_or(UNVERIFIED)?;
    let text = run(job, Tool::Wire, &["get-volume", &id.to_string()])?;
    let (level, muted) = wire_levels(&text)?;
    Ok(Node {
        kind,
        target: Target::Wire { id, serial },
        name,
        selected: true,
        muted,
        label: label.into(),
        level,
    })
}

fn wire_levels(text: &str) -> Result<(u16, bool)> {
    let mut fields = text.split_whitespace();
    if fields.next() != Some("Volume:") {
        return Err(FAILED);
    }
    let value: f64 = fields.next().and_then(|s| s.parse().ok()).ok_or(FAILED)?;
    if !(0.0..=100.).contains(&value) {
        return Err(FAILED);
    }
    let muted = match fields.next() {
        Some("[MUTED]") => true,
        None => false,
        _ => return Err(FAILED),
    };
    if fields.next().is_some() {
        return Err(FAILED);
    }
    Ok(((value * 100.).round() as u16, muted))
}

pub(super) fn cards(job: &Job) -> Vec<Card> {
    [Kind::Output, Kind::Mic]
        .into_iter()
        .map(|kind| endpoints(job, kind))
        .collect()
}

fn endpoints(job: &Job, kind: Kind) -> Card {
    let mut card = match kind {
        Kind::Output => Card::new("Output", "aster-speaker"),
        Kind::Mic => Card::new("Microphone", "aster-microphone"),
    };
    let nodes = match pulse(job, kind) {
        Ok(list) if !list.is_empty() => list,
        pulse => match wire(job, kind) {
            Ok(default) => {
                card.note = Some("WirePlumber controls the current default only. Selecting other devices requires pactl with JSON support.");
                vec![default]
            }
            Err(UNVERIFIED) => return card.explain(UNVERIFIED),
            Err(_) if pulse.is_ok() => return card.explain("No matching device is available."),
            Err(_) => return card.explain(MISSING),
        },
    };
    for node in nodes {
        let status = if node.selected {
            "Default"
        } else {
            "Available"
        };
        let status = job.label(status);
        let muted = if node.muted {
            job.label(" · Muted")
        } else {
            ""
        };
        let act = |change| Action::Audio(Command(node.clone(), change));
        let label = match node.target {
            Target::Wire { .. } => job.label(match kind {
                Kind::Mic => "Default Input",
                Kind::Output => "Default Output",
            }),
            Target::Pulse { .. } => &node.label,
        };
        let mut row =
            Row::new(label, format!("{status} · {}%{muted}", node.level)).active(node.selected);
        if node.selected {
            let warn = if node.kind == Kind::Mic && node.muted {
                card.icon = "aster-microphone-muted";
                Some("Unmute the default input? Apps with microphone access could hear you.")
            } else {
                if node.muted {
                    card.icon = "aster-speaker-muted";
                }
                None
            };
            row = row
                .button(
                    if node.muted { "Unmute" } else { "Mute" },
                    act(Change::Mute(!node.muted)),
                    warn,
                )
                .slider(
                    node.level,
                    0,
                    act(Change::Volume(node.level.min(100) as u8)),
                );
        } else {
            let confirm = if node.kind == Kind::Mic {
                "Use this microphone as the desktop default? Apps with microphone access can use it."
            } else {
                "Use this output as the desktop default? Existing streams may stay on their current output."
            };
            row = row.button("Use", act(Change::Default), Some(confirm));
        }
        card.rows.push(row);
    }
    card
}

pub(super) fn apply(job: &Job, Command(node, change): Command) -> Result<&'static str> {
    // Recheck identity, current default, volume and mute. Never pass a
    // dynamic default alias to a write, even on the WirePlumber fallback.
    let unchanged = match node.target {
        Target::Pulse { .. } => pulse(job, node.kind)?.contains(&node),
        Target::Wire { .. } => wire(job, node.kind)? == node,
    };
    if !unchanged {
        return Err(STALE);
    }
    write(job, &node, change)?;
    Ok("Sound change requested. Check the reported defaults below.")
}

fn write(job: &Job, node: &Node, change: Change) -> Result<()> {
    let (tool, target, select, set, mute) = match node.target {
        Target::Pulse { id, .. } => {
            let verbs = match node.kind {
                Kind::Output => ("set-default-sink", "set-sink-volume", "set-sink-mute"),
                Kind::Mic => ("set-default-source", "set-source-volume", "set-source-mute"),
            };
            (Tool::Pulse, id.to_string(), verbs.0, verbs.1, verbs.2)
        }
        Target::Wire { id, .. } => (Tool::Wire, id.to_string(), "", "set-volume", "set-mute"),
    };
    // A mutation is never retried through a different provider.
    match change {
        Change::Default if !node.selected && tool == Tool::Pulse => {
            run(job, tool, &[select, &target])?
        }
        Change::Volume(level) if node.selected && level <= 100 => {
            run(job, tool, &[set, &target, &format!("{level}%")])?
        }
        Change::Mute(on) if node.selected => {
            run(job, tool, &[mute, &target, if on { "1" } else { "0" }])?
        }
        _ => return Err(STALE),
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_helpers_require_owned_sockets_in_the_checked_runtime() {
        use std::{
            fs,
            os::unix::{
                fs::{symlink, PermissionsExt},
                net::UnixListener,
            },
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let pulse = root.join("pulse");
        fs::create_dir(&pulse).unwrap();
        fs::set_permissions(&pulse, fs::Permissions::from_mode(0o700)).unwrap();
        let _pulse = UnixListener::bind(pulse.join("native")).unwrap();
        let _wire = UnixListener::bind(root.join("pipewire-0")).unwrap();
        assert!(local_socket(root, Tool::Pulse) && local_socket(root, Tool::Wire));
        fs::set_permissions(&pulse, fs::Permissions::from_mode(0o770)).unwrap();
        assert!(!local_socket(root, Tool::Pulse));
        fs::set_permissions(&pulse, fs::Permissions::from_mode(0o700)).unwrap();
        fs::rename(&pulse, root.join("other")).unwrap();
        symlink("other", &pulse).unwrap();
        assert!(!local_socket(root, Tool::Pulse));
        fs::remove_file(root.join("pipewire-0")).unwrap();
        symlink("other/native", root.join("pipewire-0")).unwrap();
        assert!(!local_socket(root, Tool::Wire));
    }

    #[test]
    fn unmute_requires_the_reviewed_microphone_port_and_serial() {
        let job = Job::new(gio::Cancellable::new(), Default::default());
        let mic = serde_json::json!({
            "index": 12, "name":"mic", "mute": true, "active_port":"headset",
            "properties": {"object.serial":"520"},
            "volume":{"mono":{"value_percent":"35%"}}
        });
        let action = Command(
            pulse_node(Kind::Mic, "mic", &mic).unwrap(),
            Change::Mute(false),
        );
        for (key, value) in [
            ("/active_port", "built-in"),
            ("/properties/object.serial", "521"),
            ("/properties/object.serial", "unknown"),
        ] {
            let mut new = mic.clone();
            *new.pointer_mut(key).unwrap() = value.into();
            job.session.fixture.lock().unwrap().sources = Some(vec![new]);
            assert_eq!(apply(&job, action.clone()), Err(STALE));
        }
        job.session.fixture.lock().unwrap().sources = Some(vec![mic.clone(), mic.clone()]);
        assert_eq!(apply(&job, action.clone()), Err(UNVERIFIED));
        assert!(job.session.fixture.lock().unwrap().writes.is_empty());
        job.session.fixture.lock().unwrap().sources = Some(vec![mic]);
        assert!(apply(&job, action).is_ok());
        assert_eq!(
            job.session.fixture.lock().unwrap().writes,
            ["set-source-mute"]
        );
    }

    #[test]
    fn stalled_helpers_stop_on_cancellation_or_job_deadline() {
        use gio::prelude::CancellableExt;
        for cancelled in [false, true] {
            let cancel = gio::Cancellable::new();
            let mut job = Job::new(cancel.clone(), Default::default());
            let mut child = Process::new("/usr/bin/cat")
                .env_clear()
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            // Keep cat waiting for input through the entire read. Cancellation
            // and timeout must both reap it without help from pipe closure.
            let _writer = child.stdin.take().unwrap();
            if cancelled {
                let signal = std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(20));
                    cancel.cancel();
                });
                assert_eq!(collect(&job, Running(child)), Err(TIMEOUT));
                signal.join().unwrap();
            } else {
                job.deadline = Instant::now() + Duration::from_millis(20);
                assert_eq!(collect(&job, Running(child)), Err(TIMEOUT));
            }
        }
    }

    #[test]
    fn output_larger_than_a_pipe_is_drained_but_the_cap_is_enforced() {
        // Fixed zero bytes exercise the actual reader. Never call a sound
        // service, expand a shell command or inherit the user's environment.
        let job = Job::new(gio::Cancellable::new(), Default::default());
        let emit = |count: usize| {
            let child = Process::new("/usr/bin/head")
                .env_clear()
                .args(["-c", &count.to_string(), "/dev/zero"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            collect(&job, Running(child))
        };
        assert_eq!(emit(128 * 1024).unwrap().len(), 128 * 1024);
        assert_eq!(emit(MAX + 1), Err(FAILED));
    }

    #[test]
    fn wire_levels_reject_ambiguous_values() {
        assert_eq!(wire_levels("Volume: 0.23 [MUTED]\n"), Ok((23, true)));
        assert_eq!(wire_levels("Volume: 0.87"), Ok((87, false)));
        for invalid in [
            "Volume: NaN",
            "Volume: 0.4 [unknown]",
            "Volume: 0.4 [MUTED] extra",
        ] {
            assert!(wire_levels(invalid).is_err());
        }
    }

    #[test]
    fn wire_targets_require_one_complete_matching_identity() {
        let info = "id 28, type PipeWire:Interface:Node\n  * media.class = \"Audio/Source\"\n    node.name = \"desk microphone\"\n  * object.serial = \"815\"";
        assert_eq!(
            wire_identity(info, Kind::Mic),
            Some((28, 815, "desk microphone".into()))
        );
        assert!(wire_identity(info, Kind::Output).is_none());
        for bad in [
            info.replace("815", "unknown"),
            info.replace("object.serial", "unrelated"),
            info.replace("id 28", "id 0"),
            format!("{info}\n  * node.name = \"second\""),
        ] {
            assert!(wire_identity(&bad, Kind::Mic).is_none());
        }
    }

    #[test]
    fn malformed_levels_and_output_monitors_cannot_become_mics() {
        let mut device = serde_json::json!({
            "index": 11, "name":"input", "mute":false, "description":"Left and right",
            "volume":{"right":{"value_percent":"40%"},"left":{"value_percent":"60%"}}
        });
        let read = |data: &Value| pulse_node(Kind::Mic, "input", data);
        assert_eq!(read(&device).unwrap().level, 50);
        device["monitor_source"] = "output".into();
        assert!(read(&device).is_none());
        device["monitor_source"] = Value::Null;
        device["volume"]["left"]["value_percent"] = "huge%".into();
        assert!(read(&device).is_none());
    }
}
