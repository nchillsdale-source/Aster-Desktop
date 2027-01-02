use super::*;
#[test]
fn timeline_is_stable_at_hour_boundary() {
    for (ms, s) in [
        (1, "00:00.001"),
        (59999, "00:59.999"),
        (3600000, "1:00:00.000"),
        (86399999, "23:59:59.999"),
    ] {
        assert_eq!(stamp(ms), s);
        assert_eq!(millis(ms as f64 / 1000.), ms);
    }
}

fn wait(what: &str, ready: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "waiting for {what}"
        );
        pump(15);
    }
    pump(80);
}

fn pump(ms: u64) {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

fn find<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>, name: &str) -> Option<T> {
    let w = widget.as_ref();
    if (name.is_empty() || w.widget_name() == name) && w.is::<T>() {
        return w.clone().downcast().ok();
    }
    w.downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|v| find(&v, name))
}

fn setup(es: bool) -> (gtk::Window, Rc<Editor>, PathBuf) {
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    assert_eq!(glib::home_dir(), std::path::Path::new("/case/fixture/home"));
    gtk::init().unwrap();
    if es {
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
        )
        .unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    let dir = videos().join("Screencasts");
    std::fs::create_dir_all(&dir).unwrap();
    let input = media::tests::fixture(&dir);
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.show_all();
    open_sized(&parent, if es { (400, 420) } else { (730, 660) });
    let editor = ACTIVE.with(|v| v.borrow().upgrade().unwrap());
    let window = editor.window.upgrade().unwrap();
    wait("inline file picker", || {
        ui::picker::actions(&window).is_some()
    });
    let chooser = find::<gtk::FileChooserWidget>(&window, "").unwrap();
    assert!(
        window
            .focused_widget()
            .is_some_and(|w| w.is_ancestor(&chooser) && w.is::<gtk::TreeView>()),
        "the file list should receive keyboard shortcuts immediately"
    );
    let accept = find::<gtk::Button>(&window, "picker-accept").unwrap();
    chooser.set_filename(&input);
    wait("choose synthetic video", || {
        accept.is_sensitive() && chooser.filename().as_ref() == Some(&input)
    });
    accept.clicked();
    wait("preview frame", || editor.controls.has_frame());
    assert_eq!(editor.source.borrow().as_ref().unwrap().path, input);
    assert!(ui::picker::actions(&window).is_none());
    (parent, editor, input)
}

#[test]
#[ignore = "requires a disposable Aster Wayland test seat"]
fn studio_clip_editor() {
    let (parent, editor, input) = setup(false);
    let window = editor.window.upgrade().unwrap();
    let c = &editor.controls;
    let original = std::fs::read(&input).unwrap();
    assert!(c.audio.is_active() && c.audio.is_sensitive());
    open(&parent);
    assert!(ACTIVE.with(|v| Rc::ptr_eq(&v.borrow().upgrade().unwrap(), &editor)));
    c.scale.set_value(1.7);
    c.mark_start.clicked();
    assert_eq!(editor.edit().start, 1700);
    c.end.set_value(1.72);
    assert!(!c.save.is_sensitive());
    c.scale.set_value(2.7);
    c.mark_end.clicked();
    assert!(c.save.is_sensitive());
    wait("blue poster", || c.has_frame());
    ui::capture_widget(&window, "studio-clip-range");
    c.format.set_active(Some(1));
    assert!(!c.audio.is_sensitive());
    c.save.clicked();
    assert!(c.cancel.is_visible());
    wait("GIF saved", || editor.job.borrow().is_none());
    let files = || {
        std::fs::read_dir(videos().join("Clips"))
            .unwrap()
            .map(|d| d.unwrap().path())
            .collect::<Vec<_>>()
    };
    let output = files();
    assert_eq!(output.len(), 1);
    assert_eq!(&std::fs::read(&output[0]).unwrap()[..3], b"GIF");
    ui::capture_widget(&window, "studio-clip-saved");
    c.reset.clicked();
    c.format.set_active(Some(0));
    assert!(c.audio.is_sensitive() && c.audio.is_active());
    c.audio.set_active(false);
    c.save.clicked();
    c.cancel.clicked();
    wait("cancellation", || editor.job.borrow().is_none());
    assert_eq!(files(), output);
    c.save.clicked();
    revoke();
    pump(600);
    assert!(editor.source.borrow().is_none());
    assert!(ACTIVE.with(|v| v.borrow().upgrade().is_none()));
    assert!(!c.has_frame());
    assert_eq!(files(), output);
    assert_eq!(std::fs::read(&input).unwrap(), original);
    parent.close();
    pump(100);
}

#[test]
#[ignore = "requires a disposable Aster Wayland test seat"]
fn studio_clip_compact() {
    let (parent, editor, _input) = setup(true);
    let window = editor.window.upgrade().unwrap();

    pump(180);
    let c = &editor.controls;
    c.start.grab_focus();
    pump(140);
    assert!(window.allocated_width() <= 450);
    assert_eq!(c.save.label().as_deref(), Some("Exportar copia"));
    let scroll = find::<gtk::ScrolledWindow>(&window, "").unwrap();
    let horizontal = scroll.hadjustment();
    assert!(
        horizontal.upper() <= horizontal.page_size() + 1.,
        "{} / {}",
        horizontal.upper(),
        horizontal.page_size()
    );
    ui::capture_widget(&window, "studio-clip-compact");
    c.open.clicked();
    wait("another file picker", || {
        ui::picker::actions(&window).is_some()
    });
    ui::picker::actions(&window)
        .unwrap()
        .activate_action("cancel", None);
    pump(130);
    assert!(editor.source.borrow().is_some());
    // Mirror the chooser teardown. A modal child blocks parent delete events.
    unsafe {
        parent.destroy();
    }
    wait("parent close", || editor.dead.get());
    assert!(editor.source.borrow().is_none());
}
