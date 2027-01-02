use super::*;
use std::{fs, io::Write, process::Command};
use tempfile::tempdir;

fn request(folder: &Path) -> Request {
    Request {
        source: String::new(),
        cursor: false,
        studio: Studio::default(),
        options: Options::default(),
        folder: folder.to_owned(),
        region: Some(((13, 17, 81, 49), (128, 96))),
    }
}

fn sample() -> Frame {
    Frame {
        width: 128,
        height: 96,
        rgba: [255, 0, 0, 255].repeat(128 * 96),
    }
}

#[test]
fn startup_refresh_replaces_stale_pixels_and_keeps_unchanged_storage() {
    let stop = AtomicBool::new(false);
    let frame = sample();
    let ptr = frame.rgba.as_ptr();
    let fresh = refresh_first(frame, &stop, |mut rgba| {
        rgba.as_chunks_mut::<4>().0.fill([0, 255, 0, 255]);
        Ok(Frame {
            width: 128,
            height: 96,
            rgba,
        })
    })
    .unwrap();
    assert_eq!(fresh.rgba, [0, 255, 0, 255].repeat(128 * 96));
    let quiet = refresh_first(fresh, &stop, |rgba| {
        Ok(Frame {
            width: 128,
            height: 96,
            rgba,
        })
    })
    .unwrap();
    assert_eq!(quiet.rgba.as_ptr(), ptr);
    assert_eq!(quiet.rgba, [0, 255, 0, 255].repeat(128 * 96));
    assert!(matches!(
        refresh_first(sample(), &stop, |_| Err(frames::CHANGED)),
        Err(RESIZE)
    ));
    assert!(matches!(
        refresh_first(sample(), &stop, |_| Err(LOST)),
        Err(LOST)
    ));
    assert!(matches!(
        refresh_first(sample(), &stop, |rgba| Ok(Frame {
            width: 96,
            height: 128,
            rgba
        })),
        Err(RESIZE)
    ));
    assert!(matches!(
        refresh_first(sample(), &stop, |_| {
            stop.store(true, Ordering::Release);
            Ok(sample())
        }),
        Err(CANCELED)
    ));
    assert!(matches!(
        refresh_first(sample(), &stop, |_| panic!("canceled before refresh")),
        Err(CANCELED)
    ));
}

#[test]
fn recording_dimensions_follow_the_selection_at_each_scale() {
    for (scale, wide, portrait) in [
        (100, (3440, 1440), (49, 81)),
        (75, (2580, 1080), (37, 61)),
        (50, (1720, 720), (25, 41)),
    ] {
        let options = Options {
            scale,
            ..Default::default()
        };
        assert_eq!(options.dimensions(3440, 1440), wide);
        assert_eq!(options.dimensions(49, 81), portrait);
        assert_eq!(options.dimensions(1, 1), (1, 1));
    }
    let invalid = Options {
        scale: u32::MAX,
        fps: 0,
        ..Default::default()
    };
    assert_eq!(invalid.normalized(), Options::default());
    assert_eq!(invalid.dimensions(3440, 1440), (3440, 1440));
}

#[test]
fn crop_is_bounded_to_the_selected_source_pixels() {
    let request = request(Path::new("/"));
    let mut frame = sample();
    let selected = [10, 60, 120, 255].repeat(81);
    for y in 17..66 {
        let start = (y * 128 + 13) * 4;
        frame.rgba[start..start + selected.len()].copy_from_slice(&selected);
    }
    let mut cropped = frames::sample_region(frame, request.region.unwrap()).unwrap();
    validate(&cropped).unwrap();
    assert_eq!(cropped.rgba, selected.repeat(49));
    for crop in [
        (0, 0, 0, 1),
        (127, 95, 2, 2),
        (u32::MAX, 5, 10, 10),
        (0, u32::MAX, 10, 10),
    ] {
        assert!(matches!(
            frames::sample_region(sample(), (crop, (128, 96))),
            Err(frames::CHANGED)
        ));
    }
    assert!(matches!(
        frames::sample_region(sample(), ((0, 0, 5, 5), (127, 96))),
        Err(frames::CHANGED)
    ));
    cropped.rgba.pop();
    assert_eq!(validate(&cropped), Err(LOST));
    for width in [0, 16_384, u32::MAX] {
        cropped.width = width;
        assert_eq!(validate(&cropped), Err(AREA));
    }
}

#[test]
fn canceled_stages_and_changed_destinations_never_publish() {
    let root = tempdir().unwrap();
    let folder = root.path().join("Videos");
    let mut output = Output::new(&folder).unwrap();
    output.writer().unwrap().write_all(b"canceled").unwrap();
    assert_eq!(output.publish(&AtomicBool::new(true)), Err(CANCELED));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    output = Output::new(&folder).unwrap();
    output.writer().unwrap().write_all(b"moved").unwrap();
    let renamed = root.path().join("Moved");
    fs::rename(&folder, &renamed).unwrap();
    fs::create_dir(&folder).unwrap();
    assert_eq!(output.publish(&AtomicBool::new(false)), Err(SAVE));
    for dir in [folder, renamed] {
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    }
}

fn inspect(path: &Path) -> serde_json::Value {
    let result=Command::new("/usr/bin/ffprobe").env_clear()
        .args(["-v","error","-show_entries",
            "stream=width,height,codec_name,codec_type:format=duration:frame=best_effort_timestamp_time","-of","json"])
        .arg(path).output().unwrap();
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
#[ignore = "synthetic video fixture requires FFmpeg with VP8 and FFprobe"]
fn recording_presets_change_encoded_detail() {
    // Repeated fine lines scroll past a fixed edge. Compare the decoded
    // luminance at identical resolution and timestamps, not just the flags.
    const W: usize = 640;
    const H: usize = 360;
    let root = tempdir().unwrap();
    let discard = AtomicBool::new(false);
    let pattern = |i: usize, frame: usize| {
        let x = i % W;
        let y = i / W + 5 * frame;
        let shade = (x * 13 + y * 31 + (x / 7) * (y / 9)) % 35;
        let line = x > 85 && y % 17 < 11 && (x + y / 17) % 9 < 3;
        (shade + if line { 210 } else { 12 }) as u8
    };
    let mut results = Vec::new();
    for quality in [Quality::SmallerFile, Quality::Balanced, Quality::HighDetail] {
        let options = Options {
            quality,
            ..Options::default()
        };
        let output = Output::new(root.path()).unwrap();
        let mut encoder = Encoder::new(&output, W as u32, H as u32, options).unwrap();
        let mut rgba = vec![255; W * H * 4];
        for frame in 0..30 {
            for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                p[..3].fill(pattern(i, frame));
            }
            encoder
                .frame(
                    &rgba,
                    Duration::from_millis((frame * 1000 / 30) as u64),
                    &discard,
                )
                .unwrap();
        }
        encoder.finish(&discard).unwrap();
        let file = output.publish(&discard).unwrap();
        let decoded = Command::new(FFMPEG)
            .env_clear()
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(&file)
            .args([
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "gray",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert_eq!(decoded.stdout.len(), W * H * 30);
        let error: u64 = decoded
            .stdout
            .iter()
            .enumerate()
            .map(|(i, p)| u64::from(p.abs_diff(pattern(i % (W * H), i / (W * H)))).pow(2))
            .sum();
        let bytes = file.metadata().unwrap().len();
        eprintln!("{quality:?} {bytes} bytes, squared error {error}");
        results.push((bytes, error));
    }
    for pair in results.windows(2) {
        assert!(
            pair[0].0 < pair[1].0 && pair[0].1 > pair[1].1,
            "{results:?}"
        );
    }
}

#[test]
#[ignore = "synthetic video fixture requires FFmpeg with VP8 and FFprobe"]
fn recording_scaled_video_uses_the_crop_and_preserves_timing() {
    let root = tempdir().unwrap();
    let discard = AtomicBool::new(false);
    for (quality, scale, fps, size) in [
        (Quality::SmallerFile, 50, 15, (41, 25)),
        (Quality::Balanced, 75, 24, (61, 37)),
        (Quality::HighDetail, 100, 30, (81, 49)),
        (Quality::HighDetail, 50, 60, (41, 25)),
    ] {
        let options = Options {
            quality,
            scale,
            fps,
        };
        let output = Output::new(root.path()).unwrap();
        let request = request(root.path());
        let mut frame = sample();
        // Red surrounds a green selection. Scaling before cropping would
        // expose unselected pixels at the edge.
        for y in 17..66 {
            let row = (128 * y + 13) * 4;
            frame.rgba[row..row + 81 * 4].copy_from_slice(&[0, 255, 0, 255].repeat(81));
        }
        let frame = frames::sample_region(frame, request.region.unwrap()).unwrap();
        let pixels = &frame.rgba;
        let mut encoder = Encoder::new(&output, frame.width, frame.height, options).unwrap();
        assert_eq!(encoder.fps, fps);
        for ms in [0, 80, 1240] {
            encoder
                .frame(pixels, Duration::from_millis(ms), &discard)
                .unwrap();
        }
        encoder.finish(&discard).unwrap();
        let file = output.publish(&discard).unwrap();
        let details = inspect(&file);
        let stream = &details["streams"][0];
        assert_eq!(stream["width"], size.0);
        assert_eq!(stream["height"], size.1);
        assert_eq!(stream["codec_name"], "vp8");
        assert_eq!(details["streams"].as_array().unwrap().len(), 1);
        assert_eq!(
            details["frames"][2]["best_effort_timestamp_time"],
            "1.240000"
        );
        let decoded = Command::new(FFMPEG)
            .env_clear()
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args([
                "-frames:v",
                "1",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert_eq!(decoded.stdout.len(), (size.0 * size.1 * 3) as usize);
        assert!(decoded
            .stdout
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[0] < 24 && p[1] > 230 && p[2] < 24));
    }
}

#[test]
#[ignore = "synthetic video fixture requires FFmpeg with VP8 and FFprobe"]
fn recording_synthetic_webm() {
    let root = tempdir().unwrap();
    let output = Output::new(root.path()).unwrap();
    let discard = AtomicBool::new(false);
    let mut encoder = Encoder::new(&output, 81, 49, Options::default()).unwrap();
    for (ms, color) in [
        (0, [210, 18, 32, 255]),
        (35, [55, 161, 190, 255]),
        (2_040, [19, 212, 20, 255]),
    ] {
        encoder
            .frame(&color.repeat(81 * 49), Duration::from_millis(ms), &discard)
            .unwrap();
    }
    encoder.finish(&discard).unwrap();
    let file = output.publish(&discard).unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let details = inspect(&file);
    let streams = details["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0]["codec_name"], "vp8");
    assert_eq!(streams[0]["codec_type"], "video");
    assert_eq!(streams[0]["width"], 81);
    assert_eq!(streams[0]["height"], 49);
    let frames = details["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 3);
    let pts: Vec<f64> = frames
        .iter()
        .map(|f| {
            f["best_effort_timestamp_time"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert_eq!(pts, [0., 0.035, 2.04]);
    let duration = details["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((2.04..2.1).contains(&duration), "{duration}");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "synthetic video fixture requires FFmpeg with VP8 and FFprobe"]
fn recording_static_stop_and_source_loss() {
    for mode in ["stop", "resize", "lost", "discard"] {
        let root = tempdir().unwrap();
        let request = request(root.path());
        let output = Output::new(&request.folder).unwrap();
        let discard = AtomicBool::new(false);
        let stop = AtomicBool::new(false);
        let first = frames::sample_region(sample(), request.region.unwrap()).unwrap();
        let mut encoder =
            Encoder::new(&output, first.width, first.height, request.options).unwrap();
        let mut calls = 0;
        let result = capture(
            &mut encoder,
            &stop,
            &discard,
            first,
            || {},
            |_| {
                calls += 1;
                let mut frame = frames::sample_region(sample(), request.region.unwrap()).unwrap();
                if calls == 5 {
                    match mode {
                        "stop" => stop.store(true, Ordering::Release),
                        "resize" => frame.width += 2,
                        "lost" => return Err("Disconnected"),
                        "discard" => discard.store(true, Ordering::Release),
                        _ => unreachable!(),
                    }
                }
                assert!(calls <= 5);
                Ok((frame, calls % 2 == 0))
            },
        );
        if mode == "discard" {
            assert_eq!(result, Err(CANCELED));
            drop(encoder);
            drop(output);
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
            continue;
        }
        assert_eq!(
            result.unwrap(),
            match mode {
                "resize" => Some(CHANGED),
                "lost" => Some(LOST),
                _ => None,
            }
        );
        encoder.finish(&discard).unwrap();
        let details = inspect(&output.publish(&discard).unwrap());
        assert_eq!(details["frames"].as_array().unwrap().len(), 2);
        let duration = details["format"]["duration"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        assert!(duration >= 0.15, "{duration}");
    }
}

#[test]
#[ignore = "requires a private Aster guest with FFmpeg, FFprobe and an isolated Wayland seat"]
fn capture_native_recording() {
    assert!(frames::test_guest());
    let dir = tempdir().unwrap();
    let source = frames::sources(&AtomicBool::new(false))
        .unwrap()
        .into_iter()
        .find(|s| !s.window)
        .unwrap();
    for crop in [None, Some((251, 143, 591, 367))] {
        let stop = Arc::new(AtomicBool::new(false));
        let control = stop.clone();
        let expected = crop.map_or((1600, 1000), |(_, _, w, h)| (w, h));
        let request = Request {
            source: source.id.clone(),
            cursor: crop.is_none(),
            // Odd crop dimensions force software fallback but still take the
            // post-probe frame refresh path, even on a completely static seat.
            studio: Studio {
                hardware: crop.is_some(),
                ..Studio::default()
            },
            folder: dir.path().join("Videos"),
            options: Options {
                fps: 15,
                ..Default::default()
            },
            region: crop.map(|rect| (rect, (1600, 1000))),
        };
        let mut timer = None;
        let Report::Saved(path, reason, _) =
            run(request, stop, Arc::new(AtomicBool::new(false)), |_| {
                timer = Some(thread::spawn(move || {
                    thread::sleep(Duration::from_millis(850));
                    control.store(true, Ordering::Release);
                }));
            })
            .unwrap()
        else {
            panic!("normal capture buffered")
        };
        timer.unwrap().join().unwrap();
        assert_eq!(reason, None);
        let details = inspect(&path);
        let stream = &details["streams"][0];
        assert_eq!(stream["codec_name"], "vp8");
        assert_eq!(stream["width"], expected.0);
        assert_eq!(stream["height"], expected.1);
        let duration = details["format"]["duration"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        assert!((0.78..2.).contains(&duration), "duration {duration}");
        eprintln!(
            "Recorded {} × {} for {duration:.3}s",
            expected.0, expected.1
        );
    }
}

#[test]
#[ignore = "synthetic audio/video fixtures require FFmpeg with VP8, Opus and FFprobe"]
fn studio_audio_and_replay_export() {
    let root = tempdir().unwrap();
    let no = AtomicBool::new(false);
    // Exercise both direct WebM and the encoded replay ring at a faster
    // than real-time clock, with and without PCM samples.
    for (replay, audio) in [(false, true), (true, false), (true, true)] {
        let folder = root.path().join(format!("audio-{audio}-replay-{replay}"));
        let studio = Studio {
            microphone: audio,
            replay_seconds: if replay { 10 } else { 0 },
            ..Default::default()
        };
        let out = (!replay).then(|| Output::new(&folder).unwrap());
        let mut encoder = Encoder::begin(
            out.as_ref(),
            128,
            96,
            Options::default(),
            studio,
            &Backend::Software,
        )
        .unwrap();
        for i in 0u64..636 {
            if i % 10 == 0 {
                // Red is deliberately too old for a replay export.
                let rgba = if i < 110 {
                    [255, 0, 0, 255]
                } else {
                    [0, 255, 0, 255]
                };
                encoder
                    .frame(&rgba.repeat(128 * 96), Duration::from_millis(20 * i), &no)
                    .unwrap();
            }
            if audio {
                let mut pcm = Vec::with_capacity(3840);
                for n in 0..960 {
                    let sample = if n % 32 < 16 { 4096i16 } else { -4096i16 };
                    pcm.extend_from_slice(&sample.to_le_bytes());
                    pcm.extend_from_slice(&sample.to_le_bytes());
                }
                encoder.packet(0x82, &pcm, 20 * i, &no).unwrap();
            }
        }
        let ready = encoder.finish(&no).unwrap();
        let file = if replay {
            assert!(!folder.exists());
            let clip = ready.unwrap();
            assert!(
                (9.0..=10.0).contains(&clip.length().as_secs_f64()),
                "buffered {:?}",
                clip.length()
            );
            let file = clip.save(&folder, &no).unwrap();
            assert!(file
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("Replay "));
            file
        } else {
            assert!(ready.is_none());
            out.unwrap().publish(&no).unwrap()
        };
        let data = inspect(&file);
        let streams = data["streams"].as_array().unwrap();
        let duration = data["format"]["duration"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        eprintln!("Replay {replay}, audio {audio}, duration {duration}, streams {streams:?}");
        assert_eq!(streams.len(), 1 + usize::from(audio));
        assert_eq!(streams[0]["codec_name"], "vp8");
        if audio {
            assert_eq!(streams[1]["codec_name"], "opus");
            let decoded = Command::new(FFMPEG)
                .env_clear()
                .args(["-nostdin", "-v", "error", "-i"])
                .arg(&file)
                .args(["-map", "0:a:0", "-vn", "-f", "s16le", "pipe:1"])
                .output()
                .unwrap();
            assert!(decoded.status.success());
            let samples = decoded.stdout.as_chunks::<2>().0;
            assert!((samples.len() as f64 / 96000.0 - duration).abs() < 0.2);
            assert!(samples
                .iter()
                .any(|b| i16::from_le_bytes(*b).unsigned_abs() > 1000));
        }
        if replay {
            assert!((9.0..10.1).contains(&duration), "{duration}");
            let decoded = Command::new(FFMPEG)
                .env_clear()
                .args(["-nostdin", "-v", "error", "-i"])
                .arg(&file)
                .args([
                    "-an",
                    "-frames:v",
                    "1",
                    "-pix_fmt",
                    "rgb24",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ])
                .output()
                .unwrap();
            assert!(decoded.status.success());
            assert_eq!(decoded.stdout.len(), 128 * 96 * 3);
            assert!(decoded
                .stdout
                .as_chunks::<3>()
                .0
                .iter()
                .all(|p| p[0] < 24 && p[1] > 230 && p[2] < 24));
        } else {
            assert!((12.5..12.85).contains(&duration));
        }
    }
}

#[test]
#[ignore = "synthetic replay fixture requires FFmpeg with VP8"]
fn replay_discard_and_cancel_do_not_create_a_file() {
    let root = tempdir().unwrap();
    let folder = root.path().join("Videos");
    for canceled in [false, true] {
        let mut encoder = Encoder::begin(
            None,
            128,
            96,
            Options::default(),
            Studio {
                replay_seconds: 10,
                ..Studio::default()
            },
            &Backend::Software,
        )
        .unwrap();
        let no = AtomicBool::new(false);
        encoder.frame(&sample().rgba, Duration::ZERO, &no).unwrap();
        let clip = encoder.finish(&no).unwrap().unwrap();
        if canceled {
            assert_eq!(clip.save(&folder, &AtomicBool::new(true)), Err(CANCELED));
        } else {
            drop(clip);
        }
        assert!(!folder.exists());
    }
}
