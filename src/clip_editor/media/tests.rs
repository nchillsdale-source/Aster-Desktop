use super::*;
use std::{fs, os::unix::fs::symlink};

fn sample() -> Info {
    Info {
        width: 1920,
        height: 1080,
        length: 2_000_009,
        fps: 30,
        sound: true,
    }
}
#[test]
fn time_ranges_are_bounded_and_never_wrap() {
    let mut edit = Edit {
        start: 500,
        end: 30_500,
        kind: Kind::Gif,
        sound: true,
    };
    assert_eq!(edit.duration(sample()), Ok(30_000));
    for (end, reason) in [
        (30_501, GIF_LONG),
        (1, INVALID),
        (500, INVALID),
        (599, SHORT),
        (u64::MAX, INVALID),
    ] {
        edit.end = end;
        assert_eq!(edit.duration(sample()), Err(reason));
    }
    edit.kind = Kind::Webm;
    edit.end = 900_501;
    assert_eq!(edit.duration(sample()), Err(VIDEO_LONG));
    edit.end -= 1;
    assert_eq!(edit.duration(sample()), Ok(900_000));
}
#[test]
fn require_real_video_and_finite_duration() {
    for (duration, dims) in [
        ("0", "2"),
        ("inf", "2"),
        ("NaN", "2"),
        ("1e100", "2"),
        ("1", "0"),
        ("4", "8192"),
    ] {
        let json = format!(
            r#"{{"streams":[{{"codec_type":"video","width":{dims},"height":{dims}}}],"format":{{"duration":"{duration}"}}}}"#
        );
        assert!(Info::parse(json.as_bytes()).is_err());
    }
    let cover=br#"{"streams":[{"codec_type":"video","width":10,"height":10,"disposition":{"attached_pic":1}},{"codec_type":"audio"}],"format":{"duration":"3.5"}}"#;
    assert!(Info::parse(cover).is_err());
    let data=br#"{"streams":[{"codec_type":"video","width":40,"height":20,"duration":"3.126"},{"codec_type":"audio"}],"format":{"duration":"8"}}"#;
    let info = Info::parse(data).unwrap();
    assert_eq!(
        (info.width, info.height, info.length, info.sound),
        (40, 20, 3126, true)
    );
}
#[test]
fn never_open_links_devices_or_replaced_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.mkv");
    let link = dir.path().join("replacement.webm");
    let cancel = Cancel::default();
    fs::write(&path, b"test").unwrap();
    symlink(&path, &link).unwrap();
    for name in [
        dir.path(),
        Path::new("/dev/zero"),
        &link,
        Path::new("relative.mp4"),
    ] {
        assert_eq!(Source::load(name.to_owned(), &cancel).unwrap_err(), FILE);
    }
    let source = Source {
        info: sample(),
        file: File::open(&path).unwrap(),
        path: path.clone(),
        stamp: path.metadata().unwrap().into(),
    };
    source.current(&cancel).unwrap();
    fs::rename(&path, dir.path().join("old")).unwrap();
    fs::write(&path, b"test").unwrap();
    assert_eq!(source.current(&cancel), Err(CHANGED));
    cancel.stop();
    assert_eq!(source.current(&cancel), Err(CANCELED));
}

/// Deterministic, generated red / blue frames and a silent audio track.
/// No access to the user's display, microphone or saved recordings.
pub(in crate::clip_editor) fn fixture(dir: &Path) -> PathBuf {
    let src = dir.join("movie with a space.webm");
    let result = std::process::Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=red:s=960x540:r=24:d=1",
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=960x540:r=24:d=2",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo:d=3",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0[v]",
            "-map",
            "[v]",
            "-map",
            "2:a:0",
            "-metadata",
            "title=discard-this-source-title",
            "-metadata:s:a:0",
            "title=discard-this-track-title",
            "-c:v",
            "libvpx",
            "-threads",
            "2",
            "-deadline",
            "realtime",
            "-cpu-used",
            "7",
            "-c:a",
            "libopus",
        ])
        .arg(&src)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    src
}

#[test]
#[ignore = "synthetic media via isolated FFmpeg and ffprobe"]
fn studio_export_range_audio_and_gif() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    let original = fs::read(&path).unwrap();
    let cancel = Cancel::default();
    let source = Source::load(path.clone(), &cancel).unwrap();
    assert!(source.info.sound);
    let first = source.poster(0, &cancel).unwrap();
    assert!(first.data[0] > 200 && first.data[2] < 40);
    assert!(source.poster(source.info.length, &cancel).unwrap().data[2] > 200);
    for kind in [Kind::Webm, Kind::Gif] {
        let path = source
            .export(
                Edit {
                    start: 1800,
                    end: 1900,
                    kind,
                    sound: false,
                },
                tmp.path(),
                &cancel,
            )
            .unwrap();
        let short = Info::read(&File::open(&path).unwrap(), true, &cancel).unwrap();
        assert!((100..=185).contains(&short.length));
        fs::remove_file(path).unwrap();
    }
    for (kind, sound) in [(Kind::Webm, true), (Kind::Webm, false), (Kind::Gif, true)] {
        let edit = Edit {
            start: 1200,
            end: 2400,
            kind,
            sound,
        };
        let exported = source.export(edit, tmp.path(), &cancel).unwrap();
        let data = fs::read(&exported).unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("discard-this-"));
        assert_eq!(exported.metadata().unwrap().mode() & 0o777, 0o600);
        let file = File::open(&exported).unwrap();
        let info = Info::read(&file, true, &cancel).unwrap();
        assert!(info.length.abs_diff(1200) < 130, "{info:?}");
        assert_eq!(info.sound, kind == Kind::Webm && sound);
        let image = decoder::clip_frame(&file, 0., &cancel).unwrap();
        assert!(image.data[2] > 200 && image.data[0] < 40);
        if kind == Kind::Gif {
            assert!(data.starts_with(b"GIF89a"));
            assert_eq!(info.width, 800);
        } else {
            assert_eq!(info.width, 960);
        }
    }
    assert_eq!(fs::read(path).unwrap(), original);
    cancel.stop();
    let edit = Edit {
        start: 500,
        end: 2000,
        kind: Kind::Gif,
        sound: false,
    };
    assert_eq!(
        source.export(edit, tmp.path(), &cancel).unwrap_err(),
        CANCELED
    );
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 4);
}

#[test]
#[ignore = "synthetic variable-rate screen capture via isolated FFmpeg"]
fn studio_sparse_trim() {
    // Aster suppresses unchanged frames. Only 0 s, 5 s and 9.967 s
    // have pictures. The generated tone exists outside 2–4 s only.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sparse.webm");
    let status=std::process::Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args(["-v","error","-nostdin","-threads","1",
          "-f","lavfi","-i","color=red:s=320x180:r=30:d=5",
          "-f","lavfi","-i","color=blue:s=320x180:r=30:d=5",
          "-f","lavfi","-i","sine=f=440:duration=10",
          "-filter_complex",r"[0:v][1:v]concat=n=2:v=1:a=0,select=eq(n\,0)+eq(n\,150)+eq(n\,299)[v];[2:a]volume=0:enable='between(t,1.9,4.1)'[a]",
          "-map","[v]","-map","[a]","-c:a","libopus","-fps_mode","vfr","-c:v","libvpx","-threads","1","-g","60","-deadline","realtime"])
        .arg(&path).status().unwrap();
    assert!(status.success());
    let cancel = Cancel::default();
    let source = Source::load(path, &cancel).unwrap();
    let red = |pixels: Pixels| pixels.data[0] > 200 && pixels.data[2] < 40;
    assert!(red(source.poster(2000, &cancel).unwrap()));
    assert!(red(source.poster(4999, &cancel).unwrap()));
    assert!(!red(source.poster(5000, &cancel).unwrap()));
    for kind in [Kind::Webm, Kind::Gif] {
        for start in [2000, 4000, 6000] {
            let edit = Edit {
                start,
                end: start + 2000,
                kind,
                sound: true,
            };
            let output = source.export(edit, tmp.path(), &cancel).unwrap();
            let f = File::open(&output).unwrap();
            let info = Info::read(&f, true, &cancel).unwrap();
            assert!(info.length.abs_diff(2000) < 110, "{info:?}");
            assert_eq!(
                red(decoder::clip_frame(&f, 0.2, &cancel).unwrap()),
                start < 5000
            );
            assert_eq!(
                red(decoder::clip_frame(&f, 1.8, &cancel).unwrap()),
                start == 2000
            );
            if kind == Kind::Webm {
                let track = std::process::Command::new("/usr/bin/ffmpeg")
                    .env_clear()
                    .args(["-nostdin", "-v", "error", "-i"])
                    .arg(&output)
                    .args(["-vn", "-f", "s16le", "-ac", "1", "-ar", "48000", "pipe:1"])
                    .output()
                    .unwrap();
                assert!(track.status.success());
                assert!(track.stdout.len().abs_diff(192000) < 2000);
                let peak = track
                    .stdout
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b).unsigned_abs())
                    .max()
                    .unwrap();
                assert_eq!(peak < 100, start == 2000, "{peak} at {start}");
            }
        }
    }
}
