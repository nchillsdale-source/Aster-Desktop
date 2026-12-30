//! Quick Setup edits a handful of existing preference documents at once.
//! Prepare each sibling file with the normal private writer before replacing
//! anything. Keep prior file descriptors for a best-effort undo if a final
//! rename fails. Only a successful batch may update the visible desktop.
//! Each rename is atomic. This is not a crash-recovery journal.
use super::{directory, regular, write, write_bytes, ProfileDir};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Setup<'a> {
    files: Vec<Pending>,
    apply: Vec<Box<dyn FnOnce() + 'a>>,
}

struct Pending {
    // Both paths refer to this pinned profile directory through /proc.
    _dir: ProfileDir,
    path: PathBuf,
    staged: PathBuf,
    previous: Option<File>,
    replacement: (u64, u64),
}

impl Pending {
    fn prepare(root: &Path, id: u64, key: &str, value: &impl Serialize) -> io::Result<Self> {
        let dir = ProfileDir::open(root, id, true)?;
        let path = dir.path().join(format!("{key}.json"));
        let previous = match regular(&path) {
            Ok(file) => Some(file),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        // Reserve a private sibling. Never clobber a pre-existing temporary
        // file, even if an earlier process exited with the same PID.
        let staged = path.with_extension(format!("setup-{}", std::process::id()));
        File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staged)?;
        let mut item = Self {
            _dir: dir,
            path,
            staged,
            previous,
            replacement: (0, 0),
        };
        write(&item.staged, value)?;
        let meta = fs::symlink_metadata(&item.staged)?;
        item.replacement = (meta.dev(), meta.ino());
        Ok(item)
    }

    fn undo(&mut self) -> io::Result<()> {
        // Never undo somebody else's subsequent atomic save.
        let meta = fs::symlink_metadata(&self.path)?;
        if (meta.dev(), meta.ino()) != self.replacement {
            return Err(io::Error::other("Preference file changed during setup"));
        }
        if let Some(previous) = &mut self.previous {
            let mut bytes = Vec::new();
            previous.read_to_end(&mut bytes)?;
            write_bytes(&self.path, &bytes)
        } else {
            fs::remove_file(&self.path)
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        // Successful renames have already consumed the staged file.
        let _ = fs::remove_file(&self.staged);
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    Unchanged,
    Partial,
}

impl<'a> Setup<'a> {
    pub(crate) fn stage(&mut self, id: u64, key: &str, value: &impl Serialize) -> io::Result<()> {
        self.files
            .push(Pending::prepare(&directory(), id, key, value)?);
        Ok(())
    }

    pub(crate) fn after_commit(&mut self, apply: impl FnOnce() + 'a) {
        self.apply.push(Box::new(apply));
    }

    pub(crate) fn commit(mut self) -> Result<(), Failure> {
        for (index, file) in self.files.iter().enumerate() {
            if fs::rename(&file.staged, &file.path).is_err() {
                let mut failure = Failure::Unchanged;
                for prior in self.files[..index].iter_mut().rev() {
                    if prior.undo().is_err() {
                        failure = Failure::Partial;
                    }
                }
                return Err(failure);
            }
        }
        for apply in self.apply {
            apply();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_failure_restores_old_bytes_and_removes_new_documents() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let existing = root.join("taskbar.json");
        let old = b"{ \"dock\": false, \"custom\": 7 }";
        fs::write(&existing, old).unwrap();
        let mut setup = Setup::default();
        for name in ["taskbar", "accessibility", "welcome"] {
            setup
                .files
                .push(Pending::prepare(root, 0, name, &true).unwrap());
        }
        setup.after_commit(|| panic!("failed changes must never reach the desktop"));
        fs::remove_file(&setup.files[2].staged).unwrap();
        assert_eq!(setup.commit(), Err(Failure::Unchanged));
        assert_eq!(fs::read(existing).unwrap(), old);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[test]
    fn failed_rollback_is_reported() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let mut setup = Setup::default();
        fs::write(root.join("taskbar.json"), b"{}").unwrap();
        for name in ["taskbar", "welcome"] {
            setup
                .files
                .push(Pending::prepare(root, 0, name, &true).unwrap());
        }
        fs::remove_file(&setup.files[1].staged).unwrap();
        fs::create_dir(root.join(format!("taskbar.json.{}.tmp", std::process::id()))).unwrap();
        assert_eq!(setup.commit(), Err(Failure::Partial));
        assert!(!root.join("welcome.json").exists());
    }
}
