//! User-initiated recording, silent until audio is explicitly selected.
//! The caller checks session permissions and runs this on a worker. Never
//! queue frames faster than the encoder can accept them, and never turn a
//! slow capture into a shorter, faster film.
mod audio;
mod backend;
mod encoder;
mod output;
mod replay;
#[cfg(test)]
mod tests;

use super::frames::{self, Frame};
pub(super) use backend::Backend;
use encoder::Encoder;
pub(crate) use output::Output as ClipOutput;
use output::Output;
pub(super) use replay::Clip;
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
const AUDIO_ENCODER: &str =
    "Could not encode audio and video. Check free space and FFmpeg with Opus, or turn audio off.";
const HARDWARE_ENCODER: &str =
    "Hardware recording failed. Check free space or turn off hardware encoding and try again.";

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

/// Additional controls live together in capture.json. Loading old profiles
/// leaves all optional inputs and replay disabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Studio {
    pub microphone: bool,
    pub desktop_audio: bool,
    pub hardware: bool,
    pub replay_seconds: u32,
}

impl Studio {
    pub const LENGTHS: [u32; 4] = [0, 10, 30, 60];

    pub fn normalized(mut self) -> Self {
        if !Self::LENGTHS.contains(&self.replay_seconds) {
            self.replay_seconds = 0;
        }
        self
    }

    pub fn audio(self) -> bool {
        self.microphone || self.desktop_audio
    }
    pub fn replay(self) -> bool {
        self.replay_seconds > 0
    }
}

pub(super) struct Request {
    pub source: String,
    pub cursor: bool,
    pub studio: Studio,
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

fn startup_error(error: &'static str) -> &'static str {
    if error == frames::CHANGED {
        RESIZE
    } else {
        error
    }
}

/// The initial frame establishes the exact encoder dimensions. After a GPU
/// probe or audio startup those pixels can be several seconds old. Reuse
/// their storage for the latest damage on the same source. The Wayland
/// reader waits at most 33 ms and preserves the pixels of a static screen.
fn refresh_first(
    initial: Frame,
    stop: &AtomicBool,
    next: impl FnOnce(Vec<u8>) -> Result<Frame, &'static str>,
) -> Result<Frame, &'static str> {
    check(stop)?;
    let size = (initial.width, initial.height);
    let frame = next(initial.rgba).map_err(startup_error)?;
    check(stop)?;
    if (frame.width, frame.height) != size {
        return Err(RESIZE);
    }
    validate(&frame)?;
    Ok(frame)
}

pub(super) enum Report {
    Saved(PathBuf, Option<&'static str>, Backend),
    Buffered(Clip),
}

pub(super) fn run(
    request: Request,
    stop: Arc<AtomicBool>,
    discard: Arc<AtomicBool>,
    started: impl FnOnce(Backend),
) -> Result<Report, &'static str> {
    check(&stop)?;
    check(&discard)?;
    if !available() {
        return Err(NEEDS);
    }
    let studio = request.studio.normalized();
    if crate::session::recovery() && (studio.audio() || studio.replay() || studio.hardware) {
        return Err("Audio, replay and hardware recording are unavailable in Safe Mode.");
    }
    let output = if studio.replay() {
        None
    } else {
        Some(Output::new(&request.folder)?)
    };
    let mut stream = frames::open(&request.source, request.cursor, &stop)?;
    let first = stream
        .next_reuse(&stop, Vec::new(), request.region)
        .map_err(startup_error)?;
    let prepared = Instant::now();
    validate(&first)?;
    check(&stop)?;
    check(&discard)?;
    let backend = backend::choose(
        studio.hardware,
        first.width,
        first.height,
        request.options,
        studio.replay(),
        &stop,
    )?;
    let explain = |error| match error {
        FAILED if backend != Backend::Software => HARDWARE_ENCODER,
        FAILED if studio.audio() => AUDIO_ENCODER,
        other => other,
    };
    let mut encoder = Encoder::begin(
        output.as_ref(),
        first.width,
        first.height,
        request.options,
        studio,
        &backend,
    )
    .map_err(explain)?;
    check(&stop)?;
    encoder.sound = audio::Feed::start(studio, &stop)?;
    let first =
        if studio.hardware || studio.audio() || prepared.elapsed() >= Duration::from_millis(100) {
            refresh_first(first, &stop, |storage| {
                stream.next_reuse(&stop, storage, request.region)
            })?
        } else {
            first
        };
    check(&stop)?;
    check(&discard)?;
    let reason = capture(
        &mut encoder,
        &stop,
        &discard,
        first,
        || started(backend.clone()),
        |storage| {
            let frame = stream.next_reuse(&stop, storage, request.region)?;
            Ok((frame, stream.unchanged()))
        },
    )
    .map_err(explain)?;
    // Release the compositor session before waiting for the last packets.
    drop(stream);
    // Only an explicit stop can make a replay reviewable. A disappearing
    // or resized source is not permission to retain its last frames.
    if studio.replay() && reason.is_some() {
        return Err("Replay discarded because the source changed size or became unavailable.");
    }
    match (encoder.finish(&discard).map_err(explain)?, output) {
        (Some(clip), None) => Ok(Report::Buffered(clip)),
        (None, Some(output)) => output
            .publish_as_clip(&discard, "Screencast", backend.extension())
            .map(|path| Report::Saved(path, reason, backend)),
        _ => Err(FAILED),
    }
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
    encoder.audio(stop, discard)?;
    let mut previous = frame.rgba;
    check(discard)?;
    encoder.running()?;
    // PipeWire can deliver the first few packets together. Video must
    // share their origin, even when FFmpeg took time to accept frame zero.
    let queued = encoder
        .sound
        .as_ref()
        .map_or(Duration::ZERO, audio::Feed::emitted);
    let now = Instant::now();
    let start = now.checked_sub(queued).unwrap_or(now);
    let mut deadline = start + period;
    started();
    let reason = loop {
        check(discard)?;
        if set(stop) {
            break None;
        }
        encoder.audio(stop, discard)?;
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
        let heartbeat =
            encoder.needs_heartbeat() && start.elapsed() >= last + Duration::from_millis(500);
        if unchanged {
            // Wayland can wait for damage indefinitely. Don't spend CPU or
            // disk bandwidth continuously encoding the exact same pixels.
            if heartbeat {
                last = start.elapsed();
                encoder.frame(&previous, last, discard)?;
            }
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
        if !heartbeat && frame.rgba == previous {
            storage = frame.rgba;
            continue;
        }
        encoder.frame(&frame.rgba, elapsed, discard)?;
        last = elapsed;
        storage = std::mem::replace(&mut previous, frame.rgba);
    };
    // Stop the audio readers now. They also observe stop independently of
    // a potentially slow video writer. Do not drain fresh samples on loss.
    if reason.is_none() {
        encoder.audio(stop, discard)?;
    }
    encoder.finish_audio(discard)?;
    let end = start.elapsed().saturating_sub(period);
    if end >= last + period / 2 {
        encoder.frame(&previous, end, discard)?;
    }
    Ok(reason)
}
