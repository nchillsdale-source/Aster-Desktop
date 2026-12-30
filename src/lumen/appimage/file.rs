//! A suffix offers the action. It never establishes that a program is
//! runnable or trustworthy. Keep the same open file across the prompt.
use super::candidate;
use crate::lumen::{
    display,
    operations::{Stamp, TrashPaths},
    preview,
};
use std::{
    fs::{File, Metadata, Permissions},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, &'static str>;

const LOCAL: &str = "Choose a regular AppImage on local storage, outside the Recycle Bin and without links in its path.";
const CHANGED: &str = "The AppImage changed. Refresh the folder and review it again.";
const INVALID: &str =
    "This file has no valid AppImage header. Check the download or use Open With.";
const UNSAFE: &str =
    "Use a private copy you own, without shared write access or special privileges.";
const PERMISSION: &str =
    "Could not allow this AppImage to run. Check its permissions and location.";
const LOCATION: &str = "This location does not allow programs to run. Move the AppImage to a local applications folder.";

/// Both AppImage formats carry an AI marker inside a Linux executable.
/// Check the ELF header and the declared program table without loading,
/// extracting or invoking the untrusted runtime. The kernel validates the
/// executable itself. This check says nothing about the publisher.
fn header(bytes: &[u8; 64], size: u64) -> bool {
    if !bytes.starts_with(b"\x7fELF")
        || bytes[6] != 1
        || !matches!(&bytes[8..11], b"AI\x01" | b"AI\x02")
    {
        return false;
    }
    let little = match bytes[5] {
        1 => true,
        2 => false,
        _ => return false,
    };
    let word = |offset| {
        let data = [bytes[offset], bytes[offset + 1]];
        if little {
            u16::from_le_bytes(data)
        } else {
            u16::from_be_bytes(data)
        }
    };
    let version = if little {
        1_u32.to_le_bytes()
    } else {
        1_u32.to_be_bytes()
    };
    if !matches!(word(16), 2 | 3) || word(18) == 0 || bytes[20..24] != version {
        return false;
    }
    let (header_len, entry_len, table, fields) = match bytes[4] {
        1 => {
            let data = bytes[28..32].try_into().unwrap();
            let at = if little {
                u32::from_le_bytes(data)
            } else {
                u32::from_be_bytes(data)
            };
            (52, 32, u64::from(at), 40)
        }
        2 => {
            let data = bytes[32..40].try_into().unwrap();
            let at = if little {
                u64::from_le_bytes(data)
            } else {
                u64::from_be_bytes(data)
            };
            (64, 56, at, 52)
        }
        _ => return false,
    };
    let count = word(fields + 4);
    word(fields) == header_len
        && word(fields + 2) == entry_len
        && count > 0
        && table >= u64::from(header_len)
        && table
            .checked_add(u64::from(entry_len) * u64::from(count))
            .is_some_and(|end| end <= size)
}

fn pin(path: &Path) -> Result<File> {
    if !candidate(path) || TrashPaths::load().reserved(path) {
        return Err(LOCAL);
    }
    // Reject invisible separators and formatting in the reviewed path.
    // Keep joiners used to render ordinary text and emoji intact.
    if path.to_str().is_none_or(|name| {
        name != display(path) || name.contains(['\u{00ad}', '\u{200b}', '\u{2060}', '\u{feff}'])
    }) {
        return Err("Rename the file or folder to remove unreadable or hidden characters.");
    }
    let file = preview::pin(path).map_err(|_| LOCAL)?;
    if !file.metadata().is_ok_and(|meta| meta.is_file())
        || !preview::filesystem(&file).is_some_and(preview::local)
    {
        return Err(LOCAL);
    }
    Ok(file)
}

fn check(file: &File, meta: &Metadata) -> Result<()> {
    // Only an ordinary file belonging to this user or a non-writable,
    // pre-installed system program. Never chmod a shared inode.
    // SAFETY: geteuid takes no arguments and cannot fail.
    let own = meta.uid() == unsafe { libc::geteuid() };
    if meta.nlink() != 1
        || meta.mode() & 0o7022 != 0
        || (!own && (meta.uid() != 0 || meta.mode() & 0o101 != 0o101))
    {
        return Err(UNSAFE);
    }
    // SAFETY: a null value with zero size queries only the attribute size.
    let attrs = unsafe {
        libc::fgetxattr(
            file.as_raw_fd(),
            c"security.capability".as_ptr(),
            std::ptr::null_mut(),
            0,
        )
    };
    if attrs >= 0
        || !matches!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ENODATA | libc::EOPNOTSUPP)
        )
    {
        return Err(UNSAFE);
    }
    let mut volume = std::mem::MaybeUninit::uninit();
    // SAFETY: fstatvfs initializes the output on success.
    if unsafe { libc::fstatvfs(file.as_raw_fd(), volume.as_mut_ptr()) } != 0 {
        return Err(LOCAL);
    }
    // SAFETY: the previous call succeeded.
    if unsafe { volume.assume_init() }.f_flag & libc::ST_NOEXEC != 0 {
        return Err(LOCATION);
    }
    let mut bytes = [0; 64];
    if file.read_exact_at(&mut bytes, 0).is_err() || !header(&bytes, meta.len()) {
        return Err(INVALID);
    }
    Ok(())
}

pub(super) struct Image {
    pub path: PathBuf,
    pub file: File,
    meta: Metadata,
}

impl Image {
    pub fn inspect(path: PathBuf, expected: Stamp) -> Result<Self> {
        let source = pin(&path)?;
        let file = preview::reader(&source).map_err(|_| LOCAL)?;
        let meta = file.metadata().map_err(|_| CHANGED)?;
        if Stamp::new(&meta) != expected {
            return Err(CHANGED);
        }
        check(&file, &meta)?;
        Ok(Self { path, file, meta })
    }

    pub fn needs_permission(&self) -> bool {
        self.meta.mode() & 0o100 == 0
    }

    /// Confirm both the path and the pinned file still name the reviewed
    /// object. A permission change advances ctime, so verify every other
    /// characteristic and use the new stamp for the final pathname check.
    pub fn authorize(self, allow_permission: bool) -> Result<Self> {
        self.verify(&self.meta)?;
        if self.needs_permission() {
            if !allow_permission {
                return Err(PERMISSION);
            }
            let mode = self.meta.mode() & 0o777 | 0o100;
            self.file
                .set_permissions(Permissions::from_mode(mode))
                .map_err(|_| PERMISSION)?;
            let now = self.file.metadata().map_err(|_| CHANGED)?;
            if now.mode() & 0o777 != mode {
                return Err(PERMISSION);
            }
            if now.len() != self.meta.len()
                || now.mtime() != self.meta.mtime()
                || now.mtime_nsec() != self.meta.mtime_nsec()
                || now.uid() != self.meta.uid()
                || now.gid() != self.meta.gid()
            {
                return Err(CHANGED);
            }
            self.verify(&now)?;
        }
        Ok(self)
    }

    fn verify(&self, expected: &Metadata) -> Result<()> {
        let current = pin(&self.path).map_err(|_| CHANGED)?;
        let stamp = Stamp::new(expected);
        if current.metadata().map(|m| Stamp::new(&m)).ok() != Some(stamp) {
            return Err(CHANGED);
        }
        check(&self.file, expected)?;
        if self.file.metadata().map(|m| Stamp::new(&m)).ok() != Some(stamp) {
            return Err(CHANGED);
        }
        Ok(())
    }
}
