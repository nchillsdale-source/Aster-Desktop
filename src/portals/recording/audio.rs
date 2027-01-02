//! Optional PipeWire audio. Resolve and pin the two default node serials only
//! on confirmation. Never fall back from a missing monitor to a microphone,
//! never consult another login and never change device defaults or levels.
use super::{check, encoder::Process, set, Studio, CANCELED};
use std::{
    io::{ErrorKind, Read},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileTypeExt, MetadataExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::{ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub(in crate::portals) const MISSING: &str = "Audio needs pw-record, wpctl and your local PipeWire session. Turn audio off to record silently.";
const MIC: &str =
    "Microphone unavailable. Check the default input in Sound or turn off Microphone.";
const DESKTOP: &str =
    "Desktop audio unavailable. Check the default output in Sound or turn off Desktop audio.";
const FAILED: &str =
    "Audio stopped responding. Check your devices or turn off audio and try again.";
const PACKET: usize = 48 * 20 * 2 * 2; // 20 ms, 48 kHz, stereo, signed 16-bit LE.
const LIMIT: Duration = Duration::from_secs(2);
const RECORD: &str = "/usr/bin/pw-record";
const INSPECT: &str = "/usr/bin/wpctl";
type Chunk = Box<[u8; PACKET]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Mic,
    Desktop,
}

impl Kind {
    fn error(self) -> &'static str {
        if self == Self::Mic {
            MIC
        } else {
            DESKTOP
        }
    }

    fn alias(self) -> &'static str {
        match self {
            Self::Mic => "@DEFAULT_AUDIO_SOURCE@",
            Self::Desktop => "@DEFAULT_AUDIO_SINK@",
        }
    }

    fn serial(self, info: &str) -> Option<u64> {
        let mut lines = info.lines();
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
        let field = |name: &str| {
            let mut matches = lines.clone().filter_map(|line| {
                let (key, value) = line
                    .trim_start()
                    .trim_start_matches('*')
                    .trim_start()
                    .split_once(" = ")?;
                (key == name).then_some(value)
            });
            let value = matches.next()?.strip_prefix('"')?.strip_suffix('"')?;
            (matches.next().is_none() && !value.is_empty()).then_some(value)
        };
        let valid = match (self, field("media.class")?) {
            (Self::Mic, "Audio/Source" | "Audio/Source/Virtual") => {
                !field("node.name")?.ends_with(".monitor")
            }
            (Self::Desktop, "Audio/Sink" | "Audio/Sink/Virtual") => true,
            _ => false,
        };
        if !valid {
            return None;
        }
        field("object.serial")?
            .parse()
            .ok()
            .filter(|s| *s > 0 && *s != u64::MAX)
    }

    fn inspect(self, root: &Path, stop: &AtomicBool) -> Result<u64, &'static str> {
        let mut proc = Process(
            command(INSPECT, root)
                .args(["inspect", self.alias()])
                .spawn()
                .map_err(|_| MISSING)?,
        );
        let mut pipe = reader(&mut proc)?;
        let mut reply = Vec::new();
        let deadline = Instant::now() + LIMIT;
        loop {
            check(stop)?;
            if Instant::now() >= deadline || reply.len() > 64 * 1024 {
                return Err(self.error());
            }
            let mut buf = [0u8; 4096];
            match pipe.read(&mut buf) {
                Ok(0) => match proc.0.try_wait() {
                    Ok(Some(status)) if status.success() => break,
                    Ok(None) => (),
                    _ => return Err(self.error()),
                },
                Ok(n) => {
                    reply.extend_from_slice(&buf[..n]);
                    continue;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => (),
                Err(_) => return Err(self.error()),
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.serial(std::str::from_utf8(&reply).map_err(|_| self.error())?)
            .ok_or(self.error())
    }

    fn open(self, root: &Path, serial: u64) -> Result<Input, &'static str> {
        // WirePlumber uses object.serial for target.object. Suppress both
        // initial fallback and re-routing if a selected device disappears.
        let props=format!("{{ application.name = \"Aster Studio\" node.dont-fallback = true node.dont-reconnect = true node.dont-move = true stream.capture.sink = {} }}",self==Self::Desktop);
        let mut proc = Process(
            command(RECORD, root)
                .args([
                    "--raw",
                    "--format",
                    "s16",
                    "--rate",
                    "48000",
                    "--channels",
                    "2",
                    "--latency",
                    "40ms",
                ])
                .args(["--target", &serial.to_string(), "--properties", &props, "-"])
                .spawn()
                .map_err(|_| MISSING)?,
        );
        let pipe = reader(&mut proc)?;
        Ok(Input {
            kind: self,
            proc,
            pipe,
            data: Box::new([0; PACKET]),
            used: 0,
        })
    }
}

fn command(tool: &str, root: &Path) -> Command {
    let mut cmd = Command::new(tool);
    cmd.env_clear()
        .current_dir("/")
        .env("HOME", "/nonexistent")
        .env("XDG_RUNTIME_DIR", root)
        .env("PIPEWIRE_RUNTIME_DIR", root)
        .env("PIPEWIRE_REMOTE", "pipewire-0")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let owner = std::process::id();
    // SAFETY: before exec use only async-signal-safe Linux operations. Do
    // not leave a waiting recorder behind if the shell exits abruptly.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0
                || libc::getppid() as u32 != owner
            {
                return Err(std::io::Error::from_raw_os_error(libc::ECHILD));
            }
            Ok(())
        });
    }
    cmd
}

fn reader(proc: &mut Process) -> Result<ChildStdout, &'static str> {
    let pipe = proc.0.stdout.take().ok_or(FAILED)?;
    let fd = pipe.as_raw_fd();
    // SAFETY: this worker owns the reader, which stays open across both calls.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(FAILED);
        }
    }
    Ok(pipe)
}

struct Input {
    kind: Kind,
    proc: Process,
    pipe: ChildStdout,
    data: Chunk,
    used: usize,
}

impl Input {
    fn alive(&mut self) -> Result<(), &'static str> {
        if !matches!(self.proc.0.try_wait(), Ok(None)) {
            return Err(self.kind.error());
        }
        Ok(())
    }

    fn read(&mut self) -> Result<bool, &'static str> {
        self.alive()?;
        while self.used < PACKET {
            match self.pipe.read(&mut self.data[self.used..]) {
                Ok(0) => return Err(self.kind.error()),
                Ok(n) => self.used += n,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    break
                }
                Err(_) => return Err(self.kind.error()),
            }
        }
        Ok(self.used == PACKET)
    }
}

fn mix(a: &mut [u8], b: &[u8]) {
    for (lhs, rhs) in a
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(b.as_chunks::<2>().0)
    {
        let x = i32::from(i16::from_le_bytes(*lhs));
        let y = i32::from(i16::from_le_bytes(*rhs));
        *lhs = (((x + y) / 2) as i16).to_le_bytes();
    }
}

/// Read audio independently even while the main worker is writing a large
/// frame. The bounded channel allows two seconds of jitter and never blocks
/// disconnect on lock. Fail closed rather than publish a silent substitute.
pub(super) struct Feed {
    rx: Receiver<Chunk>,
    first: Option<Chunk>,
    close: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<Result<(), &'static str>>>,
    count: u64,
}

impl Feed {
    pub fn start(studio: Studio, stop: &Arc<AtomicBool>) -> Result<Option<Self>, &'static str> {
        if !studio.audio() {
            return Ok(None);
        }
        if cfg!(test) || !crate::session::standalone() || crate::session::recovery() {
            return Err(MISSING);
        }
        let root = crate::tray::system::audio_runtime().ok_or(MISSING)?;
        // SAFETY: geteuid takes no arguments.
        let uid = unsafe { libc::geteuid() };
        if !root
            .join("pipewire-0")
            .symlink_metadata()
            .is_ok_and(|s| s.file_type().is_socket() && s.uid() == uid)
        {
            return Err(MISSING);
        }
        Self::spawn(&root, studio, stop).map(Some)
    }

    fn spawn(root: &Path, studio: Studio, stop: &Arc<AtomicBool>) -> Result<Self, &'static str> {
        let mut targets = Vec::new();
        for (kind, selected) in [
            (Kind::Mic, studio.microphone),
            (Kind::Desktop, studio.desktop_audio),
        ] {
            if selected {
                targets.push((kind, kind.inspect(root, stop)?));
            }
        }
        if targets.is_empty() || (targets.len() == 2 && targets[0].1 == targets[1].1) {
            return Err(MISSING);
        }
        check(stop)?;
        let (tx, rx) = mpsc::sync_channel(100);
        let close = Arc::new(AtomicBool::new(false));
        let abort = close.clone();
        let cancel = stop.clone();
        let runtime = root.to_owned();
        let worker = thread::Builder::new()
            .name("aster-studio-audio".into())
            .spawn(move || {
                let mut inputs = Vec::new();
                for (kind, serial) in targets {
                    if set(&abort) || set(&cancel) {
                        return Ok(());
                    }
                    inputs.push(kind.open(&runtime, serial)?);
                }
                let mut deadline = Instant::now() + LIMIT;
                while !set(&abort) && !set(&cancel) {
                    let mut complete = true;
                    for input in &mut inputs {
                        complete &= input.read()?;
                    }
                    if !complete {
                        if Instant::now() >= deadline {
                            return Err(FAILED);
                        }
                        thread::sleep(Duration::from_millis(4));
                        continue;
                    }
                    let mut chunk = inputs[0].data.clone();
                    if inputs.len() == 2 {
                        mix(&mut chunk[..], &inputs[1].data[..]);
                    }
                    for input in &mut inputs {
                        input.used = 0;
                    }
                    if set(&abort) || set(&cancel) {
                        break;
                    }
                    tx.try_send(chunk).map_err(|_| FAILED)?;
                    deadline = Instant::now() + LIMIT;
                }
                // A device can exit between the last read and Stop. Check
                // child status without reading any samples past that point.
                for input in &mut inputs {
                    input.alive()?;
                }
                Ok(())
            })
            .map_err(|_| FAILED)?;
        let mut feed = Self {
            rx,
            first: None,
            close,
            worker: Some(worker),
            count: 0,
        };
        // Complete device startup before the video worker refreshes frame
        // zero. Keep the first samples for the encoder's normal packet order.
        feed.first = feed.receive(stop)?;
        check(stop)?;
        Ok(feed)
    }

    /// Called on the recording worker before any output can be published.
    /// Stop and a disappearing video source can both hide a just-disconnected
    /// channel. The audio worker's exit status is still authoritative.
    pub fn finish(&mut self) -> Result<(), &'static str> {
        self.close.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| FAILED)??;
        }
        Ok(())
    }

    pub fn emitted(&self) -> Duration {
        Duration::from_millis(self.count * 20)
    }

    fn receive(&mut self, stop: &AtomicBool) -> Result<Option<Chunk>, &'static str> {
        loop {
            match self.rx.try_recv() {
                Ok(chunk) => return Ok(Some(chunk)),
                Err(TryRecvError::Disconnected) => {
                    self.finish()?;
                    if !set(stop) {
                        return Err(FAILED);
                    }
                    return if self.count == 0 {
                        Err(CANCELED)
                    } else {
                        Ok(None)
                    };
                }
                Err(_) if self.count > 0 => return Ok(None),
                Err(_) if set(stop) => return Err(CANCELED),
                Err(_) => thread::sleep(Duration::from_millis(4)),
            }
        }
    }

    pub fn packet(&mut self, stop: &AtomicBool) -> Result<Option<(u64, Chunk)>, &'static str> {
        let chunk = match self.first.take() {
            Some(first) => first,
            None => match self.receive(stop)? {
                Some(next) => next,
                None => return Ok(None),
            },
        };
        let ms = self.count * 20;
        self.count += 1;
        Ok(Some((ms, chunk)))
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        // On cancellation or a previous failure there will be no publication.
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_does_not_hide_a_disconnected_audio_error() {
        for status in [Ok(()), Err(MIC), Err(DESKTOP)] {
            let (tx, rx) = mpsc::sync_channel(1);
            drop(tx);
            let mut feed = Feed {
                rx,
                first: None,
                close: Arc::default(),
                worker: Some(thread::spawn(move || status)),
                count: 1,
            };
            let stopped = AtomicBool::new(true);
            assert_eq!(
                feed.packet(&stopped).map(|p| p.is_some()),
                status.map(|_| false)
            );
            assert!(feed.worker.is_none());
        }
    }

    #[test]
    #[ignore = "synthetic capture fixture requires FFmpeg with VP8 and Opus"]
    fn audio_error_racing_stop_or_video_loss_blocks_publication() {
        use super::super::{capture, encoder::Encoder, Backend, Frame, Options, Output};
        for action in ["stop", "loss", "discard"] {
            let root = tempfile::tempdir().unwrap();
            let output = Output::new(root.path()).unwrap();
            let studio = Studio {
                microphone: true,
                ..Default::default()
            };
            let mut encoder = Encoder::begin(
                Some(&output),
                128,
                96,
                Options::default(),
                studio,
                &Backend::Software,
            )
            .unwrap();
            // Simulate an audio read that fails just as video shuts down.
            // The channel is still open until the recorder requests close.
            let (tx, rx) = mpsc::sync_channel(1);
            let close = Arc::new(AtomicBool::new(false));
            let closing = close.clone();
            encoder.sound = Some(Feed {
                rx,
                first: Some(Box::new([0; PACKET])),
                close,
                count: 0,
                worker: Some(thread::spawn(move || {
                    while !set(&closing) {
                        thread::sleep(Duration::from_millis(1));
                    }
                    drop(tx);
                    Err(MIC)
                })),
            });
            let stop = AtomicBool::new(false);
            let discard = AtomicBool::new(false);
            let frame = Frame {
                width: 128,
                height: 96,
                rgba: [255, 0, 0, 255].repeat(128 * 96),
            };
            let result = capture(
                &mut encoder,
                &stop,
                &discard,
                frame,
                || {},
                |_| {
                    match action {
                        "stop" => stop.store(true, Ordering::Release),
                        "discard" => discard.store(true, Ordering::Release),
                        _ => (),
                    }
                    Err("Source unavailable")
                },
            );
            assert_eq!(
                result,
                Err(if action == "discard" { CANCELED } else { MIC })
            );
            drop(encoder);
            drop(output);
            assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn targets_are_exact_unambiguous_and_never_swap_source_and_sink() {
        let mic="id 27, type PipeWire:Interface:Node\n * media.class = \"Audio/Source\"\n * node.name = \"test\"\n * object.serial = \"411\"";
        let speaker = mic.replace("Source", "Sink");
        assert_eq!(Kind::Mic.serial(mic), Some(411));
        assert_eq!(Kind::Desktop.serial(&speaker), Some(411));
        assert_eq!(Kind::Desktop.serial(mic), None);
        assert_eq!(Kind::Mic.serial(&speaker), None);
        for bad in [
            mic.replace("411", "0"),
            mic.replace("test", "test.monitor"),
            format!("{mic}\n * object.serial = \"84\""),
            mic.replace("411", "--help"),
        ] {
            assert_eq!(Kind::Mic.serial(&bad), None);
        }
        let stop = Arc::new(AtomicBool::default());
        assert!(Feed::start(Studio::default(), &stop).unwrap().is_none());
        assert!(matches!(
            Feed::start(
                Studio {
                    microphone: true,
                    ..Studio::default()
                },
                &stop
            ),
            Err(MISSING)
        ));
    }

    #[test]
    fn mix_samples_without_clipping_or_wrapping() {
        let mut a = [i16::MAX, i16::MIN, i16::MAX, 500, -1000].map(i16::to_le_bytes);
        let b = [i16::MAX, i16::MIN, i16::MIN, 200, -500].map(i16::to_le_bytes);
        mix(a.as_flattened_mut(), b.as_flattened());
        assert_eq!(
            a.map(i16::from_le_bytes),
            [i16::MAX, i16::MIN, 0, 350, -750]
        );
    }
}
