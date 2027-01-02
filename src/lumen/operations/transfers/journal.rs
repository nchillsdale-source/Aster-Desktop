//! A checkpoint is a description of one private staging file, never a
//! command. Reopening the dashboard reads only local metadata. Nothing
//! touches a remote path, appends data or retires a source on startup.

use super::super::{
    engine::{failed, rename_exclusive, Result, Stamp},
    manifest, TrashPaths,
};
use super::flow::{self, Progress};
use crate::{config, lumen::preview};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
};

const PREFIX: &str = "lumen-transfer-resume-";
const MAX_RECORD: u64 = 128 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::lumen::operations) struct Record {
    id: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub size: u64,
    original: Stamp,
    parent: (u64, u64),
    folder: (u64, u64),
    partial: (u64, u64),
}

/// Hold the journal entry exclusively until staging is published, discarded
/// or interrupted. Other processes can list only abandoned checkpoints.
pub(in crate::lumen::operations) struct Lease {
    root: config::ProfileDir,
    path: PathBuf,
    file: File,
}

fn path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid has no arguments or preconditions.
    meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

fn invalid() -> io::Error {
    io::Error::other("The transfer record changed or is not private.")
}

impl Lease {
    pub fn begin(
        source: &Path,
        target: &Path,
        stage: &Path,
        output: &File,
        original: Stamp,
        size: u64,
    ) -> io::Result<Self> {
        let parent = stage.parent().ok_or_else(invalid)?;
        let folder = fs::symlink_metadata(stage)?;
        let partial = output.metadata()?;
        if !private(&folder)
            || !folder.is_dir()
            || !private(&partial)
            || !partial.is_file()
            || partial.nlink() != 1
        {
            return Err(invalid());
        }
        let id = stage
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(".lumen-"))
            .ok_or_else(invalid)?;
        let record = Record {
            id: id.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            size,
            original,
            parent: Stamp::new(&fs::metadata(parent)?).id,
            folder: Stamp::new(&folder).id,
            partial: Stamp::new(&partial).id,
        };
        record.create(&config::directory())
    }

    fn open(root: &Path, id: &str) -> io::Result<(Self, Record)> {
        if !valid_id(id) {
            return Err(invalid());
        }
        let dir = config::ProfileDir::open(root, 0, false)?;
        let path = dir.path().join(format!("{PREFIX}{id}.json"));
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || !private(&meta) || meta.nlink() != 1 {
            return Err(invalid());
        }
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(&path)?;
        let lease = Self {
            root: dir,
            path,
            file,
        };
        lease.current()?;
        // Another window can take this record while its review is open.
        // Preserve WouldBlock for the existing scan and retry behavior.
        lease.file.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "This copy is in use. Check other Lumen windows before trying again.",
            ),
            error => io::Error::from(error),
        })?;
        let value: Record = config::read_private_limited(&lease.path, MAX_RECORD)?;
        if value.id != id {
            return Err(invalid());
        }
        value.check()?;
        lease.current()?;
        Ok((lease, value))
    }

    fn current(&self) -> io::Result<()> {
        let open = self.file.metadata()?;
        if !open.is_file()
            || !private(&open)
            || open.nlink() != 1
            || Stamp::new(&open) != Stamp::new(&fs::symlink_metadata(&self.path)?)
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn remove(&self) -> io::Result<()> {
        self.current()?;
        fs::remove_file(&self.path)
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 36 && id.is_ascii() && !id.contains('\0') && glib::uuid_string_is_valid(id)
}

fn valid_path(p: &Path) -> bool {
    p.is_absolute()
        && p.file_name().is_some()
        && !p.as_os_str().as_encoded_bytes().contains(&0)
        && !p.components().any(|part| part == Component::ParentDir)
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Scan {
    pub records: Vec<Record>,
    pub invalid: bool,
    pub more: bool,
}

impl Record {
    fn check(&self) -> io::Result<()> {
        if !valid_id(&self.id)
            || !valid_path(&self.source)
            || !valid_path(&self.target)
            || self.source == self.target
            || self.size < flow::MIB
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn create(&self, root: &Path) -> io::Result<Lease> {
        self.check()?;
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 > MAX_RECORD {
            return Err(invalid());
        }
        let dir = config::ProfileDir::open(root, 0, true)?;
        // Publish a complete, already locked record. Neither a scanner
        // nor a sudden exit can expose a half-written recovery document.
        let published = dir.path().join(format!("{PREFIX}{}.json", self.id));
        let path = dir.path().join(format!(".{PREFIX}{}.writing", self.id));
        let file = flow::create(&path)?;
        let mut lease = Lease {
            root: dir,
            path,
            file,
        };
        let mut persist = || -> io::Result<()> {
            lease.file.try_lock().map_err(io::Error::from)?;
            lease.file.write_all(&bytes)?;
            lease.file.sync_data()?;
            lease.current()?;
            rename_exclusive(&lease.path, &published)?;
            lease.path = published.clone();
            lease.current()?;
            lease.root.sync()
        };
        if let Err(error) = (persist)() {
            let _ = lease.remove();
            return Err(error);
        }
        Ok(lease)
    }

    pub(super) fn scan() -> io::Result<Scan> {
        Self::scan_in(&config::directory())
    }

    fn scan_in(root: &Path) -> io::Result<Scan> {
        let dir = config::ProfileDir::open(root, 0, true)?;
        let mut scan = Scan::default();
        for (index, entry) in fs::read_dir(dir.path())?.enumerate() {
            if index >= 10_000 {
                scan.more = true;
                break;
            }
            let name = entry?.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|n| n.strip_prefix(PREFIX))
                .and_then(|n| n.strip_suffix(".json"))
            else {
                continue;
            };
            match Lease::open(root, id) {
                Ok((_, record)) => scan.records.push(record),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::WouldBlock
                    ) => {}
                Err(_) => scan.invalid = true,
            }
            if scan.records.len() == 32 {
                scan.more = true;
                break;
            }
        }
        scan.records.sort_by(|a, b| a.source.cmp(&b.source));
        Ok(scan)
    }

    /// Preserve the partial file if its identity cannot be established.
    /// Removing a record alone never removes a user-selected path.
    pub(super) fn forget(&self, discard: bool) -> Result<()> {
        self.forget_in(&config::directory(), discard)
    }
    fn forget_in(&self, root: &Path, discard: bool) -> Result<()> {
        let lease = self.claim(root)?;
        if discard {
            let stage = Partial::open(self)?;
            stage.check(self)?;
            fs::remove_file(stage.item())?;
            let _ = fs::remove_dir(&stage.base);
        }
        lease.remove()?;
        Ok(())
    }

    fn claim(&self, root: &Path) -> Result<Lease> {
        // A concurrent local dashboard refresh briefly checks the same
        // lock. Wait a few milliseconds for this reader, never for a job.
        let mut attempts = 0;
        let (lease, loaded) = loop {
            match Lease::open(root, &self.id) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && attempts < 5 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(12));
                }
                result => break result?,
            }
        };
        if loaded != *self {
            return Err(invalid().into());
        }
        Ok(lease)
    }

    pub(super) fn resume(&self, progress: &Progress<'_>) -> Result<()> {
        self.resume_in(&config::directory(), progress)
    }

    fn resume_in(&self, root: &Path, progress: &Progress<'_>) -> Result<()> {
        let lease = self.claim(root)?;
        progress.checkpoint()?;
        let bins = TrashPaths::load();
        if bins.reserved(&self.source) || bins.reserved(&self.target) {
            return Err(failed("Use Restore for items in Trash."));
        }
        let mut source = flow::source_file(&self.source, self.original)?;
        if source.metadata()?.len() != self.size {
            return Err(invalid().into());
        }
        let stage = Partial::open(self)?;
        let to = path(&stage.parent).join(self.target.file_name().ok_or_else(invalid)?);
        match fs::symlink_metadata(&to) {
            Ok(_) => {
                return Err(failed(
                    "The destination is occupied. Keep the existing file or move it first.",
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        // A crash can occur after metadata is applied to a complete
        // read-only file. Its entire payload can still be verified by read.
        let initial = stage.check(self)?;
        let mut output = File::options()
            .read(true)
            .write(initial.len() != self.size)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(stage.item())?;
        if Stamp::new(&output.metadata()?) != Stamp::new(&initial) {
            return Err(invalid().into());
        }
        let written = progress.copy(&mut source, &mut output, self.size, initial.len())?;
        self.original.check(&self.source)?;
        stage.check(self)?;
        flow::attributes(
            &self.source,
            &stage.item(),
            self.original,
            &output,
            written,
            progress.token,
        )?;
        let final_copy = manifest::finish(
            &self.source,
            &stage.item(),
            self.original,
            None,
            progress.token,
        )?;
        progress.checkpoint()?;
        self.original.check(&self.source)?;
        let parent = self.target.parent().ok_or_else(invalid)?;
        if Stamp::new(&preview::pin(parent).map_err(failed)?.metadata()?).id != self.parent {
            return Err(failed("The destination folder changed."));
        }
        let meta = fs::symlink_metadata(stage.item())?;
        if Stamp::new(&meta) != final_copy || final_copy.id != self.partial || meta.nlink() != 1 {
            return Err(invalid().into());
        }
        // Recovery is always a copy, even for an interrupted cross-device move.
        rename_exclusive(&stage.item(), &to)?;
        let _ = lease.remove();
        let _ = fs::remove_dir(&stage.base);
        Ok(())
    }
}

struct Partial {
    parent: File,
    base: PathBuf,
    root: File,
}
impl Partial {
    fn open(record: &Record) -> Result<Self> {
        let dir = record.target.parent().ok_or_else(invalid)?;
        let parent = preview::pin(dir).map_err(failed)?;
        let meta = parent.metadata()?;
        if !meta.is_dir() || Stamp::new(&meta).id != record.parent {
            return Err(failed("The destination folder changed."));
        }
        let base = path(&parent).join(format!(".lumen-{}", record.id));
        let root = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH | libc::O_NOFOLLOW)
            .open(&base)?;
        let stage = Self { parent, base, root };
        stage.check(record)?;
        Ok(stage)
    }
    fn item(&self) -> PathBuf {
        path(&self.root).join("item")
    }
    fn check(&self, record: &Record) -> Result<fs::Metadata> {
        let folder = self.root.metadata()?;
        let alias = fs::symlink_metadata(&self.base)?;
        let item = fs::symlink_metadata(self.item())?;
        if !private(&folder)
            || Stamp::new(&folder).id != record.folder
            || Stamp::new(&alias).id != record.folder
            || !item.is_file()
            || item.nlink() != 1
            || Stamp::new(&item).id != record.partial
            || item.len() > record.size
            || item.uid() != folder.uid()
        {
            return Err(invalid().into());
        }
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{symlink, DirBuilderExt},
        sync::atomic::AtomicU64,
    };

    struct Fixture {
        dir: tempfile::TempDir,
        record: Record,
        stage: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let source = dir.path().join("source");
            let parent = dir.path().join("drive");
            let target = parent.join("copy");
            let id = glib::uuid_string_random().to_string();
            let stage = parent.join(format!(".lumen-{id}"));
            fs::write(&source, vec![0x41; flow::MIB as usize]).unwrap();
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&stage)
                .unwrap();
            let mut output = flow::create(&stage.join("item")).unwrap();
            output.write_all(&[0x41; 4096]).unwrap();
            let stamp = |p: &Path| Stamp::new(&fs::symlink_metadata(p).unwrap());
            let record = Record {
                id,
                original: stamp(&source),
                source,
                target,
                size: flow::MIB,
                parent: stamp(&parent).id,
                folder: stamp(&stage).id,
                partial: stamp(&stage.join("item")).id,
            };
            let result = Self { dir, record, stage };
            let lease = result.record.create(&result.profile()).unwrap();
            assert!(private(&lease.file.metadata().unwrap()));
            assert!(
                Record::scan_in(&result.profile())
                    .unwrap()
                    .records
                    .is_empty(),
                "live record was claimed"
            );
            drop(lease);
            result
        }
        fn profile(&self) -> PathBuf {
            self.dir.path().join("profile")
        }
        fn partial(&self) -> PathBuf {
            self.stage.join("item")
        }
        fn resume(&self) -> Result<()> {
            self.record.resume_in(
                &self.profile(),
                &Progress {
                    token: &gio::Cancellable::new(),
                    bytes: &AtomicU64::default(),
                    flow: None,
                },
            )
        }
    }

    #[test]
    fn competing_reviews_explain_the_busy_copy_and_protect_the_partial_file() {
        let f = Fixture::new();
        let owner = f.record.claim(&f.profile()).unwrap();
        let busy = failed("This copy is in use. Check other Lumen windows before trying again.");
        assert_eq!(Record::scan_in(&f.profile()).unwrap(), Scan::default());
        assert_eq!(f.resume().unwrap_err(), busy);
        assert_eq!(f.record.forget_in(&f.profile(), true).unwrap_err(), busy);
        assert_eq!(fs::read(f.partial()).unwrap(), vec![0x41; 4096]);
        assert!(!f.record.target.exists());
        drop(owner);
        f.resume().unwrap();
        assert_eq!(Record::scan_in(&f.profile()).unwrap(), Scan::default());
    }

    #[test]
    fn resume_rechecks_existing_bytes_publishes_and_keeps_the_source() {
        let f = Fixture::new();
        let scan = Record::scan_in(&f.profile()).unwrap();
        assert_eq!(scan.records, std::slice::from_ref(&f.record));
        f.resume().unwrap();
        assert_eq!(
            fs::read(&f.record.source).unwrap(),
            fs::read(&f.record.target).unwrap()
        );
        assert!(!f.stage.exists());
        assert_eq!(Record::scan_in(&f.profile()).unwrap(), Scan::default());
    }

    #[test]
    fn read_only_completion_can_still_be_verified_after_interruption() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new();
        fs::write(f.partial(), vec![0x41; flow::MIB as usize]).unwrap();
        fs::set_permissions(f.partial(), fs::Permissions::from_mode(0o400)).unwrap();
        f.resume().unwrap();
        assert_eq!(
            fs::read(&f.record.source).unwrap(),
            fs::read(&f.record.target).unwrap()
        );
    }

    #[test]
    fn stale_source_bad_prefix_and_occupied_target_leave_every_file_intact() {
        let f = Fixture::new();
        fs::write(f.partial(), b"wrong prefix").unwrap();
        assert!(f.resume().is_err());
        assert_eq!(fs::read(f.partial()).unwrap(), b"wrong prefix");
        fs::write(f.partial(), b"AAA").unwrap();
        fs::write(&f.record.target, b"new occupant").unwrap();
        assert!(f.resume().is_err());
        assert_eq!(fs::read(&f.record.target).unwrap(), b"new occupant");
        fs::remove_file(&f.record.target).unwrap();
        fs::write(&f.record.source, vec![0x42; flow::MIB as usize]).unwrap();
        assert!(f.resume().is_err());
        assert_eq!(fs::read(f.partial()).unwrap(), b"AAA");
        assert!(!f.record.target.exists());
        assert_eq!(Record::scan_in(&f.profile()).unwrap().records.len(), 1);
    }

    #[test]
    fn partial_replacement_and_extra_links_block_resume_and_discard() {
        let f = Fixture::new();
        let other = f.dir.path().join("other");
        fs::hard_link(f.partial(), &other).unwrap();
        assert!(f.resume().is_err());
        assert!(f.record.forget_in(&f.profile(), true).is_err());
        fs::remove_file(f.partial()).unwrap();
        symlink(&other, f.partial()).unwrap();
        assert!(f.resume().is_err());
        assert!(f.record.forget_in(&f.profile(), true).is_err());
        f.record.forget_in(&f.profile(), false).unwrap();
        assert_eq!(fs::read(other).unwrap(), [0x41; 4096]);
        assert!(f.partial().is_symlink());
    }

    #[test]
    fn private_records_do_not_redirect_with_a_replaced_parent_or_stage() {
        let f = Fixture::new();
        let old = f.dir.path().join("old");
        let parent = f.record.target.parent().unwrap();
        fs::rename(parent, &old).unwrap();
        symlink(&old, parent).unwrap();
        assert!(f.resume().is_err());
        assert!(f.record.forget_in(&f.profile(), true).is_err());
        fs::remove_file(parent).unwrap();
        fs::rename(&old, parent).unwrap();
        fs::rename(&f.stage, &old).unwrap();
        symlink(&old, &f.stage).unwrap();
        assert!(f.resume().is_err());
        assert!(f.record.forget_in(&f.profile(), true).is_err());
        assert_eq!(fs::read(old.join("item")).unwrap(), [0x41; 4096]);
        assert!(!f.record.target.exists());
    }

    #[test]
    fn ignored_record_cannot_hide_a_valid_one_or_redirect_cleanup() {
        let f = Fixture::new();
        let bad = f
            .profile()
            .join(format!("{PREFIX}{}.json", glib::uuid_string_random()));
        symlink(&f.record.source, &bad).unwrap();
        let scan = Record::scan_in(&f.profile()).unwrap();
        assert!(scan.invalid);
        assert_eq!(scan.records, std::slice::from_ref(&f.record));
        let mut invalid = f.record.clone();
        invalid.target = f.dir.path().join("drive/../unreviewed");
        assert!(invalid.check().is_err());
        assert!(invalid.forget_in(&f.profile(), true).is_err());
        assert!(f.partial().is_file());
        fs::write(f.stage.join("another file"), b"leave").unwrap();
        f.record.forget_in(&f.profile(), true).unwrap();
        assert!(!f.partial().exists());
        assert_eq!(fs::read(f.stage.join("another file")).unwrap(), b"leave");
        assert!(bad.is_symlink() && f.record.source.is_file());
    }
}
