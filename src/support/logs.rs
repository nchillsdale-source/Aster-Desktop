//! Read only the narrow journal slice the user chose. The current boot,
//! account, time range, priority and process are independent filters. Both
//! the reader and the parser enforce the scope. Nothing uses a shell.

use super::scrub;
use serde::Deserialize;
use std::{
    io::{self, Read},
    os::fd::AsRawFd,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RECORDS: usize = 12;
const OUTPUT_LIMIT: usize = 128 * 1024;
const READ_LIMIT: Duration = Duration::from_millis(1800);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Source {
    Application(String),
    Compositor,
}

/// Linux comm names are at most fifteen bytes. Refuse longer names rather
/// than selecting another application that happens to share a prefix.
pub(super) fn app(name: &str) -> Option<Source> {
    let name = name.trim();
    ((1..=15).contains(&name.len())
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c)))
    .then(|| Source::Application(name.to_owned()))
}

pub(super) const RANGES: [u8; 3] = [5, 15, 30];
pub(super) fn range(value: u8) -> u8 {
    if RANGES.contains(&value) {
        value
    } else {
        15
    }
}

impl Source {
    fn args(&self, uid: &str, minutes: u8) -> Vec<String> {
        let mut arguments = vec![
            "--no-pager".into(),
            "--quiet".into(),
            "--boot=0".into(),
            format!("--since=-{}min", range(minutes)),
            format!("--lines={RECORDS}"),
            "--output=json".into(),
            "--output-fields=MESSAGE,PRIORITY,_COMM,_UID,SYSLOG_IDENTIFIER".into(),
            match self {
                Self::Application(_) => "--priority=warning".into(),
                Self::Compositor => "--priority=info".into(),
            },
            format!("_UID={uid}"),
        ];
        match self {
            Self::Application(process) => {
                arguments.push(format!("_COMM={process}"));
            }
            Self::Compositor => {
                // The greeter can divert stderr. Include bounded Aster
                // login warnings from the independent session supervisor.
                arguments.extend([
                    "_COMM=aster-comp".into(),
                    "+".into(),
                    format!("_UID={uid}"),
                    "SYSLOG_IDENTIFIER=aster-session".into(),
                ]);
            }
        }
        arguments
    }

    pub(super) fn read(&self, minutes: u8, cancel: &AtomicBool) -> Option<String> {
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: getuid reads the caller's real UID and takes no pointers.
        let uid = unsafe { libc::getuid() }.to_string();
        let bytes = output(
            Command::new("/usr/bin/journalctl")
                .env_clear()
                .env("LC_ALL", "C")
                .current_dir("/")
                .args(self.args(&uid, minutes)),
            cancel,
        )?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        self.parse(&bytes, &uid, now, minutes)
    }

    fn parse(&self, data: &[u8], uid: &str, now: u64, minutes: u8) -> Option<String> {
        if data.len() > OUTPUT_LIMIT {
            return None;
        }
        let mut rows = Vec::new();
        for raw in std::str::from_utf8(data).ok()?.lines().take(RECORDS) {
            // A missing or binary field may be null or an array. It is
            // never useful to print the raw JSON or log decoding errors.
            let Ok(row) = serde_json::from_str::<Entry>(raw) else {
                continue;
            };
            let Some(priority) = row.priority.parse::<u8>().ok() else {
                continue;
            };
            let Some(time) = row.time.parse::<u64>().ok().map(|t| t / 1_000_000) else {
                continue;
            };
            let Some(age) = now.checked_sub(time) else {
                continue;
            };
            if row.uid != uid || age > u64::from(range(minutes)) * 60 {
                continue;
            }
            let source_matches = match self {
                Self::Application(name) => priority <= 4 && row.comm.as_ref() == Some(name),
                Self::Compositor => {
                    priority <= 6
                        && (row.comm.as_deref() == Some("aster-comp")
                            || row.tag.as_deref() == Some("aster-session"))
                }
            };
            if !source_matches || row.message.trim().is_empty() {
                continue;
            }
            let message = row.message.replace(['\r', '\n', '\t'], " ");
            rows.push(format!("−{age} s · P{priority}  {message}"));
        }
        // Mask before clipping. A key name, account or path at the end
        // of a very long message can invalidate the whole line.
        let masked = scrub::mask(&rows.join("\n"), "[…]");
        Some(
            masked
                .lines()
                .map(|row| {
                    if row.len() <= 320 {
                        row.to_owned()
                    } else {
                        format!("{}…", &row[..row.floor_char_boundary(317)])
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "_UID")]
    uid: String,
    #[serde(rename = "_COMM")]
    comm: Option<String>,
    #[serde(rename = "SYSLOG_IDENTIFIER")]
    tag: Option<String>,
    #[serde(rename = "PRIORITY")]
    priority: String,
    #[serde(rename = "__REALTIME_TIMESTAMP")]
    time: String,
    #[serde(rename = "MESSAGE")]
    message: String,
}

/// A fixed timeout also applies to a child that closes stdout but never
/// exits. Poll in small increments so revocation stops a stalled reader.
fn output(command: &mut Command, cancel: &AtomicBool) -> Option<Vec<u8>> {
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + READ_LIMIT;
    let result = (|| {
        let mut stream = child.stdout.take()?;
        let mut captured = Vec::new();
        let mut block = [0; 4096];
        let mut eof = false;
        let mut status = None;
        loop {
            if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
                return None;
            }
            if status.is_none() {
                status = child.try_wait().ok()?;
            }
            if eof {
                if let Some(status) = status {
                    return status.success().then_some(captured);
                }
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }
            let mut fd = libc::pollfd {
                fd: stream.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: stream owns the only read handle and fd is writable
            // for the single entry passed to poll.
            match unsafe { libc::poll(&mut fd, 1, 35) } {
                0 => continue,
                -1 if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => continue,
                1 if fd.revents & (libc::POLLIN | libc::POLLHUP) != 0 => {}
                _ => return None,
            }
            let size = stream.read(&mut block).ok()?;
            if captured.len() + size > OUTPUT_LIMIT {
                return None;
            }
            eof = size == 0;
            captured.extend_from_slice(&block[..size]);
        }
    })();
    if result.is_none() {
        // Child tracks try_wait; kill cannot target a reused, reaped PID.
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selectors_cannot_expand_a_log_query() {
        for bad in [
            "",
            "file/path",
            "-a",
            "app demo",
            "*",
            "_UID=0",
            "x;echo",
            "app\n+\n_COMM=abc",
            "more-than-15-bytes",
        ] {
            assert_eq!(app(bad), None, "{bad}");
        }
        let args = app("aster-desktop").unwrap().args("1900", 99);
        assert!(args.contains(&"--since=-15min".into()));
        assert!(args.contains(&"--boot=0".into()));
        assert!(args.contains(&"_UID=1900".into()));
        assert!(args.contains(&"_COMM=aster-desktop".into()));
        let comp = Source::Compositor.args("1900", 5);
        assert_eq!(comp.iter().filter(|s| *s == "_UID=1900").count(), 2);
    }

    #[test]
    fn a_report_never_includes_the_journal_envelope_or_another_account() {
        let row = |who: &str, cmd: &str, p: u8, t: u64, msg: &str| {
            json!({"_UID":who,"_COMM":cmd,"__REALTIME_TIMESTAMP":(t*1000000).to_string(),
                "PRIORITY":p.to_string(),"MESSAGE":msg,"_CMDLINE":"confidential","_PID":"11920",
                "_HOSTNAME":"secret","_EXE":"/home/author/example", "SYSLOG_IDENTIFIER":"sample"})
            .to_string()
        };
        let data = [
            row("101", "demo", 3, 999, "Gtk event\nretry"),
            row("101", "demo", 4, 960, "API_KEY=hello"),
            row("101", "demo", 4, 29, "too old"),
            row("101", "demo", 5, 999, "wrong level"),
            row("102", "demo", 4, 950, "wrong user"),
            row("101", "aster-comp", 6, 999, "screen online"),
            row("101", "demo", 1, 1080, "future"),
            row("101", "demo", 1, 999, "/home/name/My Document"),
            "garbage".into(),
        ]
        .join("\n");
        assert_eq!(
            app("demo")
                .unwrap()
                .parse(data.as_bytes(), "101", 1000, 5)
                .unwrap(),
            "−1 s · P3  Gtk event retry\n[…]\n[…]"
        );
        assert_eq!(
            Source::Compositor
                .parse(data.as_bytes(), "101", 1000, 5)
                .unwrap(),
            "−1 s · P6  screen online"
        );
    }

    #[test]
    fn bounded_reader_stops_canceled_and_oversized_children() {
        let stopped = AtomicBool::new(true);
        assert_eq!(
            output(Command::new("/usr/bin/sleep").arg("8"), &stopped),
            None
        );
        let active = AtomicBool::new(false);
        assert_eq!(
            output(Command::new("/usr/bin/printf").arg("ok"), &active),
            Some(b"ok".to_vec())
        );
        assert_eq!(
            output(
                Command::new("/usr/bin/head").args(["-c", "200000", "/dev/zero"]),
                &active
            ),
            None
        );
    }
}
