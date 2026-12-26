//! Exercise taskbar pins, context menus and window groups on the private
//! Wayland display. The same strip sits in a regular window under KWin and
//! on a narrow layer surface under COSMIC. Testing both catches popovers
//! that fail when they must extend beyond the panel.
//!
//! Use only the disposable application catalog and virtual input device
//! provided by the Wayland test harness.

mod projects;
use super::*;
use std::{
    env, fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

fn pump(ms: u64) {
    let deadline = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < deadline {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// Only fixed test commands are accepted by the private KWin fixture.
fn pointer(steps: &[u8]) {
    let fifo = env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(fifo, "/case/fixture/runtime/shift");
    let mut seat = fs::OpenOptions::new().write(true).open(fifo).unwrap();
    for step in steps {
        seat.write_all(&[*step]).unwrap();
        pump(110);
    }
}

#[track_caller]
fn until(check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "task update timed out");
        pump(10);
    }
}

fn buttons(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::Button> {
    let mut all = vec![];
    if let Some(button) = widget.as_ref().downcast_ref::<gtk::Button>() {
        all.push(button.clone());
    } else if let Some(parent) = widget.as_ref().downcast_ref::<gtk::Container>() {
        for child in parent.children() {
            all.extend(buttons(&child));
        }
    }
    all
}

fn context(strip: &Tasks, button: &gtk::Button) -> gtk::Popover {
    let mut event = gdk::Event::new(gdk::EventType::ButtonPress);
    event
        .downcast_mut::<gdk::EventButton>()
        .unwrap()
        .as_mut()
        .button = 3;
    assert!(button.emit_by_name::<bool>("button-press-event", &[&event]));
    popup(strip)
}

#[track_caller]
fn popup(strip: &Tasks) -> gtk::Popover {
    pump(180);
    let menu = strip.menu.upgrade().expect("opened task menu");
    assert!(menu.is_mapped());
    let (minimum, _) = menu.preferred_height();
    assert!(
        menu.allocated_height() >= minimum && minimum > 80,
        "popup clipped to {} instead of {minimum}",
        menu.allocated_height()
    );
    menu
}

fn action(menu: &gtk::Popover, name: &str) {
    let button = buttons(menu)
        .into_iter()
        .find(|button| {
            button.accessible().and_then(|a| a.name()).as_deref() == Some(name)
                || button.tooltip_text().as_deref() == Some(name)
        })
        .unwrap_or_else(|| panic!("missing action {name}"));
    button.clicked();
    pump(200);
}

fn fixture(name: &str) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(name);
    window.set_default_size(320, 210);
    window.show_all();
    window
}

#[test]
#[ignore = "private task strip test via scripts/test-wayland [--cosmic] task_strip"]
fn task_strip() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok("/case/fixture/runtime")
    );
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    assert_eq!(
        env::var("XDG_CONFIG_HOME").as_deref(),
        Ok("/case/fixture/config")
    );
    let cosmic = env::var("ASTER_TEST_COMPOSITOR").unwrap() == "cosmic";
    let apps = Path::new("/case/fixture/data/applications");
    fs::create_dir_all(apps).unwrap();
    for (id, name, icon) in [
        ("tests", "Aster files", "folder"),
        ("dev-notes", "Aster notes", "accessories-text-editor"),
        ("dev-web", "Aster browser", "web-browser"),
        ("dev-terms", "Aster terminal", "utilities-terminal"),
    ] {
        fs::write(apps.join(format!("{id}.desktop")), format!(
            "[Desktop Entry]\nType=Application\nName={name}\nIcon={icon}\nPath=/case/fixture/home\nExec=/usr/bin/touch pin-{id}\n"
        )).unwrap();
    }
    gtk::init().unwrap();
    crate::install_styles();
    let launcher = Launcher::new();
    let windows = Windows::new(cosmic);
    assert_eq!(windows.supported(), cosmic);
    let strip = Tasks::new(&launcher, windows.clone());
    let menu_events = Rc::new(Cell::new(0));
    strip.connect_menu_changed(
        clone!(@strong menu_events => move || menu_events.set(menu_events.get()+1)),
    );

    // A real narrow layer surface exercises popup positioning outside the
    // parent toplevel. On KWin the same strip sits inside an ordinary window.
    let background = gtk::Window::new(gtk::WindowType::Toplevel);
    let layers = cosmic.then(|| crate::nested::Layers::new(&background).unwrap());
    let host = layers.as_ref().map_or(&background, |layers| &layers.panel);
    if !cosmic {
        host.fullscreen();
    }
    let bar = ui::hbox(2);
    bar.style_context().add_class("desktop-panel");
    bar.set_valign(gtk::Align::End);
    bar.set_halign(gtk::Align::Start);
    bar.add(&strip.widget());
    host.add(&bar);
    for id in launcher.pins() {
        launcher.set_pin(&id, false);
    }
    assert!(!strip.root.is_visible());
    for id in [
        "tests.desktop",
        "dev-notes.desktop",
        "dev-web.desktop",
        "dev-terms.desktop",
    ] {
        assert!(launcher.set_pin(id, true));
    }
    strip.style(31, false, true, true, 150);
    strip.spacing(4);
    host.show_all();
    // KWin can expose one pre-fullscreen frame. Keep the pointer in the
    // empty center until both the output and the strip have their final size.
    until(|| host.allocated_width() == 1600 && (cosmic || host.allocated_height() == 1000));
    pointer(b"0");
    pump(250);
    assert!(strip.root.is_mapped());
    assert_eq!(buttons(&strip.content).len(), 4);
    assert!(strip.root.allocated_width() <= 150);
    assert!(strip.next.is_mapped() && strip.next.is_sensitive());
    strip.next.clicked();
    assert!(strip.scroll.hadjustment().value() > 0.0);
    strip.back.clicked();
    assert_eq!(strip.scroll.hadjustment().value(), 0.0);

    strip.style(31, false, true, true, 450);
    pump(130);
    // A pin-editor change can occur while the user navigates with Tab.
    // Focus follows the app, even when its old slot goes to another pin.
    buttons(&strip.content)[2].grab_focus();
    assert!(buttons(&strip.content)[2].is_focus());
    assert!(launcher.move_pin("dev-terms.desktop", "dev-notes.desktop"));
    assert!(buttons(&strip.content)[3].is_focus());
    assert!(launcher.move_pin("dev-terms.desktop", "dev-web.desktop"));
    assert!(buttons(&strip.content)[2].is_focus());
    pump(100);
    let first = &buttons(&strip.content)[0];
    let width = first.allocated_width();
    let image = first
        .child()
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap()
        .children()[0]
        .clone()
        .downcast::<gtk::Image>()
        .unwrap();
    assert_eq!(image.pixel_size(), 31);
    pointer(b"J");
    until(|| image.pixel_size() == 41);
    assert_eq!(
        first.allocated_width(),
        width,
        "hover must not move neighbors"
    );
    let marker = Path::new("/case/fixture/home/pin-tests");
    pointer(b"bu");
    until(|| marker.exists());
    fs::remove_file(marker).unwrap();
    pointer(b"bKLu");
    pump(200);
    assert!(!marker.exists(), "dragging must not launch an application");
    assert!(!first.is_mapped());
    first.clicked();
    pump(100);
    assert!(
        !marker.exists(),
        "retired pin must ignore delayed activation"
    );
    assert_eq!(
        Launcher::new().pins()[1],
        "tests.desktop",
        "drag changed saved order"
    );

    pointer(b"J");
    until(|| {
        buttons(&strip.content)[0]
            .state_flags()
            .contains(gtk::StateFlags::PRELIGHT)
    });
    pointer(b"s");
    let menu = popup(&strip);
    assert!(strip.menu_open());
    action(&menu, "Move right");
    assert!(!strip.menu_open());
    action(&menu, "Unpin from taskbar");
    assert_eq!(launcher.pins().len(), 4, "closed menu cannot act twice");
    assert_eq!(menu_events.get(), 2);
    assert_eq!(Launcher::new().pins()[0], "tests.desktop");
    let menu = context(&strip, &buttons(&strip.content)[1]);
    action(&menu, "Unpin from taskbar");
    assert_eq!(buttons(&strip.content).len(), 3);
    strip.style(20, true, true, false, 630);
    pump(100);
    assert!(!strip.next.is_visible());
    assert!(strip.root.allocated_width() <= 630);
    if cosmic {
        let first = fixture("Source editor");
        until(|| windows.list().len() == 1);
        let second = fixture("Terminal session");
        until(|| windows.list().len() == 2 && windows.list()[1].active);
        assert_eq!(
            buttons(&strip.content).len(),
            3,
            "two windows share one pin"
        );
        pump(140);
        pointer(b"Jbu");
        let group = popup(&strip);
        // Focus can change after the menu decides which verb to display.
        // Its Activate command must not turn into a Minimize on delivery.
        windows.activate(windows.list()[0].id);
        until(|| windows.list()[0].active);
        action(&group, "Source editor");
        assert!(windows.list()[0].active && !windows.list()[0].minimized);
        strip.style(20, true, false, false, 630);
        assert_eq!(buttons(&strip.content).len(), 4);
        pump(140);
        // Applications can report a new title or focus between the two
        // pointer events. The task button must remain the same event target.
        let tile = buttons(&strip.content)[0].clone();
        pointer(b"Jb");
        first.set_title("New source");
        until(|| tile.tooltip_text().as_deref() == Some("New source"));
        pointer(b"u");
        until(|| windows.list()[0].minimized);
        pointer(b"Jbu");
        until(|| windows.list()[0].active && !windows.list()[0].minimized);
        assert!(tile.is_mapped());
        let menu = context(&strip, &buttons(&strip.content)[0]);
        action(&menu, "Close window · New source");
        until(|| windows.list().len() == 1);
        assert!(!first.is_mapped());
        second.close();
        until(|| windows.list().is_empty());
    }
    bar.set_valign(gtk::Align::Start);
    bar.style_context().add_class("at-top");
    if let Some(layers) = &layers {
        layers.reserve(true, host.allocated_height());
    }
    pump(180);
    pointer(b"Ms");
    let menu = popup(&strip);
    assert_eq!(menu.position(), gtk::PositionType::Bottom);
    action(&menu, "Unpin from taskbar");
    assert_eq!(buttons(&strip.content).len(), 2);
    for id in launcher.pins() {
        launcher.set_pin(&id, false);
    }
    assert!(!strip.root.is_visible());
    if let Some(layers) = layers {
        layers.shutdown();
    }
    background.close();
}
