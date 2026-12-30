use super::*;
use std::{fs, io::Write, process::Command};
use tempfile::tempdir;

fn request(folder: &Path) -> Request {
    Request {
        source: String::new(),
        cursor: false,
        fps: 30,
        folder: folder.to_owned(),
        crop: Some((13, 17, 81, 49)),
        source_size: Some((128, 96)),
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
fn crop_is_bounded_to_the_selected_source_pixels() {
    let mut request = request(Path::new("/"));
    let mut frame = sample();
    let selected = [10, 60, 120, 255].repeat(81);
    for y in 17..66 {
        let start = (y * 128 + 13) * 4;
        frame.rgba[start..start + selected.len()].copy_from_slice(&selected);
    }
    let area = Area::new(&request, &frame).unwrap();
    assert_eq!(area.pixels(&mut frame).unwrap(), selected.repeat(49));
    for crop in [
        (0, 0, 0, 1),
        (127, 95, 2, 2),
        (u32::MAX, 5, 10, 10),
        (0, u32::MAX, 10, 10),
    ] {
        request.crop = Some(crop);
        assert!(matches!(Area::new(&request, &frame), Err(AREA)));
    }
    request.crop = None;
    request.source_size = Some((127, 96));
    assert!(matches!(Area::new(&request, &frame), Err(RESIZE)));
    frame.rgba.pop();
    assert_eq!(area.pixels(&mut frame), Err(LOST));
    frame.height = 95;
    assert_eq!(area.pixels(&mut frame), Err(CHANGED));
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
fn recording_synthetic_webm() {
    let root = tempdir().unwrap();
    let output = Output::new(root.path()).unwrap();
    let discard = AtomicBool::new(false);
    let mut encoder = Encoder::new(&output, 81, 49, 30).unwrap();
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
        let first = sample();
        let area = Area::new(&request, &first).unwrap();
        let mut encoder = Encoder::new(&output, area.width, area.height, request.fps).unwrap();
        let mut calls = 0;
        let result = capture(
            &mut encoder,
            &stop,
            &discard,
            first,
            area,
            || {},
            |_| {
                calls += 1;
                let mut frame = sample();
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
            folder: dir.path().join("Videos"),
            fps: 15,
            crop,
            source_size: crop.map(|_| (1600, 1000)),
        };
        let mut timer = None;
        let (path, reason) = run(request, stop, Arc::new(AtomicBool::new(false)), || {
            timer = Some(thread::spawn(move || {
                thread::sleep(Duration::from_millis(850));
                control.store(true, Ordering::Release);
            }));
        })
        .unwrap();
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
