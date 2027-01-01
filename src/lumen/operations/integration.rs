//! Exercise the actual GTK clipboard, confirmation dialogs, GIO Trash and
//! KIO Restore. Refuse to run without the disposable home and Wayland seat.
use super::*;
use std::{env, fs, io::Write, time::Instant};

#[track_caller]
fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(7);
    while !ready() {
        assert!(Instant::now() < deadline, "Lumen operation timed out");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn settle() {
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(90));
}

fn pulse() {
    let pipe = env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(pipe, "/case/fixture/runtime/shift");
    fs::OpenOptions::new()
        .write(true)
        .open(pipe)
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    settle();
}

#[track_caller]
fn dialog(ops: &Operations, id: &str) -> gtk::Dialog {
    until(|| {
        ops.prompt
            .borrow()
            .as_ref()
            .is_some_and(|d| d.is_mapped() && d.widget_name() == id)
    });
    let dialog = ops.prompt.borrow().clone().unwrap();
    crate::lumen::view::check_header(dialog.upcast_ref(), ops.parent.upgrade().as_ref());
    if id == "lumen-report" {
        assert!(dialog
            .widget_for_response(gtk::ResponseType::Close)
            .is_none());
    } else {
        for response in [gtk::ResponseType::Accept, gtk::ResponseType::Cancel] {
            assert!(dialog.widget_for_response(response).unwrap().is_mapped());
        }
    }
    dialog
}

#[track_caller]
fn done(ops: &Operations) {
    until(|| !ops.busy());
    assert!(ops.details.borrow().is_empty(), "{}", ops.details.borrow());
}

fn name(ops: &Operations, id: &str, name: &str) {
    let dialog = dialog(ops, id);
    let entry = dialog
        .content_area()
        .children()
        .into_iter()
        .find_map(|child| child.downcast::<gtk::Entry>().ok())
        .unwrap();
    let accept = dialog
        .widget_for_response(gtk::ResponseType::Accept)
        .unwrap();
    entry.set_text("../escape");
    assert!(!accept.is_sensitive());
    entry.set_text(name);
    assert!(accept.is_sensitive());
    entry.emit_activate();
    done(ops);
}

#[test]
#[ignore = "scripts/test-wayland lumen::operations::integration"]
fn file_roundtrip() {
    for (key, value) in [
        ("ASTER_PRIVATE_TRAY_TEST", "1"),
        ("HOME", "/case/fixture/home"),
        ("XDG_DATA_HOME", "/case/fixture/data"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(
            env::var(key).as_deref(),
            Ok(value),
            "use scripts/test-wayland"
        );
    }
    gtk::init().unwrap();
    crate::lumen::styles();
    let home = tempfile::tempdir_in("/case/fixture/home").unwrap();
    let stamp = |p: &Path| Stamp::new(&fs::symlink_metadata(p).unwrap());
    let folder = home.path().join("Notes");
    let original = home.path().join("note.md");
    let input = home.path().join("note #2?.md");
    let output = folder.join("note #2?.md");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(660, 120);
    let ops = Operations::new(&window);
    let reports = Rc::new(Cell::new(0));
    ops.connect_completed(glib::clone!(@strong reports => move |report| {
        if report.changed {
            reports.set(reports.get() + 1);
        }
    }));
    window.add(&ops.widget());
    window.show_all();
    until(|| window.is_active());
    assert!(!ops.row.is_visible());

    // A title-bar close must release run_future without accepting the name.
    ops.new_folder(home.path().to_owned(), stamp(home.path()));
    let prompt = dialog(&ops, "lumen-new-folder");
    crate::lumen::view::check_header(prompt.upcast_ref(), Some(&window)).emit_clicked();
    done(&ops);
    assert_eq!(reports.get(), 0);

    ops.new_folder(home.path().to_owned(), stamp(home.path()));
    name(&ops, "lumen-new-folder", "Notes");
    ops.new_file(home.path().to_owned(), stamp(home.path()));
    name(&ops, "lumen-new-file", "note.md");
    fs::write(&original, "fixture").unwrap();
    ops.rename((original.clone(), stamp(&original)));
    name(&ops, "lumen-rename", "note #2?.md");
    assert_eq!(fs::read(&input).unwrap(), b"fixture");
    assert!(!original.exists());
    assert_eq!(reports.get(), 3);

    // A new occupant of the old path is not the object the user reviewed.
    let displayed = (input.clone(), stamp(&input));
    ops.rename(displayed.clone());
    dialog(&ops, "lumen-rename");
    fs::rename(&input, &original).unwrap();
    fs::write(&input, "replacement").unwrap();
    name(&ops, "lumen-rename", "elsewhere");
    assert!(ops.status.text().contains("changed"));
    assert_eq!(fs::read(&input).unwrap(), b"replacement");
    assert_eq!(reports.get(), 3);
    ops.more.emit_clicked();
    let report = dialog(&ops, "lumen-report");
    report.close();
    until(|| ops.prompt.borrow().is_none() && !report.is_mapped());

    // A recursive search may still display that same old row when the
    // next gesture arrives. Reject it before opening either dialog.
    ops.rename(displayed.clone());
    done(&ops);
    assert_eq!(
        ops.status.text(),
        tr("Item changed. Refresh and try again.")
    );
    ops.trash(vec![displayed]);
    done(&ops);
    assert_eq!(
        ops.status.text(),
        tr("Item changed. Refresh and try again.")
    );
    assert_eq!(fs::read(&input).unwrap(), b"replacement");
    assert_eq!(reports.get(), 3);
    fs::remove_file(&input).unwrap();
    fs::rename(&original, &input).unwrap();
    ops.transfer(vec![input.clone()], folder.clone(), false);
    ops.cancel();
    done(&ops);
    assert!(!output.exists());

    // Round-trip Lumen's own typed clipboard data, keeping an occupied
    // destination intact. The second attempt must not silently replace it.
    pulse();
    ops.copy(vec![input.clone()]);
    settle();
    ops.paste(folder.clone(), stamp(&folder));
    done(&ops);
    fs::write(&output, "existing").unwrap();
    ops.paste(folder.clone(), stamp(&folder));
    dialog(&ops, "lumen-conflict").response(gtk::ResponseType::Accept);
    done(&ops);
    assert_eq!(fs::read(&output).unwrap(), b"existing");
    let numbered = folder.join("note #2? (2).md");
    assert_eq!(fs::read(&numbered).unwrap(), b"fixture");
    ops.transfer(vec![input.clone()], folder.clone(), true);
    dialog(&ops, "lumen-move").response(gtk::ResponseType::Accept);
    dialog(&ops, "lumen-conflict").response(gtk::ResponseType::Cancel);
    done(&ops);
    assert!(input.exists());
    assert!(ops.status.text().contains("cancelled"));

    pulse();
    let cut = Stamp::new(&fs::symlink_metadata(&numbered).unwrap());
    ops.cut(vec![numbered.clone()], Cut::from([(numbered.clone(), cut)]));
    settle();
    // An internal cut normally moves without confirmation. Swapping its
    // destination must leave the original offer available for a safe retry.
    let dest = home.path().join("destination");
    fs::create_dir(&dest).unwrap();
    let displayed = stamp(&dest);
    fs::rename(&dest, home.path().join("previous")).unwrap();
    fs::create_dir(&dest).unwrap();
    ops.paste(dest.clone(), displayed);
    until(|| !ops.busy());
    assert_eq!(
        ops.status.text(),
        tr("The destination changed. Choose the folder again.")
    );
    assert!(numbered.exists());
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    ops.paste(home.path().to_owned(), stamp(home.path()));
    done(&ops);
    assert!(!numbered.exists());
    let moved = home.path().join("note #2? (2).md");
    assert_eq!(fs::read(&moved).unwrap(), b"fixture");

    // Each window creates its own Operations object. A replacement at the
    // cut path must never be moved in the receiving window. Retry a fresh
    // cut including a whole subtree and one of its search results. Once
    // the parent has moved the child is no longer a pending clipboard item.
    let receiver = Operations::new(&window);
    let tree = home.path().join("tree");
    let leaf = tree.join("leaf");
    fs::create_dir(&tree).unwrap();
    fs::write(&leaf, "first").unwrap();
    pulse();
    ops.cut(
        vec![leaf.clone()],
        Cut::from([(leaf.clone(), stamp(&leaf))]),
    );
    settle();
    fs::rename(&leaf, tree.join("previous")).unwrap();
    fs::write(&leaf, "replacement").unwrap();
    receiver.paste(folder.clone(), stamp(&folder));
    done(&receiver);
    assert!(receiver.status.text().contains("changed"));
    assert_eq!(fs::read(&leaf).unwrap(), b"replacement");
    assert!(!folder.join("leaf").exists());
    pulse();
    ops.cut(
        vec![leaf.clone(), tree.clone()],
        Cut::from([(leaf.clone(), stamp(&leaf)), (tree.clone(), stamp(&tree))]),
    );
    settle();
    receiver.paste(folder.clone(), stamp(&folder));
    done(&receiver);
    assert!(!tree.exists());
    assert_eq!(fs::read(folder.join("tree/leaf")).unwrap(), b"replacement");
    until(|| clipboard::current_offer().upgrade().is_none());

    // Simulate Dolphin's two-target clipboard, including its explicit cut
    // marker. An external cut presents a review before moving any item.
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let uri = glib::filename_to_uri(&moved, None).unwrap();
    let entry = |name, id| gtk::TargetEntry::new(name, gtk::TargetFlags::empty(), id);
    pulse();
    assert!(board.set_with_data(
        &[
            entry("text/uri-list", 0),
            entry("application/x-kde-cutselection", 1),
        ],
        move |_, data, id| {
            data.set(
                &data.target(),
                8,
                if id == 1 { b"1" } else { uri.as_bytes() },
            );
        }
    ));
    settle();
    ops.paste(folder.clone(), stamp(&folder));
    let confirm = dialog(&ops, "lumen-move");
    assert!(moved.exists());
    confirm.response(gtk::ResponseType::Accept);
    done(&ops);
    assert!(!moved.exists());
    assert!(numbered.exists());

    // Create a changed destination while the confirmation is open. A fresh
    // restore must still work after the conflict is removed.
    ops.trash(vec![(input.clone(), stamp(&input))]);
    dialog(&ops, "lumen-trash").response(gtk::ResponseType::Cancel);
    done(&ops);
    assert!(input.exists());
    ops.trash(vec![(input.clone(), stamp(&input))]);
    dialog(&ops, "lumen-trash").response(gtk::ResponseType::Accept);
    done(&ops);
    assert!(!input.exists());
    let deleted = fs::read_dir(trash_root())
        .unwrap()
        .filter_map(|e| e.ok().map(|f| f.path()))
        .find(|p| trash_name(p).is_some_and(|(_, original)| original.as_ref() == Some(&input)))
        .unwrap();
    ops.restore(vec![deleted.clone()]);
    let confirm = dialog(&ops, "lumen-restore");
    fs::write(&input, "occupied").unwrap();
    confirm.response(gtk::ResponseType::Accept);
    until(|| !ops.busy());
    assert!(ops.status.text().contains("failed"));
    assert_eq!(fs::read(&input).unwrap(), b"occupied");
    assert!(deleted.exists());
    fs::remove_file(&input).unwrap();

    // Simulate the shell starting Empty while this confirmation is open.
    // A busy bin must leave the original restorable and allow a fresh try.
    ops.restore(vec![deleted.clone()]);
    let confirm = dialog(&ops, "lumen-restore");
    let emptying = fs::File::open(trash_root()).unwrap();
    emptying.try_lock().unwrap();
    confirm.response(gtk::ResponseType::Accept);
    done(&ops);
    assert_eq!(ops.status.text(), "Recycle Bin is busy. Try again.");
    assert!(deleted.exists() && !input.exists());
    drop(emptying);

    ops.restore(vec![deleted.clone()]);
    dialog(&ops, "lumen-restore").response(gtk::ResponseType::Accept);
    done(&ops);
    assert!(!deleted.exists());
    assert_eq!(fs::read(input).unwrap(), b"fixture");

    // Skip applies only to conflicts. An unobstructed sibling should still
    // copy, and both pre-existing destination files must retain their bytes.
    let mut batch = Vec::new();
    for name in ["existing", "second", "new"] {
        let source = home.path().join(name);
        fs::write(&source, "source").unwrap();
        if name != "new" {
            fs::write(folder.join(name), "occupied").unwrap();
        }
        batch.push(source);
    }
    ops.transfer(batch, folder.clone(), false);
    let conflict = dialog(&ops, "lumen-conflict");
    let apply = conflict
        .content_area()
        .children()
        .into_iter()
        .find_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .unwrap();
    apply.set_active(true);
    conflict.response(gtk::ResponseType::Reject);
    done(&ops);
    assert!(ops.status.text().contains("2 skipped"));
    assert_eq!(fs::read(folder.join("existing")).unwrap(), b"occupied");
    assert_eq!(fs::read(folder.join("second")).unwrap(), b"occupied");
    assert_eq!(fs::read(folder.join("new")).unwrap(), b"source");

    // Every path in a large move should be reachable before approval.
    // The first page alone must not silently authorize hidden items.
    let review = (1..=17)
        .map(|i| {
            let path = home.path().join(format!("Review-{i}"));
            fs::write(&path, "fixture").unwrap();
            path
        })
        .collect::<Vec<_>>();
    ops.transfer(review.clone(), folder.clone(), true);
    let confirm = dialog(&ops, "lumen-move");
    let bar = confirm
        .content_area()
        .children()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Box>().ok())
        .find(|bar| bar.widget_name() == "lumen-confirm-pages")
        .unwrap();
    let widgets = bar.children();
    let range = widgets[1].downcast_ref::<gtk::Label>().unwrap();
    assert_eq!(range.text(), "1–16 of 17");
    widgets[2].downcast_ref::<gtk::Button>().unwrap().clicked();
    assert_eq!(range.text(), "17 of 17");
    confirm.response(gtk::ResponseType::Cancel);
    done(&ops);
    assert!(review.iter().all(|path| path.exists()));

    // The fixture mounts /tmp separately, forcing a real EXDEV move. Verify
    // the recovery copy too, then restore it so later tray tests start empty.
    use std::os::unix::fs::MetadataExt;
    let foreign = tempfile::tempdir_in("/tmp").unwrap();
    assert_ne!(
        fs::metadata(&folder).unwrap().dev(),
        fs::metadata(foreign.path()).unwrap().dev()
    );
    // Exercise real POSIX ACLs when the optional helper and filesystem
    // support them. Use only the fixture's mapped uid. No host files or
    // accounts are looked up by name.
    let acl = |path: &Path, key: &str| {
        gio::File::for_path(path)
            .query_info(
                key,
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                gio::Cancellable::NONE,
            )
            .unwrap()
            .attribute_as_string(key)
    };
    let uid = fs::metadata(&folder).unwrap().uid();
    let mut checked = Vec::new();
    for (path, kind, key) in [
        (folder.clone(), "d:u", "xattr-sys::system.posix_acl_default"),
        (
            folder.join("new"),
            "u",
            "xattr-sys::system.posix_acl_access",
        ),
    ] {
        if std::process::Command::new("/usr/bin/setfacl")
            .args(["-m", &format!("{kind}:{uid}:r--")])
            .arg(&path)
            .status()
            .is_ok_and(|status| status.success())
        {
            let expected = acl(&path, key).unwrap();
            let relative = path.strip_prefix(folder.parent().unwrap()).unwrap();
            checked.push((foreign.path().join(relative), key, expected));
        }
    }
    ops.transfer(vec![folder.clone()], foreign.path().to_owned(), true);
    dialog(&ops, "lumen-move").response(gtk::ResponseType::Accept);
    done(&ops);
    assert!(!folder.exists());
    assert_eq!(
        fs::read(foreign.path().join("Notes/new")).unwrap(),
        b"source"
    );
    assert!(ops.status.text().contains("original in Trash"));
    for (path, key, expected) in checked {
        assert_eq!(acl(&path, key).as_ref(), Some(&expected));
    }
    let deleted = fs::read_dir(trash_root())
        .unwrap()
        .filter_map(|e| e.ok().map(|f| f.path()))
        .find(|p| trash_name(p).is_some_and(|(_, original)| original.as_ref() == Some(&folder)))
        .unwrap();
    ops.restore(vec![deleted]);
    dialog(&ops, "lumen-restore").response(gtk::ResponseType::Accept);
    done(&ops);
    assert_eq!(fs::read(folder.join("new")).unwrap(), b"source");
    assert!(ops.can_close());
    window.close();
}
