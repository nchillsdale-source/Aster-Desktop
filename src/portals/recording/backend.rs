//! Probe with synthetic pixels only, at the actual encoded dimensions. Merely
//! listing an FFmpeg encoder says very little about the GPU or driver behind it.
//! Do this only on the worker, after confirmation and before opening audio.
use super::{check, encoder::Process, set, Options, FFMPEG};
use std::{
    fs,
    os::unix::fs::FileTypeExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Default, PartialEq, Eq, Clone)]
pub(in crate::portals) enum Backend {
    #[default]
    Software,
    Nvidia(&'static str),
    Vaapi(&'static str, PathBuf),
}

impl Backend {
    pub(super) fn container(&self) -> &'static str {
        if matches!(
            self,
            Self::Nvidia("h264_nvenc") | Self::Vaapi("h264_vaapi", _)
        ) {
            "matroska"
        } else {
            "webm"
        }
    }

    pub(super) fn extension(&self) -> &'static str {
        if self.container() == "webm" {
            "webm"
        } else {
            "mkv"
        }
    }

    pub(in crate::portals) fn label(&self) -> &'static str {
        match self {
            Self::Software => "VP8",
            Self::Nvidia("av1_nvenc") => "NVENC · AV1",
            Self::Nvidia(_) => "NVENC · H.264",
            Self::Vaapi("av1_vaapi", _) => "VA-API · AV1",
            Self::Vaapi("vp9_vaapi", _) => "VA-API · VP9",
            Self::Vaapi(..) => "VA-API · H.264",
        }
    }

    pub(super) fn device(&self, command: &mut Command) {
        if let Self::Vaapi(_, path) = self {
            command.arg("-vaapi_device").arg(path);
        }
    }

    /// Crop has already happened inside the Wayland reader. Conversion and
    /// upload must never operate on the unselected part of a display.
    pub(super) fn configure(
        &self,
        command: &mut Command,
        width: u32,
        height: u32,
        options: Options,
        replay: bool,
    ) {
        let fps = options.fps;
        let (w, h) = options.dimensions(width, height);
        let (rate, crf) = options.quality.encoding(w, h, fps);
        let mut filters = Vec::new();
        if (w, h) != (width, height) {
            filters.push(format!("scale={w}:{h}:flags=bicubic,setsar=1"));
        }
        match self {
            Self::Software => {
                let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 6));
                command
                    .args(["-c:v", "libvpx", "-pix_fmt", "yuv420p"])
                    .args(["-threads:v", &threads.to_string(), "-lag-in-frames", "0"])
                    .args([
                        "-deadline",
                        "realtime",
                        "-cpu-used",
                        "8",
                        "-crf",
                        &crf.to_string(),
                    ]);
            }
            Self::Nvidia(codec) => {
                command
                    .args([
                        "-c:v", codec, "-pix_fmt", "nv12", "-preset", "p4", "-tune", "ll",
                    ])
                    .args(["-bf", "0", "-zerolatency", "1", "-forced-idr", "1"]);
            }
            Self::Vaapi(codec, _) => {
                filters.push("format=nv12,hwupload".into());
                command.args(["-c:v", codec, "-bf", "0", "-async_depth", "2"]);
            }
        }
        if !filters.is_empty() {
            command.args(["-vf", &filters.join(",")]);
        }
        if replay {
            // Time-based keyframes provide a usable starting point even
            // when most frames were identical and skipped.
            command.args(["-force_key_frames", "expr:gte(t,n_forced)"]);
        }
        command
            .args(["-g", &(2 * fps).to_string(), "-b:v", &rate.to_string()])
            .args(["-fps_mode:v", "passthrough", "-enc_time_base:v", "1:1000"]);
    }

    fn probe(
        &self,
        options: Options,
        stop: &AtomicBool,
        deadline: Instant,
        replay: bool,
        w: u32,
        h: u32,
    ) -> bool {
        let mut cmd = Command::new(FFMPEG);
        cmd.env_clear()
            .current_dir("/")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::null())
            .args([
                "-nostdin",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-v",
                "error",
                "-filter_threads",
                "2",
            ]);
        self.device(&mut cmd);
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=black:s={w}x{h}:r={},format=rgba", options.fps),
        ])
        .args(["-frames:v", "2", "-an"]);
        self.configure(
            &mut cmd,
            w,
            h,
            Options {
                scale: 100,
                ..options
            },
            replay,
        );
        cmd.args(["-f", self.container(), "pipe:1"]);
        let Ok(proc) = cmd.spawn() else {
            return false;
        };
        let mut child = Process(proc);
        let until = deadline.min(Instant::now() + Duration::from_millis(1800));
        while !set(stop) && Instant::now() < until {
            match child.0.try_wait() {
                Ok(None) => thread::sleep(Duration::from_millis(15)),
                Ok(Some(status)) => return status.success(),
                Err(_) => break,
            }
        }
        false
    }
}

fn candidates() -> Vec<Backend> {
    let mut candidates = Vec::new();
    if fs::metadata("/dev/nvidiactl").is_ok_and(|m| m.file_type().is_char_device()) {
        candidates.push(Backend::Nvidia("av1_nvenc"));
        candidates.push(Backend::Nvidia("h264_nvenc"));
    }
    // Use only canonical DRM render nodes. Do not ask for elevated access
    // to devices the current user cannot already use.
    for index in 128..=191 {
        let path = PathBuf::from(format!("/dev/dri/renderD{index}"));
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_char_device()) {
            for codec in ["vp9_vaapi", "av1_vaapi", "h264_vaapi"] {
                candidates.push(Backend::Vaapi(codec, path.clone()));
            }
        }
    }
    candidates
}

pub(super) fn choose(
    enabled: bool,
    width: u32,
    height: u32,
    options: Options,
    replay: bool,
    stop: &AtomicBool,
) -> Result<Backend, &'static str> {
    check(stop)?;
    let options = options.normalized();
    let (w, h) = options.dimensions(width, height);
    // Preserve exactly the requested dimensions. Don't silently round the
    // user's region to fit a hardware chroma format.
    if enabled && w >= 128 && h >= 128 && w.is_multiple_of(2) && h.is_multiple_of(2) {
        let deadline = Instant::now() + Duration::from_secs(4);
        for backend in candidates() {
            check(stop)?;
            if Instant::now() >= deadline {
                break;
            }
            if backend.probe(options, stop, deadline, replay, w, h) {
                check(stop)?;
                return Ok(backend);
            }
        }
    }
    check(stop)?;
    Ok(Backend::Software)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_preserves_odd_or_tiny_dimensions_via_software() {
        let cancel = AtomicBool::new(false);
        for (w, h) in [(720, 511), (127, 800), (562, 19), (501, 242)] {
            assert_eq!(
                choose(true, w, h, Options::default(), false, &cancel),
                Ok(Backend::Software)
            );
        }
        assert_eq!(
            choose(false, 1920, 1080, Options::default(), false, &cancel),
            Ok(Backend::Software)
        );
        let stop = AtomicBool::new(true);
        assert_eq!(
            choose(true, 1920, 1080, Options::default(), true, &stop),
            Err(super::super::CANCELED)
        );
    }

    #[test]
    fn encoder_choice_selects_upload_codec_and_container() {
        for (backend, codec, mux, ext) in [
            (Backend::Software, "libvpx", "webm", "webm"),
            (Backend::Nvidia("av1_nvenc"), "av1_nvenc", "webm", "webm"),
            (
                Backend::Nvidia("h264_nvenc"),
                "h264_nvenc",
                "matroska",
                "mkv",
            ),
            (
                Backend::Vaapi("vp9_vaapi", "/dev/dri/renderD128".into()),
                "vp9_vaapi",
                "webm",
                "webm",
            ),
            (
                Backend::Vaapi("h264_vaapi", "/dev/dri/renderD128".into()),
                "h264_vaapi",
                "matroska",
                "mkv",
            ),
        ] {
            let mut cmd = Command::new(FFMPEG);
            backend.device(&mut cmd);
            backend.configure(
                &mut cmd,
                1600,
                960,
                Options {
                    scale: 75,
                    ..Options::default()
                },
                true,
            );
            let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
            assert!(args.windows(2).any(|a| a == ["-c:v", codec]));
            let filter = args.iter().find(|a| a.contains("scale=1200:720")).unwrap();
            assert_eq!(
                filter.ends_with("hwupload"),
                matches!(backend, Backend::Vaapi(..))
            );
            assert_eq!(backend.container(), mux);
            assert_eq!(backend.extension(), ext);
        }
    }
}
