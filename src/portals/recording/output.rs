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
    path::{Component, Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(crate) struct Output {
    folder: PathBuf,
    directory: File,
    file: File,
    temporary: Option<PathBuf>,
    stem: String,
}

const SUBFOLDER: &str = "Use a real Screencasts or Clips folder inside Videos. Aster cannot save through a shortcut there.";

impl Output {
    pub fn new(folder: &Path) -> Result<Self, &'static str> {
        if !folder.is_absolute() || folder.components().any(|part| part == Component::ParentDir) {
            return Err(SAVE);
        }
        Self::create(folder).map_err(|_| {
            if fs::symlink_metadata(folder).is_ok_and(|m| m.is_symlink()) {
                SUBFOLDER
            } else {
                SAVE
            }
        })
    }

    /// A user's configured Videos directory may itself point to another
    /// drive. Pin that parent first, then create/open the Aster-managed
    /// Screencasts or Clips directory without following a redirect.
    fn open_folder(folder: &Path) -> io::Result<File> {
        let parent = folder.parent().ok_or(ErrorKind::InvalidInput)?;
        let name = folder.file_name().ok_or(ErrorKind::InvalidInput)?;
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
        let videos = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH)
            .open(parent)?;
        let pinned = PathBuf::from(format!("/proc/self/fd/{}", videos.as_raw_fd()));
        if crate::lumen::TrashPaths::load().reserved(&fs::read_link(&pinned)?) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let target = pinned.join(name);
        if let Err(e) = DirBuilder::new().mode(0o700).create(&target) {
            if e.kind() != ErrorKind::AlreadyExists {
                return Err(e);
            }
        }
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH | libc::O_NOFOLLOW)
            .open(target)
    }

    fn create(folder: &Path) -> io::Result<Self> {
        let directory = Self::open_folder(folder)?;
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
        let meta = output.file.metadata()?;
        if !private(&meta) || meta.nlink() != u64::from(output.temporary.is_some()) {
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

    #[cfg(test)]
    pub fn publish(self, discard: &AtomicBool) -> Result<PathBuf, &'static str> {
        self.publish_as_clip(discard, "Screencast", "webm")
    }

    pub fn publish_as_clip(
        mut self,
        discard: &AtomicBool,
        kind: &str,
        extension: &str,
    ) -> Result<PathBuf, &'static str> {
        if !matches!(
            (kind, extension),
            ("Screencast" | "Clip" | "Replay", "mkv" | "webm") | ("Animation", "gif")
        ) {
            return Err(SAVE);
        }
        self.stem = self.stem.replacen("Screencast", kind, 1);
        check(discard)?;
        self.file.sync_all().map_err(|_| SAVE)?;
        let meta = self.file.metadata().map_err(|_| SAVE)?;
        let directory = self.directory.metadata().map_err(|_| SAVE)?;
        let current = fs::symlink_metadata(&self.folder).map_err(|_| SAVE)?;
        if meta.len() == 0
            || !private(&meta)
            || meta.nlink() != u64::from(self.temporary.is_some())
            || !current.is_dir()
            || (directory.dev(), directory.ino()) != (current.dev(), current.ino())
        {
            return Err(SAVE);
        }
        for index in 1..=100 {
            check(discard)?;
            let name = if index == 1 {
                format!("{}.{extension}", self.stem)
            } else {
                format!("{} ({index}).{extension}", self.stem)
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

fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and cannot fail.
    meta.is_file() && meta.mode() & 0o077 == 0 && meta.uid() == unsafe { libc::geteuid() }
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

    #[test]
    fn configured_video_drive_is_allowed_but_the_output_folder_must_be_real() {
        let root = tempfile::tempdir().unwrap();
        let volume = root.path().join("disk");
        fs::create_dir(&volume).unwrap();
        let videos = root.path().join("Videos");
        symlink(&volume, &videos).unwrap();
        let folder = videos.join("Clips");
        let output = Output::new(&folder).unwrap();
        output.writer().unwrap().write_all(b"clip").unwrap();
        let saved = output
            .publish_as_clip(&AtomicBool::new(false), "Clip", "webm")
            .unwrap();
        assert_eq!(saved.parent(), Some(folder.as_path()));
        assert_eq!(fs::read(&saved).unwrap(), b"clip");
        assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, 0o700);
        let alias = videos.join("Screencasts");
        symlink(&folder, &alias).unwrap();
        assert_eq!(Output::new(&alias).err(), Some(SUBFOLDER));
        assert!(Output::new(&videos.join("unused/../Clips")).is_err());
        assert!(!videos.join("unused").exists());
        let in_progress = Output::new(&folder).unwrap();
        in_progress.writer().unwrap().write_all(b"new").unwrap();
        let other = root.path().join("second-disk");
        fs::create_dir_all(other.join("Clips")).unwrap();
        fs::remove_file(&videos).unwrap();
        symlink(&other, &videos).unwrap();
        assert_eq!(in_progress.publish(&AtomicBool::new(false)), Err(SAVE));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        assert_eq!(fs::read_dir(volume.join("Clips")).unwrap().count(), 1);
    }

    #[test]
    fn redirects_and_permission_changes_retire_unpublished_clips() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Videos/Screencasts");
        let moved = root.path().join("Retired");
        let output = Output::new(&folder).unwrap();
        output.writer().unwrap().write_all(b"clip").unwrap();
        fs::rename(&folder, &moved).unwrap();
        symlink(&moved, &folder).unwrap();
        assert_eq!(output.publish(&AtomicBool::new(false)), Err(SAVE));
        let output = Output::new(&moved).unwrap();
        let mut writer = output.writer().unwrap();
        writer.write_all(b"private").unwrap();
        writer
            .set_permissions(fs::Permissions::from_mode(0o640))
            .unwrap();
        assert_eq!(output.publish(&AtomicBool::new(false)), Err(SAVE));
        assert_eq!(fs::read_dir(&moved).unwrap().count(), 0);
    }

    #[test]
    fn clip_kind_and_extension_allow_only_fixed_media_names() {
        let root = tempfile::tempdir().unwrap();
        let save = |kind: &str, extension: &str| {
            let output = Output::new(root.path()).unwrap();
            output.writer().unwrap().write_all(b"clip").unwrap();
            output.publish_as_clip(&AtomicBool::new(false), kind, extension)
        };
        for (kind, ext) in [
            ("Clip", "../clip"),
            ("Private", "gif"),
            ("Screencast", "gif"),
            ("Animation", "webm"),
            ("../Replay", "mkv"),
        ] {
            assert_eq!(save(kind, ext), Err(SAVE));
        }
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        for (kind, ext) in [("Animation", "gif"), ("Clip", "webm"), ("Replay", "mkv")] {
            let path = save(kind, ext).unwrap();
            assert_eq!(path.parent(), Some(root.path()));
            assert!(path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(kind));
            assert_eq!(path.extension().unwrap(), ext);
            assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
        }
    }
}
