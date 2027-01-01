//! Bounded stdio for both one-shot CLIs and the Codex request/response
//! protocol. No persistent threads, global child registry, or shell.
use super::Client;
use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    os::unix::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::{AsRawFd, RawFd},
        process::CommandExt,
    },
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const STOPPED: &str = "Client task stopped.";
const TIMEOUT: &str = "The client timed out. Aster has stopped the task.";
const IO_ERROR: &str = "The client closed its connection unexpectedly.";
const ISOLATION: &str =
    "Cannot start an isolated client. Check Bubblewrap, user namespaces and the standalone CLI.";

#[derive(Default)]
struct State {
    stopped: bool,
    group: Option<libc::pid_t>,
}

/// Use a fresh token per request. The UI can stop an unresponsive process
/// immediately, even during shutdown when the worker may never run again.
#[derive(Clone, Default)]
pub(crate) struct Cancellation(Arc<Mutex<State>>);

impl Cancellation {
    pub(crate) fn cancel(&self) {
        let mut state = self.0.lock().unwrap();
        state.stopped = true;
        if let Some(pid) = state.group {
            kill_group(pid);
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap().stopped
    }
}

fn kill_group(pid: libc::pid_t) {
    // SAFETY: all callers hold the token lock, and wait/try_wait clear
    // this PID under the same lock before it can be reused. A negative
    // target selects the process group we created with process_group(0).
    unsafe { libc::kill(-pid, libc::SIGKILL) };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Identity(Vec<Stamp>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    changed: (i64, i64),
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Executable,
    Bundle,
    SystemTool,
}

/// An open descriptor pins the inspected inode through Bubblewrap's bind
/// mount. Verify ownership and mode on the descriptor itself, never by
/// checking the path and then opening a possibly different file.
fn pin(path: &Path, source: Source) -> Result<(File, Stamp), String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)
        .map_err(|_| "Cannot open this client. Refresh the installation and try again.")?;
    let info = file.metadata().map_err(|_| "Cannot inspect this client.")?;
    // SAFETY: geteuid takes no arguments and has no error return.
    let owner = unsafe { libc::geteuid() };
    if !info.is_file()
        || (source != Source::Bundle && info.mode() & 0o111 == 0)
        || info.mode() & 0o022 != 0
        || ![0, owner].contains(&info.uid())
    {
        return Err(
            "Choose a client owned by you or root, without group or public write access.".into(),
        );
    }
    if source == Source::SystemTool
        && (info.uid() != 0 || !supported_header(&header(&file)?, false))
    {
        return Err(
            "Gemini requires native system installations of Node.js and unzip owned by root."
                .into(),
        );
    }
    if source == Source::Bundle && info.len() != super::gemini::ZIP_BYTES {
        return Err(
            "Use the unmodified Gemini CLI 0.74.0 release ZIP. This file has a different size."
                .into(),
        );
    }
    Ok((
        file,
        Stamp {
            device: info.dev(),
            inode: info.ino(),
            changed: (info.ctime(), info.ctime_nsec()),
        },
    ))
}

pub(super) struct Runner<'a> {
    pub(super) identity: Identity,
    mounts: Vec<(File, &'static str)>,
    executable: &'static str,
    #[cfg(test)]
    script: bool,
    client: Client,
    key: Option<&'a str>,
    cancel: &'a Cancellation,
}

const SHEBANG: &[u8; 10] = b"#!/bin/sh\n";

/// Production accepts only standalone Linux executables. The private test
/// suite uses a shell fixture in place of a paid client. System tools never
/// get that exception, even in a test build.
fn supported_header(magic: &[u8; 10], fixture: bool) -> bool {
    magic.starts_with(b"\x7fELF") || (cfg!(test) && fixture && magic == SHEBANG)
}

fn header(file: &File) -> Result<[u8; 10], String> {
    let mut magic = [0; 10];
    file.read_at(&mut magic, 0)
        .map_err(|_| "Cannot read this client.")?;
    Ok(magic)
}

pub(super) fn supported_executable(path: &Path) -> Result<bool, String> {
    let (file, _) = pin(path, Source::Executable)?;
    Ok(supported_header(&header(&file)?, true))
}

impl<'a> Runner<'a> {
    pub(super) fn open(
        client: Client,
        path: &Path,
        key: Option<&'a str>,
        cancel: &'a Cancellation,
    ) -> Result<Self, String> {
        if !Path::new("/usr/bin/bwrap").is_file() {
            return Err("Install Bubblewrap for isolated client tasks.".into());
        }
        let mut mounts = Vec::new();
        let mut stamps = Vec::new();
        let mut bind = |source: &Path, target, kind| -> Result<(), String> {
            let (file, stamp) = pin(source, kind)?;
            mounts.push((file, target));
            stamps.push(stamp);
            Ok(())
        };
        let executable = match client {
            Client::Codex => "/app/codex",
            Client::Claude => "/app/claude",
            Client::Gemini => "/usr/bin/node",
            Client::Antigravity => {
                return Err("Antigravity cannot guarantee text-only tasks.".into())
            }
        };
        #[cfg(test)]
        let mut script = false;
        if client == Client::Gemini {
            // A mutable Node package tree cannot be reviewed as a single
            // executable. Pin the original release ZIP plus both helpers.
            // The adapter authenticates the complete byte stream before
            // extracting anything, even when starting an approved task.
            bind(path, "/app/bundle.zip", Source::Bundle)?;
            let node = ["/usr/bin/node", "/usr/lib/chatgpt/resources/node"]
                .into_iter()
                .find_map(|p| Path::new(p).canonicalize().ok())
                .ok_or("Install Node.js 22.18 or newer for Gemini CLI.")?;
            let unzip = Path::new("/usr/bin/unzip")
                .canonicalize()
                .map_err(|_| "Install unzip for the Gemini CLI release bundle.")?;
            bind(&node, executable, Source::SystemTool)?;
            bind(&unzip, "/usr/bin/unzip", Source::SystemTool)?;
        } else {
            bind(path, executable, Source::Executable)?;
            // Recheck the exact descriptor used for probing or dispatch.
            // Discovery opened a different handle and cannot authorize it.
            let magic = header(&mounts[0].0)?;
            if !supported_header(&magic, true) {
                return Err(format!(
                    "Install the standalone {} binary and refresh.",
                    client.label()
                ));
            }
            #[cfg(test)]
            {
                script = &magic == SHEBANG;
            }
        }
        Ok(Self {
            identity: Identity(stamps),
            mounts,
            executable,
            #[cfg(test)]
            script,
            client,
            key,
            cancel,
        })
    }

    fn command(&self, args: &[&str], extra: &[(&str, &str)]) -> Command {
        // Bubblewrap's root and /tmp are private tmpfs mounts. Bind only
        // runtime libraries and the pinned executable. In particular, no
        // project, desktop socket, host home, or /etc client policy leaks
        // into auto-discovery. The private PID namespace also contains any
        // helpers that daemonize or leave the original process group.
        let mut cmd = Command::new("/usr/bin/bwrap");
        cmd.current_dir("/")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_clear()
            .env("HOME", "/home/aster")
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .env("TERM", "dumb")
            .env("NO_COLOR", "1")
            .env("TMPDIR", "/tmp")
            .envs(extra.iter().copied())
            .args(["--unshare-all", "--unshare-user", "--disable-userns"])
            .args(["--die-with-parent", "--new-session", "--hostname", "aster"])
            .args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"])
            .args(["--ro-bind", "/usr/lib", "/usr/lib"])
            .args(["--ro-bind-try", "/usr/lib64", "/usr/lib64"])
            .args(["--symlink", "usr/lib", "/lib"])
            .args(["--symlink", "usr/lib64", "/lib64"])
            .args(["--ro-bind-try", "/etc/ld.so.cache", "/etc/ld.so.cache"])
            .args(["--dir", "/home/aster", "--dir", "/home/aster/codex"])
            .args(["--dir", "/work"]);
        // The fixture alone needs an interpreter. Never expose it to a
        // client in a normal desktop build, including development builds.
        #[cfg(test)]
        if self.script {
            cmd.args(["--ro-bind", "/bin/sh", "/bin/sh"]);
        }
        // Probe processes never share the host network. A reviewed job
        // receives just its own key via execve's environment, never argv.
        if let Some(key) = self.key {
            cmd.env(self.client.key_env(), key).arg("--share-net");
            for path in [
                "/etc/resolv.conf",
                "/etc/ssl/certs/ca-certificates.crt",
                "/etc/pki/tls/certs/ca-bundle.crt",
            ] {
                cmd.args(["--ro-bind-try", path, path]);
            }
        }
        let mut descriptors = Vec::with_capacity(self.mounts.len());
        for (file, path) in &self.mounts {
            let fd = file.as_raw_fd();
            descriptors.push(fd);
            cmd.args(["--ro-bind-fd", &fd.to_string(), path]);
        }
        cmd.args(["--chdir", "/work", "--", self.executable])
            .args(args);
        // SAFETY: only async-signal-safe calls occur between fork and exec.
        // Change CLOEXEC in this child only. The parent and concurrent GTK
        // workers retain their original descriptor flags.
        unsafe {
            cmd.pre_exec(move || {
                let no_core = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::setrlimit(libc::RLIMIT_CORE, &no_core) < 0 {
                    return Err(io::Error::last_os_error());
                }
                for fd in &descriptors {
                    if libc::fcntl(*fd, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        cmd
    }

    pub(super) fn start(&self, args: &[&str], extra: &[(&str, &str)]) -> Result<Pipe<'a>, String> {
        let mut command = self.command(args, extra);
        let mut state = self.cancel.0.lock().unwrap();
        if state.stopped || state.group.is_some() {
            return Err(STOPPED.into());
        }
        let mut child = command.spawn().map_err(|_| ISOLATION)?;
        state.group = Some(child.id() as libc::pid_t);
        drop(state);
        // Construct the guard before any fallible pipe setup. Every early
        // return thereafter kills and reaps the whole job via Drop.
        let pipe = Pipe {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            cancel: self.cancel,
            remaining: if self.key.is_some() {
                1024 * 1024
            } else {
                256 * 1024
            },
            deadline: Instant::now()
                + Duration::from_secs(if self.key.is_some() { 180 } else { 5 }),
        };
        nonblocking(pipe.input.as_ref().unwrap().as_raw_fd())?;
        nonblocking(pipe.output.get_ref().as_raw_fd())?;
        Ok(pipe)
    }

    pub(super) fn output(
        &self,
        args: &[&str],
        extra: &[(&str, &str)],
        input: &[u8],
    ) -> Result<String, String> {
        let mut pipe = self.start(args, extra)?;
        pipe.send(input)?;
        pipe.input.take(); // EOF tells the CLI the complete prompt is ready.
        let out = pipe.read_output(false)?;
        if !pipe.success()? {
            return Err(if self.key.is_none() {
                ISOLATION
            } else {
                "Client request failed. Check the API key, network and provider limits."
            }
            .into());
        }
        String::from_utf8(out).map_err(|_| "The client did not return UTF-8 text.".into())
    }
}

fn nonblocking(fd: RawFd) -> Result<(), String> {
    // SAFETY: caller owns this live pipe. F_SETFL preserves existing flags.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(IO_ERROR.into());
        }
    }
    Ok(())
}

/// Share a single byte budget and deadline over the entire exchange. In
/// particular, endless progress events cannot extend the lifetime of a task.
pub(super) struct Pipe<'a> {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    cancel: &'a Cancellation,
    remaining: usize,
    deadline: Instant,
}

impl Pipe<'_> {
    fn remaining_time(&self) -> Result<Duration, String> {
        if self.cancel.is_cancelled() {
            return Err(STOPPED.into());
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| TIMEOUT.into())
    }

    fn wait_ready(&self, fd: RawFd, events: i16) -> Result<(), String> {
        let mut pfd = libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        let ms = self.remaining_time()?.as_millis() as i32 + 1;
        // SAFETY: exactly one writable pollfd, borrowed for the duration
        // of the syscall. Cancellation kills the peer and wakes poll.
        let n = unsafe { libc::poll(&mut pfd, 1, ms) };
        if n < 0 && io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            return Err(IO_ERROR.into());
        }
        Ok(())
    }

    pub(super) fn send(&mut self, mut bytes: &[u8]) -> Result<(), String> {
        while !bytes.is_empty() {
            self.remaining_time()?;
            let input = self.input.as_mut().ok_or(IO_ERROR)?;
            match input.write(bytes) {
                Ok(0) => return Err(IO_ERROR.into()),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    let fd = input.as_raw_fd();
                    self.wait_ready(fd, libc::POLLOUT)?;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(IO_ERROR.into()),
            }
        }
        Ok(())
    }

    pub(super) fn line(&mut self) -> Result<Option<Vec<u8>>, String> {
        let buf = self.read_output(true)?;
        Ok((!buf.is_empty()).then_some(buf))
    }

    // Only Codex needs line framing. Drain one-shot output directly into
    // its final buffer, preserving the byte budget even across partial reads.
    fn read_output(&mut self, one_line: bool) -> Result<Vec<u8>, String> {
        let mut buf = Vec::new();
        loop {
            self.remaining_time()?;
            // Both readers retain partial input on WouldBlock. Include one
            // sentinel byte so a stream with no newline cannot grow forever.
            let limit = self.remaining - buf.len() + 1;
            let mut input = self.output.by_ref().take(limit as u64);
            let read = if one_line {
                input.read_until(b'\n', &mut buf)
            } else {
                input.read_to_end(&mut buf)
            };
            if buf.len() > self.remaining {
                return Err("Client output exceeded the safety limit.".into());
            }
            match read {
                Ok(_) => {
                    self.remaining -= buf.len();
                    return Ok(buf);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    self.wait_ready(self.output.get_ref().as_raw_fd(), libc::POLLIN)?;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err(IO_ERROR.into()),
            }
        }
    }

    fn success(&mut self) -> Result<bool, String> {
        // A process may close stdout long before it exits. Keep this wait
        // cancellable and bounded too, without polling during inference.
        loop {
            self.remaining_time()?;
            let mut state = self.cancel.0.lock().unwrap();
            if let Some(status) = self.child.try_wait().map_err(|_| IO_ERROR)? {
                state.group = None;
                return Ok(status.success());
            }
            drop(state);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Pipe<'_> {
    fn drop(&mut self) {
        let mut state = self.cancel.0.lock().unwrap();
        if state.group == Some(self.child.id() as libc::pid_t) {
            kill_group(state.group.take().unwrap());
        }
        drop(state);
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::script;
    use super::*;

    #[test]
    fn whole_replies_and_framed_messages_share_a_strict_output_budget() {
        let text = "a\n".repeat(1024) + "last";
        for one_line in [false, true] {
            for overflow in [false, true] {
                // A fixed, local fixture. Even the full response fits in
                // one pipe page, so no client or separate writer is needed.
                let mut child = Command::new("/usr/bin/printf")
                    .env_clear()
                    .args(["%s", &text])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let output = child.stdout.take().unwrap();
                nonblocking(output.as_raw_fd()).unwrap();
                let cancel = Cancellation::default();
                let mut pipe = Pipe {
                    input: None,
                    output: BufReader::new(output),
                    child,
                    cancel: &cancel,
                    remaining: text.len() - usize::from(overflow),
                    deadline: Instant::now() + Duration::from_secs(2),
                };
                if one_line {
                    for _ in 0..1024 {
                        assert_eq!(pipe.line().unwrap().unwrap(), b"a\n");
                    }
                }
                let result = pipe.read_output(one_line);
                if overflow {
                    assert!(result.unwrap_err().contains("limit"));
                } else {
                    assert_eq!(
                        result.unwrap(),
                        if one_line { "last" } else { &text }.as_bytes()
                    );
                    assert_eq!(pipe.remaining, 0);
                    assert!(pipe.line().unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn only_the_disposable_client_can_use_a_script() {
        for magic in [b"#!/bin/sh\n", b"#!/bin/zsh", b"#!/usr/bin", b"abcdefghij"] {
            assert!(!supported_header(magic, false));
            assert_eq!(supported_header(magic, true), magic == SHEBANG);
        }
        assert!(supported_header(b"\x7fELFbinary", false));
        assert!(supported_header(b"\x7fELFbinary", true));
    }

    #[test]
    #[ignore = "requires Bubblewrap and user namespaces"]
    fn bound_oversized_output_and_stalled_pipes() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(&dir, "printf '123456789'");
        let cancel = Cancellation::default();
        {
            let runner = Runner::open(Client::Claude, &path, None, &cancel).unwrap();
            let mut pipe = runner.start(&[], &[]).unwrap();
            pipe.remaining = 8;
            let error = pipe.line().unwrap_err();
            assert!(error.contains("limit"));
        }

        // Stop the child before it reads any bytes. Test both directions
        // without a busy-looping process or a real provider connection.
        script(&dir, "echo ready; kill -STOP $$");
        let runner = Runner::open(Client::Claude, &path, None, &cancel).unwrap();
        for write in [true, false] {
            let mut pipe = runner.start(&[], &[]).unwrap();
            assert_eq!(pipe.line().unwrap().unwrap(), b"ready\n");
            pipe.deadline = Instant::now() + Duration::from_millis(75);
            let error = if write {
                pipe.send(&vec![b'x'; 2 * 1024 * 1024]).unwrap_err()
            } else {
                pipe.line().unwrap_err()
            };
            assert_eq!(error, TIMEOUT);
        }
        assert!(cancel.0.lock().unwrap().group.is_none());
    }

    #[test]
    #[ignore = "requires Bubblewrap and user namespaces"]
    fn cancellation_interrupts_wait_and_prevents_queued_spawn() {
        let dir = tempfile::tempdir().unwrap();
        let path = script(&dir, "echo ready; kill -STOP $$");
        let cancel = Cancellation::default();
        let runner = Runner::open(Client::Claude, &path, None, &cancel).unwrap();
        let mut pipe = runner.start(&[], &[]).unwrap();
        assert_eq!(pipe.line().unwrap().unwrap(), b"ready\n");
        let start = Instant::now();
        std::thread::scope(|scope| {
            let waiter = scope.spawn(move || pipe.line());
            std::thread::sleep(Duration::from_millis(20));
            cancel.cancel();
            assert!(matches!(waiter.join().unwrap(), Err(_) | Ok(None)));
        });
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(cancel.is_cancelled());
        assert!(cancel.0.lock().unwrap().group.is_none());
        cancel.cancel();
        assert!(runner.start(&[], &[]).is_err());
    }
    #[test]
    fn a_wrong_size_archive_cannot_start_node() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("wrong.zip");
        std::fs::write(&bad, b"fixture").unwrap();
        let error = pin(&bad, Source::Bundle).err().unwrap();
        assert!(error.contains("ZIP"));
    }
}
