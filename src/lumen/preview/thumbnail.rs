//! A visible file icon may borrow one still from the sandbox. Never start
//! playback, probe streams, parse a document in GTK or write a disk cache.
use super::{decode, inspect, Cancel, Pixels};
use crate::lumen::operations::{Stamp, TrashPaths};
use std::{fs::File, os::unix::fs::MetadataExt, path::Path};

/// Called on the GTK thread. Only fold the small ASCII suffix, even if
/// the rest of the filename is long or contains non-UTF-8 bytes.
fn kind(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.as_encoded_bytes();
    let mut buffer = [0; 8];
    let folded = buffer.get_mut(..ext.len())?;
    folded.copy_from_slice(ext);
    folded.make_ascii_lowercase();
    inspect::media_kind(std::str::from_utf8(folded).ok()?)
}

pub(in crate::lumen) fn thumbnail_candidate(path: &Path) -> bool {
    kind(path).is_some()
}

/// Automatic reads are more conservative than selecting a file. Accept
/// known local storage only. In particular, a FUSE mount can be a remote
/// provider that would download each visible item on first read.
pub(in crate::lumen) fn local(kind: libc::c_long) -> bool {
    // Linux filesystem magic values missing from the libc crate.
    const XFS: libc::c_long = 0x5846_5342;
    const EXFAT: libc::c_long = 0x2011_BAB0;
    const NTFS: libc::c_long = 0x5346_544E;
    const ZFS: libc::c_long = 0x2FC1_2FC1;
    matches!(
        kind,
        libc::EXT4_SUPER_MAGIC
            | libc::BTRFS_SUPER_MAGIC
            | libc::F2FS_SUPER_MAGIC
            | libc::BCACHEFS_SUPER_MAGIC
            | libc::TMPFS_MAGIC
            | libc::MSDOS_SUPER_MAGIC
            | XFS
            | EXFAT
            | NTFS
            | ZFS
    )
}

fn source(path: &Path, expected: Stamp, kind: &str) -> Option<File> {
    // Skip the XDG home bin and the two per-volume trash layouts. Avoid
    // resolving the XDG data directory for unrelated files in a busy grid.
    if path
        .iter()
        .any(|part| part == ".Trash" || part.as_encoded_bytes().starts_with(b".Trash-"))
        || (path.iter().any(|part| part == "Trash") && TrashPaths::load().contains(path))
    {
        return None;
    }
    let file = inspect::pin(path).ok()?;
    let meta = file.metadata().ok()?;
    // FFmpeg can seek through a larger container to find the first frame.
    // Poppler and image codecs may need the entire file, so keep these small.
    let max_mib = match kind {
        "Video" => 8192,
        "Audio" => 512,
        _ => 32,
    };
    (meta.is_file()
        && meta.mode() & 0o111 == 0
        && (1..=max_mib * 1024 * 1024).contains(&meta.len())
        && Stamp::new(&meta) == expected
        && local(inspect::filesystem(&file)?))
    .then_some(file)
}

/// Worker only. A missed or cancelled preview silently keeps the type icon.
/// Pin again after decoding so replacing an ancestor or the file itself
/// cannot associate the previous picture with the new directory entry.
pub(in crate::lumen) fn thumbnail(path: &Path, expected: Stamp, cancel: &Cancel) -> Option<Pixels> {
    if cancel.stopped() {
        return None;
    }
    let kind = kind(path)?;
    let file = source(path, expected, kind)?;
    let pixels = decode::icon(&file, kind, cancel).ok()?;
    if cancel.stopped() || Stamp::new(&inspect::pin(path).ok()?.metadata().ok()?) != expected {
        return None;
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lumen::preview::process::{self, Tool};
    use std::{
        fs,
        os::unix::{
            ffi::OsStrExt,
            fs::{symlink, PermissionsExt},
            net::UnixListener,
        },
    };

    fn stamp(path: &Path) -> Stamp {
        Stamp::new(&fs::symlink_metadata(path).unwrap())
    }

    #[test]
    fn suffixes_do_not_require_access_to_the_file() {
        for name in [
            "Photo.JpEg",
            "x.WeBP",
            "x.avif",
            "x.iCo",
            "x.svg",
            "x.m4v",
            "x.m4a",
            "x.PDF",
        ] {
            assert!(thumbnail_candidate(Path::new(name)), "{name}");
        }
        let raw = std::ffi::OsStr::from_bytes(b"\xff.png");
        assert!(thumbnail_candidate(Path::new(raw)));
        for name in [
            "a.jpg.desktop",
            "a.mp4.sh",
            "script.ts",
            "list.m3u8",
            "noext",
            "x.longunknown",
        ] {
            assert!(!thumbnail_candidate(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn only_local_unchanged_regular_files_can_reach_a_decoder() {
        for fs in [
            libc::PROC_SUPER_MAGIC,
            libc::SYSFS_MAGIC,
            libc::NFS_SUPER_MAGIC,
            libc::FUSE_SUPER_MAGIC,
            libc::OVERLAYFS_SUPER_MAGIC,
            0,
        ] {
            assert!(!local(fs));
        }
        assert!(local(libc::BTRFS_SUPER_MAGIC) && local(libc::TMPFS_MAGIC));
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("item.png");
        let accepted = |p: &Path| source(p, stamp(p), "Image").is_some();
        fs::write(&path, b"test").unwrap();
        // Containers can provide an overlay-backed TMPDIR. Exercise both
        // the positive path on local storage and the fallback there.
        let mounted = inspect::filesystem(&inspect::pin(&path).unwrap()).unwrap();
        assert_eq!(accepted(&path), local(mounted));
        let before = stamp(&path);
        let alias = root.join("link.jpg");
        symlink(&path, &alias).unwrap();
        assert!(!accepted(&alias));
        let socket = root.join("special.png");
        let _listener = UnixListener::bind(&socket).unwrap();
        assert!(!accepted(&socket));
        for bin in [".Trash/123/files", ".Trash-123/files"] {
            let folder = root.join(bin);
            fs::create_dir_all(&folder).unwrap();
            let item = folder.join("item.jpg");
            fs::write(&item, b"deleted").unwrap();
            assert!(!accepted(&item));
        }
        fs::rename(&path, root.join("old")).unwrap();
        fs::write(&path, b"replacement").unwrap();
        assert!(source(&path, before, "Image").is_none());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!accepted(&path));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let file = File::create(&path).unwrap();
        assert!(!accepted(&path));
        file.set_len(33 << 20).unwrap();
        assert!(!accepted(&path));
    }

    /// These tiny fixtures use built-in FFmpeg formats. No encoder from a
    /// proprietary codec pack, audio output or user media is needed.
    fn synthesize(path: &Path, args: &[&str]) {
        let input = tempfile::tempfile().unwrap();
        let mut options = vec![
            "-v",
            "error",
            "-nostdin",
            // Several lavfi inputs would otherwise allocate a thread pool
            // per CPU even for a single-frame synthetic test.
            "-cpucount",
            "1",
            "-filter_threads",
            "1",
            "-f",
            "lavfi",
        ];
        options.extend_from_slice(args);
        options.push("pipe:1");
        let bytes = process::capture(&input, Tool::Ffmpeg, &options, &Cancel::default())
            .unwrap_or_else(|e| panic!("Preparing {path:?} with {options:?} failed: {e}"));
        fs::write(path, bytes).unwrap();
    }

    #[test]
    #[ignore = "scripts/test-wayland lumen::preview::thumbnail"]
    fn private_thumbnails() {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        let dir = tempfile::tempdir().unwrap();
        let show = |path: &Path| thumbnail(path, stamp(path), &Cancel::default());
        let picture = dir.path().join("wide.PNG");
        let red = "color=c=red:s=192x96:r=1:d=1";
        synthesize(
            &picture,
            &[
                "-i",
                red,
                "-threads",
                "1",
                "-c:v",
                "png",
                "-f",
                "image2pipe",
            ],
        );
        let cancelled = Cancel::default();
        cancelled.stop();
        assert!(thumbnail(&picture, stamp(&picture), &cancelled).is_none());
        let film = dir.path().join("film.avi");
        synthesize(
            &film,
            &["-i", red, "-threads", "1", "-c:v", "rawvideo", "-f", "avi"],
        );
        let sound = dir.path().join("silence.flac");
        let silent = "anullsrc=r=8000:cl=mono:d=0.2";
        synthesize(&sound, &["-i", silent, "-f", "flac"]);
        assert!(show(&sound).is_none());
        synthesize(
            &sound,
            &[
                "-i",
                silent,
                "-f",
                "lavfi",
                "-i",
                red,
                "-map",
                "0:a",
                "-map",
                "1:v",
                "-c:a",
                "flac",
                "-c:v",
                "png",
                "-threads",
                "1",
                "-disposition:v",
                "attached_pic",
                "-f",
                "flac",
            ],
        );
        for path in [picture, film, sound] {
            let pixels = show(&path).unwrap_or_else(|| panic!("missing thumbnail for {path:?}"));
            assert_eq!((pixels.width, pixels.height), (96, 48));
            assert!(pixels.data[0] > 240 && pixels.data[2] < 12);
            assert_eq!(pixels.data.len(), 96 * 48 * 4);
        }

        // librsvg is optional in FFmpeg packages. Distinguish an absent
        // decoder from a broken request when the decoder is installed.
        let codecs = process::capture(
            &tempfile::tempfile().unwrap(),
            Tool::Ffmpeg,
            &["-v", "error", "-decoders"],
            &Cancel::default(),
        )
        .unwrap();
        let svg = dir.path().join("vector.svg");
        fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="192" height="96">
            <rect width="192" height="96" fill="red"/></svg>"#,
        )
        .unwrap();
        if String::from_utf8_lossy(&codecs).contains("librsvg") {
            let frame = show(&svg).unwrap();
            assert_eq!((frame.width, frame.height), (96, 48));
        }
        fs::write(&svg, "broken").unwrap();
        assert!(show(&svg).is_none());

        let pdf = dir.path().join("portrait.pdf");
        fs::write(
            &pdf,
            b"%PDF-1.3\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n\
            2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n\
            3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 450]>>\nendobj\n\
            trailer\n<</Size 4/Root 1 0 R>>\n%%EOF",
        )
        .unwrap();
        if Path::new("/usr/bin/pdftoppm").is_file() {
            let page = show(&pdf).unwrap();
            assert_eq!((page.width, page.height, page.channels), (64, 96, 3));
        } else {
            assert!(show(&pdf).is_none());
        }
    }
}
