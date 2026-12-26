//! FFmpeg and Poppler decode untrusted formats in the child. GTK receives
//! only validated, tightly packed 8-bit pixels. No second image decoder or
//! document parser runs in the browser, even for SVG, HTML or PDF.
use super::{
    process::{self, Guard, Tool},
    Cancel, Result,
};
use serde::Deserialize;
use std::{
    fs::File,
    io::{BufRead, Read},
    time::Duration,
};

const BAD_FRAME: &str = "No preview frame is available for this file.";
const PROBE: &str = "Could not read the media streams.";
pub(super) const FPS: f64 = 24.;
pub(super) const CLIP: f64 = 120.;
const POSTER: i32 = 640;
const DETAIL: i32 = 2048;
const ICON: i32 = 96;

pub(in crate::lumen) struct Pixels {
    pub width: i32,
    pub height: i32,
    pub channels: i32,
    pub data: Vec<u8>,
}

impl Pixels {
    /// A binary PPM (Poppler) or PAM (FFmpeg) image starts with a few
    /// ASCII lines. Stop exactly after the newline, since binary pixel
    /// data can itself start with spaces, newlines or a comment marker.
    pub fn next(input: &mut impl BufRead) -> Result<Option<Self>> {
        Self::read(input, POSTER)
    }

    fn read(input: &mut impl BufRead, limit: i32) -> Result<Option<Self>> {
        let mut header = String::new();
        let mut lines = input.by_ref().take(160);
        loop {
            if lines.read_line(&mut header).map_err(|_| BAD_FRAME)? == 0 {
                return if header.is_empty() {
                    Ok(None)
                } else {
                    Err(BAD_FRAME)
                };
            }
            if header.ends_with("\nENDHDR\n")
                || (header.starts_with("P6\n") && header.ends_with("\n255\n"))
            {
                break;
            }
        }
        let fields: Vec<_> = header.split_ascii_whitespace().collect();
        let (w, h, channels) = match fields.as_slice() {
            ["P6", w, h, "255"] => (w, h, 3),
            ["P7", "WIDTH", w, "HEIGHT", h, "DEPTH", "4", "MAXVAL", "255", "TUPLTYPE", "RGB_ALPHA", "ENDHDR"] => {
                (w, h, 4)
            }
            ["P7", "WIDTH", w, "HEIGHT", h, "DEPTH", "3", "MAXVAL", "255", "TUPLTYPE", "RGB", "ENDHDR"] => {
                (w, h, 3)
            }
            _ => return Err(BAD_FRAME),
        };
        let dimension = |n: &str| {
            n.parse::<i32>()
                .ok()
                .filter(|v| (1..=limit).contains(v))
                .ok_or(BAD_FRAME)
        };
        let (width, height) = (dimension(w)?, dimension(h)?);
        let mut data = vec![0; (width * height * channels) as usize];
        input.read_exact(&mut data).map_err(|_| BAD_FRAME)?;
        Ok(Some(Self {
            width,
            height,
            channels,
            data,
        }))
    }
}

// The seekable fd protocol works with ordinary files redirected to stdin.
// Only standalone demuxers are allowed, excluding playlists, concat files,
// capture devices and network protocols. No shell or user-built filters.
const INPUT: &[&str] = &[
    "-v",
    "error",
    "-max_alloc",
    "134217728",
    "-threads",
    "2",
    "-probesize",
    "1048576",
    "-analyzeduration",
    "1000000",
    "-max_streams",
    "16",
    "-protocol_whitelist",
    "fd",
    "-format_whitelist",
    concat!(
        "png_pipe,apng,jpeg_pipe,webp_pipe,webp_anim,tiff_pipe,bmp_pipe,gif,svg_pipe,jpegxl_pipe,ico,",
        "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,flv,ogg,flac,wav,mp3,aac,aiff"
    ),
];

#[derive(Default, Deserialize)]
pub(super) struct Stream {
    pub codec_type: String,
    #[serde(default)]
    pub codec_name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sample_rate: Option<String>,
    pub channels: Option<u32>,
    duration: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Probe {
    pub streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}

impl Probe {
    pub fn track(&self, kind: &str) -> Option<&Stream> {
        self.streams.iter().find(|s| s.codec_type == kind)
    }

    pub fn duration(&self) -> Option<f64> {
        self.format
            .duration
            .iter()
            .chain(self.streams.iter().filter_map(|s| s.duration.as_ref()))
            .filter_map(|s| s.parse::<f64>().ok())
            .find(|s| s.is_finite() && *s > 0. && *s < 31_536_000.)
    }
}

pub(super) fn probe(file: &File, cancel: &Cancel) -> Result<Probe> {
    let mut args = INPUT.to_vec();
    args.extend([
        "-show_entries",
        "format=duration:stream=codec_type,codec_name,width,height,duration,sample_rate,channels",
        "-of",
        "json",
        "-i",
        "fd:",
    ]);
    let json = process::capture(file, Tool::Probe, &args, cancel)?;
    serde_json::from_slice(&json).map_err(|_| PROBE)
}

pub(super) fn frame(file: &File, pdf: bool, offset: f64, cancel: &Cancel) -> Result<Pixels> {
    still(file, pdf, offset, POSTER, None, cancel)
}

/// Use a single decoder, without ffprobe or playback. Lowercase v includes
/// attached cover art. Uppercase V ignores it for actual film frames.
/// For multi-size images such as ICO, let FFmpeg choose the best stream.
pub(super) fn icon(file: &File, kind: &str, cancel: &Cancel) -> Result<Pixels> {
    let stream = match kind {
        "Audio" => Some("0:v:0"),
        "Video" => Some("0:V:0"),
        _ => None,
    };
    still(file, kind == "Document", 0., ICON, stream, cancel)
}

/// Only a user-opened viewer can request the larger raster. The source
/// is the same pinned file and is still subject to all original limits.
/// At most 2048 × 2048 × 4 bytes can reach GTK for one detail frame.
pub(super) fn detail(file: &File, pdf: bool, cancel: &Cancel) -> Result<Pixels> {
    if cancel.stopped() || !file.metadata().is_ok_and(|m| m.len() <= 64 * 1024 * 1024) {
        return Err(BAD_FRAME);
    }
    still(file, pdf, 0., DETAIL, None, cancel)
}

fn still(
    file: &File,
    pdf: bool,
    offset: f64,
    limit: i32,
    stream: Option<&str>,
    cancel: &Cancel,
) -> Result<Pixels> {
    if cancel.stopped() {
        return Err(BAD_FRAME);
    }
    let mut child = if pdf {
        process::launch(
            file,
            Tool::Pdf,
            &[
                "-q",
                "-singlefile",
                "-f",
                "1",
                "-l",
                "1",
                "-scale-to",
                &limit.to_string(),
                "-",
            ],
            false,
        )?
    } else {
        let seek = format!("{offset:.3}");
        let mut args = decoder(&seek);
        if let Some(stream) = stream {
            args.extend(["-map", stream]);
        }
        let filter = format!(
            r"scale=min({limit}\,iw):min({limit}\,ih):force_original_aspect_ratio=decrease"
        );
        args.extend([
            "-an",
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-pix_fmt",
            "rgba",
            "-c:v",
            "pam",
            "-threads",
            "1",
            "-f",
            "image2pipe",
            "pipe:1",
        ]);
        process::launch(file, Tool::Ffmpeg, &args, false)?
    };
    let timeout = Duration::from_secs(if limit == ICON { 2 } else { 5 });
    let mut input = process::output(&mut child, cancel, timeout)?;
    let pixels = Pixels::read(&mut input, limit)?.ok_or(BAD_FRAME)?;
    process::finish(&mut child, cancel)?;
    Ok(pixels)
}

fn decoder(seek: &str) -> Vec<&str> {
    let mut args = INPUT.to_vec();
    args.extend([
        "-nostdin",
        "-filter_threads",
        "1",
        "-max_pixels",
        "24000000",
    ]);
    if seek != "0.000" && !seek.is_empty() {
        args.extend(["-ss", seek]);
    }
    args.extend(["-i", "fd:", "-dn", "-sn"]);
    args
}

/// A small mono sample supplies the waveform. Listening always requires a
/// separate Play action. Never scan the whole recording just to draw a card.
pub(super) fn waveform(file: &File, cancel: &Cancel) -> Result<Vec<f64>> {
    let mut args = decoder("");
    args.extend([
        "-vn", "-t", "20", "-ac", "1", "-ar", "3000", "-f", "s16le", "pipe:1",
    ]);
    let bytes = process::capture(file, Tool::Ffmpeg, &args, cancel)?;
    let block = (bytes.len() / 2).div_ceil(80).max(1) * 2;
    Ok(bytes
        .chunks(block)
        .map(|chunk| {
            let peak = chunk
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&s| i16::from_le_bytes(s).unsigned_abs())
                .max()
                .unwrap_or(0);
            (f64::from(peak) / 32768.).sqrt()
        })
        .collect())
}

pub(super) fn stream(file: &File, offset: f64, video: bool) -> Result<Guard> {
    let seek = format!("{offset:.3}");
    let length = format!("{:.3}", (CLIP - offset).max(0.01));
    let mut args = decoder(&seek);
    args.extend(["-t", &length]);
    if video {
        args.extend([
            "-an",
            "-vf",
            "fps=24,scale=448:448:force_original_aspect_ratio=decrease",
            "-pix_fmt",
            "rgb24",
            "-c:v",
            "pam",
            "-threads",
            "1",
            "-f",
            "image2pipe",
            "pipe:1",
        ]);
    } else {
        args.extend(["-vn", "-ac", "2", "-ar", "44100", "-f", "s16le", "pipe:1"]);
    }
    process::launch(file, Tool::Ffmpeg, &args, true)
}
