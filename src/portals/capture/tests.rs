//! These integration checks exercise actual GTK windows on a fixed, offline
//! Wayland test seat. They must never read the installed desktop.
use super::*;
use std::fs;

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

fn until(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "Timed out waiting for {what}"
        );
        pump(30);
    }
    pump(125);
}

fn init(spanish: bool) -> Rc<Hub> {
    assert!(frames::test_guest());
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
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
    // Test-only controller. The real shell in this preview is still barred.
    assert!(super::super::open_capture(Mode::Photo, |_| panic!("preview")).is_err());
    Hub::new(Some("private test seat".into()))
}

fn find(widget: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let current = widget.as_ref();
    if current.widget_name() == name {
        return Some(current.clone());
    }
    current
        .downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|child| find(&child, name))
}

fn button(widget: &impl IsA<gtk::Widget>, name: &str) -> gtk::Button {
    find(widget, name)
        .unwrap_or_else(|| panic!("No button {name}"))
        .downcast()
        .unwrap()
}

fn combo(widget: &impl IsA<gtk::Widget>, name: &str) -> gtk::ComboBoxText {
    find(widget, name).unwrap().downcast().unwrap()
}

fn video_controls(window: &gtk::Window, visible: bool) {
    for (id, label) in [
        ("capture-quality", "Recording Quality"),
        ("capture-scale", "Recording Scale"),
        ("capture-fps", "Recording Frame Rate"),
    ] {
        let control = combo(window, id);
        assert_eq!(control.is_mapped(), visible, "{id}");
        assert_eq!(
            control.accessible().unwrap().name().as_deref(),
            Some(tr(label))
        );
        if visible {
            let (x, y) = control.translate_coordinates(window, 0, 0).unwrap();
            assert!(x >= 0 && x + control.allocated_width() <= window.allocated_width());
            assert!(y >= 0 && y + control.allocated_height() <= window.allocated_height());
        }
    }
    let start = button(window, "capture-start");
    let y = start.translate_coordinates(window, 0, 0).unwrap().1;
    assert!(y + start.allocated_height() + 20 <= window.allocated_height());
}

fn launch(hub: &Rc<Hub>, mode: Mode) -> Rc<Tool> {
    open(hub, mode, Box::new(|m| eprintln!("Capture result {m}"))).unwrap();
    let tool = hub.tool.borrow().as_ref().unwrap().clone();
    until("capture source list", || !tool.chooser.loading.get());
    assert!(button(&tool.chooser.window, "capture-start").is_sensitive());
    tool
}

fn child(tool: &Tool, name: &str) -> gtk::Window {
    until(name, || {
        tool.child
            .borrow()
            .as_ref()
            .is_some_and(|w| w.is_mapped() && w.widget_name() == name)
    });
    tool.child.borrow().as_ref().unwrap().clone()
}

fn pulse(c: u8) {
    let fifo = std::env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(fifo, "/case/fixture/runtime/shift");
    fs::write(fifo, [c]).unwrap();
    pump(95);
}

fn point(x: i32, y: i32) {
    fs::write(
        "/case/fixture/runtime/aster-window-point",
        format!("{x} {y}"),
    )
    .unwrap();
    pulse(b':');
}

#[test]
#[ignore = "requires the private Wayland seat with full output capture"]
fn capture_flow() {
    let hub = init(false);
    let stop = indicator(&hub);
    let target = gtk::Window::new(gtk::WindowType::Toplevel);
    target.set_title("Studio test image");
    target.set_default_size(450, 350);
    target.add(&stop);
    target.show_all();
    pump(210);
    assert!(!stop.get_visible());
    let tool = launch(&hub, Mode::Photo);
    let window = &tool.chooser.window;
    video_controls(window, false);
    ui::capture_widget(window, "capture-photo");
    let pointer = find(window, "capture-pointer")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(!pointer.is_active());
    button(window, "capture-movie").clicked();
    pump(270);
    video_controls(window, true);
    assert!(pointer.is_active());
    assert_eq!(
        tool.chooser.selection().unwrap().video,
        recording::Options::default()
    );
    ui::capture_widget(window, "capture-video-quality");
    let quality = combo(window, "capture-quality");
    quality.grab_focus();
    pump(100);
    ui::capture_widget(window, "capture-quality-focus");
    pulse(b'd');
    assert_eq!(quality.active_text().as_deref(), Some("High detail"));
    for name in ["capture-scale", "capture-fps"] {
        assert!(window.child_focus(gtk::DirectionType::TabForward));
        let control = combo(window, name);
        assert!(
            control.is_focus()
                || window
                    .focused_widget()
                    .is_some_and(|f| f.is_ancestor(&control))
        );
        pulse(b'd');
    }
    let chosen = recording::Options {
        quality: recording::Quality::HighDetail,
        scale: 75,
        fps: 60,
    };
    assert_eq!(tool.chooser.selection().unwrap().video, chosen);
    let help = find(window, "capture-help")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(help.text().starts_with("1200 × 750"));
    button(window, "capture-picture").clicked();
    pump(90);
    video_controls(window, false);
    button(window, "capture-movie").clicked();
    button(window, "capture-window").clicked();
    pump(150);
    assert!(button(window, "capture-start").is_sensitive());
    assert_eq!(tool.chooser.selection().unwrap().video, chosen);
    assert!(!help.text().contains('×'));
    ui::capture_widget(window, "capture-movie");
    button(window, "capture-photo").clicked();
    button(window, "capture-region").clicked();
    assert!(!pointer.is_active());
    let folder = destination(false);
    assert!(!folder.exists());
    button(window, "capture-start").clicked();
    let area = child(&tool, "capture-area");
    until("fullscreen", || {
        area.allocated_width() == 1600 && area.allocated_height() == 1000
    });
    point(979, 729);
    pulse(b'b');
    point(780, 439);
    point(350, 230);
    pulse(b'u');
    let accept = button(&area, "capture-use-area");
    assert!(accept.is_mapped());
    ui::capture_widget(&area, "capture-selected");
    accept.clicked();
    let preview = child(&tool, "lumen-detail");
    let dimensions = find(&preview, "lumen-detail-size")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    eprintln!("Selected area {}", dimensions.text());
    assert!(dimensions.text().starts_with("629 × 499"));
    assert!(!folder.exists());
    button(&preview, "lumen-image-right").clicked();
    pump(120);
    ui::capture_widget(&preview, "capture-review");
    // Simulate logind's stop action during a dirty review.
    hub.stop();
    until("review dropped on lock", || {
        gtk::Window::list_toplevels()
            .iter()
            .all(|w| w.widget_name() != "lumen-detail")
    });
    assert!(!folder.exists());
    assert!(hub.tool.borrow().is_none());
    let movie = launch(&hub, Mode::Video);
    // A one-off quality choice survives a mode change, but never silently
    // rewrites the defaults for the next invocation.
    assert_eq!(
        movie.chooser.selection().unwrap().video,
        recording::Options::default()
    );
    combo(&movie.chooser.window, "capture-scale").set_active(Some(2));
    combo(&movie.chooser.window, "capture-quality").set_active(Some(0));
    combo(&movie.chooser.window, "capture-fps").set_active(Some(3));
    button(&movie.chooser.window, "capture-start").clicked();
    until("live recording", || movie.phase.get() == Phase::Record);
    assert!(stop.is_mapped());
    pump(950);
    // Print maps to open again, and must save exactly one recording.
    open(
        &hub,
        Mode::Photo,
        Box::new(|_| panic!("second invocation started capture")),
    )
    .unwrap();
    until("video saved", || hub.tool.borrow().is_none());
    assert!(!stop.get_visible());
    let files = fs::read_dir(destination(true))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].extension().unwrap(), "webm");
    assert!(files[0].metadata().unwrap().len() > 100);
    let probe = std::process::Command::new("/usr/bin/ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height,codec_name",
            "-of",
            "json",
        ])
        .arg(&files[0])
        .output()
        .unwrap();
    assert!(probe.status.success());
    let data: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    assert_eq!(
        data["streams"],
        serde_json::json!([{"width":800,"height":500,"codec_name":"vp8"}])
    );
    // The area picker still selects real screen pixels. Escape lets the
    // user adjust the recording options without saving another clip.
    let region = launch(&hub, Mode::Video);
    let window = &region.chooser.window;
    combo(window, "capture-scale").set_active(Some(1));
    button(window, "capture-region").clicked();
    button(window, "capture-start").clicked();
    let picker = child(&region, "capture-area");
    until("area picker ready", || {
        picker.allocated_width() == 1600 && picker.is_active()
    });
    point(100, 100);
    pulse(b'b');
    point(729, 599);
    pulse(b'u');
    let dimensions = find(&picker, "capture-area-size")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(dimensions.text(), "629 × 499 → 472 × 374 px");
    ui::capture_widget(&picker, "capture-scaled-region");
    pulse(b'e');
    until("back to video", || {
        window.is_mapped() && region.phase.get() == Phase::Choose
    });
    assert_eq!(region.chooser.selection().unwrap().video.scale, 75);
    hub.stop();
    pump(120);
    assert_eq!(fs::read_dir(destination(true)).unwrap().count(), 1);
    let delayed = launch(&hub, Mode::Video);
    let delay = find(&delayed.chooser.window, "capture-delay")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    delay.set_active(Some(1));
    button(&delayed.chooser.window, "capture-start").clicked();
    assert!(stop.is_mapped());
    stop.clicked();
    assert!(hub.tool.borrow().is_none());
    assert!(!stop.get_visible());
    hub.allowed.set(false);
    assert!(open(&hub, Mode::Photo, Box::new(|_| panic!())).is_err());
    target.close();
    pump(150);
}

#[test]
#[ignore = "requires the isolated capture seat"]
fn capture_dialog_compact() {
    let hub = init(true);
    let tool = launch(&hub, Mode::Video);
    let window = &tool.chooser.window;
    video_controls(window, true);
    ui::capture_widget(window, "capture-screen-large-text");
    button(window, "capture-region").clicked();
    pump(200);
    video_controls(window, true);
    ui::capture_widget(window, "capture-large-text");
    assert!(window.allocated_width() <= 650 && window.allocated_height() <= 495);
    hub.stop();
    pump(150);
    let options = preferences::settings(None);
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    host.set_default_size(448, 560);
    let scroll = ui::scroller();
    scroll.add(&options);
    host.add(&scroll);
    host.show_all();
    pump(100);
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    let rate = combo(&host, "capture-fps");
    rate.set_active(Some(0));
    combo(&host, "capture-scale").set_active(Some(1));
    combo(&host, "capture-quality").set_active(Some(2));
    let mouse = find(&host, "capture-screenshot-pointer")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    mouse.set_active(true);
    let prefs = preferences::Preferences::load();
    assert_eq!(
        prefs.video,
        recording::Options {
            fps: 15,
            scale: 75,
            quality: recording::Quality::HighDetail
        }
    );
    assert!(prefs.snapshot_cursor);
    // Force a write failure in the isolated fixture and verify every
    // video choice rolls back to the last successfully saved value.
    let file = crate::config::directory().join("capture.json");
    let saved_file = file.with_extension("saved");
    fs::rename(&file, &saved_file).unwrap();
    fs::create_dir(&file).unwrap();
    for (id, expected) in [
        ("capture-quality", 2),
        ("capture-scale", 1),
        ("capture-fps", 0),
    ] {
        let field = combo(&host, id);
        field.set_active(Some(3 - expected));
        assert_eq!(field.active(), Some(expected));
    }
    fs::remove_dir(&file).unwrap();
    fs::rename(&saved_file, &file).unwrap();
    mouse.set_active(false);
    mouse.set_active(true);
    assert_eq!(preferences::Preferences::load(), prefs);
    host.check_resize();
    pump(150);
    ui::capture_widget(&host, "capture-prefs");
    host.close();
    pump(100);
    let reopened = launch(&hub, Mode::Photo);
    let window = &reopened.chooser.window;
    button(window, "capture-movie").clicked();
    pump(160);
    video_controls(window, true);
    assert_eq!(reopened.chooser.selection().unwrap().video, prefs.video);
    combo(window, "capture-quality").set_active(Some(0));
    combo(window, "capture-scale").set_active(Some(2));
    combo(window, "capture-fps").set_active(Some(3));
    assert_eq!(preferences::Preferences::load(), prefs);
    pump(180);
    video_controls(window, true);
    ui::capture_widget(window, "capture-video-override");
    hub.stop();
    pump(100);
}

#[test]
#[ignore = "requires the isolated Aster capture seat and synthetic pointer"]
fn capture_picture_in_picture() {
    let hub = init(false);
    let bg = gtk::Window::new(gtk::WindowType::Toplevel);
    let _layers = crate::nested::Layers::new(&bg).unwrap();
    let source = gtk::Window::new(gtk::WindowType::Toplevel);
    source.set_title("Aster live source");
    source.set_default_size(600, 400);
    let stage = gtk::DrawingArea::new();
    let swap = Rc::new(Cell::new(false));
    stage.connect_draw(glib::clone!(@strong swap => move |_,cr|{
        let p=f64::from(u8::from(swap.get()));
        cr.set_source_rgb(p,0.,1.-p);
        cr.paint().unwrap();
        glib::Propagation::Stop
    }));
    source.add(&stage);
    source.show_all();
    pump(340);
    let picture = launch(&hub, Mode::Picture);
    let chooser = &picture.chooser.window;
    assert!(!button(chooser, "capture-display").is_sensitive());
    assert!(!find(chooser, "capture-pointer").unwrap().is_mapped());
    button(chooser, "capture-window").clicked();
    pump(120);
    ui::capture_widget(chooser, "capture-picture-chooser");
    let trigger = button(chooser, "capture-start");
    let (_, top) = trigger.translate_coordinates(chooser, 0, 0).unwrap();
    assert!(top + trigger.allocated_height() + 22 <= chooser.allocated_height());
    button(chooser, "capture-start").clicked();
    let color = || {
        picture
            .picture
            .borrow()
            .as_ref()
            .and_then(|view| view.center())
    };
    until("blue live view", || color() == Some([0, 0, 255]));
    let screen = picture.picture.borrow().as_ref().unwrap().window.clone();
    let rect = || picture.picture.borrow().as_ref().unwrap().rect();
    let initial = rect();
    until("initial keyboard focus", || screen.is_active());
    pulse(b'-');
    assert!(
        rect().0 < initial.0,
        "move the new view without a pointer click"
    );
    assert_eq!(
        (screen.allocated_width(), screen.allocated_height()),
        (initial.2, initial.3)
    );
    button(&screen, "picture-pause").clicked();
    swap.set(true);
    stage.queue_draw();
    pump(350);
    assert_eq!(color(), Some([0, 0, 255]));
    button(&screen, "picture-pause").clicked();
    until("red live view", || color() == Some([255, 0, 0]));
    button(&screen, "picture-larger").clicked();
    pump(250);
    assert!(rect().2 > initial.2);
    assert_eq!(
        (screen.allocated_width(), screen.allocated_height()),
        (rect().2, rect().3)
    );
    ui::capture_widget(&screen, "capture-live-view");
    button(&screen, "picture-smaller").clicked();
    pump(180);
    let (x, y, w, h) = rect();
    assert_eq!(w, initial.2);
    assert_eq!(
        (screen.allocated_width(), screen.allocated_height()),
        (w, h)
    );
    point(x + w / 2, y + h / 2);
    pulse(b'b');
    point(x + w / 2 - 90, y + h / 2 - 65);
    pulse(b'u');
    pump(130);
    assert!(
        rect().0 < x && rect().1 < y,
        "before {x} {y}, after {:?}",
        rect()
    );
    let moved = rect();
    pulse(b'-');
    assert!(rect().0 < moved.0);
    button(&screen, "picture-close").clicked();
    until("stopped mirror", || {
        hub.tool.borrow().is_none() && !screen.is_mapped()
    });
    assert!(picture.picture.borrow().is_none());

    let area = launch(&hub, Mode::Photo);
    button(&area.chooser.window, "capture-picture").clicked();
    button(&area.chooser.window, "capture-start").clicked();
    let select = child(&area, "capture-area");
    until("area picker", || {
        select.allocated_width() == 1600 && select.allocated_height() == 1000
    });
    point(70, 90);
    pulse(b'b');
    point(1080, 880);
    pulse(b'u');
    button(&select, "capture-use-area").clicked();
    until("live area", || {
        area.picture
            .borrow()
            .as_ref()
            .and_then(|view| view.center())
            .is_some()
    });
    let window = area.picture.borrow().as_ref().unwrap().window.clone();
    let (x, y, w, h) = area.picture.borrow().as_ref().unwrap().rect();
    assert!(x > 1080 || x + w < 70 || y > 880 || y + h < 90);
    pump(360);
    assert_eq!(
        (window.allocated_width(), window.allocated_height()),
        (w, h)
    );
    let paints = Rc::new(Cell::new(0));
    find(&window, "picture-canvas").unwrap().connect_draw(
        glib::clone!(@strong paints => move |_,_|{
            paints.set(paints.get()+1);
            glib::Propagation::Proceed
        }),
    );
    for _ in 0..4 {
        // Damage the source without changing its pixels.
        stage.queue_draw();
        pump(135);
    }
    assert_eq!(
        paints.get(),
        0,
        "the mirrored area should settle when static"
    );
    hub.stop();
    pump(130);
    assert!(hub.tool.borrow().is_none() && area.picture.borrow().is_none() && !window.is_mapped());
    let crop = launch(&hub, Mode::Picture);
    button(&crop.chooser.window, "capture-window").clicked();
    button(&crop.chooser.window, "capture-picture-crop").clicked();
    button(&crop.chooser.window, "capture-start").clicked();
    let select = child(&crop, "capture-area");
    until("window crop picker", || {
        select.allocated_width() == 1600 && select.allocated_height() == 1000
    });
    point(660, 370);
    pulse(b'b');
    point(930, 615);
    pulse(b'u');
    button(&select, "capture-use-area").clicked();
    let sample = || crop.picture.borrow().as_ref().and_then(|p| p.center());
    until("cropped window", || sample() == Some([255, 0, 0]));
    swap.set(false);
    stage.queue_draw();
    until("live cropped window", || sample() == Some([0, 0, 255]));
    source.close();
    until("source close ends crop", || {
        hub.tool.borrow().is_none() && crop.picture.borrow().is_none()
    });
    assert!(!destination(false).exists() && !destination(true).exists());
    bg.close();
}
