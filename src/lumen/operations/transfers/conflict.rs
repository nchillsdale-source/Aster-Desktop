//! A replacement always saves the previous regular file under a second,
//! visible name in the same pinned directory. Every rename is exclusive,
//! including rollback. A race can leave a backup, never erase a version.

use super::super::engine::{failed, rename_exclusive, Action, Item, Result, Stamp};
use super::flow::{self, Progress};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone)]
pub(in crate::lumen::operations) enum Resolution {
    Ask,
    KeepBoth,
    Rename(String),
    Replace(Replacement),
}

#[derive(Clone)]
pub(in crate::lumen::operations) struct Replacement {
    seen: Stamp,
    pub backup: PathBuf,
}

pub(in crate::lumen::operations) struct Version {
    pub size: u64,
    pub modified: Option<SystemTime>,
    path: PathBuf,
    stamp: Stamp,
}

impl Version {
    fn read(path: &Path, meta: &fs::Metadata) -> Self {
        Self {
            size: meta.len(),
            modified: meta.modified().ok(),
            path: path.to_owned(),
            stamp: Stamp::new(meta),
        }
    }
}

pub(in crate::lumen::operations) struct Review {
    pub incoming: Version,
    pub existing: Version,
    pub replacement: Option<Replacement>,
}

impl Review {
    pub fn inspect(item: &Item) -> Option<Self> {
        if !matches!(item.action, Action::Copy | Action::Move) {
            return None;
        }
        let path = item.target.as_ref()?;
        if !item.parent?.same_directory(path.parent()?) {
            return None;
        }
        let source = fs::symlink_metadata(&item.source).ok()?;
        let target = fs::symlink_metadata(path).ok()?;
        if !source.is_file() || !target.is_file() || Stamp::new(&source) != item.original {
            return None;
        }
        let incoming = Version::read(&item.source, &source);
        let existing = Version::read(path, &target);
        let replacement = if incoming.stamp.id != existing.stamp.id && target.nlink() == 1 {
            backup_name(&item.source, path).map(|backup| Replacement {
                seen: existing.stamp,
                backup,
            })
        } else {
            None
        };
        Some(Self {
            incoming,
            existing,
            replacement,
        })
    }

    pub fn compare(&self, token: &gio::Cancellable) -> Result<bool> {
        let mut a = flow::source_file(&self.incoming.path, self.incoming.stamp)?;
        let mut b = flow::source_file(&self.existing.path, self.existing.stamp)?;
        let progress = Progress {
            token,
            bytes: &Default::default(),
            flow: None,
        };
        let same = self.incoming.size == self.existing.size
            && flow::compare(&mut a, &mut b, self.incoming.size, &progress)?;
        self.incoming.stamp.check(&self.incoming.path)?;
        self.existing.stamp.check(&self.existing.path)?;
        Ok(same)
    }
}

fn backup_name(source: &Path, path: &Path) -> Option<PathBuf> {
    let file = path.file_name()?.to_string_lossy();
    for index in 1..=128 {
        let suffix = if index == 1 {
            ".previous".to_owned()
        } else {
            format!(".previous.{index}")
        };
        let name = if file.len() + suffix.len() > 255 {
            format!("Lumen-{}{}", glib::uuid_string_random(), suffix)
        } else {
            format!("{file}{suffix}")
        };
        let backup = path.with_file_name(name);
        if backup == source {
            continue;
        }
        match fs::symlink_metadata(&backup) {
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(backup),
            Err(_) => return None,
        }
    }
    None
}

pub(in crate::lumen::operations) struct Backup<'a> {
    target: &'a Path,
    saved: Option<(PathBuf, Stamp)>,
}

impl<'a> Backup<'a> {
    pub fn make(target: &'a Path, reviewed: Option<&Replacement>) -> Result<Self> {
        let mut guard = Self {
            target,
            saved: None,
        };
        if let Some(review) = reviewed {
            let changed = || failed("The existing file changed. Review both files again.");
            let backup = target.with_file_name(review.backup.file_name().ok_or_else(changed)?);
            let meta = fs::symlink_metadata(target).map_err(|_| changed())?;
            if !meta.is_file() || meta.nlink() != 1 || Stamp::new(&meta) != review.seen {
                return Err(changed());
            }
            rename_exclusive(target, &backup)?;
            let moved = Stamp::new(&fs::symlink_metadata(&backup)?);
            guard.saved = Some((backup, moved));
            if moved.id != review.seen.id {
                return Err(changed());
            }
        }
        Ok(guard)
    }

    pub fn commit(mut self) {
        self.saved.take();
    }
}

impl Drop for Backup<'_> {
    fn drop(&mut self) {
        if let Some((backup, stamp)) = &self.saved {
            if stamp.check(backup).is_ok() {
                let _ = rename_exclusive(backup, self.target);
            }
        }
    }
}
