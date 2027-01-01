//! Check clipboard transfers and KDE trash operations in the disposable
//! home, D-Bus session and compositor created by `scripts/test-wayland`.
//!
//! Use the private input device to give KWin a fresh event serial. After
//! recalling a clip, inspect the data a paste target actually receives so a
//! correct row label cannot hide a broken MIME transfer.

use super::Tray;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    env, fs,
    io::Write,
    path::Path,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

#[track_caller]
fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "Wayland fixture timed out");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn settle() {
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(100));
}

/// A programmatic GTK activation supplies no Wayland input serial. This
/// fixed Shift tap in the test compositor gives GTK a recent serial for copy.
fn pulse() {
    let fifo = env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(fifo, "/case/fixture/runtime/shift");
    fs::OpenOptions::new()
        .write(true)
        .open(fifo)
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    settle();
}

fn widgets(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = vec![root.clone()];
    if let Some(container) = root.downcast_ref::<gtk::Container>() {
        for child in container.children() {
            all.extend(widgets(&child));
        }
    }
    all
}

fn shows(root: &gtk::Widget, text: &str) -> bool {
    widgets(root).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text() == text)
    })
}

#[track_caller]
fn button(root: &gtk::Widget, title: &str) -> gtk::Button {
    widgets(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.tooltip_text().as_deref() == Some(title) || b.label().as_deref() == Some(title))
        .unwrap_or_else(|| panic!("Missing button {title}"))
}

#[track_caller]
fn click(root: &gtk::Widget, title: &str) {
    let button = button(root, title);
    assert!(button.is_sensitive());
    button.emit_clicked();
    settle();
}

fn copy_text(text: &str) {
    assert!(Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8", text])
        .status()
        .unwrap()
        .success());
    settle();
}

/// Minimize by unparenting the page just as the shell does. A tray toggle
/// must refresh the very same Settings checkbox when that page is restored.
fn restore_settings(tray: &Tray, panels: &gtk::Box, popup: &gtk::Widget) {
    use std::os::unix::fs::MetadataExt;

    let page = tray.clipboard_preferences();
    let capture = widgets(&page)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .unwrap();
    // A native Settings window can stay visible behind the tray.
    // Check both directions without an intervening unmap or reopen.
    panels.add(&page);
    page.show_all();
    until(|| capture.is_mapped());
    click(popup, "Pause Clipboard History");
    assert!(!capture.is_active());
    capture.set_active(true);
    assert!(button(popup, "Pause Clipboard History").is_mapped());
    assert_eq!(
        crate::config::load::<serde_json::Value>("tray")["paused"],
        false
    );
    panels.remove(&page);
    for (action, expected) in [
        ("Pause Clipboard History", false),
        ("Resume Clipboard History", true),
    ] {
        assert_ne!(capture.is_active(), expected);
        panels.add(&page);
        page.show_all();
        until(|| capture.is_mapped());
        panels.remove(&page);
        assert!(!capture.is_mapped());
        click(popup, action);
        let path = crate::config::directory().join("tray.json");
        let before = fs::File::open(&path).unwrap();
        panels.add(&page);
        until(|| capture.is_mapped());
        assert_eq!(capture.is_active(), expected);
        // A second write would atomically replace this open file.
        assert_eq!(
            before.metadata().unwrap().ino(),
            fs::metadata(path).unwrap().ino()
        );
        panels.remove(&page);
    }
}

/// Exercise a real mixed selection and verify the sensitive hint wins, then
/// offer a file list and an encoded image through the same GTK API.
fn check_targets(board: &gtk::Clipboard, popup: &gtk::Widget, search: &gtk::SearchEntry) {
    let entry = |name| gtk::TargetEntry::new(name, gtk::TargetFlags::empty(), 0);
    pulse();
    let protected = [
        entry("application/x-kde-passwordManagerHint"),
        entry("UTF8_STRING"),
    ];
    assert!(board.set_with_data(&protected, |_, data, _| {
        data.set_text("private fixture");
    }));
    settle();
    assert!(!shows(popup, "private fixture"));

    pulse();
    assert!(
        board.set_with_data(&[entry("text/uri-list")], |_, data, _| {
            data.set_uris(&["file:///case/fixture/home/sample%20file"]);
        })
    );
    until(|| shows(popup, "sample file"));
    let mut png = Vec::new();
    cairo::ImageSurface::create(cairo::Format::ARgb32, 2, 2)
        .unwrap()
        .write_to_png(&mut png)
        .unwrap();
    let expected = png.clone();
    pulse();
    assert!(
        board.set_with_data(&[entry("image/png")], move |_, data, _| {
            data.set(&data.target(), 8, &png);
        })
    );
    until(|| shows(popup, "PNG image"));

    // Recall each payload after another selection took its place. These
    // assertions check the MIME data received by a paste target, not a label.
    search.set_text("sample file");
    pulse();
    click(popup, "Copy to Clipboard");
    let files = Rc::new(RefCell::new(Vec::new()));
    board.request_uris(glib::clone!(@strong files => move |_, uris| {
        *files.borrow_mut() = uris.iter().map(ToString::to_string).collect();
    }));
    until(|| !files.borrow().is_empty());
    assert_eq!(
        files.borrow().as_slice(),
        ["file:///case/fixture/home/sample%20file"]
    );

    search.set_text("PNG");
    pulse();
    click(popup, "Copy to Clipboard");
    let image = Rc::new(RefCell::new(Vec::new()));
    board.request_contents(
        &gdk::Atom::intern("image/png"),
        glib::clone!(@strong image => move |_, data| {
            if data.length() > 0 { *image.borrow_mut() = data.data(); }
        }),
    );
    until(|| !image.borrow().is_empty());
    assert_eq!(*image.borrow(), expected);
    search.set_text("");
}

fn capture(window: &gtk::Window, name: &str) {
    // Only synthetic contents are present in this private test process.
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    let output = format!("/case/results/{name}-{mode}.png");
    settle();
    window.check_resize();
    let surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        window.allocated_width(),
        window.allocated_height(),
    )
    .unwrap();
    window.draw(&cairo::Context::new(&surface).unwrap());
    surface
        .write_to_png(&mut fs::File::create(output).unwrap())
        .unwrap();
}

/// Run after Restore, exclusively in the guarded Wayland fixture below.
/// More items than the preview can show must still be counted and reviewed.
fn empty_bin(window: &gtk::Window, tray: &Tray, bin: &gtk::Widget, full: &Cell<bool>) {
    let root = Path::new("/case/fixture/data/Trash");
    assert_eq!(glib::user_data_dir().join("Trash"), root);
    let files = root.join("files");
    assert_eq!(fs::read_dir(&files).unwrap().count(), 0);
    for i in 0..14 {
        fs::write(files.join(format!("example-{i}.txt")), "test").unwrap();
    }
    let launch = button(bin, "Empty Recycle Bin…");
    let open = button(bin, "Open Bin");
    until(|| full.get() && shows(bin, "Home Volume  ·  Showing 12 of 14"));
    assert!(launch.is_sensitive());
    // Hide before the scan's main-loop completion, then remap the very
    // same widget. A canceled result must not steal the new menu's focus.
    launch.clicked();
    assert!(shows(bin, "Checking Recycle Bin…"));
    assert!(!launch.is_sensitive());
    bin.hide();
    bin.show_all();
    until(|| launch.is_sensitive() && open.is_focus());
    settle();
    assert!(!shows(bin, "Empty Recycle Bin?"));
    let width = bin.allocated_width();
    let height = bin.allocated_height();
    let launch_y = launch.translate_coordinates(bin, 0, 0).unwrap().1;

    launch.clicked();
    launch.clicked();
    until(|| shows(bin, "Empty Recycle Bin?"));
    let cancel = button(bin, "Cancel");
    let stale = button(bin, "Empty Recycle Bin");
    assert!(cancel.is_focus());
    assert!(!open.is_mapped() && !launch.is_mapped());
    let description = cancel.accessible().unwrap().description().unwrap();
    assert!(description.contains("14 items") && description.contains("cannot be undone"));
    capture(window, "tray-empty-review");
    assert!(bin.allocated_width() <= width);
    assert_eq!(bin.allocated_height(), height);
    assert!(
        stale.translate_coordinates(bin, 0, 0).unwrap().1 + stale.allocated_height() <= launch_y
    );
    assert!(window.activate_default(), "Return must choose Cancel");
    until(|| launch.is_mapped());
    assert!(!stale.is_mapped());
    stale.clicked();
    until(|| launch.is_sensitive());
    assert!(open.is_focus());
    assert_eq!(fs::read_dir(&files).unwrap().count(), 14);

    // Modify one file in place after review, leaving the directory stamp
    // intact. The other items can be removed, but this one must survive
    // and the user must see both the partial result and a refreshed list.
    launch.clicked();
    until(|| shows(bin, "Empty Recycle Bin?"));
    let changed = files.join("example-3.txt");
    fs::write(&changed, "new contents").unwrap();
    let approve = button(bin, "Empty Recycle Bin");
    approve.clicked();
    assert!(!approve.is_mapped() && shows(bin, "Emptying Recycle Bin…"));
    approve.clicked();
    // Let the partial result finish with no mapped popup. Wait for the
    // actual completion callback, not just the last filesystem change.
    bin.hide();
    until(|| tray.bin.warning_pending());
    bin.show_all();
    until(|| shows(bin, "Some items could not be removed.") && shows(bin, "example-3.txt"));
    assert!(!tray.bin.warning_pending());
    assert!(full.get() && launch.is_sensitive());
    assert_eq!(fs::read_dir(&files).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(&changed).unwrap(), "new contents");
    bin.hide();
    bin.show_all();
    until(|| launch.is_sensitive());
    assert!(!shows(bin, "Some items could not be removed."));

    launch.clicked();
    until(|| shows(bin, "Empty Recycle Bin?"));
    button(bin, "Empty Recycle Bin").clicked();
    // An approved action can outlive the popup. Reopening it must show
    // a busy state until completion, then a fresh list and indicator.
    bin.hide();
    bin.show_all();
    assert!(!launch.is_sensitive() && shows(bin, "Emptying Recycle Bin…"));
    until(|| !full.get() && shows(bin, "Home bin is empty"));
    assert!(shows(bin, "Recycle Bin emptied."));
    assert!(!launch.is_sensitive() && open.is_sensitive());
    assert_eq!(fs::read_dir(&files).unwrap().count(), 0);

    fs::write(&changed, "later arrival").unwrap();
    until(|| full.get() && shows(bin, "example-3.txt"));
    assert!(!shows(bin, "Recycle Bin emptied."));
    fs::remove_file(changed).unwrap();
    until(|| !full.get() && shows(bin, "Home bin is empty"));
}

#[test]
#[ignore = "use scripts/test-wayland tray for the isolated compositor, clipboard and trash"]
fn private_wayland_roundtrip() {
    // Refuse an accidental 'cargo test -- --ignored' on the user's desktop.
    for (key, value) in [
        ("ASTER_PRIVATE_TRAY_TEST", "1"),
        ("HOME", "/case/fixture/home"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("XDG_CONFIG_HOME", "/case/fixture/config"),
        ("XDG_DATA_HOME", "/case/fixture/data"),
        ("ASTER_TEST_OUTPUT", "/case/results"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(
            env::var(key).as_deref(),
            Ok(value),
            "use scripts/test-wayland"
        );
    }
    assert!(env::var_os("ASTER_TEST_MODE").is_none());
    assert!(matches!(
        env::var("ASTER_TEST_COMPOSITOR").as_deref(),
        Ok("kwin" | "cosmic")
    ));

    let root = Path::new("/case/fixture/data/Trash");
    let destination = Path::new("/case/fixture/home/prompt\u{202e}.md");
    let trashed = root.join("files/idea #2?.md");
    fs::create_dir_all(root.join("files")).unwrap();
    fs::create_dir_all(root.join("info")).unwrap();
    assert_eq!(fs::read_dir(root.join("files")).unwrap().count(), 0);
    assert!(!destination.exists());

    gtk::init().unwrap();
    crate::install_styles();
    let tray = Tray::new();
    let full = Rc::new(Cell::new(true));
    tray.connect_trash_changed(glib::clone!(@strong full => move |state| full.set(state)));
    assert!(!full.get());
    let recalled = Rc::new(Cell::new(false));
    let popup = tray.clipboard(Rc::new(
        glib::clone!(@strong recalled => move || recalled.set(true)),
    ));
    let bin = tray.trash(Rc::new(|| {}));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    let panels = crate::ui::hbox(28);
    panels.set_border_width(28);
    for widget in [&popup, &bin] {
        let frame = crate::ui::vbox(0);
        frame.style_context().add_class("surface");
        frame.set_valign(gtk::Align::Start);
        frame.add(widget);
        panels.add(&frame);
    }
    window.add(&panels);
    window.show_all();
    until(|| window.is_active() && shows(&bin, "Home bin is empty"));
    assert!(!button(&bin, "Empty Recycle Bin…").is_sensitive());

    fs::write(
        root.join("info/idea #2?.md.trashinfo"),
        "[Trash Info]\nPath=/case/fixture/home/prompt%E2%80%AE.md\nDeletionDate=2026-12-25T12:34:56\n",
    )
    .unwrap();
    fs::write(&trashed, "fixture").unwrap();
    until(|| full.get() && shows(&bin, "prompt�.md"));
    copy_text("first line\n  indented\n");
    copy_text("cargo check --locked");
    until(|| shows(&popup, "cargo check --locked"));
    let search = widgets(&popup)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::SearchEntry>().ok())
        .unwrap();
    search.set_text("INDENTED");
    assert!(!shows(&popup, "cargo check --locked"));
    pulse();
    search.emit_activate();
    until(|| recalled.get());
    settle();
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let actual = Rc::new(RefCell::new(None));
    board.request_text(glib::clone!(@strong actual => move |_, text| { *actual.borrow_mut() = text.map(str::to_owned); }));
    until(|| actual.borrow().is_some());
    assert_eq!(actual.borrow().as_deref(), Some("first line\n  indented\n"));

    search.set_text("");
    check_targets(&board, &popup, &search);
    capture(&window, "tray");
    let retired = button(&popup, "Copy to Clipboard");
    click(&popup, "Remove from Aster History");
    assert!(!shows(&popup, "PNG image"));
    click(&popup, "Clear Aster History Only");
    // Deliver a delayed activation to a removed row. Even if GTK still
    // owns the PNG for paste, history must stay empty and the popup open.
    assert!(!retired.is_mapped());
    recalled.set(false);
    retired.emit_clicked();
    settle();
    assert!(!recalled.get());
    assert!(shows(&popup, "Clipboard history is empty"));
    click(&popup, "Pause Clipboard History");
    pulse();
    board.set_text("paused");
    settle();
    click(&popup, "Resume Clipboard History");
    assert!(shows(&popup, "Clipboard history is empty"));
    assert_eq!(
        crate::config::load::<serde_json::Value>("tray"),
        serde_json::json!({"paused": false})
    );
    restore_settings(&tray, &panels, &popup);

    let restore = button(&bin, "Restore to Original Folder…")
        .accessible()
        .unwrap();
    assert_eq!(restore.name().as_deref(), Some("Restore prompt�.md"));
    assert_eq!(restore.description().as_deref(), Some("/case/fixture/home"));
    click(&bin, "Restore to Original Folder…");
    assert!(shows(&bin, "/case/fixture/home/prompt�.md"));
    assert!(widgets(&bin)
        .iter()
        .any(|w| w.tooltip_text().as_deref() == Some("/case/fixture/home/prompt�.md")));
    assert!(!button(&bin, "Empty Recycle Bin…").is_sensitive());
    let stale = button(&bin, "Restore");
    button(&bin, "Cancel").clicked();
    assert!(
        !stale.is_mapped(),
        "Cancel must remove the action immediately"
    );
    stale.clicked();
    until(|| shows(&bin, "prompt�.md"));
    settle();
    assert!(trashed.is_file() && !destination.exists());

    // Simulate another Aster window starting Empty after the tray opened
    // its Restore confirmation. The helper must wait for a fresh request.
    click(&bin, "Restore to Original Folder…");
    let emptying = fs::File::open(root.join("files")).unwrap();
    emptying.try_lock().unwrap();
    click(&bin, "Restore");
    until(|| shows(&bin, "Recycle Bin is busy. Try again.") && shows(&bin, "prompt�.md"));
    assert!(trashed.is_file() && !destination.exists());
    drop(emptying);

    click(&bin, "Restore to Original Folder…");
    click(&bin, "Restore");
    until(|| !full.get() && shows(&bin, "Item restored"));
    assert_eq!(fs::read_to_string(destination).unwrap(), "fixture");
    assert!(!trashed.exists());
    empty_bin(&window, &tray, &bin, &full);
}
