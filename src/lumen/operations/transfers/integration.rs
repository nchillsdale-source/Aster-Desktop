//! Real widgets and filesystem transfers on a disposable Wayland seat.
//! Exercise the shared queue with two browsers and overlapping work from
//! one browser, without touching the host's clipboard or invoking a browser.
use super::super::{Cut, Stamp};
use super::*;
use crate::{
    config,
    lumen::{
        batch::fixture::{self, settle, until},
        Browser,
    },
    ui,
};
use gdk::{keys::constants as key, ModifierType as M};
use gtk::ResponseType as Response;
use std::{fs, os::unix::fs::MetadataExt, path::Path};

fn window(id: &str) -> gtk::Window {
    let get = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .find(|w| w.is_mapped() && w.widget_name() == id)
    };
    until(|| get().is_some());
    settle();
    get().unwrap().downcast().unwrap()
}

fn widgets(root: &impl IsA<gtk::Widget>, id: &str) -> Vec<gtk::Widget> {
    fn visit(root: &gtk::Widget, id: &str, out: &mut Vec<gtk::Widget>) {
        if root.widget_name() == id {
            out.push(root.clone());
        }
        if let Some(parent) = root.downcast_ref::<gtk::Container>() {
            for child in parent.children() {
                visit(&child, id, out);
            }
        }
    }
    let mut out = Vec::new();
    visit(root.as_ref(), id, &mut out);
    out
}

#[track_caller]
fn control<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, id: &str) -> T {
    widgets(root, id)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

#[track_caller]
fn click(root: &impl IsA<gtk::Widget>, id: &str, index: usize) {
    let button = widgets(root, id)[index]
        .clone()
        .downcast::<gtk::Button>()
        .unwrap();
    assert!(
        button.is_mapped() && button.is_sensitive(),
        "{id} #{index} not available"
    );
    assert!(button
        .accessible()
        .and_then(|info| info.name())
        .is_some_and(|title| !title.is_empty()));
    button.grab_focus();
    button.clicked();
}

fn copy(browser: &Browser, source: &Path, folder: &Path) {
    let stamp = |p: &Path| Stamp::new(&fs::symlink_metadata(p).unwrap());
    assert!(browser.operations.transfer_checked(
        vec![source.to_owned()],
        folder.to_owned(),
        false,
        Cut::from([(source.to_owned(), stamp(source))]),
        stamp(folder)
    ));
}

fn set(prefs: Preferences) {
    config::save(prefs::KEY, &prefs).unwrap();
    until(|| queue().prefs.get() == prefs);
}

fn review_buttons(review: &gtk::Dialog) {
    let cancel = review.widget_for_response(Response::Cancel).unwrap();
    let resume = review.widget_for_response(Response::Accept).unwrap();
    assert!(cancel.is_focus());
    let body = review.child().unwrap();
    for button in [&cancel, &resume] {
        let (x, y) = button.translate_coordinates(&body, 0, 0).unwrap();
        assert!(
            (44..=88).contains(&button.allocated_height()),
            "unexpected footer height {}",
            button.allocated_height()
        );
        assert!(x >= 0 && x + button.allocated_width() <= body.allocated_width());
        assert!(y >= 100 && y + button.allocated_height() <= body.allocated_height());
    }
}

fn compact_review(dashboard: &gtk::Window) -> gtk::Window {
    dashboard.close();
    until(|| !dashboard.is_mapped());
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    manager::open(None, false, (384, 490));
    let compact = window("lumen-transfer-manager");
    until(|| !widgets(&compact, "lumen-recovery-review").is_empty());
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(b"#lumen-transfer-review label {font-size:28px;}")
        .unwrap();
    let screen = gdk::Screen::default().unwrap();
    for large in [false, true] {
        if large {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_USER,
            );
        }
        click(&compact, "lumen-recovery-review", 0);
        let review = window("lumen-transfer-review")
            .downcast::<gtk::Dialog>()
            .unwrap();
        ui::capture_widget(
            &review,
            if large {
                "transfers-review-es-200"
            } else {
                "transfers-review-es"
            },
        );
        review_buttons(&review);
        let resume = review
            .widget_for_response(Response::Accept)
            .and_downcast::<gtk::Button>()
            .unwrap();
        assert_eq!(resume.label().as_deref(), Some("Reanudar copia"));
        assert!(review.preferred_width().0 <= 396);
        assert!(review.child().unwrap().allocated_width() <= 396);
        let forget = control::<gtk::Button>(&review, "lumen-recovery-forget");
        forget.grab_focus();
        settle();
        assert!(forget.is_focus());
        review.response(Response::Cancel);
        until(|| !review.is_mapped());
    }
    compact.close();
    until(|| !compact.is_mapped());
    gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
    config::save("language", &serde_json::json!({"language":"english"})).unwrap();
    crate::locale::initialize();
    present(None, false);
    let restored = window("lumen-transfer-manager");
    until(|| !widgets(&restored, "lumen-recovery-review").is_empty());
    restored
}

#[test]
#[ignore = "requires disposable Wayland seat and files"]
fn managed_transfers() {
    assert_eq!(std::env::var("ASTER_PRIVATE_TRAY_TEST").as_deref(), Ok("1"));
    assert_eq!(std::env::var("GDK_BACKEND").as_deref(), Ok("wayland"));
    let root = fixture::init();
    let input = root.path().join("source");
    let folder = root.path().join("destination");
    fs::create_dir(&input).unwrap();
    fs::create_dir(&folder).unwrap();
    let files =
        ["Morning film.mov", "Presentation.pdf", "Second take.wav"].map(|name| input.join(name));
    for (index, path) in files.iter().enumerate() {
        fs::write(path, vec![36 + index as u8; 6 * flow::MIB as usize]).unwrap();
    }
    let single = Preferences {
        concurrency: 1,
        limit_mib: 1,
        verify: true,
        notify: false,
        ..Default::default()
    };
    set(single);
    let a = fixture::open(&input);
    let b = fixture::open(&folder);
    assert!(a.key(key::j, M::CONTROL_MASK));
    let dashboard = window("lumen-transfer-manager");
    ui::capture_widget(&dashboard, "transfers-empty");
    present(None, true);
    assert_eq!(window("lumen-transfer-manager"), dashboard);
    assert!(control::<gtk::ToggleButton>(&dashboard, "lumen-transfers-browser").is_active());
    present(None, false);
    assert!(control::<gtk::ToggleButton>(&dashboard, "lumen-transfers-files").is_active());
    copy(&a, &files[0], &folder);
    let queue = queue();
    until(|| queue.jobs.borrow().len() == 1);
    copy(&a, &files[1], &folder);
    until(|| queue.jobs.borrow().len() == 2);
    copy(&b, &files[2], &folder);
    until(|| queue.jobs.borrow().len() == 3);
    let first = queue.jobs.borrow()[0].clone();
    until(|| first.bytes.load(Relaxed) > flow::MIB + 128 * 1024);
    assert_eq!(summary(&queue.jobs.borrow()).0, 1);
    assert_eq!(summary(&queue.jobs.borrow()).1, 2);
    assert_eq!(summary(&queue.jobs.borrow()).5, 18 * flow::MIB);
    assert!(!folder.join("Morning film.mov").exists());
    settle();
    ui::capture_widget(&dashboard, "transfers-queue");
    let progress = control::<gtk::ProgressBar>(&dashboard, "lumen-transfer-progress");
    let before = progress.fraction();
    assert!(before > 0.);
    present(None, true);
    let transferred = first.bytes.load(Relaxed);
    until(|| first.bytes.load(Relaxed) >= transferred + 512 * 1024);
    assert_eq!(
        progress.fraction(),
        before,
        "hidden Files tab was repainted"
    );
    present(None, false);
    until(|| progress.fraction() > before);
    click(&dashboard, "lumen-transfer-up", 2);
    assert_eq!(queue.jobs.borrow()[1].request.source, files[2]);
    let reordered = widgets(&dashboard, "lumen-transfer-pause")[1].clone();
    assert!(reordered.is_focus());
    assert!(reordered
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Second take.wav"));
    assert!(widgets(&dashboard, "lumen-transfer-locations")[1]
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Second take.wav"));
    click(&dashboard, "lumen-transfer-pause", 0);
    until(|| queue.jobs.borrow()[1].bytes.load(Relaxed) > 0);
    let paused = first.bytes.load(Relaxed);
    settle();
    assert_eq!(first.bytes.load(Relaxed), paused);
    assert_eq!(summary(&queue.jobs.borrow()).2, 1);
    set(Preferences {
        concurrency: 2,
        ..single
    });
    until(|| queue.jobs.borrow()[2].bytes.load(Relaxed) > 0);
    assert_eq!(summary(&queue.jobs.borrow()).0, 2);
    assert!(control::<gtk::Button>(&dashboard, "lumen-transfer-pause").is_focus());
    click(&dashboard, "lumen-transfer-cancel", 2);
    until(|| queue.jobs.borrow().len() == 2);
    assert!(widgets(&dashboard, "lumen-transfer-pause")[1].is_focus());
    assert!(a.operations.busy());
    assert!(!folder.join("Presentation.pdf").exists());
    dashboard.close();
    until(|| !dashboard.is_mapped());
    assert!(a.operations.busy() && b.operations.busy());
    assert!(b.key(key::j, M::CONTROL_MASK));
    let dashboard = window("lumen-transfer-manager");
    click(&dashboard, "lumen-transfer-pause", 0);
    let unrestricted = Preferences {
        limit_mib: 0,
        ..single
    };
    set(unrestricted);
    until(|| !a.operations.busy() && !b.operations.busy());
    assert_eq!(summary(&queue.jobs.borrow()), (0, 0, 0, 0, 0, 0));
    for index in [0, 2] {
        assert_eq!(
            fs::read(&files[index]).unwrap(),
            fs::read(folder.join(files[index].file_name().unwrap())).unwrap()
        );
    }
    assert_eq!(history::read().unwrap().len(), 3);
    let history_path = config::directory().join("lumen-transfer-history.json");
    assert_eq!(fs::metadata(&history_path).unwrap().mode() & 0o077, 0);
    assert!(!fs::read_to_string(&history_path)
        .unwrap()
        .contains("/case/"));
    settle();
    click(&dashboard, "lumen-transfer-clear", 0);
    assert!(history::read().unwrap().is_empty());

    // An interrupted transfer remains inert until explicit review. Resume
    // the byte prefix, always as a copy and never by retiring the source.
    set(single);
    copy(&a, &files[1], &folder);
    until(|| {
        queue
            .jobs
            .borrow()
            .first()
            .is_some_and(|job| job.bytes.load(Relaxed) >= 256 * 1024)
    });
    a.operations.device_gone(&folder);
    until(|| !a.operations.busy());
    assert_eq!(Record::scan().unwrap().records.len(), 1);
    assert!(!folder.join("Presentation.pdf").exists());
    until(|| !widgets(&dashboard, "lumen-recovery-review").is_empty());
    settle();
    ui::capture_widget(&dashboard, "transfers-recovery");
    click(&dashboard, "lumen-recovery-review", 0);
    let review = window("lumen-transfer-review")
        .downcast::<gtk::Dialog>()
        .unwrap();
    ui::capture_widget(&review, "transfers-review");
    review_buttons(&review);
    review.response(Response::Cancel);
    until(|| !review.is_mapped());
    let dashboard = compact_review(&dashboard);
    assert!(queue.jobs.borrow().is_empty());
    set(unrestricted);
    // Another occupant must survive a failed recovery. The specific failure
    // must disappear when the user corrects it and retries the same job.
    let occupied = folder.join("Presentation.pdf");
    fs::write(&occupied, b"existing").unwrap();
    click(&dashboard, "lumen-recovery-review", 0);
    window("lumen-transfer-review")
        .downcast::<gtk::Dialog>()
        .unwrap()
        .response(Response::Accept);
    let warning = control::<gtk::Label>(&dashboard, "lumen-transfer-message");
    until(|| warning.is_mapped() && !widgets(&dashboard, "lumen-recovery-review").is_empty());
    assert!(warning.text().contains("occupied"));
    assert_eq!(fs::read(&occupied).unwrap(), b"existing");
    fs::remove_file(&occupied).unwrap();
    click(&dashboard, "lumen-recovery-review", 0);
    let review = window("lumen-transfer-review")
        .downcast::<gtk::Dialog>()
        .unwrap();
    review.response(Response::Accept);
    settle();
    until(|| folder.join("Presentation.pdf").is_file() && queue.jobs.borrow().is_empty());
    assert!(!warning.is_mapped());
    assert_eq!(
        fs::read(&files[1]).unwrap(),
        fs::read(folder.join("Presentation.pdf")).unwrap()
    );
    assert!(Record::scan().unwrap().records.is_empty());

    // Conflict comparisons leave both names intact. Renaming and replacing
    // each require their own precise decision, with Cancel the safe default.
    let note = input.join("Notes.txt");
    fs::write(&note, b"report").unwrap();
    let dest = folder.join("Notes.txt");
    fs::write(&dest, b"report").unwrap();
    copy(&a, &note, &folder);
    let conflict = fixture::dialog(&a, "lumen-conflict");
    assert_eq!(summary(&queue.jobs.borrow()).3, 1);
    click(&conflict, "lumen-conflict-compare", 0);
    let result = control::<gtk::Label>(&conflict, "lumen-conflict-comparison");
    until(|| result.text() == tr("Contents match."));
    settle();
    ui::capture_widget(&conflict, "transfers-conflict");
    click(&conflict, "lumen-conflict-rename", 0);
    let rename = fixture::dialog(&a, "lumen-incoming-name");
    let entry = control::<gtk::Entry>(&rename, "lumen-incoming-name-field");
    entry.set_text("../unsafe");
    assert!(!rename
        .widget_for_response(Response::Accept)
        .unwrap()
        .is_sensitive());
    entry.set_text("Report.txt");
    entry.emit_activate();
    until(|| !a.operations.busy());
    assert_eq!(fs::read(folder.join("Report.txt")).unwrap(), b"report");
    fs::write(&note, b"incoming").unwrap();
    copy(&a, &note, &folder);
    let conflict = fixture::dialog(&a, "lumen-conflict");
    click(&conflict, "lumen-conflict-replace", 0);
    settle();
    assert!(
        !conflict.is_mapped(),
        "the old prompt must disappear before the next one"
    );
    let replace = fixture::dialog(&a, "lumen-replace");
    assert!(replace
        .widget_for_response(Response::Cancel)
        .unwrap()
        .is_focus());
    replace.response(Response::Accept);
    until(|| !a.operations.busy());
    assert_eq!(fs::read(&dest).unwrap(), b"incoming");
    assert_eq!(
        fs::read(folder.join("Notes.txt.previous")).unwrap(),
        b"report"
    );
    // Two simultaneous conflicts must never share a prompt or the scope of
    // an approval. A stale preflight failure must outlive its sibling's success.
    copy(&a, &note, &folder);
    let conflict = fixture::dialog(&a, "lumen-conflict");
    copy(&a, &files[0], &folder);
    until(|| summary(&queue.jobs.borrow()).3 == 2);
    settle();
    assert!(queue.jobs.borrow()[0].prompt().is_some());
    assert!(queue.jobs.borrow()[1].prompt().is_none());
    assert!(!widgets(&dashboard, "lumen-transfer-pause")[1].is_sensitive());
    conflict.response(Response::Reject);
    until(|| queue.jobs.borrow().len() == 1 && queue.jobs.borrow()[0].prompt().is_some());
    let second = fixture::dialog(&a, "lumen-conflict");
    assert_ne!(second, conflict);
    let stamp = |path: &Path| Stamp::new(&fs::symlink_metadata(path).unwrap());
    let stale = stamp(&note);
    fs::rename(&note, input.join("Previous.txt")).unwrap();
    fs::write(&note, b"replacement").unwrap();
    assert!(a.operations.transfer_checked(
        vec![note.clone()],
        folder.clone(),
        false,
        Cut::from([(note.clone(), stale)]),
        stamp(&folder)
    ));
    until(|| {
        a.operations
            .reports
            .borrow()
            .iter()
            .any(|line| line.contains("changed"))
    });
    second.response(Response::Accept);
    until(|| !a.operations.busy());
    assert!(a.operations.details.borrow().contains("changed"));
    assert!(a.operations.details.borrow().contains("Copied"));
    assert_eq!(fs::read(&note).unwrap(), b"replacement");
    dashboard.close();
    until(|| !dashboard.is_mapped());

    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    settings.style_context().add_class("aster-settings");
    let page = panel();
    settings.add(&ui::scroll(&page));
    settings.set_default_size(420, 484);
    settings.show_all();
    until(|| settings.is_mapped());
    settle();
    let search = page.action_group("settings-search").unwrap();
    search.activate_action("reveal", Some(&"Límite de velocidad".to_variant()));
    let limit = control::<gtk::SpinButton>(&settings, "settings-transfers-limit");
    assert!(limit.is_focus());
    limit.set_value(2.);
    until(|| queue.prefs.get().limit_mib == 2);
    let keep = control::<gtk::CheckButton>(&settings, "settings-transfers-history");
    keep.set_active(false);
    until(|| !queue.prefs.get().history);
    assert!(history::read().unwrap().is_empty());
    settle();
    ui::capture_widget(&settings, "transfers-settings-es");
    settings.close();
    manager::open(None, false, (384, 490));
    let dashboard = window("lumen-transfer-manager");
    assert!(dashboard.preferred_width().0 <= 396);
    assert!(dashboard.child().unwrap().allocated_width() <= 396);
    ui::capture_widget(&dashboard, "transfers-compact-es");
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(b"#lumen-transfer-manager .transfers label {font-size:28px;}")
        .unwrap();
    let screen = gdk::Screen::default().unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_USER,
    );
    settle();
    ui::capture_widget(&dashboard, "transfers-compact-es-200");
    let setting = control::<gtk::Button>(&dashboard, "lumen-transfers-settings");
    let body = dashboard.child().unwrap();
    let (x, _) = setting.translate_coordinates(&body, 0, 0).unwrap();
    assert!(
        x >= 0 && x + setting.allocated_width() <= body.allocated_width(),
        "settings at x={x}, width={}, body={}",
        setting.allocated_width(),
        body.allocated_width()
    );
    assert!(dashboard.preferred_width().0 <= 396);
    // A full destination must be clear even on the first attempt with
    // history disabled. Simulate the worker result without filling a disk.
    let submit = || {
        queue
            .add(
                Request {
                    action: Action::Copy,
                    source: files[0].clone(),
                    target: folder.join("next"),
                    count: 1,
                    total: None,
                    recovery: None,
                },
                Weak::new(),
                gio::Cancellable::new(),
                Default::default(),
            )
            .unwrap()
    };
    let full = submit();
    let concurrent = submit();
    let space = control::<gtk::Label>(&dashboard, "lumen-transfer-space");
    let scroll = space
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
        .unwrap()
        .vadjustment();
    setting.grab_focus();
    settle();
    scroll.set_value(scroll.upper());
    assert!(scroll.value() > 0.);
    full.flow.destination_full.store(true, Relaxed);
    queue.finish(&full, Outcome::Failed);
    queue.finish(&concurrent, Outcome::Completed);
    settle();
    assert!(setting.is_focus() && scroll.value() == 0.);
    assert!(space.is_mapped() && space.text().contains("Libera espacio"));
    assert_eq!(space.accessible().unwrap().role(), gtk::atk::Role::Alert);
    assert!(dashboard.preferred_width().0 <= 396);
    assert!(history::read().unwrap().is_empty());
    let retry = submit();
    assert!(!space.is_mapped());
    queue.finish(&retry, Outcome::Cancelled);
    present(None, true);
    settle();
    let allow = control::<gtk::CheckButton>(&dashboard, "settings-downloads-enable");
    assert!(!allow.is_active());
    allow.grab_focus();
    settle();
    assert!(allow.is_focus() && allow.allocated_height() >= 44);
    ui::capture_widget(&dashboard, "downloads-setup-es-200");
    assert!(
        dashboard.preferred_width().0 <= 396,
        "Browser setup minimum width {}",
        dashboard.preferred_width().0
    );
    gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
    dashboard.close();
    until(|| !dashboard.is_mapped() && !queue.ticking.get());
    for browser in [a, b] {
        browser.window.upgrade().unwrap().close();
    }
}
