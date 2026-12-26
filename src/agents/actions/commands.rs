//! Run a small set of known checks against reviewed snapshots. No host
//! project directory is mounted, even read-only. A test cannot discover a
//! sibling credential file, a changed checkout or the shell's environment.
//! The only arguments derived from input are validated relative filenames.
use super::files::Snapshot;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{fs::MetadataExt, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) const MAX_FILES: usize = 12;
const BWRAP: &str = "/usr/bin/bwrap";
const STOPPED: &str = "Check stopped.";
const UNAVAILABLE: &str =
    "The isolated check could not start. Verify Bubblewrap and unprivileged user namespaces.";
const TIME: u64 = 10;
const OUTPUT: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::agents) enum Tool {
    #[default]
    Count,
    Json,
    Rustfmt,
    Unittest,
}

impl Tool {
    pub const ALL: [Self; 4] = [Self::Count, Self::Json, Self::Rustfmt, Self::Unittest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Count => "Count lines, words and bytes",
            Self::Json => "Validate JSON",
            Self::Rustfmt => "Check Rust formatting",
            Self::Unittest => "Run Python unit tests",
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Count => "/usr/bin/wc",
            Self::Json => "/usr/bin/jq",
            Self::Rustfmt => "/usr/bin/rustfmt",
            Self::Unittest => "/usr/bin/python3",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Count => "Count each selected text file and show the total.",
            Self::Json => "Check each .json file for one complete document, then parse it with jq.",
            Self::Rustfmt => "Check selected Rust 2021 sources. Include any modules they reference.",
            Self::Unittest => "Runs selected Python code. Include a top-level test*.py file and its imports. Standard library only.",
        }
    }

    fn argv(self, inputs: &[Snapshot]) -> Vec<String> {
        let flags: &[&str] = match self {
            Self::Count => &["-l", "-w", "-c", "--"],
            Self::Json => &["-n"],
            Self::Rustfmt => &["--check", "--edition", "2021", "--"],
            Self::Unittest => &[
                "-I", "-B", "-S", "-m", "unittest", "discover", "-s", "/project", "-p", "test*.py",
                "-v",
            ],
        };
        let mut args = flags.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        if self == Self::Json {
            // jq's default input stream concatenates values in neighboring
            // files without a trailing newline. Give every file its own EOF.
            for (index, file) in inputs.iter().enumerate() {
                args.extend([
                    "--slurpfile".into(),
                    format!("input{index}"),
                    format!("./{}", file.path),
                ]);
            }
            args.push("empty".into());
        } else if self != Self::Unittest {
            // The ./ prefix keeps dash-prefixed names out of option parsing.
            args.extend(inputs.iter().map(|f| format!("./{}", f.path)));
        }
        args
    }

    /// Validate both before showing a command and again before spawning.
    pub(super) fn validate(self, paths: &[String]) -> Result<(), String> {
        if !(1..=MAX_FILES).contains(&paths.len()) {
            return Err(format!("Select between one and {MAX_FILES} project files."));
        }
        if paths
            .iter()
            .enumerate()
            .any(|(i, p)| paths[..i].contains(p))
        {
            return Err("List each project file just once.".into());
        }
        match self {
            Self::Json if paths.iter().any(|s| !s.ends_with(".json")) => {
                return Err("Choose .json files for this check.".into())
            }
            Self::Rustfmt if paths.iter().any(|s| !s.ends_with(".rs")) => {
                return Err("Choose .rs files for this check.".into())
            }
            Self::Unittest
                if !paths.iter().any(|p| {
                    p.strip_suffix(".py").is_some_and(|stem| {
                        stem.starts_with("test")
                            && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
                    })
                }) =>
            {
                return Err("Include a top-level Python test module such as test_sum.py.".into())
            }
            _ => {}
        }
        // A read-only packaged /usr may map root to the overflow uid in a
        // user namespace. Use the system directory as the ownership anchor,
        // and reject user-controlled executables and writable system paths.
        let system = fs::metadata("/usr/bin").map_err(|_| UNAVAILABLE)?;
        // SAFETY: geteuid is an argument-free query.
        if system.mode() & 0o022 != 0 || system.uid() == unsafe { libc::geteuid() } {
            return Err(UNAVAILABLE.into());
        }
        for path in [BWRAP, self.program()] {
            if !fs::metadata(path).is_ok_and(|s| {
                s.is_file()
                    && s.uid() == system.uid()
                    && s.mode() & 0o022 == 0
                    && s.mode() & 0o111 != 0
            }) {
                return Err(format!(
                    "Install a trusted system copy of {path} to run this check."
                ));
            }
        }
        Ok(())
    }

    pub(super) fn review(self, inputs: &[Snapshot]) -> String {
        let mut argv = vec![self.program().to_owned()];
        argv.extend(self.argv(inputs));
        // Keep the complete literal argument list readable on one row for
        // short commands. JSON quoting preserves spaces and empty values.
        let args = argv
            .iter()
            .map(|s| serde_json::to_string(s).unwrap())
            .collect::<Vec<_>>()
            .join(", ");
        let mut details = format!(
            "Working directory   /project\nCommand and arguments\n[{args}]\n\nRead-only copies"
        );
        for file in inputs {
            let content = file.text.as_deref().unwrap();
            details.push_str(&format!(
                "\n\n{}   ·   {} bytes\n{content}",
                file.path,
                content.len()
            ));
        }
        details
    }

    pub(super) fn run(
        self,
        root: &Path,
        files: &[Snapshot],
        cancel: &AtomicBool,
    ) -> Result<String, String> {
        if cancel.load(Ordering::Acquire) {
            return Err(STOPPED.into());
        }
        self.validate(&files.iter().map(|f| f.path.clone()).collect::<Vec<_>>())?;
        let mut cmd = Command::new(BWRAP);
        cmd.current_dir("/")
            .process_group(0)
            .env_clear()
            .env("HOME", "/tmp")
            .env("PATH", "/usr/bin")
            .env("LANG", "C.UTF-8")
            .env("TERM", "dumb")
            .stdin(Stdio::null())
            .args([
                "--unshare-all",
                "--unshare-user",
                "--disable-userns",
                "--cap-drop",
                "ALL",
            ])
            .args([
                "--die-with-parent",
                "--new-session",
                "--hostname",
                "aster-check",
            ])
            .args([
                "--ro-bind",
                "/usr/lib",
                "/usr/lib",
                "--ro-bind-try",
                "/usr/lib64",
                "/usr/lib64",
            ])
            .args([
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib64",
                "/lib64",
            ])
            .args(["--ro-bind-try", "/etc/ld.so.cache", "/etc/ld.so.cache"])
            .args(["--ro-bind", self.program(), self.program()])
            .args(["--dev-bind", "/dev/null", "/dev/null"])
            .args([
                "--size", "8388608", "--tmpfs", "/tmp", "--tmpfs", "/project",
            ]);
        let mut handles = Vec::new();
        for file in files {
            if cancel.load(Ordering::Acquire) {
                return Err(STOPPED.into());
            }
            file.verify(root, false)?;
            let content = file
                .text
                .as_deref()
                .ok_or("Select an existing project file.")?;
            // jq reads a stream. Its successful exit alone accepts empty
            // files and multiple top-level values, even across input files.
            // Verify the boundary of each reviewed snapshot independently.
            if self == Self::Json {
                serde_json::from_str::<serde::de::IgnoredAny>(content)
                    .map_err(|e| format!("{} must contain one JSON document. {e}", file.path))?;
            }
            let data = anonymous()
                .and_then(|mut fd| {
                    fd.write_all(content.as_bytes())?;
                    fd.rewind()?;
                    Ok(fd)
                })
                .map_err(|_| "Cannot stage a read-only copy.")?;
            cmd.arg("--ro-bind-data")
                .arg(data.as_raw_fd().to_string())
                .arg(format!("/project/{}", file.path));
            handles.push(data);
        }
        if self == Self::Unittest {
            // Python tests execute selected source code. Require a separate
            // syscall filter for these, in addition to the mount, network,
            // user, IPC and PID namespaces used for every check.
            let fd = super::filter::python()?;
            cmd.arg("--seccomp").arg(fd.as_raw_fd().to_string());
            handles.push(fd);
        }
        cmd.args([
            "--remount-ro",
            "/project",
            "--remount-ro",
            "/",
            "--chdir",
            "/project",
            "--",
        ])
        .arg(self.program())
        .args(self.argv(files));
        let descriptors: Vec<_> = handles.iter().map(AsRawFd::as_raw_fd).collect();
        // SAFETY: limit changes and descriptor flags affect the forked
        // child only. Do not allocate or acquire locks before exec.
        unsafe {
            cmd.pre_exec(move || {
                for fd in &descriptors {
                    if libc::fcntl(*fd, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                for (kind, cap) in [
                    (libc::RLIMIT_CPU, 5),
                    (libc::RLIMIT_AS, 256 * 1024 * 1024),
                    (libc::RLIMIT_FSIZE, 1024 * 1024),
                    (libc::RLIMIT_CORE, 0),
                ] {
                    let limit = libc::rlimit {
                        rlim_cur: cap,
                        rlim_max: cap,
                    };
                    if libc::setrlimit(kind, &limit) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        if cancel.load(Ordering::Acquire) {
            return Err(STOPPED.into());
        }
        let result = execute(cmd, cancel, Duration::from_secs(TIME));
        drop(handles);
        result
    }
}

/// Anonymous file descriptors keep snapshots out of host temporary folders.
/// They are passed only to Bubblewrap, which consumes them before exec.
pub(super) fn anonymous() -> io::Result<File> {
    // SAFETY: The name is NUL-terminated and a successful call transfers
    // exactly one new descriptor to us.
    let fd = unsafe { libc::memfd_create(c"aster-check".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        // Only this worker waits for its child. An unreaped PID cannot be
        // reused by another process. Bubblewrap's private PID namespace ends
        // with it, including anything outside our parent's process group.
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            // SAFETY: the negative ID targets our child process group.
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
            let _ = self.0.wait();
        }
    }
}

fn execute(mut cmd: Command, cancel: &AtomicBool, timeout: Duration) -> Result<String, String> {
    let (mut input, output) = io::pipe().map_err(|_| UNAVAILABLE)?;
    let stderr = output.try_clone().map_err(|_| UNAVAILABLE)?;
    let mut child = Guard(
        cmd.stdout(output)
            .stderr(stderr)
            .spawn()
            .map_err(|_| UNAVAILABLE)?,
    );
    drop(cmd);
    let deadline = Instant::now() + timeout;
    let mut bytes = Vec::new();
    let mut ended = false;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(STOPPED.into());
        }
        if Instant::now() >= deadline {
            return Err("Check stopped after its time limit.".into());
        }
        if ended {
            if let Some(status) = child.0.try_wait().map_err(|_| UNAVAILABLE)? {
                // Keep output strictly inert and copyable, even if a test
                // prints markup or terminal control sequences.
                let output: String = String::from_utf8_lossy(&bytes)
                    .chars()
                    .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                    .collect();
                let text = format!("{status}\n\n{}", output.trim_end());
                return if status.success() {
                    Ok(text)
                } else {
                    Err(text)
                };
            }
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        let mut pfd = libc::pollfd {
            fd: input.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: this worker exclusively owns the reader and one pollfd.
        // Only an active check wakes periodically to observe cancellation.
        let ready = unsafe { libc::poll(&mut pfd, 1, 40) };
        if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(UNAVAILABLE.into());
        }
        if ready <= 0 {
            continue;
        }
        let mut chunk = [0; 4096];
        let n = input.read(&mut chunk).map_err(|_| UNAVAILABLE)?;
        if n == 0 {
            ended = true;
        }
        if bytes.len() + n > OUTPUT {
            return Err("Check stopped after 32 KiB of output.".into());
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
}
