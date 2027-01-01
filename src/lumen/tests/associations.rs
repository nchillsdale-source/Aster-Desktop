//! User associations are real GIO records in an isolated test profile.
//! The test selects a fixture that copies its file argument to a marker.
use super::*;
use gtk::ResponseType;
use std::env;

fn pick_fixture(w: &gtk::Widget) {
    if let Some(tree) = w.downcast_ref::<gtk::TreeView>() {
        let Some(model) = tree.model() else { return };
        let Some(column) = (0..model.n_columns())
            .find(|&index| model.column_type(index) == gio::AppInfo::static_type())
        else {
            return;
        };
        model.foreach(|m, path, iter| {
            if m.value(iter, column)
                .get::<gio::AppInfo>()
                .ok()
                .and_then(|a| a.id())
                .as_deref()
                == Some("fixture.desktop")
            {
                tree.selection().select_path(path);
                return true;
            }
            false
        });
    } else if let Some(container) = w.downcast_ref::<gtk::Container>() {
        container.forall(pick_fixture);
    }
}

fn chooser(browser: &Rc<Browser>, path: &Path) -> (gtk::Dialog, gtk::CheckButton) {
    // A launch or a worker response can finish before Wayland processes
    // the last chooser's close. Never interact with that stale dialog.
    let closed = Instant::now() + Duration::from_secs(4);
    while gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.widget_name() == "lumen-chooser" && w.is_mapped())
    {
        assert!(Instant::now() < closed, "previous chooser did not close");
        pump(10);
    }
    let entry = browser
        .listing
        .borrow()
        .entries
        .iter()
        .position(|e| e.path == path)
        .unwrap();
    let selection = browser.view.table.selection();
    selection.unselect_all();
    selection.select_path(&gtk::TreePath::from_indicesv(&[entry as i32]));
    browser.act(actions::Action::OpenWith);
    let timeout = Instant::now() + Duration::from_secs(4);
    loop {
        pump(15);
        if let Some(dialog) = gtk::Window::list_toplevels()
            .into_iter()
            .find(|w| w.widget_name() == "lumen-chooser" && w.is_mapped())
            .and_then(|d| d.downcast::<gtk::Dialog>().ok())
        {
            let check = named(&dialog, "lumen-set-default")
                .unwrap()
                .downcast::<gtk::CheckButton>()
                .unwrap();
            assert!(!check.is_active());
            let chooser = dialog
                .content_area()
                .children()
                .into_iter()
                .find_map(|w| w.downcast::<gtk::AppChooserWidget>().ok())
                .unwrap();
            // Never launch a real installed application, even if the
            // platform's MIME fallback order differs on another distro.
            pick_fixture(chooser.upcast_ref());
            assert_eq!(
                chooser.app_info().unwrap().id().as_deref(),
                Some("fixture.desktop")
            );
            return (dialog, check);
        }
        assert!(Instant::now() < timeout, "chooser did not appear");
    }
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] lumen_associations"]
fn lumen_associations() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let base = tempfile::tempdir_in("/case/fixture").unwrap();
    let config = base.path().join("config");
    let data = base.path().join("data");
    let docs = base.path().join("documents");
    let folder = docs.join("examples");
    let apps = data.join("applications");
    let marker = base.path().join("opened");
    for path in [&config, &apps, &folder] {
        fs::create_dir_all(path).unwrap();
    }
    env::set_var("XDG_CONFIG_HOME", &config);
    // A relocated XDG directory must still present exactly the same
    // read-only Recycle bin as a direct visit via the physical mount.
    let data_link = base.path().join("linked data");
    std::os::unix::fs::symlink(&data, &data_link).unwrap();
    env::set_var("XDG_DATA_HOME", &data_link);
    let file = docs.join("my file.txt");
    fs::write(&file, "Example").unwrap();
    fs::write(apps.join("fixture.desktop"),format!(
        "[Desktop Entry]\nName=Lumen Fixture\nType=Application\nExec=/usr/bin/cp -- %f {}\nMimeType=text/plain;inode/directory;\n",marker.display())).unwrap();
    let preferences = config.join("mimeapps.list");
    let original =
        "[Added Associations]\ntext/plain=fixture.desktop;\ninode/directory=fixture.desktop;\n";
    fs::write(&preferences, original).unwrap();
    gtk::init().unwrap();
    styles();
    // Search from above the home Trash must not surface deleted documents
    // as ordinary files, even with hidden items enabled.
    let trash = data.join("Trash/files");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("DeletedMemo.txt"), "in Trash").unwrap();
    for folder in [&data, &data_link] {
        let mut search = scan(folder);
        search.hidden = true;
        search.recursive = true;
        search.query = "DeletedMemo".to_owned();
        assert!(search
            .run(&AtomicBool::new(false))
            .unwrap()
            .entries
            .is_empty());
    }
    let bin = operations::trash_root();
    let bin_window = Browser::open(None, bin.clone());
    ready(&bin_window);
    let window = bin_window.window.upgrade().unwrap();
    assert_eq!(window.title().as_deref(), Some("Recycle Bin — Lumen"));
    assert!(bin_window.trash());
    assert_eq!(
        bin_window.listing.borrow().entries[0].path,
        bin.join("DeletedMemo.txt")
    );
    bin_window.change(trash.clone());
    ready(&bin_window);
    assert!(bin_window.trash());
    assert_eq!(window.title().as_deref(), Some("Recycle Bin — Lumen"));
    assert!(!bin_window.view.add.is_sensitive());
    assert!(!bin_window.view.below.is_sensitive());
    assert_eq!(bin_window.physical(&trash), bin);
    bin_window.act(actions::Action::NewFile);
    assert!(bin_window.view.message.text().contains("Restore"));
    window.close();
    let browser = Browser::open(None, docs);
    ready(&browser);
    // Queue an Open and switch away and back before GTK can deliver
    // the worker reply. Same tab number and location, new navigation.
    let current = browser.folder();
    browser.activate(folder.clone());
    browser.new_tab(folder.clone());
    browser.switch(0);
    ready(&browser);
    pump(100);
    assert_eq!(browser.folder(), current);
    browser.close_tab(1);
    // A mapped dialog must accept an immediate response, even when its
    // first frame runs later than the code that constructed its contents.
    let first = view::dialog(
        &browser.window.upgrade().unwrap(),
        "Immediate response",
        "document-open-symbolic",
        (340, 180),
        &[("Cancel", ResponseType::Cancel)],
    );
    first.connect_map(|d| d.response(ResponseType::Cancel));
    let answer = Rc::new(std::cell::Cell::new(None));
    let received = answer.clone();
    glib::MainContext::default().spawn_local(async move {
        let result = view::dialog_response(&first).await;
        received.set(Some(result));
        first.close();
    });
    let timeout = Instant::now() + Duration::from_secs(3);
    while answer.get().is_none() {
        assert!(Instant::now() < timeout, "lost response on first map");
        pump(10);
    }
    assert_eq!(answer.get(), Some(ResponseType::Cancel));

    let (dialog, check) = chooser(&browser, &folder);
    assert!(check.label().unwrap().contains("inode/directory"));
    check.set_active(true);
    dialog.response(ResponseType::Cancel);
    pump(120);
    assert_eq!(fs::read_to_string(&preferences).unwrap(), original);
    assert!(!marker.exists());
    for change in [false, true] {
        let (dialog, check) = chooser(&browser, &file);
        assert!(check.label().unwrap().contains("text/plain"));
        check.set_active(change);
        dialog.response(ResponseType::Ok);
        let timeout = Instant::now() + Duration::from_secs(4);
        while fs::read_to_string(&marker).as_deref().ok() != Some("Example")
            || (change && !browser.view.message.text().contains("is now the default"))
        {
            assert!(Instant::now() < timeout, "{}", browser.view.message.text());
            pump(10);
        }
        fs::remove_file(&marker).unwrap();
        let saved = fs::read_to_string(&preferences).unwrap();
        if change {
            assert!(saved.contains("[Default Applications]"));
            assert_eq!(
                gio::AppInfo::default_for_type("text/plain", false)
                    .unwrap()
                    .id()
                    .as_deref(),
                Some("fixture.desktop")
            );
        } else {
            assert_eq!(saved, original);
        }
    }
    // A later edit to an unrelated association must also invalidate a
    // review. The selected app may still open the document once.
    let (dialog, check) = chooser(&browser, &file);
    check.set_active(true);
    let edited = format!(
        "{}\n# Edited outside Lumen\n",
        fs::read_to_string(&preferences).unwrap()
    );
    fs::write(&preferences, &edited).unwrap();
    dialog.response(ResponseType::Ok);
    let timeout = Instant::now() + Duration::from_secs(4);
    while !marker.exists() || !browser.view.message.text().contains("Opened once") {
        assert!(Instant::now() < timeout, "{}", browser.view.message.text());
        pump(10);
    }
    fs::remove_file(&marker).unwrap();
    assert_eq!(fs::read_to_string(&preferences).unwrap(), edited);

    // A link must never be followed for writing. Keep the application
    // registered so Open once still works with the protected profile.
    let linked = base.path().join("linked-profile");
    fs::rename(&preferences, &linked).unwrap();
    std::os::unix::fs::symlink(&linked, &preferences).unwrap();
    let (dialog, check) = chooser(&browser, &file);
    assert!(!check.is_sensitive());
    dialog.response(ResponseType::Ok);
    let timeout = Instant::now() + Duration::from_secs(4);
    while fs::read_to_string(&marker).as_deref().ok() != Some("Example") {
        assert!(Instant::now() < timeout, "{}", browser.view.message.text());
        pump(10);
    }
    fs::remove_file(&marker).unwrap();
    assert!(preferences.is_symlink());
    assert_eq!(fs::read_to_string(&linked).unwrap(), edited);
    fs::remove_file(&preferences).unwrap();
    fs::rename(&linked, &preferences).unwrap();

    let (dialog, _) = chooser(&browser, &file);
    fs::rename(&file, file.with_extension("old")).unwrap();
    fs::write(&file, "replacement").unwrap();
    dialog.response(ResponseType::Ok);
    pump(240);
    assert!(!marker.exists());
    assert!(browser.view.message.text().contains("changed"));
    browser.window.upgrade().unwrap().close();
    pump(50);
}

/// Keep the mount point writable, like an ordinary directory exposed by
/// a successful unmount. A queued paste must not silently land there.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] lumen_device_departure"]
fn lumen_device_departure() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let base = tempfile::tempdir_in("/case/fixture").unwrap();
    env::set_var("XDG_CONFIG_HOME", base.path().join("config"));
    let root = base.path().join("data");
    let sibling = base.path().join("database");
    let nested = root.join("Photos");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir_all(&sibling).unwrap();
    let source = sibling.join("Important.txt");
    fs::write(&source, "Original").unwrap();
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, sibling.clone());
    ready(&browser);
    browser.change(root.clone());
    browser.new_tab(nested.clone());
    browser.new_tab(sibling.clone());
    browser.switch(1);
    ready(&browser);
    let previous = browser.navigation.get();
    browser
        .operations
        .transfer(vec![source.clone()], nested.clone(), false);
    assert!(browser.operations.busy());
    browser.device_gone(&root);
    ready(&browser);
    assert_ne!(browser.navigation.get(), previous);
    assert_eq!(browser.folder(), glib::home_dir());
    assert!(browser.view.message.text().contains("disconnected"));
    assert!(!browser.operations.busy());
    assert!(!nested.join("Important.txt").exists());
    assert_eq!(fs::read_to_string(&source).unwrap(), "Original");
    browser.switch(0);
    assert_eq!(browser.folder(), glib::home_dir());
    browser.step(false);
    assert_eq!(browser.folder(), sibling);
    browser.switch(2);
    assert_eq!(browser.folder(), sibling);
    ready(&browser);
    browser
        .operations
        .transfer(vec![source], base.path().to_owned(), false);
    browser.device_gone(&root);
    let deadline = Instant::now() + Duration::from_secs(5);
    while browser.operations.busy() {
        assert!(Instant::now() < deadline);
        pump(10);
    }
    assert_eq!(
        fs::read_to_string(base.path().join("Important.txt")).unwrap(),
        "Original"
    );
    // The same signal during an unmount requested by this window still
    // moves departing tabs, but does not announce a second unplug error.
    browser.change(nested.clone());
    ready(&browser);
    browser.view.notice.hide();
    browser.releasing.replace(Some(root.clone()));
    browser.device_gone(&root);
    browser.releasing.take();
    browser.device_gone(&root);
    ready(&browser);
    assert_eq!(browser.folder(), glib::home_dir());
    assert!(!browser.view.notice.is_visible());

    // The drag source has not sent its URIs yet. Do not restart a cancelled
    // drop or allow its late reply to consume a different pending request.
    let ops = &browser.operations;
    let late = ops.begin_read(&nested).unwrap();
    browser.device_gone(&root);
    assert!(!ops.busy());
    let next = ops.begin_read(&sibling).unwrap();
    let source = sibling.join("Important.txt");
    assert!(!ops.receive_drop(late, Some(vec![source]), nested.clone(), false, None, None));
    assert!(ops.busy());
    let from_device = nested.join("On Device.txt");
    fs::write(&from_device, "Drive file").unwrap();
    browser.device_gone(&root);
    assert!(!ops.receive_drop(
        next,
        Some(vec![from_device.clone()]),
        sibling.clone(),
        false,
        None,
        None
    ));
    assert!(!ops.busy());
    assert!(!nested.join("Important.txt").exists());
    assert!(!sibling.join("On Device.txt").exists());

    // A bookmark might name the device via an alias in the home folder.
    // Copy and Cut both remember the real parent, preserving the item name.
    let alias = base.path().join("USB alias");
    std::os::unix::fs::symlink(&nested, &alias).unwrap();
    browser.change(alias.clone());
    browser.device_gone(&root);
    ready(&browser);
    assert_eq!(browser.folder(), glib::home_dir());
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let pulse = || {
        let pipe = env::var("ASTER_TEST_PULSE").unwrap();
        assert_eq!(pipe, "/case/fixture/runtime/shift");
        fs::write(pipe, b"\n").unwrap();
        pump(90);
    };
    for action in [actions::Action::Copy, actions::Action::Cut] {
        browser.change(alias.clone());
        ready(&browser);
        assert_eq!(browser.folder(), alias);
        select(&browser, "On Device.txt");
        pulse();
        browser.act(action);
        pump(90);
        let uris = board.wait_for_uris();
        assert_eq!(uris.len(), 1);
        assert_eq!(model::local_uri(&uris[0]), Some(from_device.clone()));
        browser.device_gone(&sibling);
        assert_eq!(board.wait_for_uris(), uris);
        browser.device_gone(&root);
        ready(&browser);
        assert_eq!(browser.folder(), glib::home_dir());
        assert!(board.wait_for_uris().is_empty());
        assert_eq!(fs::read_to_string(&from_device).unwrap(), "Drive file");
    }
    pulse();
    board.set_text("Unrelated clipboard");
    browser.device_gone(&root);
    assert_eq!(
        board.wait_for_text().as_deref(),
        Some("Unrelated clipboard")
    );
    browser.window.upgrade().unwrap().close();
    pump(50);
}
