//! Only synthetic home bins created by these tests are writable here.

use super::*;
use std::os::unix::{ffi::OsStringExt, fs::symlink};

/// These tests never discover or modify the account's real trash.
fn fixture() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    for directory in ["Trash/files", "Trash/info"] {
        fs::create_dir_all(data.path().join(directory)).unwrap();
    }
    data
}

fn scan(data: &Path) -> EmptyPlan {
    EmptyPlan::scan(data.to_owned(), &gio::Cancellable::new()).unwrap()
}

fn execute(plan: EmptyPlan) -> Outcome {
    plan.apply(&gio::Cancellable::new()).unwrap()
}

#[test]
fn an_unused_bin_remains_uncreated() {
    let data = tempfile::tempdir().unwrap();
    let plan = scan(data.path());
    assert_eq!(plan.count(), 0);
    assert_eq!(execute(plan), Outcome::AlreadyEmpty);
    assert!(BinLock::for_restore(data.path()).is_err());
    assert!(!data.path().join("Trash").exists());
}

#[test]
fn restore_and_empty_share_one_nonblocking_directory_lock() {
    let data = fixture();
    let data = data.path();
    let folder = data.join("Trash/files/archive");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("keep"), "original").unwrap();
    let token = gio::Cancellable::new();
    // A review does not hold the lock. An independent window may restore
    // before the user confirms, but not concurrently with actual deletion.
    let reviewed = scan(data);
    let restoring = BinLock::for_restore(data).unwrap();
    assert!(matches!(
        EmptyPlan::scan(data.to_owned(), &token),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock
    ));
    assert_eq!(execute(reviewed), Outcome::Busy);
    assert_eq!(fs::read(folder.join("keep")).unwrap(), b"original");
    // Simulate a descriptor briefly inherited by another process.
    let _duplicate = restoring.directory.try_clone().unwrap();
    drop(restoring);

    // Check the other direction with a fresh, independent open. A lock
    // taken for Empty must also prevent Restore until the guard drops.
    let bin = Storage::open(data).unwrap().unwrap();
    let emptying = bin.try_lock().unwrap();
    assert!(matches!(
        BinLock::for_restore(data),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock
    ));
    drop(emptying);
    assert_eq!(execute(scan(data)), Outcome::Finished(0));
    assert!(!folder.exists());
}

#[test]
fn oversized_review_never_returns_a_partial_plan() {
    let data = fixture();
    let data = data.path();
    let files = data.join("Trash/files");
    fs::write(files.join("a"), "first").unwrap();
    fs::write(files.join("bc"), "second").unwrap();
    // Use small budgets to test both exact boundaries without creating a
    // large fixture. Neither failure should strand a lock or remove a row.
    let scan = |entries, bytes| {
        EmptyPlan::scan_limited(data.to_owned(), &gio::Cancellable::new(), entries, bytes)
    };
    for (entries, bytes) in [(1, 3), (2, 2)] {
        assert!(matches!(
            scan(entries, bytes),
            Err(error) if error.kind() == io::ErrorKind::FileTooLarge
        ));
    }
    assert_eq!(scan(2, 3).unwrap().count(), 2);
    assert_eq!(fs::read(files.join("a")).unwrap(), b"first");
    assert_eq!(fs::read(files.join("bc")).unwrap(), b"second");
}

#[test]
fn deletes_raw_ids_including_hidden_files_beyond_the_preview_and_leaves_other_data_intact() {
    let data = fixture();
    let data = data.path();
    let files = data.join("Trash/files");
    let info = data.join("Trash/info");
    let outside = data.join("original");
    fs::create_dir(&outside).unwrap();
    let keep = outside.join("report");
    fs::write(&keep, b"original").unwrap();
    let pending = info.join("unrelated.trashinfo");
    fs::write(&pending, "in progress").unwrap();
    // Only the opaque storage ID may be used, never the destination in
    // the record. Two private names may even describe the same original.
    let mut ids = (0..15)
        .map(|i| OsString::from(format!(".note #{i}")))
        .collect::<Vec<_>>();
    ids.push(OsString::from_vec(vec![0xfd, b'!', 0xfe]));
    for id in ids {
        fs::write(files.join(&id), "deleted").unwrap();
        fs::write(
            info.join(info_name(&id)),
            format!("[Trash Info]\nPath={}\n", keep.display()),
        )
        .unwrap();
    }
    let sub = files.join("folder/child");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("nested"), "gone").unwrap();
    symlink(&outside, sub.join("no-follow")).unwrap();
    symlink(&outside, files.join("alias")).unwrap();
    symlink(&keep, info.join("alias.trashinfo")).unwrap();
    symlink("absent", files.join("dangling")).unwrap();
    let plan = scan(data);
    assert_eq!(plan.count(), 19);
    assert!(plan.question().contains("19 items"));
    assert!(plan.question().contains("no restore information"));
    assert_eq!(execute(plan), Outcome::Finished(0));
    assert_eq!(fs::read_dir(files).unwrap().count(), 0);
    assert_eq!(fs::read_dir(info).unwrap().count(), 1);
    assert_eq!(fs::read(pending).unwrap(), b"in progress");
    assert_eq!(fs::read(keep).unwrap(), b"original");
}

#[test]
fn cancellation_and_stale_reviews_cannot_delete_another_selection() {
    let data = fixture();
    let data = data.path();
    let item = data.join("Trash/files/item");
    fs::write(&item, "reviewed").unwrap();
    let token = gio::Cancellable::new();
    let plan = scan(data);
    assert!(plan.question().contains("only item"));
    token.cancel();
    assert_eq!(plan.apply(&token).unwrap(), Outcome::Cancelled(false));
    assert!(EmptyPlan::scan(data.to_owned(), &token).is_err());
    let plan = scan(data);
    // Real confirmation waits on human input. Give the filesystem a tick
    // even when a test performs both directory mutations immediately.
    std::thread::sleep(std::time::Duration::from_millis(3));
    let new = data.join("Trash/files/new");
    fs::write(&new, "new").unwrap();
    assert_eq!(execute(plan), Outcome::Changed);
    assert_eq!(fs::read(&item).unwrap(), b"reviewed");
    let plan = scan(data);
    std::thread::sleep(std::time::Duration::from_millis(3));
    fs::rename(&item, data.join("restored")).unwrap();
    fs::write(&item, "replacement").unwrap();
    assert_eq!(execute(plan), Outcome::Changed);
    assert_eq!(fs::read(new).unwrap(), b"new");
    assert_eq!(fs::read(item).unwrap(), b"replacement");
}

#[test]
fn refuses_links_for_each_storage_directory_and_rechecks_after_review() {
    for relative in ["Trash", "Trash/files", "Trash/info"] {
        let data = fixture();
        let data = data.path();
        fs::write(data.join("Trash/files/item"), "test").unwrap();
        let initial = scan(data);
        let path = data.join(relative);
        let moved = data.join("moved");
        fs::rename(&path, &moved).unwrap();
        symlink(&moved, &path).unwrap();
        assert!(EmptyPlan::scan(data.to_owned(), &gio::Cancellable::new()).is_err());
        assert!(BinLock::for_restore(data).is_err());
        let root = data.join("Trash");
        assert!(!super::super::files::has_items(&root));
        assert!(super::super::files::snapshot(&root).is_err());
        assert!(super::super::files::Entry::read(&root, "item").is_none());
        assert!(initial.apply(&gio::Cancellable::new()).is_err());
        assert_eq!(fs::read(data.join("Trash/files/item")).unwrap(), b"test");
    }
}

#[test]
fn untrusted_bin_contents_cannot_be_reviewed_or_emptied() {
    use std::os::unix::fs::PermissionsExt;
    for relative in ["Trash", "Trash/files", "Trash/info"] {
        let data = fixture();
        let root = data.path();
        let file = root.join("Trash/files/item");
        fs::write(&file, "test").unwrap();
        let initial = scan(root);
        fs::set_permissions(root.join(relative), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(Storage::open(root).is_err());
        assert!(initial.apply(&gio::Cancellable::new()).is_err());
        assert!(BinLock::for_restore(root).is_err());
        assert!(super::super::files::snapshot(&root.join("Trash")).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"test");
    }
}

#[test]
fn allows_a_relocated_data_directory_but_never_descends_into_another_mount() {
    let data = fixture();
    let alias = data.path().join("alias");
    symlink(data.path(), &alias).unwrap();
    fs::write(data.path().join("Trash/files/item"), "here").unwrap();
    assert_eq!(execute(scan(&alias)), Outcome::Finished(0));
    // A read-only descriptor probe across the ordinary Linux /proc
    // mount checks the no-cross-mount flag without mounting anything.
    let root = File::open("/").unwrap();
    assert_eq!(
        directory(&root, OsStr::new("proc"))
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EXDEV)
    );
}

#[test]
fn keeps_restore_metadata_when_one_directory_cannot_be_completely_removed() {
    let data = fixture();
    let data = data.path();
    let info = data.join("Trash/info/deep.trashinfo");
    let tree = data.join("Trash/files/deep").join("a/".repeat(130));
    fs::create_dir_all(&tree).unwrap();
    fs::write(&info, "recoverable").unwrap();
    fs::write(data.join("Trash/files/regular"), "unrelated").unwrap();
    let result = execute(scan(data));
    assert_eq!(result, Outcome::Finished(1));
    assert!(!result.report().details.is_empty());
    assert_eq!(fs::read(&info).unwrap(), b"recoverable");
    assert!(tree.exists());
    assert!(!data.join("Trash/files/regular").exists());
}

#[test]
fn two_trashed_hard_links_can_be_emptied_together() {
    let data = fixture();
    let data = data.path();
    let outside = data.join("untouched");
    fs::write(&outside, b"shared").unwrap();
    for name in ["Trash/files/one", "Trash/files/two"] {
        fs::hard_link(&outside, data.join(name)).unwrap();
    }
    let plan = scan(data);
    // Make the ctime change on unlink observable even on a fast tmpfs.
    std::thread::sleep(std::time::Duration::from_millis(3));
    assert_eq!(execute(plan), Outcome::Finished(0));
    assert_eq!(fs::read(outside).unwrap(), b"shared");
}

#[test]
fn stops_if_another_program_restores_a_folder_during_traversal() {
    let data = fixture();
    let data = data.path();
    let relative = Path::new("Trash/files/archive/reports");
    let folder = data.join(relative);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("keep"), "original").unwrap();
    let bin = Storage::open(data).unwrap().unwrap();
    let branch = BinFolder {
        data: &bin.data,
        relative,
        id: Identity::from(&folder.metadata().unwrap()),
    };
    // At this point the walker has already listed this nested directory.
    // Restore the top-level item before it tries to remove the next leaf.
    let handle = branch.open().unwrap();
    let next = fs::read_dir(anchored(&handle))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    fs::rename(data.join("Trash/files/archive"), data.join("restored")).unwrap();
    let remove = || branch.remove(&next.file_name(), None, &gio::Cancellable::new(), 2);
    assert!(remove().is_err());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("keep"), "replacement").unwrap();
    assert!(remove().is_err());
    assert_eq!(fs::read(folder.join("keep")).unwrap(), b"replacement");
    assert_eq!(
        fs::read(data.join("restored/reports/keep")).unwrap(),
        b"original"
    );
}

#[test]
fn editing_a_hard_link_during_review_still_protects_the_item() {
    let data = fixture();
    let data = data.path();
    let outside = data.join("document");
    let item = data.join("Trash/files/document");
    fs::write(&outside, "old").unwrap();
    fs::hard_link(&outside, &item).unwrap();
    let plan = scan(data);
    std::thread::sleep(std::time::Duration::from_millis(3));
    fs::write(&outside, "new").unwrap();
    fs::remove_file(&outside).unwrap();
    assert_eq!(execute(plan), Outcome::Finished(1));
    assert_eq!(fs::read(&item).unwrap(), b"new");
}

#[test]
fn a_changed_restore_record_protects_both_halves_of_the_pair() {
    let data = fixture();
    let data = data.path();
    let item = data.join("Trash/files/item");
    let info = data.join("Trash/info/item.trashinfo");
    fs::write(&item, "payload").unwrap();
    fs::write(&info, "first").unwrap();
    let plan = scan(data);
    std::thread::sleep(std::time::Duration::from_millis(3));
    fs::write(&info, "second").unwrap();
    assert_eq!(execute(plan), Outcome::Finished(1));
    assert_eq!(fs::read(info).unwrap(), b"second");
    assert_eq!(fs::read(item).unwrap(), b"payload");
}
