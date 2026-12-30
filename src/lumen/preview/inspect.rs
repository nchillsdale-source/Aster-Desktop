//! The selection is inspected off GTK's main thread. The MIME label is a
//! display hint. It never selects an executable or relaxes decoder limits.
use super::{decode, process, Cancel, Result};
use crate::lumen::{icons::Icon, operations};
use std::{
    ffi::CString,
    fs::{self, File},
    io::Read,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Component, Path},
    sync::Arc,
};

pub(super) struct Item {
    pub name: String,
    pub kind: String,
    pub rows: Vec<(&'static str, String)>,
    pub visual: Visual,
    pub note: Option<&'static str>,
    pub playback: Option<Clip>,
    pub still: Option<Still>,
}

#[derive(Clone)]
pub(super) struct Still {
    pub file: Arc<File>,
    pub pdf: bool,
    pub editable: Option<(std::path::PathBuf, operations::Stamp)>,
}

pub(super) enum Visual {
    Icon(Icon),
    Picture(decode::Pixels),
    Wave(Vec<f64>),
    Text(String),
}

#[derive(Clone)]
pub(super) struct Clip {
    pub file: Arc<File>,
    pub video: bool,
    pub sound: bool,
    pub duration: Option<f64>,
}

const UNAVAILABLE: &str = "This item is unavailable. Refresh the folder and try again.";

pub(in crate::lumen) fn pin(path: &Path) -> Result<File> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(UNAVAILABLE);
    }
    // O_PATH gets the identity first, without opening a FIFO or device.
    // A final symlink can be described but is never followed. Reject links
    // in parent components too, including a swapped-in /proc magic link.
    let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| UNAVAILABLE)?;
    // SAFETY: All-zero fields are valid defaults for Linux's open_how.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC | libc::O_NOFOLLOW) as _;
    how.resolve = libc::RESOLVE_NO_MAGICLINKS | libc::RESOLVE_NO_SYMLINKS;
    // SAFETY: Both pointers remain live for this synchronous syscall.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            libc::AT_FDCWD,
            name.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err("Preview requires a readable location without links in its path.");
    }
    // SAFETY: A successful openat2 transfers one new descriptor.
    Ok(unsafe { File::from_raw_fd(fd as _) })
}

pub(in crate::lumen) fn filesystem(file: &File) -> Option<libc::c_long> {
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: On success fstatfs fully initializes the output structure.
    if unsafe { libc::fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: The syscall succeeded above.
    Some(unsafe { stat.assume_init() }.f_type)
}

fn ordinary(file: &File) -> bool {
    let Some(kind) = filesystem(file) else {
        return false;
    };
    !matches!(
        kind,
        libc::PROC_SUPER_MAGIC
            | libc::SYSFS_MAGIC
            | libc::DEBUGFS_MAGIC
            | libc::TRACEFS_MAGIC
            | libc::SECURITYFS_MAGIC
            | libc::CGROUP_SUPER_MAGIC
            | libc::CGROUP2_SUPER_MAGIC
            | libc::BPF_FS_MAGIC
            | libc::DEVPTS_SUPER_MAGIC
    )
}

fn clean(s: &str) -> String {
    crate::lumen::model::display(Path::new(s))
}

fn folder(item: &mut Item, file: &File, cancel: &Cancel) -> Result<()> {
    // The descriptor still names the selected directory even if it moves.
    // Count one level only, charging hidden and unreadable entries too.
    const LIMIT: usize = 512;
    let entries = fs::read_dir(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .map_err(|_| "Cannot list this folder.")?;
    let (mut folders, mut files) = (0, 0);
    for (i, entry) in entries.take(LIMIT + 1).enumerate() {
        if i == LIMIT {
            item.note = Some("Counts cover the first 512 entries.");
            break;
        }
        if cancel.stopped() {
            return Err(UNAVAILABLE);
        }
        let Ok(entry) = entry else { continue };
        if entry.file_name().as_bytes().starts_with(b".") {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => folders += 1,
            Ok(kind) if kind.is_file() => files += 1,
            _ => {}
        }
    }
    item.kind = "Folder".into();
    item.rows.push(("Visible Folders", folders.to_string()));
    item.rows.push(("Visible Files", files.to_string()));
    Ok(())
}

/// Limit bytes *and* lines, since shaping thousands of empty or extremely
/// narrow lines can cost more than reading a large block of normal prose.
fn text(file: &File) -> Result<(String, bool)> {
    const LIMIT: usize = 32 * 1024;
    let mut bytes = Vec::new();
    process::reader(file)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    let clipped = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let unsupported = "No built-in preview for this file type.";
    let input = match std::str::from_utf8(&bytes) {
        Ok(input) => input,
        Err(error) if clipped && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).map_err(|_| unsupported)?
        }
        Err(_) => return Err(unsupported),
    };
    if input
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(unsupported);
    }
    let lines = input.split_inclusive('\n').take(400).collect::<String>();
    let truncated = clipped || lines.len() < input.len();
    Ok((lines, truncated))
}

pub(super) fn load(path: &Path, cancel: &Cancel) -> Result<Item> {
    if cancel.stopped() {
        return Err(UNAVAILABLE);
    }
    let file = pin(path)?;
    let meta = file.metadata().map_err(|_| UNAVAILABLE)?;
    let name = clean(
        &path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy(),
    );
    // Classification only supplies the fallback graphic. A decoder still
    // sees the original pinned handle and follows the same type/size rules.
    let symbol = Icon::entry(&name.to_lowercase(), &meta, "");
    let mut item = Item {
        name,
        kind: "File".into(),
        rows: Vec::new(),
        visual: Visual::Icon(symbol),
        note: None,
        playback: None,
        still: None,
    };
    if meta.is_file() {
        item.rows
            .push(("Size", glib::format_size(meta.len()).to_string()));
    }
    if let Some(time) = glib::DateTime::from_unix_local(meta.mtime())
        .ok()
        .and_then(|date| date.format("%b %-d, %Y").ok())
    {
        item.rows.push(("Modified", time.to_string()));
    }
    if operations::TrashPaths::load().contains(path) {
        if let Some((name, _)) = operations::trash_name(path) {
            item.name = clean(&name);
        }
        item.kind = "In Trash".into();
        item.visual = Visual::Icon(Icon::Recycle);
        item.note = Some("Restore this item to preview its contents.");
    } else if meta.is_symlink() {
        item.kind = "Symbolic link".into();
        item.note = Some("The preview does not follow links.");
    } else if !ordinary(&file) || !(meta.is_file() || meta.is_dir()) {
        item.kind = "System item".into();
        item.note = Some("Only ordinary files and folders can be previewed.");
    } else if meta.is_dir() {
        if let Err(note) = folder(&mut item, &file, cancel) {
            item.note = Some(note);
        }
    } else if meta.len() == 0 {
        item.note = Some("This file is empty.");
    } else if !cancel.stopped() {
        let suffix = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if let Err(note) = contents(&mut item, path, &suffix, file, &meta, cancel) {
            item.note = Some(note);
        }
    }
    Ok(item)
}

/// Both consumers recognize the same standalone formats. A suffix is only
/// a hint. The restricted helper still has to recognize the actual bytes.
pub(super) fn media_kind(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" | "apng" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "tif" | "tiff" | "bmp"
        | "gif" | "svg" | "avif" | "avifs" | "jxl" | "heic" | "heif" | "hif" | "ico" | "cur" => {
            "Image"
        }
        "pdf" => "Document",
        "mp4" | "m4v" | "webm" | "mkv" | "avi" | "mov" | "qt" | "ogv" | "mpeg" | "mpg" | "flv"
        | "f4v" | "3gp" | "3g2" | "m2ts" | "mts" | "vob" => "Video",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "oga" | "m4a" | "m4b" | "opus" | "aif"
        | "aiff" | "aifc" | "weba" => "Audio",
        _ => return None,
    })
}

fn contents(
    item: &mut Item,
    path: &Path,
    ext: &str,
    file: File,
    meta: &fs::Metadata,
    cancel: &Cancel,
) -> Result<()> {
    const MIB: u64 = 1024 * 1024;
    let Some(kind) = media_kind(ext) else {
        let (body, clipped) = text(&file)?;
        item.kind = if ext.is_empty() {
            "Text".into()
        } else {
            format!("{} text", clean(ext).to_uppercase())
        };
        item.visual = Visual::Text(body);
        if clipped {
            item.note = Some("Excerpt shown. Preview stops at 32 KiB or 400 lines.");
        }
        return Ok(());
    };
    item.kind = format!("{} {kind}", ext.to_ascii_uppercase());
    if matches!(kind, "Image" | "Document") && meta.len() > 64 * MIB {
        return Err("Image and PDF previews are limited to 64 MiB.");
    }
    if ext == "pdf" {
        item.visual = Visual::Picture(decode::frame(&file, true, 0., cancel)?);
        item.still = Some(Still {
            file: Arc::new(file),
            pdf: true,
            editable: None,
        });
        item.rows.push(("Preview", "Page 1".into()));
        return Ok(());
    }
    let streams = decode::probe(&file, cancel);
    if cancel.stopped() {
        return Err(UNAVAILABLE);
    }
    if let Ok(probe) = &streams {
        if let Some(video) = probe.track("video") {
            if let (Some(w), Some(h)) = (video.width, video.height) {
                item.rows.push(("Dimensions", format!("{w} × {h}")));
            }
        }
    }
    if kind == "Image" {
        item.visual = Visual::Picture(decode::frame(&file, false, 0., cancel)?);
        let editable = streams
            .as_ref()
            .ok()
            .filter(|probe| probe.editable(ext))
            .map(|_| (path.to_owned(), operations::Stamp::new(meta)));
        item.still = Some(Still {
            file: Arc::new(file),
            pdf: false,
            editable,
        });
        return Ok(());
    }
    let probe = streams?;
    let video = kind == "Video" && probe.track("video").is_some();
    let sound = probe.track("audio").is_some();
    let track = probe
        .track(if video { "video" } else { "audio" })
        .ok_or("This file has no playable streams.")?;
    if !track.codec_name.is_empty() {
        item.rows
            .push(("Codec", clean(&track.codec_name).to_ascii_uppercase()));
    }
    if !video {
        if let Some(rate) = &track.sample_rate {
            item.rows
                .push(("Sample Rate", format!("{} Hz", clean(rate))));
        }
        if let Some(count) = track.channels {
            item.rows.push(("Channels", count.to_string()));
        }
    }
    let duration = probe.duration();
    if let Some(seconds) = duration {
        item.rows.push(("Duration", super::clock(seconds)));
        if seconds > decode::CLIP {
            item.note = Some("Preview covers the first 2 minutes.");
        }
    }
    item.visual = if video {
        Visual::Picture(decode::frame(&file, false, 0., cancel)?)
    } else {
        Visual::Wave(decode::waveform(&file, cancel)?)
    };
    item.playback = Some(Clip {
        file: Arc::new(file),
        video,
        sound,
        duration,
    });
    Ok(())
}
