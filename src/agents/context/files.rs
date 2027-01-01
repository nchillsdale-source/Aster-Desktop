//! Linux descriptor boundary shared by discovery, preview and Git overview.
//! Each caller supplies its own allowlist. Sharing the low-level reads never
//! makes hidden metadata available in the file picker or model attachments.
//!
//! A canonical path or a symlink_metadata check followed by File::open
//! leaves a race if a checkout changes between those operations. Ask Linux
//! to enforce the entire path walk, including intermediate directories.

use super::MAX_FILE;
use std::{
    ffi::{CString, OsStr},
    fs::{self, File, Metadata, OpenOptions, ReadDir},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path},
};

/// O_PATH takes a stable reference to a filesystem object without reading
/// it or invoking a device driver. Reject symlinks even at the last component
/// by deliberately omitting O_NOFOLLOW, which would pin a final symlink.
pub(crate) fn pin(root: Option<&File>, path: &OsStr) -> io::Result<File> {
    let name = CString::new(path.as_bytes())?;
    // SAFETY: open_how contains integer fields whose reserved bits and mode
    // must start at zero when no file creation flags are requested.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC) as _;
    how.resolve = libc::RESOLVE_NO_SYMLINKS | libc::RESOLVE_NO_MAGICLINKS;
    let directory = if let Some(root) = root {
        // The selected project may itself be on a mounted drive. Do not
        // traverse nested mounts (including bind mounts) inside it.
        how.resolve |= libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV;
        root.as_raw_fd()
    } else {
        how.flags |= libc::O_DIRECTORY as u64;
        libc::AT_FDCWD
    };
    // SAFETY: name is NUL-terminated, how has the Linux ABI and correct
    // byte count, and any directory descriptor stays open across the call.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            directory,
            name.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat2 returned one new owned descriptor on success.
    Ok(unsafe { File::from_raw_fd(fd as _) })
}

/// A few virtual filesystems label generated kernel interfaces as regular
/// files. Exclude them even if they are explicitly selected as the root.
fn ordinary_filesystem(file: &File) -> bool {
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: fstatfs initializes stat on success. The descriptor is live.
    if unsafe { libc::fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: the successful fstatfs above filled every field.
    let kind = unsafe { stat.assume_init() }.f_type;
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

pub(crate) fn project(path: &Path) -> Result<File, String> {
    if !path.is_absolute()
        || path.file_name().is_none()
        || path.components().any(|part| part == Component::ParentDir)
    {
        return Err("Choose a project folder inside the filesystem.".into());
    }
    let root = pin(None, path.as_os_str()).map_err(|error| {
        if error.raw_os_error() == Some(libc::ENOSYS) {
            "Project previews need a Linux kernel with openat2 support."
        } else {
            "Choose a readable project folder without symbolic links in its path."
        }
    })?;
    if !ordinary_filesystem(&root) {
        return Err("Choose a folder on a regular filesystem.".into());
    }
    Ok(root)
}

/// Reopen only the kernel's reference to an object we already hold. No user
/// path is appended to this string. The original descriptor remains live
/// until the read handle is open, so its number cannot be reused meanwhile.
pub(in crate::agents) fn descriptor(file: &File) -> String {
    format!("/proc/self/fd/{}", file.as_raw_fd())
}

pub(super) fn entries(root: &File, folder: &str) -> io::Result<ReadDir> {
    if folder.is_empty() {
        return fs::read_dir(descriptor(root));
    }
    let dir = pin(Some(root), OsStr::new(folder))?;
    fs::read_dir(descriptor(&dir))
}

pub(crate) fn metadata(root: &File, relative: &str) -> io::Result<Metadata> {
    pin(Some(root), OsStr::new(relative))?.metadata()
}

pub(super) fn regular(metadata: &Metadata) -> bool {
    // Multiple directory entries could point to sensitive data outside the
    // project, even without any symlink. Never offer a multiply-linked file.
    metadata.is_file() && metadata.nlink() == 1
}

const UNAVAILABLE: &str = "This file is unavailable or has changed. Refresh the overview.";
const TOO_LARGE: &str = "This file exceeds the 16 KiB preview limit. Choose a smaller file.";

pub(crate) fn read(root: &File, relative: &str) -> Result<String, String> {
    read_versioned(root, relative).map(|(text, _)| text)
}

/// Return metadata from the actual read handle. A separate path lookup
/// could accidentally associate old bytes with a new file's identity.
pub(super) fn read_versioned(root: &File, relative: &str) -> Result<(String, Metadata), String> {
    let pinned = pin(Some(root), OsStr::new(relative)).map_err(|_| UNAVAILABLE)?;
    let before = pinned.metadata().map_err(|_| UNAVAILABLE)?;
    read_pinned(&pinned, &before)
}

/// A reviewed operation has already inspected the target's ownership and
/// permissions. Read that same pinned inode even if the path changes.
pub(in crate::agents) fn read_pinned(
    pinned: &File,
    before: &Metadata,
) -> Result<(String, Metadata), String> {
    if !regular(before) {
        return Err("Choose a regular project file without links.".into());
    }
    if before.len() > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(descriptor(pinned))
        .map_err(|_| UNAVAILABLE)?;
    // Reading one extra byte distinguishes an exact-size file from a file
    // that grew after metadata inspection. Never return a partial preview.
    let mut bytes = Vec::with_capacity(before.len() as usize);
    (&mut file)
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    let after = file.metadata().map_err(|_| UNAVAILABLE)?;
    if !regular(&after)
        || before.len() != bytes.len() as u64
        || before.len() != after.len()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err(UNAVAILABLE.into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "Choose a UTF-8 text file.")?;
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err("This file appears to be binary. Choose a plain text file.".into());
    }
    Ok((text, after))
}
