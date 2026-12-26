//! Erase saved AI history only after the user's decision is durable. A
//! pending ID in workspaces.json is enough to resume after process exit.
//! No transcript, prompt, or backup is copied into a transaction file.
use super::{config, Registry};
use std::{fs, io, path::Path};

impl Registry {
    pub(crate) fn history_pending(&self, id: u64) -> bool {
        self.history_cleanup.contains(&id)
    }

    /// Called only by a shell that holds the profile lock. Lumen also reads
    /// the registry and must never perform cleanup during a read-only load.
    pub(crate) fn finish_history_cleanup(&mut self) -> bool {
        if self.history_cleanup.is_empty() {
            return true;
        }
        self.finish_cleanup_at(&config::directory())
    }

    fn finish_cleanup_at(&mut self, profile: &Path) -> bool {
        let Ok(root) = config::ProfileDir::open(profile, 0, false) else {
            return false;
        };
        let index = root.path().join("workspaces.json");
        let Ok(mut disk) = config::read::<Self>(&index) else {
            return false;
        };
        // A draft registry or an externally replaced file is not permission
        // to erase anything. An unavailable project can make the shell fall
        // back to Home, so preserve the on-disk active ID when retiring work.
        // Sync the directory entry, too. A power loss must not leave the
        // old enabled preference alongside newly emptied histories.
        if !disk.valid() || !self.matches_disk(&disk) || root.sync().is_err() {
            return false;
        }
        disk.history_cleanup
            .retain(|&id| clear(&root.path(), id).is_err());
        if disk.history_cleanup.len() != self.history_cleanup.len()
            && disk.save_at(&index, self).is_ok()
        {
            self.history_cleanup = disk.history_cleanup;
        }
        self.history_cleanup.is_empty()
    }
}

/// Only the two explicitly named files in Aster's profile are affected.
/// Hold directory descriptors so a renamed or symlinked project profile
/// cannot redirect a second write into a user document directory.
fn clear(root: &Path, id: u64) -> io::Result<()> {
    let dir = match config::ProfileDir::open(root, id, false) {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    // Check both destinations before the first replacement. A failed write
    // leaves the opt-out in force and the marker intact for a later retry.
    let mut targets = Vec::with_capacity(2);
    for file in ["agent-history.json", "assistant-history.json"] {
        let path = dir.path().join(file);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => targets.push(path),
            Ok(_) => return Err(io::Error::other("Unexpected AI history file type.")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for path in targets {
        config::write_bytes(&path, b"[]\n")?;
    }
    // Only retire a pending ID after both replacements are durable. If
    // the retirement itself is interrupted, repeating cleanup is harmless.
    dir.sync()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn interrupted_opt_out_rechecks_disk_before_erasing_history() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let index = root.join("workspaces.json");
        let file = root.join("assistant-history.json");
        let mut enabled = Registry::default();
        let mut access = enabled.active().access;
        access.keep_results = true;
        enabled.update(0, "Home", access).unwrap();
        enabled.save_at(&index, &Registry::default()).unwrap();
        fs::write(&file, b"private").unwrap();
        let mut disabled = enabled.clone();
        access.keep_results = false;
        disabled.update(0, "Home", access).unwrap();
        assert!(!disabled.finish_cleanup_at(root));
        assert_eq!(fs::read(&file).unwrap(), b"private");
        disabled.save_at(&index, &enabled).unwrap();
        let (mut restarted, _) = Registry::load_at(&index);
        assert!(restarted.history_pending(0));
        assert_eq!(fs::read(&file).unwrap(), b"private");
        assert!(restarted.finish_cleanup_at(root));
        assert_eq!(fs::read(&file).unwrap(), b"[]\n");
        assert_eq!(Registry::load_at(&index), (restarted, None));
    }

    #[test]
    fn cleanup_is_repeatable_and_never_follows_links() {
        let profile = tempfile::tempdir().unwrap();
        let root = profile.path();
        let project = root.join("projects/12");
        let external = root.join("outside");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir(&external).unwrap();
        let local = project.join("agent-history.json");
        let assistant = project.join("assistant-history.json");
        let other = external.join("assistant-history.json");
        fs::write(&local, b"fixture").unwrap();
        fs::write(&other, b"external").unwrap();
        symlink(&other, &assistant).unwrap();
        assert!(clear(root, 12).is_err());
        assert_eq!(fs::read(&local).unwrap(), b"fixture");
        fs::remove_file(&assistant).unwrap();
        fs::write(&assistant, b"sample").unwrap();
        let recovery = project.join("agent-history.invalid-1234");
        fs::write(&recovery, b"recovery").unwrap();
        for _ in 0..2 {
            clear(root, 12).unwrap();
            assert_eq!(fs::read(&local).unwrap(), b"[]\n");
            assert_eq!(fs::read(&assistant).unwrap(), b"[]\n");
        }
        assert_eq!(fs::read(&recovery).unwrap(), b"recovery");
        assert_eq!(fs::read_dir(&project).unwrap().count(), 3);
        symlink(&external, root.join("projects/13")).unwrap();
        assert!(clear(root, 13).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"external");
        clear(root, 14).unwrap();
        assert!(!root.join("projects/14").exists());
    }

    #[test]
    fn only_a_confirmed_opt_out_can_mark_a_profile_for_cleanup() {
        let mut book = Registry::default();
        let mut access = book.active().access;
        access.keep_results = true;
        book.update(0, "Home", access).unwrap();
        let old = serde_json::to_value(&book).unwrap();
        assert!(old.get("history_cleanup").is_none());
        let mut book: Registry = serde_json::from_value(old).unwrap();
        book.history_cleanup.push(0);
        assert!(!book.valid(), "never erase an enabled profile");
        book.history_cleanup.clear();
        access.keep_results = false;
        book.update(0, "Home", access).unwrap();
        assert!(book.valid() && book.history_pending(0));
        access.keep_results = true;
        assert!(book.update(0, "Home", access).is_err());
        assert!(!book.active().access.keep_results);
        book.history_cleanup.push(0);
        assert!(!book.valid(), "duplicate cleanup");
        book.history_cleanup = vec![123];
        assert!(!book.valid(), "unknown workspace");
    }
}
