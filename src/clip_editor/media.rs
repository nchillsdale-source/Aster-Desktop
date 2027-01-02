//! Pin one regular file across metadata, previews and export. Neither a
//! replaced path nor an edited recording should silently change the clip.
use crate::{
    lumen::decoder::{self, Cancel, Pixels},
    portals::ClipOutput,
};
use serde::Deserialize;
use std::{
    fs::{File, Metadata},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(super) type Result<T> = std::result::Result<T, &'static str>;
const CHANGED: &str = "The recording changed. Choose it again.";
const FILE: &str = "Choose a readable video file. Links and devices cannot be opened.";
const NO_MOVIE: &str = "Choose a WebM, MKV, MP4 or MOV video with a readable duration.";
const PREVIEW: &str = "No frame at this position. Try a point earlier in the recording.";
const INVALID: &str = "End must be after Start and within the recording.";
const SHORT: &str = "Select at least 0.1 seconds.";
const GIF_LONG: &str = "Select up to 30 seconds for a GIF.";
const VIDEO_LONG: &str = "Select up to 15 minutes for a WebM clip.";
const CANCELED: &str = "Export canceled.";
const INCOMPLETE: &str = "The encoded clip is incomplete. Try a shorter range or another source.";
const FORMATS: &str = "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2";
const COMMON: &[&str] = &[
    "-v",
    "error",
    "-max_alloc",
    "134217728",
    "-probesize",
    "4194304",
    "-analyzeduration",
    "2000000",
    "-max_streams",
    "16",
    "-threads",
    "2",
    "-protocol_whitelist",
    "fd",
];

#[derive(PartialEq, Eq, Debug)]
struct Stamp(u64, u64, u64, i64, i64, i64, i64);

impl From<Metadata> for Stamp {
    fn from(m: Metadata) -> Self {
        Self(
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    }
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: String,
    r_frame_rate: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    duration: Option<String>,
    #[serde(default)]
    disposition: Disposition,
}
#[derive(Default, Deserialize)]
struct Disposition {
    #[serde(default)]
    attached_pic: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Info {
    pub width: u32,
    pub height: u32,
    pub length: u64, // Milliseconds keep range checks independent of locale.
    pub sound: bool,
    pub fps: u32,
}

impl Info {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let probe: Probe = serde_json::from_slice(bytes).map_err(|_| NO_MOVIE)?;
        let video = probe
            .streams
            .iter()
            .find(|v| v.codec_type == "video" && v.disposition.attached_pic == 0)
            .ok_or(NO_MOVIE)?;
        let (Some(width @ 1..=16384), Some(height @ 1..=16384)) = (video.width, video.height)
        else {
            return Err(NO_MOVIE);
        };
        if width * height > 24_000_000 {
            return Err(NO_MOVIE);
        }
        let length = video
            .duration
            .iter()
            .chain(probe.format.duration.iter())
            .filter_map(|v| v.parse::<f64>().ok())
            .find(|n| (0.1..=86400.).contains(n))
            .ok_or(NO_MOVIE)?;
        Ok(Info {
            width,
            height,
            length: (length * 1000.).round() as u64,
            sound: probe.streams.iter().any(|v| v.codec_type == "audio"),
            fps: video
                .r_frame_rate
                .as_deref()
                .and_then(|rate| {
                    let (n, d) = rate.split_once('/')?;
                    let fps = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
                    (12.0..=60.1).contains(&fps).then(|| fps.round() as u32)
                })
                .unwrap_or(30),
        })
    }

    fn read(file: &File, exported: bool, cancel: &Cancel) -> Result<Self> {
        let mut args = COMMON.to_vec();
        args.extend(["-format_whitelist",if exported{"matroska,webm,gif"}else{FORMATS},
            "-show_entries","format=duration:stream=codec_type,width,height,duration,r_frame_rate:stream_disposition=attached_pic",
            "-of","json","-i","fd:"]);
        Self::parse(&decoder::clip_probe(file, &args, cancel)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Webm,
    Gif,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Edit {
    pub start: u64,
    pub end: u64,
    pub kind: Kind,
    pub sound: bool,
}

impl Edit {
    pub fn duration(self, source: Info) -> Result<u64> {
        if self.end <= self.start || self.end > source.length {
            return Err(INVALID);
        }
        let duration = self.end - self.start;
        if duration < 100 {
            return Err(SHORT);
        }
        if self.kind == Kind::Gif && duration > 30_000 {
            return Err(GIF_LONG);
        }
        if duration > 900_000 {
            return Err(VIDEO_LONG);
        }
        Ok(duration)
    }
}

#[derive(Debug)]
pub(super) struct Source {
    pub path: PathBuf,
    pub info: Info,
    file: File,
    stamp: Stamp,
}

impl Source {
    pub fn load(path: PathBuf, cancel: &Cancel) -> Result<Self> {
        if !path.is_absolute() || cancel.stopped() {
            return Err(FILE);
        }
        let file = decoder::pin_media(&path).map_err(|_| FILE)?;
        let stamp = Stamp::from(file.metadata().map_err(|_| FILE)?);
        let info = Info::read(&file, false, cancel)?;
        let source = Self {
            path,
            info,
            file,
            stamp,
        };
        source.current(cancel)?;
        Ok(source)
    }

    fn current(&self, cancel: &Cancel) -> Result<()> {
        if cancel.stopped() {
            return Err(CANCELED);
        }
        if self.file.metadata().map(Stamp::from).ok().as_ref() != Some(&self.stamp)
            || decoder::pin_media(&self.path)
                .and_then(|f| f.metadata().map_err(|_| CHANGED))
                .map(Stamp::from)
                .ok()
                .as_ref()
                != Some(&self.stamp)
        {
            return Err(CHANGED);
        }
        Ok(())
    }

    pub fn poster(&self, time: u64, cancel: &Cancel) -> Result<Pixels> {
        self.current(cancel)?;
        // The end mark is exclusive. Stay before the final frame boundary.
        let time = time.min(self.info.length.saturating_sub(1));
        let image =
            decoder::clip_frame(&self.file, time as f64 / 1000., cancel).map_err(|_| PREVIEW)?;
        self.current(cancel)?;
        Ok(image)
    }

    pub fn export(&self, edit: Edit, folder: &Path, cancel: &Cancel) -> Result<PathBuf> {
        let duration = edit.duration(self.info)?;
        self.current(cancel)?;
        let output = ClipOutput::new(folder)?;
        let start = format!("{}.{:03}", edit.start / 1000, edit.start % 1000);
        let length = format!("{}.{:03}", duration / 1000, duration % 1000);
        // FFmpeg rounds a raw -t to its nearest output tick, which would
        // lose the last frame of a 100 ms selection. Count the frames
        // starting strictly before End. Audio still ends at the exact cut.
        let rate = if edit.kind == Kind::Gif {
            12
        } else {
            u64::from(self.info.fps)
        };
        let frames = (duration * rate).div_ceil(1000);
        let video_length = format!("{:.6}", frames as f64 / rate as f64);
        let mut args = COMMON.to_vec();
        args.extend([
            "-nostdin",
            "-xerror",
            "-abort_on",
            "empty_output_stream",
            "-filter_threads",
            "2",
            "-max_pixels",
            "24000000",
            "-format_whitelist",
            FORMATS,
            // Retain the preceding keyframe so the fps filter can sample
            // the frame visible at Start. Explicitly trim preroll audio.
            "-noaccurate_seek",
            "-ss",
            &start,
            "-i",
            "fd:",
            "-t",
            &video_length,
            "-map",
            "0:V:0",
            "-sn",
            "-dn",
            "-map_metadata",
            "-1",
            "-map_metadata:s",
            "-1",
            "-map_chapters",
            "-1",
        ]);
        let sound = edit.sound && self.info.sound && edit.kind == Kind::Webm;
        let bitrate = (u64::from(self.info.width) * u64::from(self.info.height) * 3)
            .clamp(750_000, 24_000_000)
            .to_string();
        let fps = format!("fps={}:start_time=0:round=up", self.info.fps);
        let audio_range = format!("atrim=start=0:end={length}");
        let (name, extension) = match edit.kind {
            Kind::Webm => {
                args.extend([
                    "-vf",
                    &fps,
                    "-c:v",
                    "libvpx",
                    "-threads:v",
                    "3",
                    "-deadline",
                    "realtime",
                    "-cpu-used",
                    "5",
                    "-pix_fmt",
                    "yuv420p",
                    "-b:v",
                    &bitrate,
                    "-crf",
                    "14",
                    "-fps_mode",
                    "vfr",
                ]);
                if sound {
                    args.extend([
                        "-map",
                        "0:a:0",
                        "-af",
                        &audio_range,
                        "-c:a",
                        "libopus",
                        "-b:a",
                        "128k",
                        "-ac",
                        "2",
                    ]);
                } else {
                    args.push("-an");
                }
                ("Clip", "webm")
            }
            Kind::Gif => {
                // A palette for each frame avoids buffering the entire video
                // while a global palette is computed. Bound the longest side.
                args.extend(["-an","-vf",r"fps=12:start_time=0:round=up,scale=min(800\,iw):min(800\,ih):force_original_aspect_ratio=decrease:flags=lanczos,split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=bayer:bayer_scale=3",
                    "-loop","0","-c:v","gif","-threads:v","1"]);
                ("Animation", "gif")
            }
        };
        args.extend(["-f", extension, "-fd", "1", "fd:"]);
        decoder::encode_clip(&self.file, output.writer()?, &args, cancel)?;
        self.current(cancel)?;
        // Only make the private temporary visible after checking the actual
        // encoded movie. A truncated or audio-only response cannot succeed.
        let info = Info::read(&output.writer()?, true, cancel).map_err(|_| INCOMPLETE)?;
        if info.sound != sound
            || info.length.abs_diff(duration) > 250
            || (edit.kind == Kind::Gif && info.width.max(info.height) > 800)
        {
            return Err(INCOMPLETE);
        }
        self.current(cancel)?;
        output.publish_as_clip(cancel.flag(), name, extension)
    }
}

#[cfg(test)]
pub(super) mod tests;
