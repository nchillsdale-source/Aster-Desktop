//! Send only the chosen RGBA pixels to one fixed encoder. A seekable output
//! descriptor lets FFmpeg finalize WebM duration and cues without giving the
//! subprocess a filename. The socket limits outstanding data to a few pages.
use super::{check, Options, Output, Quality, FAILED, FFMPEG, NEEDS, STALLED};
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
    fn encoding(self, width: u32, height: u32, fps: u32) -> (u64, u8) {
        let rate =
            (u64::from(width) * u64::from(height) * u64::from(fps) / 9).clamp(800_000, 32_000_000);
        match self {
            Self::SmallerFile => (rate / 3, 32),
            Self::Balanced => (rate, 13),
            Self::HighDetail => (rate * 2, 7),
        }
    }
}

pub(super) struct Encoder {
    pub fps: u32,
    child: Child,
    input: Option<UnixStream>,
}

impl Encoder {
    pub fn new(
        output: &Output,
        width: u32,
        height: u32,
        options: Options,
    ) -> Result<Self, &'static str> {
        let (input, reader) = UnixStream::pair().map_err(|_| FAILED)?;
        input
            .set_write_timeout(Some(Duration::from_millis(40)))
            .map_err(|_| FAILED)?;
        let options = options.normalized();
        let fps = options.fps;
        let (w, h) = options.dimensions(width, height);
        let (rate, crf) = options.quality.encoding(w, h, fps);
        let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 6));
        let mut command = Command::new(FFMPEG);
        command
            .env_clear()
            .current_dir("/")
            .stdin(OwnedFd::from(reader))
            .stdout(output.writer()?)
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
            ])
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
            ])
            .args(["-an", "-sn", "-dn", "-c:v", "libvpx", "-pix_fmt", "yuv420p"]);
        // The input header and frame bytes still describe the native crop.
        // Never resample the whole screen before the privacy boundary.
        if (w, h) != (width, height) {
            command.args(["-vf", &format!("scale={w}:{h}:flags=bicubic,setsar=1")]);
        }
        let child = command
            .args(["-threads", &threads.to_string(), "-lag-in-frames", "0"])
            .args([
                "-deadline",
                "realtime",
                "-cpu-used",
                "8",
                "-g",
                &(2 * fps).to_string(),
            ])
            .args(["-b:v", &rate.to_string(), "-crf", &crf.to_string()])
            .args(["-fps_mode", "passthrough", "-enc_time_base:v", "1:1000"])
            .args(["-f", "webm", "-fd", "1", "fd:"])
            .spawn()
            .map_err(|_| NEEDS)?;
        let mut encoder = Self {
            child,
            input: Some(input),
            fps,
        };
        let header = header(width, height, fps);
        encoder
            .input
            .as_mut()
            .unwrap()
            .write_all(&header)
            .map_err(|_| NEEDS)?;
        Ok(encoder)
    }

    /// The desktop can stay still for hours without another write. Detect
    /// a codec or storage failure promptly even during that quiet period.
    pub fn running(&mut self) -> Result<(), &'static str> {
        match self.child.try_wait() {
            Ok(None) => Ok(()),
            _ => Err(FAILED),
        }
    }

    /// A stalled writer cannot keep capturing. A discard interrupts even
    /// a partially sent frame. A normal stop lets the last frame finish.
    pub fn frame(
        &mut self,
        rgba: &[u8],
        time: Duration,
        discard: &AtomicBool,
    ) -> Result<(), &'static str> {
        let header = cluster(rgba.len(), time.as_millis() as u64);
        let input = self.input.as_mut().ok_or(FAILED)?;
        let deadline = Instant::now() + WRITE_LIMIT;
        for mut bytes in [header.as_slice(), rgba] {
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
                        ) => {}
                    Err(_) => return Err(FAILED),
                }
            }
        }
        Ok(())
    }

    pub fn finish(mut self, discard: &AtomicBool) -> Result<(), &'static str> {
        // EOF tells the muxer to write the seek index and final duration.
        self.input.take();
        let deadline = Instant::now() + DRAIN_LIMIT;
        loop {
            check(discard)?;
            if let Some(status) = self.child.try_wait().map_err(|_| FAILED)? {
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

impl Drop for Encoder {
    fn drop(&mut self) {
        // Includes aborted captures, short writes, panics and timeouts.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Rawvideo on a pipe loses capture timestamps. Give each frame a minimal
// Matroska envelope instead, so a dropped refresh, a static desktop and a
// clock adjustment all keep their original duration. Only the encoder sees
// this in-memory stream. No scratch file ever contains raw pixels.
fn prefix(out: &mut Vec<u8>, id: u32, size: usize) {
    let bytes = id.to_be_bytes();
    out.extend_from_slice(&bytes[(id.leading_zeros() / 8) as usize..]);
    // An eight-byte EBML size starts with one marker bit after seven zeros.
    out.extend_from_slice(&((1u64 << 56) | size as u64).to_be_bytes());
}

fn field(out: &mut Vec<u8>, id: u32, data: &[u8]) {
    prefix(out, id, data.len());
    out.extend_from_slice(data);
}

fn header(width: u32, height: u32, fps: u32) -> Vec<u8> {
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
    field(&mut out, 0x1654ae6b, &tracks);
    out
}

fn cluster(bytes: usize, timestamp: u64) -> Vec<u8> {
    let mut block = Vec::with_capacity(32);
    field(&mut block, 0xe7, &timestamp.to_be_bytes());
    prefix(&mut block, 0xa3, 4 + bytes);
    block.extend_from_slice(&[0x81, 0, 0, 0x80]); // Track 1, relative time 0, keyframe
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
            child: Command::new("/usr/bin/sleep")
                .arg("8")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
            input: Some(input),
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
