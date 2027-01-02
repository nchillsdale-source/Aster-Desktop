//! Private history stores only a short display name, outcome, completion
//! time and byte count. No path, URL, error details or executable action.
use super::{
    super::Batch,
    prefs::{self, Preferences},
};
use crate::{config, locale::tr, lumen::model::clean};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const KEY: &str = "lumen-transfer-history";
const KEEP: usize = 50;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Outcome {
    Completed,
    Skipped,
    Cancelled,
    Interrupted,
    CopiedOnly,
    Failed,
}

impl Outcome {
    pub fn from_batch(batch: &Batch, disconnected: bool) -> Self {
        if disconnected && (batch.cancelled > 0 || batch.failed > 0) {
            Self::Interrupted
        } else if batch.failed > batch.copied_only {
            Self::Failed
        } else if batch.copied_only > 0 {
            Self::CopiedOnly
        } else if batch.cancelled > 0 {
            Self::Cancelled
        } else if batch.skipped > 0 {
            Self::Skipped
        } else {
            Self::Completed
        }
    }

    pub fn label(self) -> &'static str {
        tr(match self {
            Self::Completed => "Completed",
            Self::Skipped => "Items skipped",
            Self::Cancelled => "Cancelled",
            Self::Interrupted => "Device disconnected",
            Self::CopiedOnly => "Copied, source retained",
            Self::Failed => "Transfer failed",
        })
    }

    pub fn notify(self) -> Option<bool> {
        match self {
            Self::Completed => Some(true),
            Self::Skipped | Self::Cancelled => None,
            _ => Some(false),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Entry {
    pub name: String,
    pub result: Outcome,
    pub bytes: u64,
    pub when: i64,
}

fn short(name: &str) -> String {
    clean(name).chars().take(160).collect()
}

impl Entry {
    pub fn new(name: &str, result: Outcome, bytes: u64) -> Self {
        Self {
            name: short(name),
            result,
            bytes,
            when: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
        }
    }
}

pub(super) fn read() -> io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = config::private_profile(0, KEY, 128 * 1024)?;
    entries.truncate(KEEP);
    for entry in &mut entries {
        entry.name = short(&entry.name);
    }
    Ok(entries)
}

// Settings and Lumen are separate processes. Serialize each
// read-modify-write through one stable lock. Taking the lock before reading
// policy prevents a completion from undoing a simultaneous history opt-out.
struct Store {
    root: config::ProfileDir,
    _lock: File,
}
impl Store {
    fn open(root: &Path) -> io::Result<Self> {
        let root = config::ProfileDir::open(root, 0, true)?;
        let path = root.path().join(".lumen-transfers.lock");
        // SAFETY: geteuid has no preconditions.
        let uid = unsafe { libc::geteuid() };
        let private = |m: &fs::Metadata| {
            m.is_file() && m.uid() == uid && m.nlink() == 1 && m.mode() & 0o7777 == 0o600
        };
        match fs::symlink_metadata(&path) {
            Ok(meta) if private(&meta) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(io::ErrorKind::PermissionDenied.into()),
        }
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(&path)?;
        lock.try_lock()?;
        let opened = lock.metadata()?;
        let named = fs::symlink_metadata(&path)?;
        if !private(&opened)
            || !private(&named)
            || (named.dev(), named.ino()) != (opened.dev(), opened.ino())
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self { root, _lock: lock })
    }

    fn read<T: serde::de::DeserializeOwned + Default>(
        &self,
        key: &str,
        limit: u64,
    ) -> io::Result<T> {
        let path = self.root.path().join(format!("{key}.json"));
        match config::read_private_limited(&path, limit) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            result => result,
        }
    }

    fn save<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> io::Result<()> {
        config::write(&self.root.path().join(format!("{key}.json")), value)
    }

    fn append(&self, entry: Entry) -> io::Result<()> {
        if !self.read::<Preferences>(prefs::KEY, 4096)?.history {
            return Ok(());
        }
        let mut entries = self.read::<Vec<Entry>>(KEY, 128 * 1024)?;
        entries.insert(0, entry);
        entries.truncate(KEEP);
        self.save(KEY, &entries)
    }

    fn edit(&self, change: impl FnOnce(&mut Preferences)) -> io::Result<()> {
        let mut policy = self.read::<Preferences>(prefs::KEY, 4096)?;
        let before = policy.history;
        change(&mut policy);
        if before && !policy.history {
            self.clear()?;
        }
        self.save(prefs::KEY, &policy.bounded())
    }

    fn clear(&self) -> io::Result<()> {
        self.save(KEY, &Vec::<Entry>::new())
    }
}

pub(super) fn record(entry: Entry) -> io::Result<()> {
    Store::open(&config::directory())?.append(entry)
}
pub(super) fn edit(change: impl FnOnce(&mut Preferences)) -> io::Result<()> {
    Store::open(&config::directory())?.edit(change)
}
pub(super) fn clear() -> io::Result<()> {
    Store::open(&config::directory())?.clear()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_out_is_serialized_and_malformed_policy_does_not_clear_history() {
        let profile = tempfile::tempdir().unwrap();
        let root = profile.path();
        let store = Store::open(root).unwrap();
        assert!(
            Store::open(root).is_err(),
            "a simultaneous edit took the same lock"
        );
        let name = Entry::new("Example", Outcome::Completed, 10);
        for _ in 0..KEEP + 2 {
            store.append(name.clone()).unwrap();
        }
        let path = root.join(format!("{}.json", prefs::KEY));
        let list = || store.read::<Vec<Entry>>(KEY, 128 * 1024).unwrap();
        assert_eq!(list().len(), KEEP);
        config::write_bytes(&path, b"invalid").unwrap();
        assert!(store.edit(|prefs| prefs.limit_mib = 2).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
        assert_eq!(list().len(), KEEP);
        config::write(&path, &Preferences::default()).unwrap();
        store.edit(|prefs| prefs.history = false).unwrap();
        assert!(list().is_empty());
        store.append(name.clone()).unwrap();
        assert!(list().is_empty());
        store.save(KEY, &[name]).unwrap();
        store.edit(|prefs| prefs.limit_mib = 2).unwrap();
        assert_eq!(list().len(), 1, "an unrelated edit cleared history");
    }

    #[test]
    fn skipped_or_cancelled_work_is_never_announced_as_complete() {
        let mut batch = Batch::default();
        assert_eq!(Outcome::from_batch(&batch, false).notify(), Some(true));
        batch.skipped += 1;
        assert_eq!(Outcome::from_batch(&batch, false).notify(), None);
        batch.cancelled += 1;
        assert_eq!(Outcome::from_batch(&batch, false).notify(), None);
        assert_eq!(Outcome::from_batch(&batch, true).notify(), Some(false));
        batch.failed += 1;
        batch.copied_only += 1;
        assert_eq!(Outcome::from_batch(&batch, false), Outcome::CopiedOnly);
        batch.failed += 1;
        assert_eq!(Outcome::from_batch(&batch, false), Outcome::Failed);
    }
    #[test]
    fn retained_names_are_short_plain_text() {
        let name = format!("x\n\u{202e}{}", "x".repeat(5000));
        let entry = Entry::new(&name, Outcome::Completed, 19);
        assert_eq!(entry.name.chars().count(), 160);
        assert!(!entry.name.contains(['\n', '\u{202e}']));
    }
}
