#[test]
fn issue_link_contains_no_title_body_or_query() {
    let url = super::review::ISSUE;
    assert_eq!(
        url,
        "https://github.com/nchillsdale-source/Aster-Desktop/issues/new"
    );
    assert!(!url.contains(['?', '#']));
}

use super::*;
use std::{
    fs,
    time::{Duration, Instant},
};

fn pump(ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

#[track_caller]
fn until(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "Timeout waiting for {what}"
        );
        pump(25);
    }
    pump(180);
}

fn init(spanish: bool) {
    // These tests deliberately exercise the clipboard and chooser. They
    // only run on the private, disposable Wayland seat.
    for (name, expected) in [
        ("ASTER_TEST_OUTPUT", "/case/results"),
        ("HOME", "/case/fixture/home"),
        ("XDG_CONFIG_HOME", "/case/fixture/config"),
        ("XDG_DATA_HOME", "/case/fixture/data"),
        ("USER", "astertest"),
        ("ASTER_TEST_COMPOSITOR", "cosmic"),
        ("WAYLAND_DISPLAY", "/run/user/1000/wayland-1"),
    ] {
        assert_eq!(std::env::var(name).as_deref(), Ok(expected));
    }
    assert!(std::env::var_os("WAYLAND_SOCKET").is_none());
    assert_eq!(
        fs::read_to_string("/proc/sys/kernel/hostname")
            .unwrap()
            .trim(),
        "aster-lab"
    );
    gtk::init().unwrap();
    if spanish {
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
}

fn window(widget: gtk::Widget, compact: bool) -> gtk::Window {
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    let (w, h) = if compact { (410, 360) } else { (720, 690) };
    win.set_default_size(w, h);
    win.set_decorated(false);
    if widget.widget_name().starts_with("support-") {
        widget.style_context().add_class("aster-window");
        widget.style_context().add_class("surface");
    }
    win.add(&widget);
    win.show_all();
    until("report window", || win.is_mapped());
    if compact {
        minimum_size(&win);
    }
    win
}

#[track_caller]
fn minimum_size(win: &gtk::Window) {
    let (w, h) = (win.allocated_width(), win.allocated_height());
    assert!(
        w <= 410 && h <= 360,
        "Tool exceeded its minimum frame at {w} by {h}"
    );
}

fn find(root: &impl IsA<gtk::Widget>, id: &str) -> Option<gtk::Widget> {
    let w = root.as_ref();
    if w.widget_name() == id || (id == "file-picker" && w.is::<gtk::FileChooserWidget>()) {
        return Some(w.clone());
    }
    w.downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|child| find(&child, id))
}

#[track_caller]
fn control(root: &impl IsA<gtk::Widget>, id: &str) -> gtk::Widget {
    let w = find(root, id).unwrap_or_else(|| panic!("Missing {id}"));
    assert!(w.is_mapped(), "{id} hidden");
    w
}

#[track_caller]
fn click(root: &impl IsA<gtk::Widget>, id: &str) {
    let button = control(root, id).downcast::<gtk::Button>().unwrap();
    assert!(button.is_sensitive(), "{id} disabled");
    button.clicked();
    pump(100);
}

fn notes(window: &gtk::Window, id: &str) -> gtk::TextBuffer {
    control(window, id)
        .downcast::<gtk::TextView>()
        .unwrap()
        .buffer()
        .unwrap()
}

fn content(buffer: &gtk::TextBuffer) -> String {
    let (a, b) = buffer.bounds();
    buffer.text(&a, &b, true).unwrap().into()
}

fn draft(win: &gtk::Window) -> gtk::TextBuffer {
    click(win, "support-prepare");
    until("visible report and restart action", || {
        ["support-review", "support-restart"].into_iter().all(|id| {
            find(win, id).is_some_and(|w| {
                w.is_mapped() && w.allocated_width() > 40 && w.allocated_height() > 24
            })
        })
    });
    notes(win, "support-review")
}

fn within(win: &gtk::Window, ids: &[&str]) {
    for id in ids {
        let child = control(win, id);
        let (x, _) = child.translate_coordinates(win, 0, 0).unwrap();
        assert!(
            x >= 0 && x + child.allocated_width() <= win.allocated_width(),
            "{id} outside window"
        );
    }
}

// Handle HTTPS entirely inside the offline test profile. The only
// "browser" here records its argument list for inspection.
fn mock_browser() -> std::path::PathBuf {
    let root = glib::user_data_dir();
    let apps = root.join("applications");
    fs::create_dir_all(&apps).unwrap();
    let path = apps.join("support-test.desktop");
    fs::write(root.join("browser.py"),"from pathlib import Path\nimport sys\nPath('/case/fixture/data/args').write_text('\\n'.join(sys.argv[1:]))\n").unwrap();
    fs::write(&path,"[Desktop Entry]\nType=Application\nName=Test Browser\nExec=/usr/bin/python3 /case/fixture/data/browser.py %u\nMimeType=x-scheme-handler/https;\n").unwrap();
    let handler = gio::DesktopAppInfo::from_filename(&path).unwrap();
    handler
        .set_as_default_for_type("x-scheme-handler/https")
        .unwrap();
    assert_eq!(
        gio::AppInfo::default_for_uri_scheme("https")
            .unwrap()
            .id()
            .as_deref(),
        Some("support-test.desktop")
    );
    root.join("args")
}

fn check_clipboard_hint(board: &gtk::Clipboard) {
    let target = gdk::Atom::intern("application/x-kde-passwordManagerHint");
    assert_eq!(board.wait_for_contents(&target).unwrap().data(), b"secret");
}

fn fail(_: String) -> Result<(), &'static str> {
    panic!("Unexpected handoff")
}

#[test]
#[ignore = "scripts/test-wayland support_draft_review"]
fn support_draft_review() {
    init(false);
    let uri = mock_browser();
    let values = Rc::new(RefCell::new(Vec::new()));
    let handoff = |agent: &'static str| -> Draft {
        let values = values.clone();
        Box::new(move |s| {
            values.borrow_mut().push((agent, s));
            Ok(())
        })
    };
    let win = window(
        inner(None, Mode::Bug, handoff("local"), handoff("codex")),
        false,
    );
    let source = notes(&win, "support-description");
    assert!(control(&win, "support-description").is_focus());
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("original");
    source.insert_at_cursor(&"a".repeat(16_385));
    assert_eq!(source.char_count(), 0);
    source.insert_at_cursor("bad\u{202e}example");
    assert_eq!(source.char_count(), 0);
    let editor = control(&win, "support-description")
        .downcast::<gtk::TextView>()
        .unwrap();
    source.set_text("keep");
    source.select_range(&source.start_iter(), &source.end_iter());
    board.set_text(&"x".repeat(16_385));
    editor.emit_by_name::<()>("paste-clipboard", &[]);
    pump(100);
    assert_eq!(content(&source), "keep");
    let example =
        "Alex saw a black screen after switching displays.\nPath /home/example/photos/flower.png";
    board.set_text(example);
    editor.emit_by_name::<()>("paste-clipboard", &[]);
    until("pasted notes", || content(&source) == example);
    board.set_text("original");
    assert!(control(&win, "support-filter")
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    assert!(!find(&win, "support-source-status").unwrap().is_visible());
    ui::capture_widget(&win, "support-start");
    assert!(!find(&win, "support-process").unwrap().is_mapped());
    click(&win, "support-application");
    let process = control(&win, "support-process")
        .downcast::<gtk::Entry>()
        .unwrap();
    process.set_text("all *");
    click(&win, "support-prepare");
    assert!(control(&win, "support-source-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("process name"));
    let status = control(&win, "support-source-status").accessible().unwrap();
    assert_eq!(status.role(), gtk::atk::Role::Statusbar);
    assert!(status.name().unwrap().contains("process name"));
    process.set_text("aster-desktop");
    click(&win, "support-compositor");
    // Guarded by init() above. The disposable guest journal is the
    // only real journal used by any of these tests.
    let journal = std::os::unix::net::UnixDatagram::unbound().unwrap();
    for message in [
        "Synthetic display connected",
        "Path /home/fixture/confidential.png",
    ] {
        journal
            .send_to(
                format!("PRIORITY=5\nSYSLOG_IDENTIFIER=aster-session\nMESSAGE={message}\n")
                    .as_bytes(),
                "/run/systemd/journal/socket",
            )
            .unwrap();
    }
    journal.send_to(b"PRIORITY=4\nSYSLOG_IDENTIFIER=demo-application\nMESSAGE=Synthetic application warning\n", "/run/systemd/journal/socket").unwrap();
    pump(240);
    ui::capture_widget(&win, "support-sources");
    within(
        &win,
        &["support-process", "support-application", "support-prepare"],
    );
    let name = fs::read_to_string("/proc/self/comm").unwrap();
    process.set_text(name.trim());
    let buffer = draft(&win);
    assert!(control(&win, "support-review").is_focus());
    assert!(content(&buffer).contains("Aster Desktop"));
    assert!(!content(&buffer).contains("flower.png"));
    assert!(content(&buffer).contains(&format!(
        "Application warnings and errors · {} · 15 min",
        name.trim()
    )));
    assert!(content(&buffer).contains("Synthetic application warning"));
    assert!(content(&buffer).contains("Compositor events · 15 min"));
    assert!(content(&buffer).contains("Synthetic display connected"));
    assert!(!content(&buffer).contains("confidential.png"));
    assert!(!content(&buffer).contains("Hardware readings"));
    assert_eq!(source.char_count(), 0);
    assert_eq!(board.wait_for_text().as_deref(), Some("original"));
    assert!(values.borrow().is_empty());
    assert!(!control(&win, "support-redact").is_sensitive());
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(4));
    pump(150);
    let primary = gtk::Clipboard::get(&gdk::SELECTION_PRIMARY);
    assert_ne!(primary.wait_for_text().as_deref(), Some("Alex"));
    ui::capture_widget(&win, "support-review");
    click(&win, "support-redact");
    assert!(content(&buffer).starts_with("[…] saw"));
    buffer.insert(&mut buffer.end_iter(), "\nhttps://private.example/token");
    click(&win, "support-mask");
    assert!(!content(&buffer).contains("private.example"));
    assert!(!content(&buffer).contains("Alex") && !content(&buffer).contains("flower.png"));
    let text = content(&buffer);
    assert!(values.borrow().is_empty());
    click(&win, "support-copy");
    check_clipboard_hint(&board);
    assert!(!uri.exists());
    click(&win, "support-github");
    until("blank issue form", || uri.exists());
    assert_eq!(fs::read_to_string(&uri).unwrap(), review::ISSUE);
    assert_eq!(board.wait_for_text().as_deref(), Some(text.as_str()));
    click(&win, "support-codex");
    click(&win, "support-ask");
    assert_eq!(
        *values.borrow(),
        vec![("codex", text.clone()), ("local", text)]
    );
    buffer.set_text(&"ß".repeat(4097));
    assert!(!control(&win, "support-codex").is_sensitive());
    assert!(control(&win, "support-ask").is_sensitive());
    buffer.set_text(&"a".repeat(24 * 1024 + 1));
    assert!(!control(&win, "support-ask").is_sensitive());
    assert!(control(&win, "support-copy").is_sensitive());
    buffer.set_text("edited");
    let review = control(&win, "support-review")
        .downcast::<gtk::TextView>()
        .unwrap();
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(4));
    review.emit_by_name::<()>("copy-clipboard", &[]);
    check_clipboard_hint(&board);
    assert_eq!(board.wait_for_text().as_deref(), Some("edit"));
    let old = control(&win, "support-ask")
        .downcast::<gtk::Button>()
        .unwrap();
    click(&win, "support-restart");
    click(&win, "support-keep");
    assert_eq!(content(&buffer), "edited");
    click(&win, "support-restart");
    click(&win, "support-discard");
    old.clicked();
    assert_eq!(values.borrow().len(), 2);
    assert_eq!(buffer.char_count(), 0);
    let source = notes(&win, "support-description");
    source.set_text("pending");
    control(&win, "support-prepare")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    control(&win, "support-cancel")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    pump(220);
    assert_eq!(content(&source), "pending");
    assert!(find(&win, "support-review").is_none());
    control(&win, "support-prepare")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    revoke();
    pump(250);
    assert_eq!(source.char_count(), 0);
    assert!(find(&win, "support-review").is_none());
    assert!(!crate::config::directory().join("support.json").exists());

    // A lock between requesting and receiving clipboard text must not
    // revive a detached note or write into the next draft.
    let prior = notes(&win, "support-description");
    prior.set_text("existing");
    let target = gtk::TargetEntry::new("UTF8_STRING", gtk::TargetFlags::empty(), 0);
    let replied = Rc::new(Cell::new(false));
    assert!(board.set_with_data(
        &[target],
        glib::clone!(@strong replied => move |_,data,_| {
            if !replied.replace(true) { revoke(); }
            data.set_text("late reply");
        })
    ));
    control(&win, "support-description").emit_by_name::<()>("paste-clipboard", &[]);
    until("simulated lock during paste", || replied.get());
    assert_eq!(prior.char_count(), 0);
    assert_eq!(notes(&win, "support-description").char_count(), 0);
    board.set_text("original");
    click(&win, "support-filter");
    click(&win, "support-hardware");
    click(&win, "support-performance");
    notes(&win, "support-description").set_text("Review /home/test/example");
    let latest = draft(&win);
    assert!(content(&latest).starts_with("Review /home/test/example"));
    assert!(content(&latest).contains("Hardware readings"));
    assert!(content(&latest).contains("Run a performance check"));
    assert!(!content(&latest).contains("Synthetic "));
    win.close();
    pump(150);
}

#[test]
#[ignore = "scripts/test-wayland support_compact_spanish"]
fn support_compact_spanish() {
    init(true);
    let opened = Rc::new(RefCell::new(Vec::new()));
    let settings = window(
        preferences(glib::clone!(@strong opened => move |mode|opened.borrow_mut().push(mode))),
        true,
    );
    ui::capture_widget(&settings, "support-settings-es");
    within(
        &settings,
        &[
            "support-open-bug",
            "support-open-explain",
            "support-default-displays",
            "support-default-range",
        ],
    );
    assert!(!crate::config::directory().join("support.json").exists());
    click(&settings, "support-open-bug");
    click(&settings, "support-open-explain");
    assert_eq!(*opened.borrow(), vec![Mode::Bug, Mode::Explain]);
    click(&settings, "support-default-displays");
    let range = control(&settings, "support-default-range")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    range.set_active_id(Some("5"));
    assert_eq!(
        prefs::Settings::current(),
        prefs::Settings {
            displays: false,
            hardware: false,
            minutes: 5
        }
    );
    settings.close();
    pump(160);
    let win = window(
        inner(None, Mode::Explain, Box::new(fail), Box::new(fail)),
        true,
    );
    assert_eq!(tr("Report a Bug"), "Informar de un error");
    let view = control(&win, "support-description")
        .downcast::<gtk::TextView>()
        .unwrap();
    assert!(!view.accepts_tab());
    assert!(view.accessible().unwrap().name().is_some());
    let source = view.buffer().unwrap();
    click(&win, "support-prepare");
    assert!(control(&win, "support-source-status").is_visible());
    source.set_text("¿Por qué tarda tanto en abrir un archivo?");
    view.grab_focus();
    pump(200);
    assert!(view.is_focus());
    assert!(!find(&win, "support-source-status").unwrap().is_visible());
    assert_eq!(
        control(&win, "support-prepare")
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Revisar borrador")
    );
    ui::capture_widget(&win, "support-compact-es");
    assert!(win.child_focus(gtk::DirectionType::TabForward));
    assert!(control(&win, "support-filter").is_focus());
    control(&win, "support-compositor").grab_focus();
    pump(240);
    ui::capture_widget(&win, "support-fields-es");
    within(
        &win,
        &["support-description", "support-displays", "support-prepare"],
    );
    let buffer = draft(&win);
    assert_eq!(
        content(&buffer),
        "¿Por qué tarda tanto en abrir un archivo?"
    );
    for id in ["support-codex", "support-add-image", "support-github"] {
        assert!(find(&win, id).is_none());
    }
    ui::capture_widget(&win, "support-review-es");
    within(
        &win,
        &[
            "support-review",
            "support-redact",
            "support-ask",
            "support-restart",
        ],
    );
    let stale = control(&win, "support-ask")
        .downcast::<gtk::Button>()
        .unwrap();
    stale.grab_focus();
    pump(210);
    ui::capture_widget(&win, "support-actions-es");
    minimum_size(&win);
    click(&win, "support-mask");
    minimum_size(&win);
    click(&win, "support-restart");
    minimum_size(&win);
    assert!(control(&win, "support-keep").is_focus());
    click(&win, "support-keep");
    revoke();
    pump(150);
    assert_eq!(buffer.char_count(), 0);
    stale.clicked();
    assert!(find(&win, "support-review").is_none());
    win.close();
    pump(150);
    let bug = window(inner(None, Mode::Bug, Box::new(fail), Box::new(fail)), true);
    click(&bug, "support-application");
    control(&bug, "support-process")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("invalid process *");
    click(&bug, "support-prepare");
    minimum_size(&bug);
    pump(180);
    ui::capture_widget(&bug, "support-input-error-es");
    let process = control(&bug, "support-process");
    let scroll = control(&bug, "support-source-scroll");
    let (_, y) = process.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(process.is_focus());
    assert!(
        y >= 0 && y + process.allocated_height() <= scroll.allocated_height(),
        "Focused entry is outside its scroll area at {y}"
    );
    click(&bug, "support-application");
    draft(&bug);
    click(&bug, "support-add-image");
    pump(270);
    ui::capture_widget(&bug, "support-chooser-es");
    minimum_size(&bug);
    within(&bug, &["picker-cancel", "picker-accept"]);
    click(&bug, "picker-cancel");
    minimum_size(&bug);
    bug.close();
    pump(120);
}

fn editor() -> Option<gtk::Window> {
    WINDOWS.with(|w| {
        w.borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .find_map(|desk| desk.child.borrow().clone())
    })
}

#[test]
#[ignore = "scripts/test-wayland support_screenshot"]
fn support_screenshot() {
    init(false);
    let root = glib::home_dir().join("Pictures/Screenshots");
    fs::create_dir_all(&root).unwrap();
    let file = root.join("demo.png");
    let image = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, true, 8, 320, 180).unwrap();
    image.fill(0xff5511ff);
    let bytes = image.save_to_bufferv("png", &[]).unwrap();
    fs::write(&file, &bytes).unwrap();
    let win = window(
        inner(None, Mode::Bug, Box::new(fail), Box::new(fail)),
        false,
    );
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("original");
    let text = draft(&win);
    click(&win, "support-add-image");
    click(&win, "picker-cancel");
    assert!(find(&win, "aster-file-picker").is_none());
    let select = || {
        click(&win, "support-add-image");
        let chooser = control(&win, "file-picker")
            .downcast::<gtk::FileChooserWidget>()
            .unwrap();
        assert!(chooser.set_filename(&file));
        until("selected PNG", || {
            control(&win, "picker-accept").is_sensitive()
        });
        click(&win, "picker-accept");
        until("image review", || {
            editor().is_some() || control(&win, "support-add-image").is_sensitive()
        });
        editor().unwrap_or_else(|| {
            let msg = control(&win, "support-review-status")
                .downcast::<gtk::Label>()
                .unwrap()
                .text();
            panic!("Opening the demo image failed: {msg}")
        })
    };
    let child = select();
    click(&child, "lumen-image-redact");
    click(&child, "lumen-image-redact-bounds");
    let bounds = gtk::Window::list_toplevels()
        .into_iter()
        .find(|w| w.widget_name() == "lumen-image-crop-bounds" && w.is_mapped())
        .unwrap()
        .downcast::<gtk::Dialog>()
        .unwrap();
    for (id, value) in ["x", "y", "w", "h"].into_iter().zip([20, 12, 100, 80]) {
        control(&bounds, &format!("lumen-image-{id}"))
            .downcast::<gtk::SpinButton>()
            .unwrap()
            .set_value(value as f64);
    }
    bounds.response(gtk::ResponseType::Accept);
    pump(200);
    click(&child, "lumen-image-redact-apply");
    click(&child, "lumen-image-attach");
    until("reviewed image", || {
        find(&win, "support-copy-image").is_some()
    });
    ui::capture_widget(&win, "support-image");
    assert_eq!(board.wait_for_text().as_deref(), Some("original"));
    assert!(!content(&text).contains("demo.png"));
    assert_eq!(bytes, fs::read(&file).unwrap());
    click(&win, "support-copy-image");
    check_clipboard_hint(&board);
    let copy = board.wait_for_image().unwrap();
    assert_eq!((copy.width(), copy.height()), (320, 180));
    let i = (35 * copy.rowstride() + 50 * copy.n_channels()) as usize;
    let pixels = copy.read_pixel_bytes();
    assert_eq!(&pixels[i..i + 3], &[0, 0, 0]);
    assert_eq!(&pixels[..3], &[255, 85, 17]);
    click(&win, "support-remove-image");
    assert!(find(&win, "support-copy-image").is_none());
    let child = select();
    click(&child, "lumen-image-redact");
    click(&child, "lumen-image-redact-bounds");
    let nested = gtk::Window::list_toplevels()
        .into_iter()
        .find(|w| w.widget_name() == "lumen-image-crop-bounds" && w.is_mapped())
        .unwrap();
    revoke();
    pump(250);
    assert!(!nested.is_mapped());
    assert!(!child.is_mapped() && editor().is_none());
    assert_eq!(text.char_count(), 0);
    assert!(find(&win, "support-review").is_none());
    let _text = draft(&win);
    click(&win, "support-add-image");
    let old = control(&win, "picker-cancel")
        .downcast::<gtk::Button>()
        .unwrap();
    revoke();
    old.clicked();
    pump(210);
    assert!(editor().is_none());
    assert!(find(&win, "aster-file-picker").is_none());
    assert!(find(&win, "support-description").is_some());
    win.close();
    pump(170);
}
