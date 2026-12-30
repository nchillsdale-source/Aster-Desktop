//! Silent, user-initiated recording. The caller checks session permissions
//! and runs this on a worker. Never queue frames faster than the encoder can
//! accept them, and never stretch a slow capture into a shorter, faster film.
mod encoder;
mod output;
#[cfg(test)]
mod tests;

use super::frames::{self, Frame};
use encoder::Encoder;
use output::Output;
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const FFMPEG: &str = "/usr/bin/ffmpeg";
const NEEDS: &str = "Recording needs FFmpeg with the VP8 encoder.";
const SAVE: &str = "Could not save the recording. Check the Videos folder and free space.";
const STALLED: &str = "The encoder stopped responding.";
const CANCELED: &str = "Recording canceled.";
const AREA: &str = "Choose a recording area within the selected screen.";
const RESIZE: &str = "The screen size changed. Select the area again.";
const CHANGED: &str = "Recording stopped because the capture size changed.";
const LOST: &str = "Recording stopped because the source became unavailable.";
const FAILED: &str = "Could not encode the recording. Check FFmpeg and free space.";

pub(super) struct Request {
    pub source: String,
    pub cursor: bool,
    pub fps: u32,
    pub folder: PathBuf,
    /// Pixel coordinates within the captured source, before encoding.
    pub crop: Option<(u32, u32, u32, u32)>,
    pub source_size: Option<(u32, u32)>,
}

pub(super) fn available() -> bool {
    Path::new(FFMPEG)
        .metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn set(flag: &AtomicBool) -> bool {
    flag.load(Ordering::Acquire)
}

fn check(discard: &AtomicBool) -> Result<(), &'static str> {
    if set(discard) {
        Err(CANCELED)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Area {
    size: (u32, u32),
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Area {
    fn new(request: &Request, frame: &Frame) -> Result<Self, &'static str> {
        let size = (frame.width, frame.height);
        if request.source_size.is_some_and(|expected| expected != size) {
            return Err(RESIZE);
        }
        let (x, y, width, height) = request.crop.unwrap_or((0, 0, frame.width, frame.height));
        // VP8 stores each coded dimension in fourteen bits.
        if !(1..=16_383).contains(&width)
            || !(1..=16_383).contains(&height)
            || x.checked_add(width).is_none_or(|n| n > frame.width)
            || y.checked_add(height).is_none_or(|n| n > frame.height)
        {
            return Err(AREA);
        }
        Ok(Self {
            size,
            x,
            y,
            width,
            height,
        })
    }

    /// Pack only the selected rows into the front of the reusable capture
    /// buffer. Pixels outside the selection never reach the subprocess.
    fn pixels(self, frame: &mut Frame) -> Result<&[u8], &'static str> {
        if (frame.width, frame.height) != self.size {
            return Err(CHANGED);
        }
        let stride = frame.width as usize * 4;
        if stride.checked_mul(frame.height as usize) != Some(frame.rgba.len()) {
            return Err(LOST);
        }
        let offset = self.y as usize * stride + self.x as usize * 4;
        let row = self.width as usize * 4;
        let len = row * self.height as usize;
        if stride == row {
            if offset != 0 {
                frame.rgba.copy_within(offset..offset + len, 0);
            }
        } else {
            for y in 0..self.height as usize {
                let start = offset + stride * y;
                frame.rgba.copy_within(start..start + row, y * row);
            }
        }
        Ok(&frame.rgba[..len])
    }
}

type Report = (PathBuf, Option<&'static str>);

pub(super) fn run(
    request: Request,
    stop: Arc<AtomicBool>,
    discard: Arc<AtomicBool>,
    started: impl FnOnce(),
) -> Result<Report, &'static str> {
    check(&stop)?;
    check(&discard)?;
    if !available() {
        return Err(NEEDS);
    }
    let output = Output::new(&request.folder)?;
    let mut stream = frames::open(&request.source, request.cursor, &stop)?;
    let first = stream.next(&stop)?;
    let area = Area::new(&request, &first)?;
    check(&stop)?;
    check(&discard)?;
    let fps = request.fps.clamp(1, 60);
    let mut encoder = Encoder::new(&output, area.width, area.height, fps)?;
    let reason = capture(
        &mut encoder,
        &stop,
        &discard,
        first,
        area,
        started,
        |storage| {
            let frame = stream.next_reuse(&stop, storage)?;
            Ok((frame, stream.unchanged()))
        },
    )?;
    // Release the compositor session before waiting for the last packets.
    drop(stream);
    encoder.finish(&discard)?;
    output.publish(&discard).map(|path| (path, reason))
}

fn capture(
    encoder: &mut Encoder,
    stop: &AtomicBool,
    discard: &AtomicBool,
    mut frame: Frame,
    area: Area,
    started: impl FnOnce(),
    mut next: impl FnMut(Vec<u8>) -> Result<(Frame, bool), &'static str>,
) -> Result<Option<&'static str>, &'static str> {
    let period = Duration::from_secs_f64(1. / f64::from(encoder.fps));
    let pixels = area.width as usize * area.height as usize * 4;
    let mut storage = Vec::new();
    let mut last = Duration::ZERO;
    // Retain one completed frame so a stop in the middle of a long, static
    // scene can extend playback to the actual stop time without recapturing.
    encoder.frame(area.pixels(&mut frame)?, last, discard)?;
    let mut previous = frame.rgba;
    check(discard)?;
    encoder.running()?;
    let start = Instant::now();
    let mut deadline = start + period;
    started();
    let reason = loop {
        check(discard)?;
        if set(stop) {
            break None;
        }
        let delay = deadline.saturating_duration_since(Instant::now());
        if !delay.is_zero() {
            thread::sleep(delay.min(Duration::from_millis(15)));
            continue;
        }
        deadline = Instant::now() + period;
        encoder.running()?;
        let captured = next(storage);
        check(discard)?;
        if set(stop) {
            break None;
        }
        let (mut frame, unchanged) = match captured {
            Ok(pair) => pair,
            Err(frames::CHANGED) => break Some(CHANGED),
            Err(_) => break Some(LOST),
        };
        if (frame.width, frame.height) != area.size {
            break Some(CHANGED);
        }
        if unchanged {
            // Wayland can wait for damage indefinitely. Don't spend CPU or
            // disk bandwidth continuously encoding the exact same pixels.
            storage = frame.rgba;
            continue;
        }
        // A pending Wayland response can arrive just before the next
        // request is due. Keep the integer timecodes strictly increasing.
        let elapsed = start.elapsed().max(last + Duration::from_millis(1));
        let Ok(bytes) = area.pixels(&mut frame) else {
            break Some(LOST);
        };
        // A compositor may conservatively mark the whole output dirty.
        // This also suppresses damage outside a selected recording area.
        if bytes == &previous[..pixels] {
            storage = frame.rgba;
            continue;
        }
        encoder.frame(bytes, elapsed, discard)?;
        last = elapsed;
        storage = std::mem::replace(&mut previous, frame.rgba);
    };
    let end = start.elapsed().saturating_sub(period);
    if end >= last + period / 2 {
        encoder.frame(&previous[..pixels], end, discard)?;
    }
    Ok(reason)
}
