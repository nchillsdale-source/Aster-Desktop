//! One private, bounded document. Read the current version under a lock
//! before each edit so a stale window cannot remove a newer search. Never
//! turn an unreadable document into an empty list on the write path.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

const LIMIT: usize = 64;
const MAX_BYTES: u64 = 1024 * 1024;
const NAME: &str = "lumen-searches.json";
const LOCK: &str = ".lumen-searches.lock";
const BUSY: &str = "Another window is saving searches. Try again.";
pub(super) const INVALID: &str = "Could not read saved searches. Check lumen-searches.json.";
pub(super) const CHANGED: &str = "Saved searches changed in another window. Reopen the list.";
pub(super) const FAILED: &str = "Could not save changes to saved searches.";
pub(super) const BAD_NAME: &str = "Enter a name with 1 to 64 visible characters.";
pub(super) const TAKEN: &str = "A saved search already has this name.";
pub(super) const FULL: &str = "You can save up to 64 searches. Remove one to make room.";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    pub name: String,
    pub root: SavedRoot,
    pub query: String,
    pub filters: Filters,
    pub recursive: bool,
}

pub(super) fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 64
        && !name.chars().any(crate::text::invisible)
        && name
            .chars()
            .any(|c| !c.is_whitespace() && !matches!(c, '\u{200b}'..='\u{200d}' | '\u{feff}'))
}

impl Saved {
    fn valid(&self) -> bool {
        name_ok(&self.name)
            && self.root.valid()
            && self.query.len() <= 4096
            && !self.query.contains('\0')
            && self.filters.validate().is_ok()
    }

    pub fn detail(&self) -> String {
        let mut parts = self.filters.summary();
        if !self.query.is_empty() {
            parts.insert(0, crate::text::clean(&self.query));
        }
        if self.recursive {
            parts.push(tr("Subfolders").to_owned());
        }
        parts.join(" · ")
    }
}

pub(super) enum Change {
    Add(Saved),
    Rename(Saved, String),
    Remove(Saved),
}

type Reply<T> = Result<T, &'static str>;

fn load(path: &Path) -> Reply<Vec<Saved>> {
    let entries: Vec<Saved> = match config::read_private_limited(path, MAX_BYTES) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(INVALID),
    };
    let mut names = HashSet::new();
    if entries.len() > LIMIT
        || entries
            .iter()
            .any(|s| !s.valid() || !names.insert(crate::launcher::fold(&s.name)))
    {
        return Err(INVALID);
    }
    Ok(entries)
}

struct SearchLock(File);

impl Drop for SearchLock {
    fn drop(&mut self) {
        // A concurrent fork can briefly hold the same file description.
        // Release the lock at the end of the edit, even on an early error.
        let _ = self.0.unlock();
    }
}

// The shell owns the profile directory lock for its entire lifetime. Only
// Lumen writers contend for this separate, stable inode. The JSON document
// itself changes inode on every atomic save.
fn lock(dir: &Path) -> Reply<SearchLock> {
    let path = dir.join(LOCK);
    // SAFETY: geteuid has no arguments and only returns our effective UID.
    let uid = unsafe { libc::geteuid() };
    let private = |m: &std::fs::Metadata| {
        m.is_file() && m.uid() == uid && m.nlink() == 1 && m.mode() & 0o7777 == 0o600
    };
    match std::fs::symlink_metadata(&path) {
        Ok(m) if private(&m) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        _ => return Err(FAILED),
    }
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(&path)
        .map_err(|_| FAILED)?;
    let opened = file.metadata().map_err(|_| FAILED)?;
    if !private(&opened) {
        return Err(FAILED);
    }
    file.try_lock().map_err(|err| {
        if io::Error::from(err).kind() == io::ErrorKind::WouldBlock {
            BUSY
        } else {
            FAILED
        }
    })?;
    let guard = SearchLock(file);
    let current = std::fs::symlink_metadata(&path).map_err(|_| FAILED)?;
    if !private(&current) || (opened.dev(), opened.ino()) != (current.dev(), current.ino()) {
        return Err(FAILED);
    }
    Ok(guard)
}

fn edit(root: &Path, change: Change) -> Reply<Vec<Saved>> {
    let directory = config::ProfileDir::open(root, 0, true).map_err(|_| FAILED)?;
    let _lock = lock(&directory.path())?;
    let path = directory.path().join(NAME);
    let mut entries = load(&path)?;
    let updated = match change {
        Change::Add(record) => Some(record),
        Change::Rename(record, name) => {
            let i = entries.iter().position(|s| s == &record).ok_or(CHANGED)?;
            entries.remove(i);
            Some(Saved { name, ..record })
        }
        Change::Remove(record) => {
            let i = entries.iter().position(|s| s == &record).ok_or(CHANGED)?;
            entries.remove(i);
            None
        }
    };
    if let Some(entry) = updated {
        if !name_ok(&entry.name) {
            return Err(BAD_NAME);
        }
        if !entry.valid() {
            return Err(FAILED);
        }
        let name = crate::launcher::fold(&entry.name);
        if entries
            .iter()
            .any(|s| crate::launcher::fold(&s.name) == name)
        {
            return Err(TAKEN);
        }
        if entries.len() >= LIMIT {
            return Err(FULL);
        }
        entries.push(entry);
    }
    entries.sort_by_cached_key(|s| crate::launcher::fold(&s.name));
    let mut bytes = serde_json::to_vec_pretty(&entries).map_err(|_| FAILED)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_BYTES {
        return Err(FAILED);
    }
    config::write_bytes(&path, &bytes).map_err(|_| FAILED)?;
    Ok(entries)
}

pub(super) async fn list() -> Reply<Vec<Saved>> {
    gio::spawn_blocking(|| load(&config::directory().join(NAME)))
        .await
        .unwrap_or(Err(INVALID))
}

pub(super) async fn update(change: Change) -> Reply<Vec<Saved>> {
    let _hold = gio::Application::default().map(|app| app.hold());
    gio::spawn_blocking(move || edit(&config::directory(), change))
        .await
        .unwrap_or(Err(FAILED))
}

pub(super) async fn open(record: Saved) -> Reply<Place> {
    gio::spawn_blocking(move || {
        if !load(&config::directory().join(NAME))?.contains(&record) {
            return Err(CHANGED);
        }
        let scope = record.root.current().ok_or(UNAVAILABLE)?;
        Ok(Place {
            folder: record.root.path.clone(),
            query: record.query,
            recursive: record.recursive,
            filters: record.filters,
            scope: Some((record.root, scope)),
            ..Place::default()
        })
    })
    .await
    .unwrap_or(Err(UNAVAILABLE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_search::filters::{Category, Period};
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };

    fn sample(name: &str) -> Saved {
        Saved {
            name:name.into(),
            root:serde_json::from_value(serde_json::json!({
                "path":"/fixture/docs","project":4,"volume":"/fixture","id":{"System":3},"inode":1234
            })).unwrap(),
            query:"budget".into(),
            filters:Filters{category:Category::Pdf,modified:Period::Seven,min:Some(1024),max:Some(1<<20),..Default::default()},
            recursive:true,
        }
    }

    #[test]
    fn named_records_are_private_bounded_and_stale_edits_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(NAME);
        let _shell = crate::lock_profile(root).unwrap();
        let saved = sample("Reports");
        assert_eq!(load(&path), Ok(vec![]));
        assert_eq!(
            edit(root, Change::Add(saved.clone())),
            Ok(vec![saved.clone()])
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(load(&path), Ok(vec![saved.clone()]));
        assert_eq!(edit(root, Change::Add(sample("REPORTS"))), Err(TAKEN));
        assert_eq!(
            edit(root, Change::Rename(saved.clone(), "\u{202e}".into())),
            Err(BAD_NAME)
        );
        let renamed = sample("Week");
        assert_eq!(
            edit(root, Change::Rename(saved.clone(), renamed.name.clone())),
            Ok(vec![renamed.clone()])
        );
        assert_eq!(edit(root, Change::Remove(saved)), Err(CHANGED));
        assert_eq!(edit(root, Change::Remove(renamed)), Ok(vec![]));
        let many: Vec<_> = (0..LIMIT).map(|n| sample(&format!("Report {n}"))).collect();
        config::write(&path, &many).unwrap();
        assert_eq!(edit(root, Change::Add(sample("New"))), Err(FULL));
        assert_eq!(load(&path).unwrap(), many);
    }

    #[test]
    fn finished_edit_releases_lock_even_while_a_child_has_the_descriptor() {
        let dir = tempfile::tempdir().unwrap();
        let writer = lock(dir.path()).unwrap();
        // A concurrent fork holds the same open file description until exec.
        let inherited = writer.0.try_clone().unwrap();
        assert!(matches!(lock(dir.path()), Err(BUSY)));
        drop(writer);
        let second = lock(dir.path()).unwrap();
        drop(inherited);
        assert!(matches!(lock(dir.path()), Err(BUSY)));
        drop(second);
        assert!(lock(dir.path()).is_ok());
    }

    #[test]
    fn dedicated_lock_rejects_busy_redirected_or_public_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let _shell = crate::lock_profile(root).unwrap();
        let add = || edit(root, Change::Add(sample("Trial")));
        let first = lock(root).unwrap();
        let path = root.join(LOCK);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(add(), Err(BUSY));
        drop(first);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(add(), Err(FAILED));
        let other = root.join("other");
        fs::rename(&path, &other).unwrap();
        fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&other, &path).unwrap();
        assert_eq!(add(), Err(FAILED));
        fs::remove_file(&path).unwrap();
        fs::hard_link(&other, &path).unwrap();
        assert_eq!(add(), Err(FAILED));
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(add(), Err(FAILED));
        assert!(!root.join(NAME).exists());
    }

    #[test]
    fn invalid_oversized_or_linked_library_cannot_be_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(NAME);
        let add = || edit(root, Change::Add(sample("Trial")));
        for bytes in [
            b"[{}".as_slice(),
            br#"[{"name":"Missing data"}]"#,
            br#"[{"name":"Unknown","conditions":[],"newer":true}]"#,
        ] {
            config::write_bytes(&path, bytes).unwrap();
            assert_eq!(add(), Err(INVALID));
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        let mut bad = sample("Reversed");
        bad.filters.max = Some(0);
        config::write(&path, &[bad]).unwrap();
        assert_eq!(add(), Err(INVALID));
        let mut bad = sample("Parent");
        bad.root.path = "/fixture/docs/../private".into();
        config::write(&path, &[bad]).unwrap();
        assert_eq!(add(), Err(INVALID));
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(add(), Err(INVALID));
        fs::remove_file(&path).unwrap();
        let other = root.join("untouched");
        config::write_bytes(&other, b"[]").unwrap();
        symlink(&other, &path).unwrap();
        assert_eq!(add(), Err(INVALID));
        fs::remove_file(&path).unwrap();
        fs::hard_link(&other, &path).unwrap();
        assert_eq!(add(), Err(INVALID));
        fs::remove_file(&path).unwrap();
        config::write_bytes(&path, b"[]").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(add(), Err(INVALID));
        assert_eq!(fs::read(&path).unwrap(), b"[]");
        assert_eq!(fs::read(&other).unwrap(), b"[]");
    }
}
