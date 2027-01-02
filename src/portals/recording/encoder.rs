//! Send only the chosen RGBA pixels and explicitly requested PCM samples to
//! FFmpeg. A seekable output descriptor lets FFmpeg finalize duration and
//! cues without a filename. Replays use a bounded stream in memory instead.
use super::{
    audio, check, replay, Backend, Options, Output, Quality, Studio, FAILED, FFMPEG, NEEDS, STALLED,
};
use std::{
    io::{ErrorKind, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, Stdio},
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

const WRITE_LIMIT: Duration = Duration::from_secs(4);
const DRAIN_LIMIT: Duration = Duration::from_secs(8);

impl Quality {
    /// VP8 constrained quality uses both a target bitrate and a quality
    /// level (lower is sharper). Keep the original encoder settings for
    /// Balanced. Budget for the encoded pixels, not the whole desktop.
    pub(super) fn encoding(self, width: u32, height: u32, fps: u32) -> (u64, u8) {
        let rate =
            (u64::from(width) * u64::from(height) * u64::from(fps) / 9).clamp(800_000, 32_000_000);
        match self {
            Self::SmallerFile => (rate / 3, 32),
            Self::Balanced => (rate, 13),
            Self::HighDetail => (rate * 2, 7),
        }
    }
}

pub(super) struct Process(pub Child);

impl Process {
    pub fn finish(&mut self, discard: &AtomicBool) -> Result<(), &'static str> {
        let deadline = Instant::now() + DRAIN_LIMIT;
        loop {
            check(discard)?;
            if let Some(status) = self.0.try_wait().map_err(|_| FAILED)? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(FAILED)
                };
            }
            if Instant::now() >= deadline {
                return Err(STALLED);
            }
            thread::sleep(Duration::from_millis(15));
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // Also covers aborted captures, short writes, panics and timeouts.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) struct Encoder {
    pub fps: u32,
    child: Process,
    input: Option<UnixStream>,
    collector: Option<replay::Collector>,
    pub sound: Option<audio::Feed>,
}

impl Encoder {
    #[cfg(test)]
    pub fn new(
        output: &Output,
        width: u32,
        height: u32,
        options: Options,
    ) -> Result<Self, &'static str> {
        Self::begin(
            Some(output),
            width,
            height,
            options,
            Studio::default(),
            &Backend::Software,
        )
    }

    pub fn begin(
        output: Option<&Output>,
        width: u32,
        height: u32,
        options: Options,
        studio: Studio,
        backend: &Backend,
    ) -> Result<Self, &'static str> {
        let (input, reader) = UnixStream::pair().map_err(|_| FAILED)?;
        input
            .set_write_timeout(Some(Duration::from_millis(40)))
            .map_err(|_| FAILED)?;
        let options = options.normalized();
        let fps = options.fps;
        let mut command = Command::new(FFMPEG);
        command
            .env_clear()
            .current_dir("/")
            .stdin(OwnedFd::from(reader))
            .stderr(Stdio::null())
            .args([
                "-nostdin",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-loglevel",
                "error",
                "-filter_threads",
                "2",
            ]);
        backend.device(&mut command);
        command
            .args(["-probesize", "32", "-analyzeduration", "1", "-threads", "1"])
            .args(["-thread_queue_size", "1", "-protocol_whitelist", "pipe"])
            .args([
                "-f",
                "matroska",
                "-i",
                "pipe:0",
                "-map",
                "0:v:0",
                "-map_metadata",
                "-1",
                "-sn",
                "-dn",
            ]);
        if studio.audio() {
            command.args(["-map", "0:a:0", "-c:a", "libopus", "-b:a", "128k"]);
        } else {
            command.arg("-an");
        }
        backend.configure(&mut command, width, height, options, studio.replay());
        if studio.replay() {
            command
                .stdout(Stdio::piped())
                .args([
                    "-f",
                    "matroska",
                    "-live",
                    "1",
                    "-write_crc32",
                    "0",
                    "-flush_packets",
                    "1",
                ])
                .args([
                    "-cluster_time_limit",
                    "1000",
                    "-cluster_size_limit",
                    "4194304",
                    "pipe:1",
                ]);
        } else {
            command.stdout(output.ok_or(FAILED)?.writer()?).args([
                "-f",
                backend.container(),
                "-fd",
                "1",
                "fd:",
            ]);
        }
        let mut child = Process(command.spawn().map_err(|_| NEEDS)?);
        let collector = if studio.replay() {
            Some(replay::collect(
                child.0.stdout.take().ok_or(FAILED)?,
                studio.replay_seconds,
                backend.clone(),
            )?)
        } else {
            None
        };
        let mut encoder = Self {
            child,
            input: Some(input),
            fps,
            collector,
            sound: None,
        };
        let header = header(width, height, fps, studio.audio());
        encoder
            .input
            .as_mut()
            .unwrap()
            .write_all(&header)
            .map_err(|_| NEEDS)?;
        Ok(encoder)
    }

    pub fn needs_heartbeat(&self) -> bool {
        self.sound.is_some() || self.collector.is_some()
    }

    /// The desktop can stay still for hours without another write. Detect
    /// a codec or storage failure promptly even during that quiet period.
    pub fn running(&mut self) -> Result<(), &'static str> {
        match self.child.0.try_wait() {
            Ok(None) => Ok(()),
            _ => Err(FAILED),
        }
    }

    pub fn frame(
        &mut self,
        rgba: &[u8],
        time: Duration,
        discard: &AtomicBool,
    ) -> Result<(), &'static str> {
        self.packet(0x81, rgba, time.as_millis() as u64, discard)
    }

    pub fn packet(
        &mut self,
        track: u8,
        bytes: &[u8],
        ms: u64,
        discard: &AtomicBool,
    ) -> Result<(), &'static str> {
        let header = cluster(track, bytes.len(), ms);
        let input = self.input.as_mut().ok_or(FAILED)?;
        send(input, &header, discard)?;
        send(input, bytes, discard)
    }

    pub fn audio(&mut self, stop: &AtomicBool, discard: &AtomicBool) -> Result<(), &'static str> {
        // A bounded batch gives the video loop a chance to run even when
        // draining a backlog after an expensive keyframe.
        for _ in 0..100 {
            check(discard)?;
            let Some(sound) = self.sound.as_mut() else {
                break;
            };
            let Some((ms, bytes)) = sound.packet(stop)? else {
                break;
            };
            self.packet(0x82, &bytes[..], ms, discard)?;
        }
        Ok(())
    }

    pub fn finish_audio(&mut self, discard: &AtomicBool) -> Result<(), &'static str> {
        if let Some(mut sound) = self.sound.take() {
            let status = sound.finish();
            check(discard)?;
            status?;
        }
        Ok(())
    }

    pub fn finish(mut self, discard: &AtomicBool) -> Result<Option<replay::Clip>, &'static str> {
        self.finish_audio(discard)?;
        // EOF tells the muxer to write the seek index and final duration.
        self.input.take();
        self.child.finish(discard)?;
        self.collector
            .take()
            .map(|worker| worker.join().map_err(|_| FAILED)?)
            .transpose()
    }
}

/// A stalled writer cannot keep capturing. A discard interrupts even a
/// partially sent frame. A normal stop lets the last frame finish.
pub(super) fn send(
    input: &mut UnixStream,
    mut bytes: &[u8],
    discard: &AtomicBool,
) -> Result<(), &'static str> {
    let deadline = Instant::now() + WRITE_LIMIT;
    while !bytes.is_empty() {
        check(discard)?;
        if Instant::now() >= deadline {
            return Err(STALLED);
        }
        match input.write(bytes) {
            Ok(0) => return Err(FAILED),
            Ok(count) => bytes = &bytes[count..],
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue
            }
            Err(_) => return Err(FAILED),
        }
    }
    Ok(())
}

// Rawvideo on a pipe loses capture timestamps. Give each frame a minimal
// Matroska envelope instead, so a dropped refresh, a static desktop and a
// clock adjustment all keep their original duration. Only the encoder sees
// this in-memory stream. No scratch file ever contains raw pixels.
pub(super) fn prefix(out: &mut Vec<u8>, id: u32, size: usize) {
    let bytes = id.to_be_bytes();
    out.extend_from_slice(&bytes[(id.leading_zeros() / 8) as usize..]);
    // An eight-byte EBML size starts with one marker bit after seven zeros.
    out.extend_from_slice(&((1u64 << 56) | size as u64).to_be_bytes());
}

pub(super) fn field(out: &mut Vec<u8>, id: u32, data: &[u8]) {
    prefix(out, id, data.len());
    out.extend_from_slice(data);
}

fn header(width: u32, height: u32, fps: u32, audio: bool) -> Vec<u8> {
    let mut ebml = Vec::new();
    field(&mut ebml, 0x4282, b"matroska");
    field(&mut ebml, 0x4287, &[4]);
    field(&mut ebml, 0x4285, &[2]);
    let mut out = Vec::new();
    field(&mut out, 0x1a45dfa3, &ebml);
    out.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]); // Unknown-length Segment
    let mut info = Vec::new();
    field(&mut info, 0x2ad7b1, &1_000_000u32.to_be_bytes()); // One millisecond per tick
    field(&mut info, 0x4d80, b"Aster");
    field(&mut info, 0x5741, b"Aster");
    field(&mut out, 0x1549a966, &info);
    let mut video = Vec::new();
    field(&mut video, 0xb0, &width.to_be_bytes());
    field(&mut video, 0xba, &height.to_be_bytes());
    field(&mut video, 0x2eb524, b"RGBA");
    let mut track = Vec::new();
    field(&mut track, 0xd7, &[1]); // Number
    field(&mut track, 0x73c5, &[1]); // UID
    field(&mut track, 0x83, &[1]); // Video
    field(
        &mut track,
        0x23e383,
        &(1_000_000_000u32 / fps).to_be_bytes(),
    );
    field(&mut track, 0x86, b"V_UNCOMPRESSED");
    field(&mut track, 0xe0, &video);
    let mut tracks = Vec::new();
    field(&mut tracks, 0xae, &track);
    if audio {
        let mut sound = Vec::new();
        field(&mut sound, 0xb5, &48_000f64.to_be_bytes());
        field(&mut sound, 0x9f, &[2]);
        field(&mut sound, 0x6264, &[16]);
        let mut track = Vec::new();
        field(&mut track, 0xd7, &[2]);
        field(&mut track, 0x73c5, &[2]);
        field(&mut track, 0x83, &[2]);
        field(&mut track, 0x86, b"A_PCM/INT/LIT");
        field(&mut track, 0xe1, &sound);
        field(&mut tracks, 0xae, &track);
    }
    field(&mut out, 0x1654ae6b, &tracks);
    out
}

fn cluster(track: u8, bytes: usize, timestamp: u64) -> Vec<u8> {
    let mut block = Vec::with_capacity(32);
    field(&mut block, 0xe7, &timestamp.to_be_bytes());
    prefix(&mut block, 0xa3, 4 + bytes);
    block.extend_from_slice(&[track, 0, 0, 0x80]); // Selected track, relative time 0, keyframe
    let mut out = Vec::with_capacity(48);
    prefix(&mut out, 0x1f43b675, block.len() + bytes);
    out.extend_from_slice(&block);
    out
}

#[cfg(test)]
mod tests {
    use super::super::CANCELED;
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn quality_changes_both_vp8_controls_and_preserves_the_default() {
        use Quality::*;
        assert_eq!(Balanced.encoding(3440, 1440, 30), (16_512_000, 13));
        assert_eq!(Balanced.encoding(8, 8, 15), (800_000, 13));
        assert_eq!(Balanced.encoding(7680, 4320, 60), (32_000_000, 13));
        for (w, h) in [(1, 1), (1920, 1080), (3440, 1440), (16383, 16383)] {
            for fps in Options::RATES {
                let (small, a) = SmallerFile.encoding(w, h, fps);
                let (normal, b) = Balanced.encoding(w, h, fps);
                let (high, c) = HighDetail.encoding(w, h, fps);
                assert!(small < normal && normal < high);
                assert!(a > b && b > c);
            }
        }
    }

    #[test]
    fn discard_interrupts_a_blocked_encoder_write() {
        let (input, _blocked) = UnixStream::pair().unwrap();
        input
            .set_write_timeout(Some(Duration::from_millis(40)))
            .unwrap();
        let mut encoder = Encoder {
            fps: 30,
            child: Process(
                Command::new("/usr/bin/sleep")
                    .arg("8")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            ),
            input: Some(input),
            collector: None,
            sound: None,
        };
        let discard = AtomicBool::new(false);
        let time = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                discard.store(true, Ordering::Release);
            });
            let frame = vec![0; 8 * 1024 * 1024];
            assert_eq!(
                encoder.frame(&frame, Duration::ZERO, &discard),
                Err(CANCELED)
            );
        });
        drop(encoder);
        assert!(time.elapsed() < Duration::from_secs(2));
    }
}
