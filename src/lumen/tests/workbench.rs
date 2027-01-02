//! End-to-end checks for pane ownership, menu captures and profile changes.
//! All files and GTK windows live on the private, disposable test seat.
use super::*;
use batch::fixture::{close, dialog, until};
use gdk::{keys::constants as key, ModifierType as M};
use gtk::ResponseType as Response;
use tools::Tool;

fn popup(browser: &Browser) -> gtk::Popover {
    until(|| {
        browser
            .frame
            .popup
            .upgrade()
            .is_some_and(|menu| menu.is_mapped())
    });
    pump(200);
    browser.frame.popup.upgrade().unwrap()
}
fn dismiss(popover: &gtk::Popover) {
    popover.popdown();
    until(|| !popover.is_mapped());
    pump(100);
}
fn button(widget: &impl IsA<gtk::Widget>, id: &str) -> gtk::Button {
    named(widget, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}
fn shutdown(browser: &Browser) {
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
    pump(120);
}

fn cell(browser: &Browser, row: i32, column: i32) -> String {
    let model = &browser.view.model;
    model
        .iter_nth_child(None, row)
        .and_then(|iter| model.value(&iter, column).get().ok())
        .unwrap_or_default()
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_split_workflow() {
    let project = sample_at("/case/fixture/lumen-split", "Northlight");
    gtk::init().unwrap();
    styles();
    let folder = project.join("src");
    let left = Browser::open(None, project.clone());
    ready(&left);
    assert!(!left.is_split() && left.peer().is_none());
    select(&left, "README.md");
    assert!(left.key(key::F3, M::empty()));
    let right = left.peer().unwrap();
    ready(&right);
    assert!(left.is_current() && !right.is_current());
    assert!(left.is_split() && right.is_split());
    assert_eq!(left.folder(), right.folder());
    left.menu(&left.view.table, None, false);
    let menu = popup(&left);
    for id in ["lumen-menu-copy-across", "lumen-menu-move-across"] {
        assert!(!button(&menu, id).is_sensitive());
    }
    dismiss(&menu);
    left.toggle_bookmark();
    assert!(right.prefs.borrow().favorites.contains(&project));
    right.toggle_bookmark();
    assert!(!left.prefs.borrow().favorites.contains(&project));
    assert!(left.key(key::F6, M::empty()));
    assert!(right.is_current());
    right.new_tab(folder.clone());
    ready(&right);
    assert_eq!(left.tabs.borrow().len(), 1);
    assert_eq!(right.tabs.borrow().len(), 2);
    assert_eq!(
        left.frame.tabs.visible_child_name().as_deref(),
        Some("right")
    );
    select(&right, "main.rs");
    assert!(right.key(key::F6, M::empty()));
    assert!(left.is_current());
    assert_eq!(left.selected(), [project.join("README.md")]);
    capture(&left, "split");
    assert!(left.key(key::F8, M::empty()));
    let tools = popup(&left);
    assert!(button(&tools, "lumen-tool-copy-across").is_sensitive());
    assert!(!button(&tools, "lumen-tool-archive").is_sensitive());
    assert!(button(&tools, "lumen-tool-checksums").is_sensitive());
    ui::capture_widget(&tools, "lumen-tools");
    button(&tools, "lumen-tool-copy-across").clicked();
    until(|| folder.join("README.md").is_file() && !left.operations.busy());
    assert_eq!(
        fs::read(folder.join("README.md")).unwrap(),
        fs::read(project.join("README.md")).unwrap()
    );
    ready(&right);
    assert!(left.is_current(), "background folder refresh stole focus");
    // An intercepted context click on the other side needs to change
    // keyboard ownership even after its popup closes.
    assert!(right.press(right.view.table.upcast_ref(), 3, 9, 8));
    let menu = popup(&right);
    assert!(right.is_current());
    assert_eq!(
        right.frame.tabs.visible_child_name().as_deref(),
        Some("right")
    );
    ui::capture_widget(&menu, "lumen-file-context");
    dismiss(&menu);
    assert!(right.is_current());
    assert!(!right.selected().is_empty());
    right.switch_pane();
    select(&left, "Cargo.toml");
    left.run_tool(Tool::MoveAcross);
    let question = dialog(&left, "lumen-move");
    close(&left, &question, Response::Cancel);
    assert!(project.join("Cargo.toml").is_file());
    assert!(!folder.join("Cargo.toml").exists());
    left.act(actions::Action::Hidden);
    ready(&left);
    left.switch_pane();
    right.act(actions::Action::Order(Order::Size));
    ready(&right);
    assert!(Preferences::load().hidden);
    assert_eq!(Preferences::load().order, Order::Size);
    right.toggle_split();
    pump(220);
    assert!(right.is_current() && !right.is_split() && !left.view.root.is_mapped());
    assert!(left.monitor.borrow().is_none() && left.current.borrow().is_none());
    assert_eq!(right.folder(), folder);
    right.toggle_split();
    ready(&left);
    assert_eq!(left.folder(), project);
    assert!(right.is_current() && left.view.root.is_mapped());
    right.change(project.join("tests"));
    ready(&right);
    right.switch_pane();
    assert!(left.is_current() && right.view.empty_area.is_mapped());
    assert!(!right.press(right.view.empty_area.upcast_ref(), 1, 4, 4));
    assert!(right.is_current() && right.view.empty_area.is_focus());
    right.close_tab(1);
    ready(&right);
    right.close_tab(0);
    pump(160);
    assert!(!left.is_split() && left.is_current() && !left.closed.get());
    shutdown(&left);
    assert!(right.closed.get());
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_tools_compact() {
    let root = batch::fixture::init();
    fs::write(root.path().join("small.txt"), b"small").unwrap();
    config::save(
        "lumen",
        &Preferences {
            width: 610,
            height: 430,
            ..Preferences::default()
        },
    )
    .unwrap();
    config::save(
        settings::KEY,
        &settings::Options {
            split: true,
            ..settings::Options::default()
        },
    )
    .unwrap();
    let left = batch::fixture::open(root.path());
    let right = left.peer().unwrap();
    ready(&right);
    assert!(left.view.root.allocated_width() >= 235 && right.view.root.allocated_width() >= 235);
    assert!(left.window.upgrade().unwrap().size().0 <= 660);
    for b in [&left, &right] {
        if !b.is_current() {
            b.current_pane().switch_pane();
        }
        assert!(b.is_current());
        assert!(b.view.back.is_mapped() && b.view.up.is_mapped());
        assert!(!b.view.list.is_mapped() && !b.view.grid.is_mapped());
        b.frame.more.clicked();
        let commands = popup(b);
        button(&commands, "lumen-menu-view-options").clicked();
        until(|| !commands.is_mapped());
        let menu = popup(b);
        assert!(named(&menu, "lumen-view-menu").is_some());
        assert_eq!(menu.relative_to().as_ref(), Some(b.frame.more.upcast_ref()));
        dismiss(&menu);
    }
    capture(&left, "split-compact");
    right.key(key::F3, M::empty());
    assert!(right.is_current() && !right.is_split());
    shutdown(&left);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_tag_workflow() {
    let project = sample_at("/case/fixture/lumen-tags", "Northlight");
    let name = "Cost <A> & long #1.txt";
    let path = project.join(name);
    fs::write(&path, b"keep me").unwrap();
    std::os::unix::fs::symlink(&path, project.join("shortcut.zip")).unwrap();
    gtk::init().unwrap();
    styles();
    let browser = batch::fixture::open(&project);
    assert!(!browser.browsable_archive(&project.join("shortcut.zip")));
    select(&browser, name);
    assert!(browser.key(key::t, M::CONTROL_MASK | M::SHIFT_MASK));
    let picker = dialog(&browser, "lumen-tags");
    capture_window(picker.upcast_ref(), "tag-picker");
    assert!(!button(&picker, "lumen-tag-clear").is_sensitive());
    for i in 0..6 {
        let choice = button(&picker, &format!("lumen-tag-{i}"));
        let label = choice.child().unwrap().downcast::<gtk::Label>().unwrap();
        assert_eq!(
            label.layout().unwrap().unknown_glyphs_count(),
            0,
            "missing tag glyph {i}"
        );
    }
    button(&picker, "lumen-tag-4").clicked();
    until(|| browser.tags.label(&path) == Some(tr("Blue")));
    assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&path));
    assert!(browser.view.status.text().contains(tr("Blue")));
    let selected = browser.view.table.selection().selected_rows().0;
    let model = &browser.view.model;
    let iter = model.iter(&selected[0]).unwrap();
    assert_eq!(model.value(&iter, 1).get::<String>().unwrap(), name);
    let visible = model.value(&iter, 7).get::<String>().unwrap();
    assert!(visible.contains("&lt;A&gt; &amp;") && visible.contains("foreground"));
    config::save(
        settings::KEY,
        &settings::Options {
            tags: false,
            ..settings::Options::default()
        },
    )
    .unwrap();
    until(|| browser.tags.label(&path).is_none());
    assert!(!model
        .value(&iter, 7)
        .get::<String>()
        .unwrap()
        .contains("foreground"));
    config::save(settings::KEY, &settings::Options::default()).unwrap();
    until(|| browser.tags.label(&path) == Some(tr("Blue")));
    assert!(model
        .value(&iter, 7)
        .get::<String>()
        .unwrap()
        .contains("foreground"));
    let document = config::directory().join("lumen-tags.json");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&document).unwrap().permissions().mode() & 0o777,
        0o600
    );
    select(&browser, "src");
    browser.run_tool(Tool::Tags);
    let picker = dialog(&browser, "lumen-tags");
    button(&picker, "lumen-tag-3").clicked();
    until(|| browser.tags.label(&project.join("src")) == Some(tr("Green")));
    capture(&browser, "tag-list");
    browser.change(project.join("tests"));
    ready(&browser);
    browser.run_tool(Tool::Tagged);
    let tagged = dialog(&browser, "lumen-tagged-items");
    let table = named(&tagged, "lumen-tagged-table")
        .unwrap()
        .downcast::<gtk::TreeView>()
        .unwrap();
    assert_eq!(table.model().unwrap().iter_n_children(None), 2);
    table
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[0]));
    capture_window(tagged.upcast_ref(), "tag-browser");
    close(&browser, &tagged, Response::Accept);
    ready(&browser);
    assert_eq!(browser.folder(), project);
    assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&path));
    // The stale context menu should not reuse a replacement row.
    let guard = tools::Guard::new(&browser, &browser.selected());
    fs::rename(&path, project.join("original")).unwrap();
    fs::write(&path, b"replacement").unwrap();
    browser.refresh();
    ready(&browser);
    assert!(!guard.valid(&browser, std::slice::from_ref(&path), false));
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    fs::remove_file(&path).unwrap();
    browser.run_tool(Tool::Tagged);
    let tagged = dialog(&browser, "lumen-tagged-items");
    let table = named(&tagged, "lumen-tagged-table")
        .unwrap()
        .downcast::<gtk::TreeView>()
        .unwrap();
    table
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[0]));
    tagged.response(Response::Accept);
    let status = named(&tagged, "lumen-tags-status")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until(|| status.text().contains("missing"));
    assert!(tagged.is_mapped() && tagged.is_sensitive());
    tagged.response(Response::Apply);
    until(|| browser.tags.label(&path).is_none());
    close(&browser, &tagged, Response::Close);
    assert_eq!(fs::read(project.join("original")).unwrap(), b"keep me");
    // A conflict on the second item can stay open indefinitely. The first
    // item's tag and shelf status must already be correct in other windows.
    let destination = project.join("tests");
    fs::write(destination.join("Cargo.toml"), b"existing file").unwrap();
    let target = batch::fixture::open(&destination);
    shelf::add(
        &browser,
        vec![project.join("src"), project.join("Cargo.toml")],
    );
    assert_eq!(shelf::count(), 2);
    target.refresh();
    target.open_tool_when_ready(target.navigation.get(), "shelf");
    assert!(target.pending_tool.get().is_some());
    let shelf = dialog(&target, "lumen-shelf");
    assert!(button(&shelf, "lumen-shelf-move").is_sensitive());
    shelf.response(Response::Apply);
    dialog(&target, "lumen-move").response(Response::Accept);
    let conflict = dialog(&target, "lumen-conflict");
    assert_eq!(shelf::count(), 1);
    let moved = destination.join("src");
    until(|| browser.tags.label(&moved) == Some(tr("Green")));
    let intermediate = destination.join("intermediate");
    let renamed = destination.join("renamed");
    fs::rename(&moved, &intermediate).unwrap();
    tags::relocate(&[(moved, intermediate.clone())]);
    fs::rename(&intermediate, &renamed).unwrap();
    tags::relocate(&[(intermediate, renamed.clone())]);
    until(|| browser.tags.label(&renamed) == Some(tr("Green")));
    close(&target, &conflict, Response::Reject);
    assert_eq!(shelf::count(), 1);
    assert_eq!(
        fs::read(destination.join("Cargo.toml")).unwrap(),
        b"existing file"
    );
    assert!(project.join("Cargo.toml").exists());
    shutdown(&target);
    shutdown(&browser);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_tool_preferences() {
    let root = batch::fixture::init();
    let browser = batch::fixture::open(root.path());
    browser.refresh();
    browser.open_tool_when_ready(browser.navigation.get(), "tools");
    assert!(browser.pending_tool.get().is_some());
    let tools = popup(&browser);
    assert!(button(&tools, "lumen-tool-usage").is_sensitive());
    dismiss(&tools);
    browser.refresh();
    browser.open_tool_when_ready(browser.navigation.get(), "shelf");
    browser.change(root.path().join("config"));
    ready(&browser);
    assert!(browser.pending_tool.get().is_none());
    assert!(!gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.widget_name() == "lumen-shelf" && w.is_mapped()));
    browser.change(root.path().to_owned());
    ready(&browser);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(550, 610);
    let settings = thumbnail_settings::panel();
    window.add(&ui::scroll(&settings));
    window.show_all();
    pump(240);
    let toggle = |id: &str| {
        named(&settings, id)
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let split = toggle("settings-lumen-split");
    let drive_space = toggle("settings-lumen-drive-space");
    assert!(drive_space.is_active());
    let folder_sizes = toggle("settings-lumen-folder-sizes");
    assert!(folder_sizes.is_active());
    assert_eq!(
        folder_sizes.accessible().unwrap().name().as_deref(),
        Some(tr("Show Folder Sizes"))
    );
    let drag_select = toggle("settings-lumen-drag-select");
    let edit_images = toggle("settings-lumen-edit-images");
    assert!(drag_select.is_active() && edit_images.is_active());
    let archives = toggle("settings-lumen-archives");
    let appimages = toggle("settings-lumen-appimages");
    let tags = toggle("settings-lumen-tags");
    assert!(
        !split.is_active() && !archives.is_active() && tags.is_active() && appimages.is_active()
    );
    let config_path = config::directory().join("lumen-tools.json");
    assert!(!config_path.exists());
    split.set_active(true);
    drive_space.set_active(false);
    folder_sizes.set_active(false);
    drag_select.set_active(false);
    edit_images.set_active(false);
    archives.set_active(true);
    appimages.set_active(false);
    tags.set_active(false);
    assert_eq!(
        settings::options(),
        settings::Options {
            split: true,
            drive_space: false,
            folder_sizes: false,
            remember_views: true,
            drag_select: false,
            edit_images: false,
            archives: true,
            appimages: false,
            tags: false,
            saved_searches: true
        }
    );
    for tool in ["tools", "server", "tags", "shelf", "searches", "transfers"] {
        assert!(button(&settings, &format!("settings-lumen-open-{tool}")).is_mapped());
    }
    assert!(
        !browser.is_split(),
        "preference changes affect only new windows"
    );
    capture_window(&window, "tool-settings");
    // The two groups share a preference file. External changes must
    // update every toggle without writing the old settings back.
    let custom = settings::options();
    let defaults = settings::Options::default();
    config::save(settings::KEY, &defaults).unwrap();
    until(|| {
        !split.is_active()
            && drive_space.is_active()
            && folder_sizes.is_active()
            && drag_select.is_active()
            && edit_images.is_active()
            && !archives.is_active()
            && appimages.is_active()
            && tags.is_active()
    });
    assert_eq!(settings::options(), defaults);
    settings.hide();
    until(|| !settings.is_mapped());
    config::save(settings::KEY, &custom).unwrap();
    settings.show();
    until(|| settings.is_mapped() && split.is_active() && !tags.is_active());
    assert_eq!(settings::options(), custom);
    window.close();
    pump(120);
    browser.edit_location();
    browser
        .view
        .location
        .set_text("sftp://alex@example.invalid/Photos");
    browser.enter_location();
    let connection = dialog(&browser, "lumen-connect");
    let address = named(&connection, "lumen-server-address")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    assert_eq!(address.text(), "sftp://alex@example.invalid/Photos");
    assert!(!browser.view.location.text().contains("example.invalid"));
    capture_window(connection.upcast_ref(), "connect");
    address.set_text("sftp://a:password@example.invalid");
    connection.response(Response::Accept);
    pump(100);
    assert!(connection.is_mapped() && address.is_sensitive());
    close(&browser, &connection, Response::Cancel);
    assert_eq!(browser.folder(), root.path());
    shutdown(&browser);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_split_device_departure() {
    let root = batch::fixture::init();
    let lhs = root.path().join("Projects");
    let disk = root.path().join("External Drive");
    for p in [&lhs, &disk] {
        fs::create_dir_all(p).unwrap();
    }
    let name = "Do not redirect this copy";
    fs::write(lhs.join(name), b"only in source").unwrap();
    let left = batch::fixture::open(&lhs);
    left.toggle_split();
    let right = left.peer().unwrap();
    ready(&right);
    right.change(disk.clone());
    ready(&right);
    select(&left, name);
    left.file_tools();
    let menu = popup(&left);
    let copy = button(&menu, "lumen-tool-copy-across");
    assert!(copy.is_sensitive());
    right.device_gone(&disk);
    ready(&right);
    assert!(left.is_current() && copy.is_mapped());
    assert_eq!(right.folder(), glib::home_dir());
    copy.clicked();
    pump(250);
    assert!(!left.operations.busy());
    assert!(left.view.notice.is_visible());
    assert!(!glib::home_dir().join(name).exists());
    right.change(disk.clone());
    ready(&right);
    left.edit_location();
    assert!(left.view.location.is_focus());
    right.device_gone(&disk);
    ready(&right);
    assert!(left.is_current() && left.view.location.is_focus());
    right.change(disk.clone());
    ready(&right);
    left.toggle_split();
    right.device_gone(&disk);
    pump(260);
    assert_eq!(right.folder(), glib::home_dir());
    assert!(
        !right.view.root.is_mapped()
            && right.current.borrow().is_none()
            && right.monitor.borrow().is_none()
    );
    shutdown(&left);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_spanish_large_text() {
    let root = batch::fixture::init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    assert_ne!(tr("File Tools"), "File Tools");
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    config::save(
        "lumen",
        &Preferences {
            width: 750,
            height: 500,
            ..Preferences::default()
        },
    )
    .unwrap();
    let files = root.path().join("Fotografías");
    fs::create_dir_all(files.join("Archivo")).unwrap();
    fs::write(files.join("Archivo/.oculto"), b"123456").unwrap();
    for name in [
        "Entrega - año nuevo.txt",
        "Más fotos y vídeos",
        "Lista de compras.csv",
    ] {
        fs::write(files.join(name), b"data").unwrap();
    }
    let browser = batch::fixture::open(&files);
    browser.toggle_split();
    let right = browser.peer().unwrap();
    let bin = operations::trash_root();
    fs::create_dir_all(&bin).unwrap();
    for i in 0..=listing::PAGE {
        fs::write(bin.join(format!("entry-{i}")), b"x").unwrap();
    }
    right.change(bin);
    ready(&right);
    assert!(right.view.paging.is_visible() && right.view.empty_bin.is_mapped());
    let row = right.view.root.clone();
    let (x, _) = right
        .view
        .empty_bin
        .translate_coordinates(&row, 0, 0)
        .unwrap();
    assert!(x >= 0 && x + right.view.empty_bin.allocated_width() <= row.allocated_width());
    assert!(right.view.next.allocated_width() > 18 && right.view.empty_bin.allocated_width() > 18);
    assert!(browser.is_current());
    select(&browser, "Lista de compras.csv");
    until(|| {
        browser.listing.borrow().entries[0].folder_size == Some(folder_sizes::Total::Bytes(6))
    });
    assert_eq!(cell(&browser, 0, 3), "Carpeta");
    capture(&browser, "split-spanish");
    browser.file_tools();
    let tools = popup(&browser);
    assert!(!button(&tools, "lumen-tool-copy-across").is_sensitive());
    assert!(button(&tools, "lumen-tool-tags").is_sensitive());
    ui::capture_widget(&tools, "lumen-tools-spanish");
    dismiss(&tools);
    browser.run_tool(Tool::Tags);
    let picker = dialog(&browser, "lumen-tags");
    capture_window(picker.upcast_ref(), "tag-picker-spanish");
    assert!(picker.size().0 <= 600);
    close(&browser, &picker, Response::Cancel);
    browser.change_view(views::Change::Layout(views::Mode::Tiles));
    let summary = format!("{} · Carpeta", glib::format_size(6));
    until(|| cell(&browser, 0, 6) == summary);
    browser.refresh();
    ready(&browser);
    until(|| cell(&browser, 0, 6) == summary);
    shutdown(&browser);
}

#[test]
#[ignore = "requires a private test bus and Wayland compositor"]
fn lumen_network_backend() {
    // Request a name only on the throwaway bus of the isolated GTK runner.
    for (key, value) in [
        ("ASTER_PRIVATE_TRAY_TEST", "1"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("GDK_BACKEND", "wayland"),
        ("HOME", "/case/fixture/home"),
    ] {
        assert_eq!(std::env::var(key).as_deref(), Ok(value));
    }
    let root = batch::fixture::init();
    let browser = batch::fixture::open(root.path());
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    let grant = bus
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&("org.kde.KIOFuse", 4u32).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1500,
            gio::Cancellable::NONE,
        )
        .unwrap();
    assert_eq!(grant.get::<(u32,)>(), Some((1,)));
    let xml=gio::DBusNodeInfo::for_xml(r#"<node><interface name="org.kde.KIOFuse.VFS">
    <method name="mountUrl"><arg type="s" direction="in"/><arg type="s" direction="out"/></method></interface></node>"#).unwrap();
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let service = bus
        .register_object(
            "/org/kde/KIOFuse",
            &xml.lookup_interface("org.kde.KIOFuse.VFS").unwrap(),
            glib::clone!(@strong calls=>move|_,_,_,_,_,args,invocation|{
                calls.lock().unwrap().push(args.get::<(String,)>().unwrap().0);
                glib::timeout_add_local_once(Duration::from_millis(280),move||{
                    invocation.return_value(Some(&("/tmp",).to_variant()));
                });
            }),
            |_, _, _, _, _| false.to_variant(),
            |_, _, _, _, _, _| false,
        )
        .unwrap();
    browser.key(key::k, M::CONTROL_MASK);
    let connect = dialog(&browser, "lumen-connect");
    let input = named(&connect, "lumen-server-address")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    input.set_text("sftp://user:password@example.invalid/private");
    connect.response(Response::Accept);
    pump(140);
    assert!(calls.lock().unwrap().is_empty());
    input.set_text("davs://example.invalid/Field notes");
    connect.response(Response::Accept);
    until(|| calls.lock().unwrap().len() == 1);
    assert_eq!(
        &*calls.lock().unwrap(),
        &["webdavs://example.invalid/Field%20notes"]
    );
    // A malformed or untrusted reply outside the user's runtime mount
    // must never navigate Lumen, even if this directory really exists.
    until(|| input.is_sensitive());
    assert_eq!(browser.folder(), root.path());
    input.set_text("smb://nas.example.invalid/share");
    connect.response(Response::Accept);
    until(|| calls.lock().unwrap().len() == 2);
    close(&browser, &connect, Response::Cancel);
    pump(350);
    assert_eq!(browser.folder(), root.path());
    assert_eq!(calls.lock().unwrap().len(), 2);
    bus.unregister_object(service).unwrap();
    shutdown(&browser);
}

#[test]
#[ignore = "scripts/test-wayland lumen_folder_size_controls"]
fn lumen_folder_size_controls() {
    let fixture = batch::fixture::init();
    let root = fixture.path().join("Projects");
    fs::create_dir_all(root.join("Studio")).unwrap();
    fs::write(root.join("Studio/.idea"), b"hidden").unwrap();
    fs::write(root.join("Notes.txt"), b"note").unwrap();
    let prefs = settings::Options {
        drive_space: false,
        tags: false,
        ..Default::default()
    };
    config::save(settings::KEY, &prefs).unwrap();
    let panel = thumbnail_settings::panel();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(660, 520);
    window.add(&ui::scroll(&panel));
    window.show_all();
    let setting = named(&panel, "settings-lumen-folder-sizes")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    let browser = batch::fixture::open(&root);
    let folder_size = || cell(&browser, 0, 2);
    let size = |n| glib::format_size(n).to_string();
    until(|| setting.is_active() && folder_size() == size(6));
    select(&browser, "Notes.txt");
    let open = || {
        assert!(browser.key(key::F10, M::empty()));
        let menu = popup(&browser);
        let check = named(&menu, "lumen-show-folder-sizes")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        let host = browser.window.upgrade().unwrap();
        named(&menu, "lumen-show-thumbnails").unwrap().grab_focus();
        menus::keypress(&host, key::Down);
        assert!(check.is_focus() && check.allocated_height() >= 44);
        assert_eq!(
            check.accessible().unwrap().name(),
            setting.accessible().unwrap().name()
        );
        assert_eq!(
            check.accessible().unwrap().description(),
            setting.accessible().unwrap().description()
        );
        (menu, check)
    };

    let (menu, check) = open();
    assert!(check.is_active());
    pump(170);
    ui::capture_widget(&menu, "lumen-folder-size-menu");
    assert!(browser.window.upgrade().unwrap().activate_focus());
    until(|| !menu.is_mapped() && !setting.is_active() && folder_size() == "—");
    assert_eq!(
        settings::options(),
        settings::Options {
            folder_sizes: false,
            ..prefs
        }
    );
    assert_eq!(cell(&browser, 1, 2), size(4));
    assert!(!cell(&browser, 0, 5).contains(&size(6)));
    assert_eq!(browser.selected(), [root.join("Notes.txt")]);

    // External changes update an already open menu without dismissing
    // it or re-saving stale settings. Failure must restore the old state.
    let (menu, check) = open();
    assert!(!check.is_active());
    setting.set_active(true);
    until(|| check.is_active() && folder_size() == size(6));
    assert!(menu.is_mapped());
    let path = config::directory().join("lumen-tools.json");
    let blocked = path.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    check.set_active(false);
    until(|| !menu.is_mapped() && browser.view.notice.is_visible());
    assert!(check.is_active() && setting.is_active());
    assert_eq!(settings::options(), prefs);
    assert_eq!(folder_size(), size(6));
    fs::remove_dir(blocked).unwrap();
    setting.set_active(false);
    until(|| folder_size() == "—");
    shutdown(&browser);
    let reopened = batch::fixture::open(&root);
    assert!(!reopened.folder_sizes.enabled.get());
    assert_eq!(cell(&reopened, 0, 2), "—");
    assert!(reopened.listing.borrow().entries[0].folder_size.is_none());
    window.close();
    shutdown(&reopened);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_folder_sizes() {
    use std::os::unix::fs::symlink;
    let fixture = batch::fixture::init();
    let root = fixture.path().join("Projects");
    let nested = root.join("Studio/Audio");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(root.join("Empty")).unwrap();
    fs::create_dir(root.join("Notes")).unwrap();
    fs::write(root.join("Notes/Idea"), b"abc").unwrap();
    fs::write(root.join("Studio/.hidden"), b"hidden").unwrap();
    let track = nested.join("Sample.wav");
    fs::File::create(&track)
        .unwrap()
        .set_len(8_000_000)
        .unwrap();
    symlink(&root, nested.join("loop")).unwrap();
    fs::write(root.join("First.txt"), b"sample").unwrap();
    let size = |n| glib::format_size(n).to_string();
    let left = batch::fixture::open(&root);
    until(|| cell(&left, 2, 2) == size(8_000_006));
    assert_eq!(cell(&left, 0, 2), size(0));
    assert_eq!(cell(&left, 1, 2), size(3));
    assert_eq!(cell(&left, 3, 2), size(6));
    assert!(cell(&left, 2, 5).contains(&size(8_000_006)));
    select(&left, "Notes");
    capture(&left, "folder-sizes");
    left.act(actions::Action::Order(Order::Size));
    until(|| cell(&left, 0, 1) == "Studio" && cell(&left, 0, 2) == size(8_000_006));
    assert_eq!(left.selected(), [root.join("Notes")]);
    left.act(actions::Action::Order(Order::Size));
    until(|| cell(&left, 0, 1) == "Empty" && cell(&left, 0, 2) == size(0));
    left.toggle_split();
    let right = left.peer().unwrap();
    right.change(root.join("Studio"));
    until(|| cell(&right, 0, 1) == "Audio" && cell(&right, 0, 2) == size(8_000_000));
    fs::write(&track, b"a").unwrap();
    until(|| cell(&left, 2, 2) == size(7) && cell(&right, 0, 2) == size(1));
    // Adding a second link outside both watched trees can leave both
    // parent directories unchanged. An explicit Refresh recovers both.
    let link = fixture.path().join("new-link");
    fs::hard_link(&track, &link).unwrap();
    fs::write(&link, b"outside").unwrap();
    left.act(actions::Action::Refresh);
    until(|| cell(&left, 2, 2) == size(13) && cell(&right, 0, 2) == size(7));
    // Once counted as a hard link, following writes are automatic.
    fs::write(&link, b"a").unwrap();
    until(|| cell(&left, 2, 2) == size(7) && cell(&right, 0, 2) == size(1));
    // Downloads can repeatedly refresh this listing. Ordinary sizes
    // should stay live while recursive walks wait for a quiet interval.
    for n in 1..=3 {
        fs::write(root.join("First.txt"), vec![0; n]).unwrap();
        until(|| cell(&left, 3, 2) == size(n as u64));
        assert!(left.folder_sizes.wait_for_idle.get());
        assert_eq!(cell(&left, 2, 2), size(7));
    }
    fs::write(root.join("First.txt"), b"sample").unwrap();
    until(|| cell(&left, 3, 2) == size(6) && cell(&left, 2, 2) == size(7));
    // Simulate another process editing Settings. Both panes should update,
    // retain independent paths and leave ordinary file sizes alone.
    config::save(
        settings::KEY,
        &settings::Options {
            folder_sizes: false,
            ..Default::default()
        },
    )
    .unwrap();
    until(|| cell(&left, 2, 2) == "—" && cell(&right, 0, 2) == "—");
    assert_eq!(cell(&left, 3, 2), size(6));
    config::save(settings::KEY, &settings::Options::default()).unwrap();
    until(|| cell(&left, 2, 2) == size(7) && cell(&right, 0, 2) == size(1));
    left.change_view(views::Change::Layout(views::Mode::Tiles));
    until(|| cell(&left, 2, 6).contains(&size(7)) && cell(&right, 0, 6).contains(&size(1)));
    assert_eq!(right.views.get().mode, views::Mode::Details);
    capture(&left, "folder-sizes-tiles");
    right.refresh();
    right.change(root.join("Empty"));
    ready(&right);
    assert_eq!(right.view.model.iter_n_children(None), 0);
    assert_eq!(left.selected(), [root.join("Notes")]);
    shutdown(&left);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_folder_size_pages() {
    let fixture = batch::fixture::init();
    let root = fixture.path().join("Projects");
    fs::create_dir(&root).unwrap();
    for i in 0..=listing::PAGE {
        let dir = root.join(format!("Project {i:03}"));
        fs::create_dir(&dir).unwrap();
        fs::File::create(dir.join(".hidden"))
            .unwrap()
            .set_len(i as u64)
            .unwrap();
    }
    let browser = batch::fixture::open(&root);
    let size = |i: usize| browser.listing.borrow().entries[i].folder_size;
    until(|| size(0) == Some(folder_sizes::Total::Bytes(0)));
    assert!(size(listing::PAGE - 1).is_none() && size(listing::PAGE).is_none());
    browser.page_by(true);
    until(|| size(listing::PAGE) == Some(folder_sizes::Total::Bytes(listing::PAGE as u64)));
    // The ListStore contains one page. This folder is row zero in GTK
    // and row 400 in the backing listing.
    browser
        .view
        .table
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[0]));
    assert_eq!(browser.selected(), [root.join("Project 400")]);
    browser.act(actions::Action::Order(Order::Size));
    until(|| browser.page.get() == 0 && size(0) == Some(folder_sizes::Total::Bytes(400)));
    assert_eq!(size(400), Some(folder_sizes::Total::Bytes(0)));
    assert_eq!(browser.selected(), [root.join("Project 400")]);
    shutdown(&browser);
}
