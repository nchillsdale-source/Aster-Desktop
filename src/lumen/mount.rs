//! Respect the user's chosen traversal root, even when an unrelated tree
//! has been bind-mounted under it. Bind mounts can share both a device and
//! an inode with a path elsewhere, so comparing st_dev alone is insufficient.
use std::{
    ffi::CString,
    fs::Metadata,
    io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};

// A path on the machine can still name a network share, GVfs bridge or
// automounter. Never probe one just because it has a local-looking address.
pub(crate) fn local(kind: &str, source: &Path, root: &Path) -> bool {
    match kind {
        "overlay" => root == Path::new("/"),
        "fuseblk" => source.starts_with("/dev"),
        "ext2" | "ext3" | "ext4" | "xfs" | "btrfs" | "bcachefs" | "zfs" | "f2fs" | "vfat"
        | "msdos" | "exfat" | "ntfs" | "ntfs3" | "hfs" | "hfsplus" | "udf" | "iso9660"
        | "squashfs" | "erofs" | "jfs" | "reiserfs" => true,
        _ => false,
    }
}

pub(super) struct Boundary {
    device: u64,
    mount: Option<u64>,
}

impl Boundary {
    /// Follow the root if the user explicitly opened an alias. Subsequent
    /// checks inspect directory entries themselves, including dangling links.
    pub fn new(root: &Path, metadata: &Metadata) -> io::Result<Self> {
        Ok(Self {
            device: metadata.dev(),
            mount: mount_id(root, 0)?,
        })
    }

    pub fn contains(&self, path: &Path, metadata: &Metadata) -> io::Result<bool> {
        Ok(metadata.dev() == self.device
            && (self.mount.is_none() || mount_id(path, libc::AT_SYMLINK_NOFOLLOW)? == self.mount))
    }
}

pub(super) fn mount_id(path: &Path, flags: i32) -> io::Result<Option<u64>> {
    read_id(path, flags, libc::STATX_MNT_ID)
}

/// A device name and a mount point can both be reused for a different
/// removable disk. Prefer the ID that is unique for the duration of a boot.
pub(crate) fn instance(path: &Path) -> Option<u64> {
    let flags = libc::AT_SYMLINK_NOFOLLOW;
    read_id(path, flags, libc::STATX_MNT_ID_UNIQUE)
        .ok()
        .flatten()
        .or_else(|| mount_id(path, flags).ok().flatten())
}

fn read_id(path: &Path, flags: i32, mask: u32) -> io::Result<Option<u64>> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = std::mem::MaybeUninit::<libc::statx>::zeroed();
    // SAFETY: statx receives one live NUL-terminated path and writable
    // storage of the correct size. No symlink target or file data is read.
    let result = unsafe {
        libc::statx(
            libc::AT_FDCWD,
            name.as_ptr(),
            flags | libc::AT_NO_AUTOMOUNT | libc::AT_STATX_DONT_SYNC,
            mask,
            stat.as_mut_ptr(),
        )
    };
    if result != 0 {
        let error = io::Error::last_os_error();
        // Older Linux kernels predate mount IDs. Preserve the existing
        // device and cycle guards there, but never ignore an I/O failure.
        return match error.raw_os_error() {
            Some(libc::ENOSYS | libc::EINVAL) => Ok(None),
            _ => Err(error),
        };
    }
    // SAFETY: statx succeeded and the buffer started initialized to zeros.
    let stat = unsafe { stat.assume_init() };
    Ok((stat.stx_mask & mask != 0).then_some(stat.stx_mnt_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn the_same_device_does_not_necessarily_mean_the_same_mount() {
        let root = tempfile::tempdir().unwrap();
        let link = root.path().join("dangling");
        symlink("missing", &link).unwrap();
        let info = fs::symlink_metadata(&link).unwrap();
        let mut boundary = Boundary::new(root.path(), &fs::metadata(root.path()).unwrap()).unwrap();
        assert!(boundary.contains(&link, &info).unwrap());
        // Simulate an enclosing bind mount without requiring any mount
        // privileges. The device, inode and file path are unchanged.
        if let Some(id) = boundary.mount {
            boundary.mount = Some(id.wrapping_add(1));
            assert!(!boundary.contains(&link, &info).unwrap());
        }
        boundary.mount = None;
        boundary.device = boundary.device.wrapping_add(1);
        assert!(!boundary.contains(&link, &info).unwrap());
    }
}
