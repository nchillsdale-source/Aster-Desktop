use super::*;
use plan::{preview, Preview, Rules};
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
};

fn rule(pattern: &str) -> Rules {
    Rules {
        pattern: pattern.to_owned(),
        find: String::new(),
        replacement: String::new(),
        keep_extension: true,
        first: 7,
        digits: 3,
    }
}

fn file(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, name).unwrap();
    path
}

fn capture(paths: &[PathBuf]) -> Vec<(PathBuf, Stamp)> {
    paths
        .iter()
        .map(|p| (p.clone(), Stamp::new(&fs::symlink_metadata(p).unwrap())))
        .collect()
}

fn draft(paths: &[PathBuf], rules: &Rules) -> Preview {
    preview(&capture(paths), rules, &gio::Cancellable::new()).unwrap()
}

#[test]
fn template_keeps_last_extension_and_never_reinterprets_inserted_tokens() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Photos.2026");
    fs::create_dir(&folder).unwrap();
    let files = [
        file(root.path(), "red.{n}.tar.gz"),
        file(root.path(), ".config"),
        folder,
    ];
    let mut rules = rule("Trip {n} {name}-copy");
    rules.find = "red".into();
    rules.replacement = "{name}".into();
    let preview = draft(&files, &rules);
    assert!(preview.ready());
    assert_eq!(preview.0[0].name, "Trip 007 {name}.{n}.tar-copy.gz");
    assert_eq!(preview.0[1].name, "Trip 008 .config-copy");
    assert_eq!(preview.0[2].name, "Trip 009 Photos.2026-copy");
    assert!(files.iter().all(|p| p.exists()));
    rules.keep_extension = false;
    assert_eq!(
        draft(&files, &rules).0[0].name,
        "Trip 007 {name}.{n}.tar.gz-copy"
    );
    let mut remove_stem = rule("{name}");
    remove_stem.find = "red.{n}.tar".into();
    assert!(!draft(&files, &remove_stem).ready());
}

#[test]
fn invalid_names_and_cancelled_or_unchanged_drafts_cannot_apply() {
    let root = tempfile::tempdir().unwrap();
    let files = [file(root.path(), "Start")];
    for name in [
        "",
        " ",
        ".",
        "..",
        "new/",
        "../escape",
        "ab\ncd",
        "hidden\u{202e}txt",
        "{name}",
    ] {
        assert!(draft(&files, &rule(name)).changes().is_none(), "{name:?}");
    }
    assert!(draft(&files, &rule(&"ñ".repeat(127))).ready());
    assert!(!draft(&files, &rule(&"ñ".repeat(128))).ready());
    let invalid = root.path().join(std::ffi::OsStr::from_bytes(b"a\xff"));
    fs::write(&invalid, b"unchanged").unwrap();
    assert!(!draft(&[invalid], &rule("new")).ready());
    let cancel = gio::Cancellable::new();
    cancel.cancel();
    assert!(preview(&capture(&files), &rule("new"), &cancel).is_none());
}

#[test]
fn preview_refuses_duplicate_names_occupied_names_and_overlapping_selections() {
    let root = tempfile::tempdir().unwrap();
    let a = file(root.path(), "a");
    let b = file(root.path(), "b");
    let pair = [a.clone(), b];
    let duplicate = draft(&pair, &rule("shared"));
    assert!(duplicate.0.iter().all(|row| row.action.is_err()));
    assert!(!draft(&pair, &rule("b")).ready());
    let link = root.path().join("link");
    fs::hard_link(&a, &link).unwrap();
    assert!(!draft(&[a, link], &rule("new-{n}")).ready());
    let folder = root.path().join("folder");
    fs::create_dir(&folder).unwrap();
    let child = file(&folder, "child");
    assert!(!draft(&[child, folder], &rule("new-{name}")).ready());
}

#[test]
fn rename_across_folders_preserves_symlink_targets_and_skips_unchanged_items() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("subfolder");
    fs::create_dir(&folder).unwrap();
    let target = file(root.path(), "target");
    let link = folder.join("item");
    symlink(&target, &link).unwrap();
    let mut replace = rule("{name}");
    replace.find = "item".into();
    replace.replacement = "new".into();
    let changes = draft(&[target.clone(), file(root.path(), "item"), link], &replace)
        .changes()
        .unwrap();
    assert_eq!(changes.len(), 2);
    let result = apply::apply(changes, &gio::Cancellable::new());
    assert!(result.problem.is_none());
    assert_eq!(result.moved.len(), 2);
    assert_eq!(fs::read_to_string(root.path().join("new")).unwrap(), "item");
    assert_eq!(fs::read_link(folder.join("new")).unwrap(), target);
    assert_eq!(fs::read_to_string(target).unwrap(), "target");
}

#[test]
fn home_and_volume_bins_are_reserved_as_sources_and_destinations() {
    let root = tempfile::tempdir().unwrap();
    let bins = operations::TrashPaths {
        configured: root.path().join("home/Trash/files"),
        physical: root.path().join("data/Trash/files"),
    };
    for name in [
        "home/Trash",
        "home/Trash/info/old",
        "data/Trash/files/old",
        ".Trash/1000/files",
        ".Trash-1000/info",
        ".Trash-0",
    ] {
        assert!(bins.reserved(&root.path().join(name)), "{name}");
    }
    assert!(!bins.reserved(&root.path().join(".Trash-ideas")));
    let active = file(root.path(), "entry");
    for folder in [".Trash", ".Trash-1000"] {
        assert!(!draft(std::slice::from_ref(&active), &rule(folder)).ready());
        let location = root.path().join(folder);
        fs::create_dir(&location).unwrap();
        assert!(!draft(&[file(&location, "old")], &rule("new")).ready());
    }
}

#[test]
fn preflight_rechecks_every_source_and_dangling_destination_before_first_write() {
    let root = tempfile::tempdir().unwrap();
    let files = [file(root.path(), "A"), file(root.path(), "B")];
    let rules = rule("new-{name}");
    let changes = draft(&files, &rules).changes().unwrap();
    fs::rename(&files[1], root.path().join("original")).unwrap();
    fs::write(&files[1], "replacement").unwrap();
    let failure = apply::apply(changes, &gio::Cancellable::new());
    assert_eq!(failure.problem, Some((files[1].clone(), plan::CHANGED)));
    let changes = draft(&files, &rules).changes().unwrap();
    let late = root.path().join("new-B");
    symlink("missing", &late).unwrap();
    let failure = apply::apply(changes, &gio::Cancellable::new());
    assert_eq!(failure.problem, Some((files[1].clone(), plan::EXISTS)));
    assert_eq!(fs::read_link(late).unwrap(), Path::new("missing"));
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), "A");
    assert_eq!(fs::read_to_string(&files[1]).unwrap(), "replacement");
    assert!(!root.path().join("new-A").exists());
}

#[test]
fn renamed_parent_cannot_redirect_the_batch() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder");
    let other = root.path().join("other");
    fs::create_dir(&folder).unwrap();
    let files = [file(&folder, "before")];
    let changes = draft(&files, &rule("after")).changes().unwrap();
    fs::rename(&folder, &other).unwrap();
    symlink(&other, &folder).unwrap();
    assert!(apply::apply(changes, &gio::Cancellable::new())
        .problem
        .is_some());
    assert!(!draft(&files, &rule("after")).ready());
    assert_eq!(fs::read_to_string(other.join("before")).unwrap(), "before");
}

#[test]
fn late_conflicts_and_cancellation_rollback_without_clobbering() {
    for cancel in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let files = [file(root.path(), "A"), file(root.path(), "B")];
        let changes = draft(&files, &rule("new-{name}")).changes().unwrap();
        let first = changes[0].to.clone();
        let second = changes[1].to.clone();
        let outcome = apply::execute(changes, || {
            if !first.exists() {
                return false;
            }
            if cancel {
                return true;
            }
            fs::write(&second, "unrelated").unwrap();
            false
        });
        assert!(outcome.moved.is_empty() && outcome.unresolved.is_empty());
        assert!(outcome.problem.is_some());
        assert_eq!(fs::read_to_string(&files[0]).unwrap(), "A");
        assert_eq!(fs::read_to_string(&files[1]).unwrap(), "B");
        assert!(!first.exists());
        if !cancel {
            assert_eq!(fs::read_to_string(second).unwrap(), "unrelated");
        }
    }
}

#[test]
fn rollback_leaves_reused_old_names_and_replaced_new_names_untouched() {
    for reused_old_name in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let files = [file(root.path(), "A"), file(root.path(), "B")];
        let changes = draft(&files, &rule("new-{name}")).changes().unwrap();
        let first = changes[0].to.clone();
        let outcome = apply::execute(changes, || {
            if !first.exists() {
                return false;
            }
            if reused_old_name {
                fs::write(&files[0], "unrelated").unwrap();
            } else {
                fs::rename(&first, root.path().join("saved")).unwrap();
                fs::write(&first, "unrelated").unwrap();
            }
            true
        });
        assert_eq!(outcome.unresolved, vec![(files[0].clone(), first.clone())]);
        assert_eq!(outcome.moved.len(), usize::from(reused_old_name));
        assert_eq!(fs::read_to_string(&files[1]).unwrap(), "B");
        if reused_old_name {
            assert_eq!(fs::read_to_string(&files[0]).unwrap(), "unrelated");
            assert_eq!(fs::read_to_string(first).unwrap(), "A");
        } else {
            assert!(!files[0].exists());
            assert_eq!(fs::read_to_string(first).unwrap(), "unrelated");
        }
    }
}

#[test]
#[ignore = "scripts/test-wayland lumen::batch::tests::lumen_batch_preview"]
fn lumen_batch_preview() {
    use fixture::*;
    let root = init();
    let folder = root.path().join("Photos");
    fs::create_dir(&folder).unwrap();
    let a = file(&folder, "IMG_001.jpg");
    let b = file(&folder, "IMG_002.jpg");
    let browser = open(&folder);
    show(&browser, vec![b.clone(), a.clone()]);
    let preview = dialog(&browser, "lumen-batch");
    let pattern = named(&preview, "lumen-batch-pattern")
        .downcast::<gtk::Entry>()
        .unwrap();
    let table = named(&preview, "lumen-batch-preview")
        .downcast::<gtk::TreeView>()
        .unwrap();
    let accept = preview.widget_for_response(ResponseType::Accept).unwrap();
    assert!(pattern.is_focus());
    assert!(!accept.is_sensitive());
    pattern.set_text("Duplicate");
    until(|| table.model().unwrap().iter_n_children(None) == 2);
    assert!(!accept.is_sensitive());
    pattern.set_text("North Shore");
    named(&preview, "lumen-batch-number")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    until(|| accept.is_sensitive());
    let first = named(&preview, "lumen-batch-first")
        .downcast::<gtk::Entry>()
        .unwrap();
    first.set_text("bad");
    assert!(!accept.is_sensitive());
    first.set_text("007");
    until(|| accept.is_sensitive());
    settle();
    crate::lumen::tests::capture_window(preview.upcast_ref(), "batch-preview");
    assert!(a.exists() && b.exists());
    close(&browser, &preview, ResponseType::Accept);
    assert_eq!(
        fs::read_to_string(folder.join("North Shore-007.jpg")).unwrap(),
        "IMG_001.jpg"
    );
    assert_eq!(
        fs::read_to_string(folder.join("North Shore-008.jpg")).unwrap(),
        "IMG_002.jpg"
    );
    assert!(!a.exists() && !b.exists());
    browser.window.upgrade().unwrap().close();
}
