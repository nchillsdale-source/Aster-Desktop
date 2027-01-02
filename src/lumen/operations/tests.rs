//! Worker tests use only fresh temporary directories. Actions that need
//! the user's clipboard or Trash are reserved for the disposable display.
use super::*;
use engine::{plan, rename_exclusive, Stamp};
use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
};

fn item(action: Action, source: &Path, target: &Path) -> Item {
    plan(
        action,
        vec![source.to_owned()],
        Some(target.to_owned()),
        &gio::Cancellable::new(),
    )
    .remove(0)
    .item
    .unwrap()
}

fn run(item: &Item, keep: bool) -> Result<Output> {
    item.perform(keep, &gio::Cancellable::new(), &AtomicU64::new(0))
}

#[test]
fn rename_and_trash_reject_namesakes_between_listing_and_planning() {
    let temp = tempfile::tempdir().unwrap();
    let nested = temp.path().join("nested");
    fs::create_dir(&nested).unwrap();
    let path = nested.join("photo");
    fs::write(&path, "reviewed").unwrap();
    let stamp = Stamp::new(&fs::symlink_metadata(&path).unwrap());
    let rows = Cut::from([(path.clone(), stamp)]);
    let check = |expected| {
        for action in [Action::Rename, Action::Trash] {
            let plans = plan(
                action,
                vec![path.clone()],
                (action == Action::Rename).then(|| PathBuf::from("new name")),
                &gio::Cancellable::new(),
            );
            assert!(plans[0].item.is_ok());
            assert_eq!(changed_source(&plans, &rows), expected);
        }
    };
    check(None);

    // A changed physical route is stale even when the same inode can be
    // reached via a new symlink in a recursive search result's parent.
    let moved = temp.path().join("moved");
    fs::rename(&nested, &moved).unwrap();
    symlink(&moved, &nested).unwrap();
    assert_eq!(Stamp::new(&fs::symlink_metadata(&path).unwrap()), stamp);
    check(Some(path.as_path()));

    fs::remove_file(&nested).unwrap();
    fs::create_dir(&nested).unwrap();
    fs::write(&path, "replacement").unwrap();
    let current = Stamp::before_name(Action::Rename, &path).unwrap();
    assert!(!stamp.matches(Action::Rename, current));
    check(Some(path.as_path()));
    assert_eq!(fs::read(path).unwrap(), b"replacement");
    assert_eq!(fs::read(moved.join("photo")).unwrap(), b"reviewed");
}

#[test]
fn creation_and_paste_allow_new_children_but_reject_replaced_destinations() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("folder");
    fs::create_dir(&folder).unwrap();
    let stamp = Stamp::new(&fs::metadata(&folder).unwrap());
    let source = temp.path().join("source");
    fs::write(&source, "exists").unwrap();
    let check = |valid| {
        for action in [Action::NewFile, Action::NewFolder] {
            let created = item(action, &folder, Path::new("new"));
            assert_eq!(created.matches_name_prompt(stamp), valid);
        }
        for action in [Action::Copy, Action::Move] {
            assert_eq!(
                item(action, &source, &folder).targets(&folder, stamp),
                valid
            );
        }
    };
    fs::write(folder.join("unrelated"), "file").unwrap();
    check(true);
    fs::rename(&folder, temp.path().join("previous")).unwrap();
    fs::create_dir(&folder).unwrap();
    check(false);
}

#[test]
fn relocated_trash_rejects_transfers_through_either_address() {
    // GLib caches XDG_DATA_HOME. Use one fresh child instead of changing
    // the process environment under other tests. Only the parent creates
    // files, and the child only prepares plans, never executing them.
    let Some(base) = std::env::var_os("ASTER_TEST_TRASH_PROFILE") else {
        let profile = tempfile::tempdir().unwrap();
        let root = profile.path();
        let files = root.join("data/Trash/files");
        fs::create_dir_all(&files).unwrap();
        fs::write(files.join("deleted.txt"), "example").unwrap();
        fs::write(root.join("active.txt"), "active").unwrap();
        symlink("data", root.join("linked data")).unwrap();
        symlink("data/Trash/files", root.join("bookmark")).unwrap();
        symlink("data/Trash/files/deleted.txt", root.join("shortcut")).unwrap();
        let status = std::process::Command::new("/proc/self/exe")
            .args([
                "--exact",
                "lumen::operations::tests::relocated_trash_rejects_transfers_through_either_address",
            ])
            .env("ASTER_TEST_TRASH_PROFILE", root)
            .env("XDG_DATA_HOME", root.join("linked data"))
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    let root = PathBuf::from(base);
    let copy = |source, dest| {
        plan(
            Action::Copy,
            vec![source],
            Some(dest),
            &gio::Cancellable::new(),
        )
        .remove(0)
        .item
    };
    for bin in [
        trash_root(),
        root.join("data/Trash/files"),
        root.join("bookmark"),
    ] {
        assert!(copy(bin.join("deleted.txt"), root.clone()).is_err());
        assert!(copy(root.join("active.txt"), bin).is_err());
    }
    // A copy of a link must continue to refer to the link itself.
    let shortcut = root.join("shortcut");
    // Open, in contrast, follows the link. Never present or launch an
    // external file handler with the deleted target of a shortcut.
    use crate::lumen::actions::open_target;
    let bookmark = root.join("bookmark");
    for choose in [false, true] {
        assert!(open_target(&shortcut, choose).unwrap().is_none());
        assert!(open_target(&bookmark.join("deleted.txt"), choose)
            .unwrap()
            .is_none());
        assert!(open_target(&root.join("active.txt"), choose)
            .unwrap()
            .unwrap()
            .is_file());
    }
    assert!(open_target(&bookmark, false).unwrap().unwrap().is_dir());
    assert!(open_target(&bookmark, true).unwrap().is_none());
    assert_eq!(
        copy(shortcut.clone(), root.join("data")).unwrap().source,
        shortcut
    );
}

#[test]
fn exclusive_new_names_and_rename_never_truncate_files_or_replace_links() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    for invalid in [
        "",
        ".",
        "..",
        "old/.",
        "part/name",
        "a\0b",
        "a\nb",
        "a\u{202E}b",
    ] {
        assert!(engine::name_error(invalid).is_some());
    }
    let input = root.join("data.md");
    let create = item(Action::NewFile, root, Path::new("data.md"));
    run(&create, false).unwrap();
    fs::write(&input, "original").unwrap();
    assert!(matches!(run(&create, false), Err(Error::Conflict)));
    let rename = item(Action::Rename, &input, Path::new("other.md"));
    symlink("missing", root.join("other.md")).unwrap();
    assert!(matches!(run(&rename, false), Err(Error::Conflict)));
    assert_eq!(
        rename_exclusive(&input, &root.join("other.md"))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    run(&rename, true).unwrap();
    assert!(root.join("other.md").is_symlink());
    assert_eq!(fs::read(root.join("other (2).md")).unwrap(), b"original");
    assert!(!input.exists());
    let folder = item(Action::NewFolder, root, Path::new("Focus"));
    run(&folder, false).unwrap();
    assert!(root.join("Focus").is_dir());
    assert!(matches!(run(&folder, false), Err(Error::Conflict)));
}

#[test]
fn copies_empty_folders_binary_files_and_links_without_dereferencing() {
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("Source");
    let dest = home.path().join("Target");
    fs::create_dir_all(source.join("empty")).unwrap();
    fs::create_dir(&dest).unwrap();
    fs::write(source.join("bytes"), [0, 42, 254]).unwrap();
    symlink("missing", source.join("dangling")).unwrap();
    symlink("..", source.join("loop")).unwrap();
    let copy = item(Action::Copy, &source, &dest);
    run(&copy, false).unwrap();
    assert!(dest.join("Source/empty").is_dir());
    assert_eq!(fs::read(dest.join("Source/bytes")).unwrap(), [0, 42, 254]);
    assert_eq!(
        fs::read_link(dest.join("Source/dangling")).unwrap(),
        Path::new("missing")
    );
    assert_eq!(
        fs::read_link(dest.join("Source/loop")).unwrap(),
        Path::new("..")
    );
    assert!(matches!(run(&copy, false), Err(Error::Conflict)));
    run(&copy, true).unwrap();
    assert!(dest.join("Source (2)/empty").is_dir());
    let moved = item(Action::Move, &source, &dest);
    run(&moved, true).unwrap();
    assert!(!source.exists());
    assert!(dest.join("Source (3)/bytes").is_file());
}

#[test]
fn changed_inputs_and_replaced_destination_are_rejected_after_review() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("to");
    let file = home.path().join("notes");
    fs::create_dir(&dir).unwrap();
    fs::write(&file, "first").unwrap();
    let job = item(Action::Move, &file, &dir);
    fs::rename(&file, home.path().join("other")).unwrap();
    fs::write(&file, "new").unwrap();
    assert!(matches!(run(&job, false), Err(Error::Failed(_))));
    let job = item(Action::Move, &file, &dir);
    fs::rename(&dir, home.path().join("previous")).unwrap();
    fs::create_dir(&dir).unwrap();
    assert!(matches!(run(&job, false), Err(Error::Failed(_))));
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert!(fs::read_dir(dir).unwrap().next().is_none());
}

#[test]
fn selected_descendants_and_aliases_never_start_a_second_transfer() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("notes");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("entry");
    fs::write(&file, "fixture").unwrap();
    let alias = home.path().join("alias");
    symlink(&dir, &alias).unwrap();
    let check = gio::Cancellable::new();
    let plans = plan(
        Action::Copy,
        vec![file, dir.clone(), alias.join("entry")],
        Some(home.path().to_owned()),
        &check,
    );
    assert!(matches!(plans[0].item, Err(Error::Covered)));
    assert!(plans[1].item.is_ok());
    assert!(matches!(plans[2].item, Err(Error::Covered)));
    let recurse = plan(Action::Copy, vec![dir], Some(alias), &check);
    assert!(matches!(recurse[0].item, Err(Error::Failed(_))));
}

#[test]
fn cancellation_and_pipes_leave_no_partial_copy_or_private_stage() {
    let home = tempfile::tempdir().unwrap();
    let src = home.path().join("from");
    let dst = home.path().join("to");
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let fifo = CString::new(src.join("pipe").as_os_str().as_bytes()).unwrap();
    // SAFETY: only creates a FIFO at this test's fresh NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let job = item(Action::Copy, &src, &dst);
    assert!(matches!(run(&job, false), Err(Error::Failed(_))));
    let cancel = gio::Cancellable::new();
    cancel.cancel();
    assert!(matches!(
        copy_tree::Stage::copy(&src, &dst, false, &cancel, &AtomicU64::new(0)),
        Err(Error::Cancelled)
    ));
    assert!(fs::read_dir(&dst).unwrap().next().is_none());
}

#[test]
fn cross_device_copy_keeps_original_if_nested_content_changes() {
    let home = tempfile::tempdir().unwrap();
    let src = home.path().join("from");
    let dst = home.path().join("to");
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let original = src.join("file");
    fs::write(&original, "first").unwrap();
    let cancel = gio::Cancellable::new();
    let stage = copy_tree::Stage::copy(&src, &dst, true, &cancel, &AtomicU64::new(0)).unwrap();
    let occupied = dst.join("taken");
    fs::write(&occupied, "intact").unwrap();
    assert!(matches!(stage.publish(&occupied), Err(Error::Conflict)));
    assert_eq!(fs::read(occupied).unwrap(), b"intact");
    let copied = dst.join("copied");
    let published = stage.publish(&copied).unwrap();
    stage
        .verify_move(&src, &copied, published, &cancel)
        .unwrap();
    fs::rename(&original, home.path().join("retained")).unwrap();
    fs::write(&original, "changed").unwrap();
    // Check the inventory only. Never ask GIO for the host's real Trash.
    assert!(stage
        .verify_move(&src, &copied, published, &cancel)
        .is_err());
    assert_eq!(fs::read(original).unwrap(), b"changed");
    assert_eq!(fs::read(dst.join("copied/file")).unwrap(), b"first");
    assert!(Stamp::new(&fs::metadata(&src).unwrap()).same_directory(&src));
}

#[test]
fn a_batch_reports_completed_skipped_failed_and_cancelled_items_individually() {
    let mut batch = Batch::default();
    batch.record("a".into(), Ok(Output::Created("out/a".into())));
    batch.record("b".into(), Err(Error::Skip));
    batch.record("c".into(), Err(Error::Cancelled));
    batch.record("d".into(), Err(engine::failed("permission denied")));
    batch.record(
        "e".into(),
        Ok(Output::CopiedOnly("out/e".into(), "Original kept".into())),
    );
    assert!(batch.report.changed);
    assert_eq!(
        batch.report.created,
        [Path::new("out/a"), Path::new("out/e")]
    );
    assert_eq!(
        batch.status(Action::Move),
        "Moved  ·  1 item  ·  1 skipped  ·  1 copied only  ·  1 failed  ·  1 cancelled"
    );
    assert_eq!(batch.details.len(), 2);
    assert_eq!(batch.remaining.len(), 4);
}

#[test]
fn dropping_a_read_only_staged_tree_only_removes_private_copies() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("from");
    let target = home.path().join("to");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(source.join("data"), "sample").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o500)).unwrap();
    let stage = copy_tree::Stage::copy(
        &source,
        &target,
        false,
        &gio::Cancellable::new(),
        &AtomicU64::new(0),
    )
    .unwrap();
    drop(stage);
    assert!(fs::read_dir(target).unwrap().next().is_none());
    assert_eq!(
        fs::metadata(&source).unwrap().permissions().mode() & 0o777,
        0o500
    );
    fs::set_permissions(&source, fs::Permissions::from_mode(0o700)).unwrap();
}

/// Exercise the verification step directly. No host Trash call is permitted
/// even if a future regression accidentally reports that a move is safe.
#[test]
fn changed_copy_never_qualifies_for_retiring_the_original() {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("to");
    fs::create_dir(&destination).unwrap();
    let cancel = gio::Cancellable::new();
    for kind in ["updated", "nested", "removed", "hard-linked"] {
        let src = root.path().join(kind);
        let dst = destination.join(kind);
        let (from, to) = if matches!(kind, "nested" | "removed") {
            fs::create_dir(&src).unwrap();
            (src.join("child"), dst.join("child"))
        } else {
            (src.clone(), dst.clone())
        };
        fs::write(&from, "original").unwrap();
        if kind == "hard-linked" {
            fs::hard_link(&from, root.path().join("alias")).unwrap();
        }
        let stage =
            copy_tree::Stage::copy(&src, &destination, true, &cancel, &AtomicU64::new(0)).unwrap();
        let stamp = stage.publish(&dst).unwrap();
        if kind != "hard-linked" {
            stage.verify_move(&src, &dst, stamp, &cancel).unwrap();
            if kind == "removed" {
                fs::remove_file(&to).unwrap();
            } else {
                // A write preserves the inode. Wait for another filesystem
                // timestamp tick so ctime can distinguish two equal lengths.
                std::thread::sleep(std::time::Duration::from_millis(10));
                fs::write(&to, "modified").unwrap();
            }
        }
        assert!(
            stage.verify_move(&src, &dst, stamp, &cancel).is_err(),
            "{kind}"
        );
        assert_eq!(fs::read(&from).unwrap(), b"original");
    }
}

#[test]
fn directories_keep_sticky_bit_modification_time_and_user_attributes() {
    use std::{
        os::unix::fs::{MetadataExt, PermissionsExt},
        time::{Duration, UNIX_EPOCH},
    };
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("from");
    let target = home.path().join("to");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(source.join("member"), b"example").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o1750)).unwrap();
    let timestamp = UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789);
    fs::File::open(&source)
        .unwrap()
        .set_modified(timestamp)
        .unwrap();
    // Some tmpfs configurations have xattrs disabled. Still exercise mode
    // and timestamp preservation on those systems.
    let name = "xattr::lumen-example";
    let flags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;
    let has_attr = gio::File::for_path(&source)
        .set_attribute_string(name, "fixture", flags, gio::Cancellable::NONE)
        .is_ok();
    run(&item(Action::Copy, &source, &target), false).unwrap();
    let copied = target.join("from");
    let meta = fs::symlink_metadata(&copied).unwrap();
    assert_eq!(meta.mode() & 0o7777, 0o1750);
    assert_eq!(
        meta.modified().unwrap(),
        fs::metadata(&source).unwrap().modified().unwrap()
    );
    if has_attr {
        let info = gio::File::for_path(&copied)
            .query_info(name, flags, gio::Cancellable::NONE)
            .unwrap();
        assert_eq!(info.attribute_as_string(name).as_deref(), Some("fixture"));
    }
}

#[test]
fn moving_a_link_preserves_raw_text_without_touching_the_referent() {
    use std::ffi::OsStr;
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("link");
    let target = home.path().join("to");
    fs::create_dir(&target).unwrap();
    let referent = home.path().join(OsStr::from_bytes(b"elsewhere-\xff"));
    fs::write(&referent, "outside").unwrap();
    let unchanged = Stamp::new(&fs::metadata(&referent).unwrap());
    symlink(&referent, &source).unwrap();
    let saved = fs::symlink_metadata(&source).unwrap().modified().unwrap();
    let cancel = gio::Cancellable::new();
    let stage =
        copy_tree::Stage::copy(&source, &target, true, &cancel, &AtomicU64::new(0)).unwrap();
    let copy = target.join("link");
    let published = stage.publish(&copy).unwrap();
    stage
        .verify_move(&source, &copy, published, &cancel)
        .unwrap();
    assert_eq!(fs::read_link(&copy).unwrap(), referent);
    assert_eq!(
        fs::symlink_metadata(&copy).unwrap().modified().unwrap(),
        saved
    );
    unchanged.check(&referent).unwrap();
}

fn resolve(item: &Item, resolution: Resolution) -> Result<Output> {
    item.perform_transfer(
        &resolution,
        &transfers::flow::Progress {
            token: &gio::Cancellable::new(),
            bytes: &AtomicU64::default(),
            flow: None,
        },
    )
}

#[test]
fn conflict_review_compares_bytes_and_keeps_both_replaced_versions() {
    use transfers::conflict::Review;
    for action in [Action::Copy, Action::Move] {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("to");
        fs::create_dir(&folder).unwrap();
        let source = root.path().join("note.txt");
        let target = folder.join("note.txt");
        fs::write(&source, b"incoming").unwrap();
        fs::write(&target, b"existing").unwrap();
        let previous = folder.join("note.txt.previous");
        fs::write(&previous, b"earlier backup").unwrap();
        let plan = item(action, &source, &folder);
        let review = Review::inspect(&plan).unwrap();
        assert!(
            !review.compare(&gio::Cancellable::new()).unwrap(),
            "equal size isn't equal content"
        );
        let approval = review.replacement.unwrap();
        let backup = approval.backup.clone();
        assert_ne!(previous, backup);
        assert!(
            matches!(resolve(&plan,Resolution::Replace(approval)),Ok(Output::Created(ref path)) if path==&target)
        );
        assert_eq!(fs::read(&target).unwrap(), b"incoming");
        assert_eq!(fs::read(&backup).unwrap(), b"existing");
        assert_eq!(fs::read(&previous).unwrap(), b"earlier backup");
        assert_eq!(source.exists(), action == Action::Copy);
        if source.exists() {
            let review = Review::inspect(&plan).unwrap();
            assert!(review.compare(&gio::Cancellable::new()).unwrap());
        }
    }
}

#[test]
fn explicit_conflict_names_are_single_components_and_never_replace_occupants() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("to");
    fs::create_dir(&folder).unwrap();
    let source = root.path().join("photo");
    let dest = folder.join("photo");
    fs::write(&source, b"incoming").unwrap();
    fs::write(&dest, b"existing").unwrap();
    let plan = item(Action::Copy, &source, &folder);
    for invalid in [
        "../escape",
        "/absolute",
        "a/b",
        ".",
        "..",
        "photo",
        "foo\nbar",
    ] {
        assert!(resolve(&plan, Resolution::Rename(invalid.to_owned())).is_err());
    }
    resolve(&plan, Resolution::Rename("photo-new".to_owned())).unwrap();
    assert_eq!(fs::read(folder.join("photo-new")).unwrap(), b"incoming");
    assert_eq!(fs::read(dest).unwrap(), b"existing");
    assert!(!root.path().join("escape").exists());
}

#[test]
fn a_new_occupant_invalidates_replace_approval_and_backup_rollback_is_exclusive() {
    use transfers::conflict::{Backup, Review};
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("to");
    fs::create_dir(&folder).unwrap();
    let source = root.path().join("file");
    let dest = folder.join("file");
    fs::write(&source, b"incoming").unwrap();
    fs::write(&dest, b"existing").unwrap();
    let plan = item(Action::Copy, &source, &folder);
    let review = || Review::inspect(&plan).unwrap().replacement.unwrap();
    let before = review();
    fs::rename(&dest, folder.join("old")).unwrap();
    fs::write(&dest, b"replacement").unwrap();
    assert!(resolve(&plan, Resolution::Replace(before)).is_err());
    assert_eq!(fs::read(&dest).unwrap(), b"replacement");
    let approval = review();
    fs::write(&approval.backup, b"backup became occupied").unwrap();
    assert!(resolve(&plan, Resolution::Replace(approval.clone())).is_err());
    assert_eq!(
        fs::read(&approval.backup).unwrap(),
        b"backup became occupied"
    );
    let approval = review();
    drop(Backup::make(&dest, Some(&approval)).unwrap());
    assert_eq!(fs::read(&dest).unwrap(), b"replacement");
    assert!(!approval.backup.exists());
    let approval = review();
    let guard = Backup::make(&dest, Some(&approval)).unwrap();
    fs::write(&dest, b"arrival").unwrap();
    drop(guard);
    assert_eq!(fs::read(&dest).unwrap(), b"arrival");
    assert_eq!(fs::read(&approval.backup).unwrap(), b"replacement");
    assert_eq!(fs::read(source).unwrap(), b"incoming");
}

#[test]
fn conflict_replacement_is_never_available_for_a_link_folder_or_same_file() {
    use transfers::conflict::Review;
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("to");
    fs::create_dir(&folder).unwrap();
    let source = root.path().join("file");
    let dest = folder.join("file");
    fs::write(&source, b"untouched").unwrap();
    let review = || Review::inspect(&item(Action::Copy, &source, &folder));
    symlink(&source, &dest).unwrap();
    assert!(review().is_none());
    fs::remove_file(&dest).unwrap();
    fs::create_dir(&dest).unwrap();
    assert!(review().is_none());
    fs::remove_dir(&dest).unwrap();
    fs::hard_link(&source, &dest).unwrap();
    assert!(review().unwrap().replacement.is_none());
    fs::remove_file(&dest).unwrap();
    let same = item(Action::Copy, &source, root.path());
    assert!(Review::inspect(&same).unwrap().replacement.is_none());
}

#[test]
fn streaming_restores_user_file_metadata_without_privileged_bits() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::time::{Duration, UNIX_EPOCH};
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("utility");
    let folder = root.path().join("to");
    let target = folder.join("utility");
    fs::create_dir(&folder).unwrap();
    fs::write(&source, b"fixture").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o6750)).unwrap();
    let modified = UNIX_EPOCH + Duration::new(1_650_000_000, 624_120_000);
    fs::File::open(&source)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    run(&item(Action::Copy, &source, &folder), false).unwrap();
    let meta = fs::metadata(target).unwrap();
    assert_eq!(meta.modified().unwrap(), modified);
    assert_eq!(meta.mode() & 0o7777, 0o750);
}
