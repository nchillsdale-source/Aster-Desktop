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
use serde::{Deserialize, Serialize};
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Quality {
    SmallerFile,
    HighDetail,
    #[default]
    #[serde(other)]
    Balanced,
}

/// A snapshot of the video controls at confirmation. The scale is a
/// percentage of the selected pixels, independent of desktop UI scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Options {
    pub quality: Quality,
    pub scale: u32,
    pub fps: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quality: Quality::Balanced,
            scale: 100,
            fps: 30,
        }
    }
}

impl Options {
    pub const SCALES: [u32; 3] = [100, 75, 50];
    pub const RATES: [u32; 4] = [15, 24, 30, 60];

    pub fn normalized(mut self) -> Self {
        if !Self::SCALES.contains(&self.scale) {
            self.scale = Self::default().scale;
        }
        if !Self::RATES.contains(&self.fps) {
            self.fps = Self::default().fps;
        }
        self
    }

    pub fn dimensions(self, width: u32, height: u32) -> (u32, u32) {
        let scale = u64::from(self.normalized().scale);
        let pixels = |n: u32| ((u64::from(n) * scale + 50) / 100).max(1) as u32;
        (pixels(width), pixels(height))
    }
}

pub(super) struct Request {
    pub source: String,
    pub cursor: bool,
    pub options: Options,
    pub folder: PathBuf,
    /// Pixel coordinates within the captured source, before encoding.
    pub region: Option<frames::Region>,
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

/// The capture reader has already checked and packed the selection.
/// VP8 stores each coded dimension in fourteen bits.
fn validate(frame: &Frame) -> Result<(), &'static str> {
    if !(1..=16_383).contains(&frame.width) || !(1..=16_383).contains(&frame.height) {
        return Err(AREA);
    }
    if frame.rgba.len() != (frame.width * frame.height * 4) as usize {
        return Err(LOST);
    }
    Ok(())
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
    let first = stream
        .next_reuse(&stop, Vec::new(), request.region)
        .map_err(|error| {
            if error == frames::CHANGED {
                RESIZE
            } else {
                error
            }
        })?;
    validate(&first)?;
    check(&stop)?;
    check(&discard)?;
    let mut encoder = Encoder::new(&output, first.width, first.height, request.options)?;
    let reason = capture(&mut encoder, &stop, &discard, first, started, |storage| {
        let frame = stream.next_reuse(&stop, storage, request.region)?;
        Ok((frame, stream.unchanged()))
    })?;
    // Release the compositor session before waiting for the last packets.
    drop(stream);
    encoder.finish(&discard)?;
    output.publish(&discard).map(|path| (path, reason))
}

fn capture(
    encoder: &mut Encoder,
    stop: &AtomicBool,
    discard: &AtomicBool,
    frame: Frame,
    started: impl FnOnce(),
    mut next: impl FnMut(Vec<u8>) -> Result<(Frame, bool), &'static str>,
) -> Result<Option<&'static str>, &'static str> {
    let period = Duration::from_secs_f64(1. / f64::from(encoder.fps));
    let size = (frame.width, frame.height);
    let mut storage = Vec::new();
    let mut last = Duration::ZERO;
    // Retain one completed frame so a stop in the middle of a long, static
    // scene can extend playback to the actual stop time without recapturing.
    encoder.frame(&frame.rgba, last, discard)?;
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
        let (frame, unchanged) = match captured {
            Ok(pair) => pair,
            Err(frames::CHANGED) => break Some(CHANGED),
            Err(_) => break Some(LOST),
        };
        if (frame.width, frame.height) != size {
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
        if frame.rgba.len() != previous.len() {
            break Some(LOST);
        }
        // A compositor may conservatively mark the whole output dirty.
        // This also suppresses damage outside a selected recording area.
        if frame.rgba == previous {
            storage = frame.rgba;
            continue;
        }
        encoder.frame(&frame.rgba, elapsed, discard)?;
        last = elapsed;
        storage = std::mem::replace(&mut previous, frame.rgba);
    };
    let end = start.elapsed().saturating_sub(period);
    if end >= last + period / 2 {
        encoder.frame(&previous, end, discard)?;
    }
    Ok(reason)
}
