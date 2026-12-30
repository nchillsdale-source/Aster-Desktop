//! Give a decoder a single, already selected file on stdin. The helper
//! cannot see the user's home, other files in this folder, the network,
//! Wayland, the audio server or GPU devices. No path goes through a shell.
use super::{Cancel, Result};
use std::{
    fs::File,
    io::{self, BufReader, Read},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

const ISOLATION: &str = "Preview needs Bubblewrap with user namespaces enabled.";
const LIMIT: &str = "The preview exceeded its time or size limit.";
const UNREADABLE: &str = "This format or codec could not be previewed.";

#[derive(Clone, Copy)]
pub(super) enum Tool {
    Ffmpeg,
    Probe,
    Pdf,
    Archive,
}

/// Kill and reap on every return path, including malformed data, an early
/// close or a canceled selection. Bubblewrap's PID namespace owns its
/// descendants. The host audio sink, when requested, has its own guard.
pub(super) struct Guard(pub(super) Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A file descriptor duplicated with try_clone would share its seek offset
/// with audio, video and metadata readers. Opening our pinned kernel handle
/// creates an independent position and never reopens the original path.
pub(in crate::lumen) fn reader(file: &File) -> Result<File> {
    File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .map_err(|_| "This file is no longer readable.")
}

pub(super) fn launch(file: &File, tool: Tool, args: &[&str], playing: bool) -> Result<Guard> {
    let executable = match tool {
        Tool::Ffmpeg => "/usr/bin/ffmpeg",
        Tool::Probe => "/usr/bin/ffprobe",
        Tool::Pdf => "/usr/bin/pdftoppm",
        Tool::Archive => "/usr/bin/python3",
    };
    if !std::path::Path::new(executable).is_file() {
        return Err(match tool {
            Tool::Pdf => "Install Poppler utilities to preview PDF pages.",
            Tool::Archive => "Install Python 3 to browse archives.",
            _ => "Install FFmpeg with ffprobe to preview this format.",
        });
    }
    // Python finds its standard library relative to its executable.
    let inside = if matches!(tool, Tool::Archive) {
        executable
    } else {
        "/decoder"
    };
    let mut command = Command::new("/usr/bin/bwrap");
    command
        .current_dir("/")
        .env_clear()
        .env("LANG", "C.UTF-8")
        .env("HOME", "/empty")
        // On glibc each additional malloc arena can reserve a large
        // address range. A multithreaded codec may otherwise exhaust
        // RLIMIT_AS before it even starts decoding a small image.
        // Limit only the isolated helper, leaving Aster and apps alone.
        .env("MALLOC_ARENA_MAX", "2")
        .stdin(reader(file)?)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
            "--hostname",
            "lumen",
            "--ro-bind",
            "/usr/lib",
            "/usr/lib",
            "--ro-bind-try",
            "/usr/lib64",
            "/usr/lib64",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--ro-bind-try",
            "/etc/ld.so.cache",
            "/etc/ld.so.cache",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--size",
            "8388608",
            "--tmpfs",
            "/tmp",
            "--dir",
            "/empty",
            "--chdir",
            "/empty",
            "--ro-bind",
            executable,
            inside,
        ]);
    // PDF and SVG text can use system fonts, never private user fonts.
    if matches!(tool, Tool::Pdf | Tool::Ffmpeg) && !playing {
        for path in [
            "/etc/fonts",
            "/usr/share/fonts",
            "/usr/share/fontconfig",
            "/usr/share/poppler",
            "/var/cache/fontconfig",
        ] {
            command.args(["--ro-bind-try", path, path]);
        }
    }
    command.args(["--", inside]).args(args);
    // SAFETY: Only async-signal-safe setrlimit and errno access between
    // fork and exec. Also bound virtual memory for input parsers which
    // allocate before FFmpeg's pixel limit is checked.
    unsafe {
        command.pre_exec(move || {
            let (mib, seconds) = match tool {
                Tool::Archive => (384, 45),
                _ => (768, if playing { 240 } else { 5 }),
            };
            for (resource, limit) in [
                (libc::RLIMIT_AS, mib << 20),
                (libc::RLIMIT_CPU, seconds),
                (libc::RLIMIT_CORE, 0),
            ] {
                let limits = libc::rlimit {
                    rlim_cur: limit,
                    rlim_max: limit,
                };
                if libc::setrlimit(resource, &limits) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    command.spawn().map(Guard).map_err(|_| ISOLATION)
}

/// Keep archive parsing in the same read-only sandbox as image decoders.
/// Only the caller in Lumen can choose and write destination paths. It
/// checks each frame and only publishes a folder after a clean child exit.
pub(in crate::lumen) fn archive<T>(
    file: &File,
    args: &[&str],
    cancel: &Cancel,
    consume: impl FnOnce(&mut dyn io::BufRead) -> Result<T>,
) -> Result<T> {
    let mut child = launch(file, Tool::Archive, args, false).map_err(|error| match error {
        ISOLATION => "Archive browsing needs Bubblewrap with user namespaces enabled.",
        _ => error,
    })?;
    // Skipping an unselected compressed TAR member can legitimately
    // take longer than the media idle timeout without emitting a byte.
    let timeout = Duration::from_secs(120);
    let mut stream = output(&mut child, cancel, timeout)?;
    stream.get_mut().idle = timeout;
    let result = consume(&mut stream)?;
    finish(&mut child, cancel).map_err(|_| "The archive reader stopped unexpectedly.")?;
    Ok(result)
}

/// Polling makes a blocked decoder interruptible without a reader thread
/// or a process ID shared with GTK. Only the owner ever kills the child.
pub(super) struct Output<'a> {
    pipe: ChildStdout,
    cancel: &'a Cancel,
    deadline: Instant,
    idle: Duration,
}

impl Read for Output<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut fd = libc::pollfd {
            fd: self.pipe.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // A video can run for two minutes, but it must still deliver data.
        // Do not let a stuck decoder keep playing audio under a frozen frame.
        let deadline = self.deadline.min(Instant::now() + self.idle);
        while !self.cancel.stopped() && Instant::now() < deadline {
            // SAFETY: A single initialized pollfd, with a live owned pipe.
            match unsafe { libc::poll(&mut fd, 1, 30) } {
                0 => continue,
                n if n > 0 => return self.pipe.read(buffer),
                _ => {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
        }
        Err(io::Error::from(io::ErrorKind::TimedOut))
    }
}

pub(super) fn output<'a>(
    child: &mut Guard,
    cancel: &'a Cancel,
    timeout: Duration,
) -> Result<BufReader<Output<'a>>> {
    Ok(BufReader::with_capacity(
        32768,
        Output {
            pipe: child.0.stdout.take().ok_or(UNREADABLE)?,
            cancel,
            deadline: Instant::now() + timeout,
            idle: Duration::from_secs(5),
        },
    ))
}

pub(super) fn finish(child: &mut Guard, cancel: &Cancel) -> Result<()> {
    let deadline = Instant::now() + Duration::from_millis(500);
    while !cancel.stopped() && Instant::now() < deadline {
        if let Some(status) = child.0.try_wait().map_err(|_| UNREADABLE)? {
            return if status.success() {
                Ok(())
            } else {
                Err(UNREADABLE)
            };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(LIMIT)
}

/// Textual metadata and downsampled waveforms fit in a small fixed budget.
pub(super) fn capture(file: &File, tool: Tool, args: &[&str], cancel: &Cancel) -> Result<Vec<u8>> {
    const LIMIT_BYTES: usize = 128 * 1024;
    if cancel.stopped() {
        return Err(UNREADABLE);
    }
    let mut child = launch(file, tool, args, false)?;
    let mut bytes = Vec::new();
    output(&mut child, cancel, Duration::from_secs(4))?
        .take(LIMIT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| LIMIT)?;
    if bytes.len() > LIMIT_BYTES {
        return Err(LIMIT);
    }
    finish(&mut child, cancel)?;
    Ok(bytes)
}

/// The only process with a connection to the local sound server is the
/// fixed-format PCM consumer. Tests never open even a local audio socket.
pub(super) fn listen(source: &mut Guard) -> Result<Guard> {
    if cfg!(test) {
        return Err(UNREADABLE);
    }
    let input = source.0.stdout.take().ok_or(UNREADABLE)?;
    let socket = crate::tray::system::audio_runtime()
        .ok_or(UNREADABLE)?
        .join("pulse/native");
    use std::os::unix::fs::FileTypeExt;
    if !socket
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_socket())
    {
        return Err(UNREADABLE);
    }
    Command::new("/usr/bin/paplay")
        .env_clear()
        .env("HOME", "/nonexistent")
        .env("PULSE_SERVER", format!("unix:{}", socket.display()))
        .current_dir("/")
        .stdin(Stdio::from(input))
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .args([
            "--raw",
            "--format=s16le",
            "--rate=44100",
            "--channels=2",
            "--latency-msec=80",
            "--client-name=Aster Lumen",
            "--stream-name=Preview",
        ])
        .spawn()
        .map(Guard)
        .map_err(|_| UNREADABLE)
}
