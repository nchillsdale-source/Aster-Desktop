//! A folder total counts logical file bytes, like the Size column. Only
//! metadata is needed. Reuse Disk Usage's pinned, local-only root so even
//! the first row cannot silently redirect a scan through a link or mount.
use super::{cache::Recording, Total};
use crate::lumen::{
    inspect::Root,
    operations::{Stamp, TrashPaths},
    preview::Cancel,
};
use std::{
    collections::HashSet,
    fs,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_ENTRIES: usize = 1_000_000;
const MAX_DEPTH: usize = 96;
const MAX_TIME: Duration = Duration::from_secs(6);

struct Walk<'a> {
    record: Option<&'a mut Recording>,
    root: &'a Root,
    bin: &'a TrashPaths,
    cancel: &'a Cancel,
    deadline: Instant,
    left: usize,
    linked: HashSet<(u64, u64)>,
}

type Result<T> = std::result::Result<T, Total>;

impl Walk<'_> {
    fn check(&self) -> Result<()> {
        if self.cancel.stopped() || Instant::now() >= self.deadline {
            Err(Total::Limit)
        } else {
            Ok(())
        }
    }

    fn directory(&mut self, path: &Path, expected: Stamp, depth: usize) -> Result<u64> {
        self.check()?;
        if depth >= MAX_DEPTH {
            return Err(Total::Limit);
        }
        let pin = self.root.entry(path).map_err(|_| Total::Unknown)?;
        let same = || {
            pin.metadata()
                .is_ok_and(|meta| meta.is_dir() && Stamp::new(&meta) == expected)
        };
        if let Some(record) = self.record.as_deref_mut() {
            record.watch(&pin, true);
        }
        if !same() {
            return Err(Total::Unknown);
        }
        let entries = fs::read_dir(format!("/proc/self/fd/{}", pin.as_raw_fd()))
            .map_err(|_| Total::Unknown)?;
        let mut bytes = 0u64;
        for item in entries {
            self.check()?;
            self.left = self.left.checked_sub(1).ok_or(Total::Limit)?;
            let item = item.map_err(|_| Total::Unknown)?;
            if item.file_type().map_err(|_| Total::Unknown)?.is_symlink() {
                continue;
            }
            let child = path.join(item.file_name());
            let child_pin = self.root.entry(&child).map_err(|_| Total::Unknown)?;
            let meta = child_pin.metadata().map_err(|_| Total::Unknown)?;
            let count = if meta.is_dir() {
                if self.bin.reserved(&child) {
                    continue;
                }
                drop(child_pin);
                self.directory(&child, Stamp::new(&meta), depth + 1)?
            } else if meta.is_file()
                && (meta.nlink() == 1 || self.linked.insert((meta.dev(), meta.ino())))
            {
                // A write through a link outside this subtree is not
                // reported on the directory. Watch that inode directly.
                if meta.nlink() > 1 {
                    if let Some(record) = self.record.as_deref_mut() {
                        record.watch(&child_pin, false);
                        if !child_pin
                            .metadata()
                            .is_ok_and(|now| Stamp::new(&now) == Stamp::new(&meta))
                        {
                            return Err(Total::Unknown);
                        }
                    }
                }
                meta.len()
            } else {
                continue;
            };
            bytes = bytes.checked_add(count).ok_or(Total::Limit)?;
        }
        // A concurrent edit or a permission failure must never turn a
        // partial count into an apparently successful total.
        if !same() {
            return Err(Total::Unknown);
        }
        Ok(bytes)
    }
}

pub(super) struct Batch {
    pub parent: PathBuf,
    pub expected: Stamp,
    pub items: Vec<(usize, PathBuf, Stamp)>,
}

impl Batch {
    #[cfg(test)]
    fn run(self, cancel: &Cancel) -> Vec<(usize, Total)> {
        self.measure(cancel, None)
    }

    pub fn measure(
        self,
        cancel: &Cancel,
        mut record: Option<&mut Recording>,
    ) -> Vec<(usize, Total)> {
        if cancel.stopped() {
            return Vec::new();
        }
        let bin = TrashPaths::load();
        let root = Root::new(self.parent, Some(self.expected), &bin);
        let start = Instant::now();
        let mut results = Vec::new();
        for (index, path, stamp) in self.items {
            if cancel.stopped() {
                break;
            }
            let total = match &root {
                Ok(root) if !bin.reserved(&path) => {
                    let mut walk = Walk {
                        record: record.as_deref_mut(),
                        root,
                        bin: &bin,
                        cancel,
                        deadline: Instant::now() + MAX_TIME,
                        left: MAX_ENTRIES,
                        linked: HashSet::new(),
                    };
                    match walk.directory(&path, stamp, 0) {
                        Ok(bytes) if root.check().is_ok() => Total::Bytes(bytes),
                        Ok(_) => Total::Unknown,
                        Err(status) => status,
                    }
                }
                _ => Total::Unknown,
            };
            if let Some(rec) = record.as_deref_mut() {
                rec.finish(&path, stamp, total);
            }
            results.push((index, total));
            // Publish completed folders promptly. Scrolling can make
            // different rows more important while this batch is running.
            if start.elapsed() >= Duration::from_millis(40) {
                break;
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{fs::symlink, net::UnixListener};

    fn stamp(path: &Path) -> Stamp {
        Stamp::new(&fs::symlink_metadata(path).unwrap())
    }

    fn batch(path: &Path) -> Batch {
        let parent = path.parent().unwrap();
        Batch {
            parent: parent.to_owned(),
            expected: stamp(parent),
            items: vec![(17, path.to_owned(), stamp(path))],
        }
    }

    #[test]
    fn counts_nested_hidden_and_sparse_files_once_without_following_links() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("selected");
        let nested = dir.join(".hidden/deeper");
        fs::create_dir_all(&nested).unwrap();
        let first = dir.join("item");
        fs::write(&first, b"abc").unwrap();
        fs::hard_link(&first, nested.join("duplicate")).unwrap();
        fs::write(nested.join(".secret"), b"xy").unwrap();
        fs::File::create(nested.join("sparse"))
            .unwrap()
            .set_len(1 << 35)
            .unwrap();
        symlink(&dir, nested.join("loop")).unwrap();
        let external = tmp.path().join("other");
        fs::write(&external, b"outside").unwrap();
        symlink(&external, dir.join("external")).unwrap();
        symlink("missing", dir.join("broken")).unwrap();
        let _socket = UnixListener::bind(dir.join("socket")).unwrap();
        let bin = dir.join(".Trash-1234");
        fs::create_dir(&bin).unwrap();
        fs::write(bin.join("deleted"), b"deleted").unwrap();
        let result = batch(&dir).run(&Cancel::default());
        assert_eq!(result, [(17, Total::Bytes((1 << 35) + 5))]);
    }

    #[test]
    fn empty_cancelled_replaced_or_unsupported_are_distinct() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("empty");
        fs::create_dir(&dir).unwrap();
        assert_eq!(batch(&dir).run(&Cancel::default()), [(17, Total::Bytes(0))]);
        let cancelled = Cancel::default();
        cancelled.stop();
        assert!(batch(&dir).run(&cancelled).is_empty());
        let stale = batch(&dir);
        fs::rename(&dir, tmp.path().join("old")).unwrap();
        fs::create_dir(&dir).unwrap();
        assert_eq!(stale.run(&Cancel::default()), [(17, Total::Unknown)]);
        let stale = batch(&dir);
        fs::remove_dir(&dir).unwrap();
        symlink("old", &dir).unwrap();
        assert_eq!(stale.run(&Cancel::default()), [(17, Total::Unknown)]);
        assert_eq!(
            batch(Path::new("/proc/self")).run(&Cancel::default()),
            [(17, Total::Unknown)]
        );
    }

    #[test]
    fn bounds_and_unreadable_subtrees_cannot_publish_partial_totals() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("selected");
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(dir.join("file"), b"ok").unwrap();
        fs::write(sub.join("file"), b"unreadable").unwrap();
        let bin = TrashPaths::load();
        let root = Root::new(tmp.path().to_owned(), None, &bin).unwrap();
        let cancel = Cancel::default();
        let mut walk = Walk {
            record: None,
            root: &root,
            bin: &bin,
            cancel: &cancel,
            deadline: Instant::now() + MAX_TIME,
            left: 1,
            linked: HashSet::new(),
        };
        assert_eq!(walk.directory(&dir, stamp(&dir), 0), Err(Total::Limit));
        walk.left = MAX_ENTRIES;
        assert_eq!(
            walk.directory(&dir, stamp(&dir), MAX_DEPTH),
            Err(Total::Limit)
        );
        walk.deadline = Instant::now();
        assert_eq!(walk.directory(&dir, stamp(&dir), 0), Err(Total::Limit));
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&sub).is_err() {
            assert_eq!(batch(&dir).run(&cancel), [(17, Total::Unknown)]);
        }
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o700)).unwrap();
    }
}
