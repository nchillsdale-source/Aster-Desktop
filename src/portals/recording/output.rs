//! A completed clip is the only public directory entry. Pin the destination
//! directory while encoding and never replace an existing name or symlink.
use super::{check, SAVE};
use std::{
    ffi::CString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(super) struct Output {
    folder: PathBuf,
    directory: File,
    file: File,
    temporary: Option<PathBuf>,
    stem: String,
}

impl Output {
    pub fn new(folder: &Path) -> Result<Self, &'static str> {
        Self::create(folder).map_err(|_| SAVE)
    }

    fn create(folder: &Path) -> io::Result<Self> {
        if !folder.is_absolute() {
            return Err(ErrorKind::InvalidInput.into());
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH)
            .open(folder)?;
        let base = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
        let (file, temporary) = match OpenOptions::new()
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_TMPFILE)
            .open(&base)
        {
            Ok(output) => (output, None),
            // Some removable filesystems do not support anonymous files.
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::EOPNOTSUPP | libc::EINVAL | libc::EISDIR)
                ) =>
            {
                let path = base.join(format!(".aster-{}.part", glib::uuid_string_random()));
                let file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)?;
                (file, Some(path))
            }
            Err(e) => return Err(e),
        };
        let stamp = glib::DateTime::now_local()
            .and_then(|t| t.format("%Y-%m-%d %H-%M-%S"))
            .map_or_else(
                |_| glib::uuid_string_random().to_string(),
                |time| time.to_string(),
            );
        let output = Self {
            folder: folder.to_owned(),
            directory,
            file,
            temporary,
            stem: format!("Screencast {stamp}"),
        };
        if output.file.metadata()?.mode() & 0o077 != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(output)
    }

    pub fn writer(&self) -> Result<File, &'static str> {
        self.file.try_clone().map_err(|_| SAVE)
    }

    fn publish_as(&self, name: &str) -> io::Result<()> {
        let dest = CString::new(name)?;
        let fd = self.directory.as_raw_fd();
        let rc = if let Some(path) = &self.temporary {
            if !same_file(&self.file, path) {
                return Err(ErrorKind::NotFound.into());
            }
            let source = CString::new(path.as_os_str().as_bytes())?;
            // SAFETY: both strings and the directory handle remain valid for
            // this call. RENAME_NOREPLACE atomically protects existing names.
            unsafe {
                libc::renameat2(
                    libc::AT_FDCWD,
                    source.as_ptr(),
                    fd,
                    dest.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
        } else {
            let source = CString::new(format!("/proc/self/fd/{}", self.file.as_raw_fd()))?;
            // SAFETY: the proc link points at our live O_TMPFILE and the
            // destination has a single generated component in the pinned dir.
            unsafe {
                libc::linkat(
                    libc::AT_FDCWD,
                    source.as_ptr(),
                    fd,
                    dest.as_ptr(),
                    libc::AT_SYMLINK_FOLLOW,
                )
            }
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn publish(mut self, discard: &AtomicBool) -> Result<PathBuf, &'static str> {
        check(discard)?;
        self.file.sync_all().map_err(|_| SAVE)?;
        let meta = self.file.metadata().map_err(|_| SAVE)?;
        let directory = self.directory.metadata().map_err(|_| SAVE)?;
        let current = fs::metadata(&self.folder).map_err(|_| SAVE)?;
        if meta.len() == 0
            || meta.nlink() != u64::from(self.temporary.is_some())
            || (directory.dev(), directory.ino()) != (current.dev(), current.ino())
        {
            return Err(SAVE);
        }
        for index in 1..=100 {
            check(discard)?;
            let name = if index == 1 {
                format!("{}.webm", self.stem)
            } else {
                format!("{} ({index}).webm", self.stem)
            };
            match self.publish_as(&name) {
                Ok(()) => {
                    self.temporary = None;
                    return Ok(self.folder.join(name));
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(SAVE),
            }
        }
        Err(SAVE)
    }
}

fn same_file(file: &File, path: &Path) -> bool {
    let (Ok(a), Ok(b)) = (file.metadata(), fs::symlink_metadata(path)) else {
        return false;
    };
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Some(path) = &self.temporary {
            if same_file(&self.file, path) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::unix::fs::symlink};

    #[test]
    fn publication_skips_existing_names_and_links() {
        let root = tempfile::tempdir().unwrap();
        let mut output = Output::new(root.path()).unwrap();
        output.stem = "Screencast".into();
        let old = root.path().join("Screencast.webm");
        fs::write(&old, b"old").unwrap();
        let link = root.path().join("Screencast (2).webm");
        symlink(&old, &link).unwrap();
        output.writer().unwrap().write_all(b"new").unwrap();
        let actual = output.publish(&AtomicBool::new(false)).unwrap();
        assert_eq!(actual, root.path().join("Screencast (3).webm"));
        assert_eq!(fs::read(actual).unwrap(), b"new");
        assert_eq!(fs::read(old).unwrap(), b"old");
        assert!(link.is_symlink());
    }
}
