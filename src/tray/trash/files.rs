//! Build a small preview from the home trash directory and its metadata.
//! A deleted item's trash ID may differ from its original filename and can
//! be reused. Recheck its identity and destination before handing it to KIO.
//!
//! KIO performs restores. Lumen and the tray both display the home bin.
//! Previewing a directory never requires walking its deleted contents.

use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

const PREVIEW_ITEMS: usize = 12;
const INFO_LIMIT: u64 = 16 * 1024;

#[derive(Default)]
pub struct Snapshot {
    pub total: usize,
    pub items: Vec<Entry>,
}

#[derive(PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
    pub original: Option<PathBuf>,
    // KIO uses a unique trash ID instead of the original name. They may be
    // different when two files of the same name were deleted.
    id: String,
    // The same trash ID may be reused while a confirmation is open. Reject
    // the stale click if the file was replaced, even at an identical path.
    identity: Identity,
}

/// A reused name or inode must not inherit an earlier confirmation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Identity {
    dev: u64,
    ino: u64,
    changed: (i64, i64),
}

impl Identity {
    /// Use only when our own unlink can have changed the timestamp. Normal
    /// restore and delete checks include ctime to catch reused inode numbers.
    pub(super) fn same_node(self, m: &fs::Metadata) -> bool {
        (self.dev, self.ino) == (m.dev(), m.ino())
    }
}

impl From<&fs::Metadata> for Identity {
    fn from(m: &fs::Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            changed: (m.ctime(), m.ctime_nsec()),
        }
    }
}

pub(super) fn info_name(id: &OsStr) -> OsString {
    let mut name = id.to_os_string();
    name.push(".trashinfo");
    name
}

fn info_path(root: &Path, id: &OsStr) -> PathBuf {
    root.join("info").join(info_name(id))
}

/// Query just one directory entry for the always-visible icon.
pub fn has_items(root: &Path) -> bool {
    fs::read_dir(root.join("files"))
        .ok()
        .and_then(|mut it| it.next())
        .is_some()
}

pub fn snapshot(root: &Path) -> io::Result<Snapshot> {
    let files = match fs::read_dir(root.join("files")) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Snapshot::default()),
        result => result?,
    };
    let mut result = Snapshot::default();
    // Keep only the newest metadata records. File modification times would
    // describe the last edit, not the move to Trash. Never recurse into a
    // deleted directory or read the contents of a trashed file.
    let mut latest = BinaryHeap::new();
    for entry in files {
        let file = entry?;
        result.total += 1;
        let id = file.file_name();
        let created = fs::symlink_metadata(info_path(root, &id))
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        latest.push(Reverse((created, id)));
        if latest.len() > PREVIEW_ITEMS {
            latest.pop();
        }
    }
    for Reverse((_, id)) in latest.into_sorted_vec() {
        // Non-UTF-8 names still contribute to the count. Defer them to the
        // file manager instead of constructing a lossy restore identifier.
        if let Some(item) = id.to_str().and_then(|id| Entry::read(root, id)) {
            result.items.push(item);
        }
    }
    Ok(result)
}

/// ".trashinfo" is user-controlled. Treat malformed files as preview-only
/// instead of guessing a destination or following a symlink to another file.
fn original_path(path: &Path) -> Option<PathBuf> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut info = String::new();
    file.take(INFO_LIMIT + 1).read_to_string(&mut info).ok()?;
    if info.len() as u64 > INFO_LIMIT || info.contains('\0') {
        return None;
    }
    let mut lines = info.lines();
    if lines.next()? != "[Trash Info]" {
        return None;
    }
    let mut paths = lines.filter_map(|line| line.strip_prefix("Path="));
    let encoded = paths.next()?;
    if paths.next().is_some() || !encoded.starts_with('/') || encoded.starts_with("//") {
        return None;
    }
    let (path, host) = glib::filename_from_uri(&format!("file://{encoded}")).ok()?;
    if host.is_some()
        || !path.is_absolute()
        || path.file_name().is_none()
        || path.components().any(|c| c == Component::ParentDir)
        || path.to_str()?.chars().any(char::is_control)
    {
        return None;
    }
    Some(path)
}

impl Entry {
    pub(crate) fn read(root: &Path, id: &str) -> Option<Self> {
        // Never accept a path here. It must be one exact filename from files/.
        if Path::new(id).file_name()? != id {
            return None;
        }
        let metadata = fs::symlink_metadata(root.join("files").join(id)).ok()?;
        let original = original_path(&info_path(root, id.as_ref()));
        let name = original
            .as_ref()
            .and_then(|path| path.file_name()?.to_str())
            .unwrap_or(id)
            .to_owned();
        Some(Self {
            name,
            directory: metadata.is_dir(),
            original,
            id: id.to_owned(),
            identity: Identity::from(&metadata),
        })
    }

    /// Re-read after the confirmation, including dangling symlinks at the
    /// destination. KIO also performs its own non-overwrite check at restore.
    pub fn restore_url(&self, root: &Path) -> Result<String, &'static str> {
        if Self::read(root, &self.id).as_ref() != Some(self) {
            return Err("Item changed. Refresh the list.");
        }
        let destination = self.original.as_ref().ok_or("Use the file manager.")?;
        match fs::symlink_metadata(destination) {
            Ok(_) => return Err("Name in use. Open the bin."),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err("Check folder permissions."),
        }
        if !destination.parent().is_some_and(Path::is_dir) {
            return Err("Original folder is missing.");
        }
        // KIO identifies the home trash as 0. Escape the complete single
        // component, including any literal '#', '?' or '%' characters.
        let escaped = glib::uri_escape_string(self.id.as_str(), None::<&str>, false);
        Ok(format!("trash:/0-{escaped}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn make_entry(root: &Path, id: &str) -> PathBuf {
        fs::create_dir_all(root.join("files")).unwrap();
        fs::create_dir_all(root.join("info")).unwrap();
        fs::write(root.join("files").join(id), "fixture").unwrap();
        let path = info_path(root, id.as_ref());
        let info = format!(
            "[Trash Info]\nPath={}/my%20note.md\nDeletionDate=2026-12-25T12:34:56\n",
            root.display()
        );
        fs::write(&path, info).unwrap();
        path
    }

    #[test]
    fn encodes_ids_and_rechecks_destination_without_modifying_trash() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(!has_items(root));
        assert_eq!(snapshot(root).unwrap().total, 0);
        let info = make_entry(root, "my note #2?.md");
        assert!(has_items(root));
        let listing = snapshot(root).unwrap();
        let item = &listing.items[0];
        assert_eq!(item.name, "my note.md");
        assert_eq!(
            item.restore_url(root).unwrap(),
            "trash:/0-my%20note%20%232%3F.md"
        );
        let destination = root.join("my note.md");
        fs::write(&destination, "existing").unwrap();
        assert!(item.restore_url(root).is_err());
        fs::remove_file(&destination).unwrap();
        symlink(root.join("missing"), &destination).unwrap();
        assert!(item.restore_url(root).is_err());
        fs::remove_file(&destination).unwrap();
        let copy = root.join("files/my note #2?.md");
        fs::rename(&copy, root.join("moved-aside")).unwrap();
        fs::write(&copy, "replacement").unwrap();
        assert!(item.restore_url(root).is_err());
        let fresh = snapshot(root).unwrap();
        fs::remove_file(info).unwrap();
        assert!(fresh.items[0].restore_url(root).is_err());
        assert!(has_items(root));
    }

    #[test]
    fn unsafe_or_ambiguous_metadata_is_preview_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let info = make_entry(root, "demo");
        for bad in [
            "Path=relative",
            "Path=/a/../b",
            "Path=/abc\nPath=/def",
            "Path=//host/path",
            "Path=/x%00y",
        ] {
            fs::write(&info, format!("[Trash Info]\n{bad}\n")).unwrap();
            assert!(original_path(&info).is_none());
        }
        fs::remove_file(&info).unwrap();
        symlink(root.join("files/demo"), &info).unwrap();
        assert!(original_path(&info).is_none());
        assert!(Entry::read(root, "../demo").is_none());
    }

    #[test]
    fn previews_are_bounded_and_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..PREVIEW_ITEMS + 2 {
            let info = make_entry(root, &format!("note-{i}"));
            let date = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(i as u64);
            fs::File::open(info).unwrap().set_modified(date).unwrap();
        }
        let listing = snapshot(root).unwrap();
        assert_eq!(listing.total, PREVIEW_ITEMS + 2);
        assert_eq!(listing.items.len(), PREVIEW_ITEMS);
        assert_eq!(listing.items[0].id, format!("note-{}", PREVIEW_ITEMS + 1));
        assert_eq!(listing.items.last().unwrap().id, "note-2");
    }
}
