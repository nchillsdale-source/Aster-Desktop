//! Exercise taskbar pins, context menus and window groups on the private
//! Wayland display. The same strip sits in a regular window under KWin and
//! on a narrow layer surface under COSMIC. Testing both catches popovers
//! that fail when they must extend beyond the panel.
//!
//! Use only the disposable application catalog and virtual input device
//! provided by the Wayland test harness.

mod launches;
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
    let (_, natural) = menu.preferred_height();
    assert!(
        menu.allocated_height() >= natural && natural > 80,
        "popup clipped to {} instead of {natural}",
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

/// A GtkViewport keeps offscreen tiles mapped. Check their actual position,
/// not just is_mapped(), while feeding deterministic compositor snapshots.
#[test]
#[ignore = "private Wayland fixture via scripts/test-wayland [--nested] task_overflow"]
fn task_overflow() {
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    assert_eq!(
        env::var("XDG_CONFIG_HOME").as_deref(),
        Ok("/case/fixture/config")
    );
    let apps = Path::new("/case/fixture/data/applications");
    fs::create_dir_all(apps).unwrap();
    fs::write(
        apps.join("overflow-editor.desktop"),
        "[Desktop Entry]\nType=Application\nName=Editor\nIcon=text-editor\nExec=/usr/bin/true\n",
    )
    .unwrap();
    gtk::init().unwrap();
    crate::install_styles();
    let launcher = Launcher::new();
    for id in launcher.pins() {
        launcher.set_pin(&id, false);
    }
    assert!(launcher.set_pin("overflow-editor.desktop", true));
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    host.set_default_size(650, 180);
    let bar = ui::hbox(0);
    // Keep the viewport narrow even if the compositor gives this first
    // top-level the full output while negotiating its initial size.
    bar.set_halign(gtk::Align::Start);
    bar.set_valign(gtk::Align::Start);
    bar.style_context().add_class("desktop-panel");
    host.add(&bar);
    let strip = Tasks::new(&launcher, Rc::new(Windows::default()));
    bar.add(&strip.widget());
    let visible = |id| {
        strip.tiles.borrow().iter().any(|tile| {
            let width = tile.cell.allocated_width();
            tile.contains(id)
                && tile.cell.is_mapped()
                && width > 1
                && tile
                    .cell
                    .translate_coordinates(&strip.scroll, 0, 0)
                    .is_some_and(|(x, _)| x >= 0 && x + width <= strip.scroll.allocated_width())
        })
    };
    let window = |id| Window {
        id,
        app_id: format!("unknown-{id}"),
        title: format!("App {id}"),
        active: false,
        minimized: false,
    };

    for labels in [true, false] {
        host.hide();
        if !labels {
            bar.style_context().add_class("dock");
        }
        strip.style(21, labels, true, !labels, 198);
        let mut live: Vec<_> = (1..=8).map(window).collect();
        live[0].app_id = "overflow-editor".into();
        live[7].active = true;
        strip.set_windows(live.clone());
        pump(40);
        host.show_all();
        until(|| host.allocated_width() >= 400 && strip.root.is_mapped());
        pump(200);
        let scroll = strip.scroll.hadjustment();
        assert!(strip.root.allocated_width() <= 198);
        assert!(scroll.upper() > scroll.page_size());
        until(|| visible(8));
        assert!(!visible(1));

        // Scrolling back to older tasks sticks through ordinary title edits.
        strip.shift(-20.);
        until(|| visible(1) && !visible(8));
        assert_eq!(scroll.value(), scroll.lower());
        live[7].title = "Updated".into();
        strip.set_windows(live.clone());
        pump(130);
        assert!(
            visible(1) && !visible(8),
            "title edit moved the strip: labels={labels}, offset={}, page={}, total={}",
            scroll.value(),
            scroll.page_size(),
            scroll.upper()
        );

        // Window creation and activation can arrive in separate messages.
        live.push(window(9));
        strip.set_windows(live.clone());
        until(|| visible(9));
        live.push(Window {
            app_id: live[0].app_id.clone(),
            ..window(10)
        });
        strip.set_windows(live.clone());
        until(|| visible(10));
        assert!(visible(1), "the new editor shares its existing pin");
        live[7].active = false;
        live[8].active = true;
        strip.set_windows(live);
        until(|| visible(9));
        assert!(!visible(1));
        strip.set_windows(Vec::new());
    }

    // Keep Start accessible on a crowded row. Moving it out of the
    // leading slot intentionally makes it part of the scrolling order.
    use crate::launcher::Shortcut;
    let start = gtk::Button::with_label("Aster");
    let search = gtk::Button::with_label("Search");
    start.show();
    search.show();
    strip.style(19, true, true, false, 350);
    strip.tools(
        vec![("start", start.clone()), ("search", search.clone())],
        gtk::Separator::new(gtk::Orientation::Vertical),
    );
    // Simulate a delayed font change after the strip has measured its
    // built-ins. A wide desktop must use the available space, not clip
    // the first running application's title at the old viewport edge.
    strip.style(19, true, true, false, 580);
    let fitted = || strip.scroll.allocated_width() == strip.content.preferred_width().1;
    until(fitted);
    let original = strip.scroll.allocated_width();
    search.set_width_request(search.allocated_width() + 85);
    until(|| fitted() && strip.scroll.allocated_width() > original);
    search.set_width_request(-1);
    until(|| fitted() && strip.scroll.allocated_width() == original);
    strip.style(19, true, true, false, 350);
    strip.set_windows((1..=8).map(window).collect());
    until(|| visible(8));
    let pos = || start.translate_coordinates(&strip.root, 0, 0).unwrap().0;
    let origin = pos();
    assert!(start.is_mapped() && origin >= 0 && start.is_ancestor(&strip.start));
    strip.shift(-20.);
    until(|| !visible(8));
    assert_eq!(pos(), origin);
    // Each right-arrow click must fully reveal the next clipped task.
    let first_hidden = (1..=8).find(|id| !visible(*id)).unwrap();
    strip.next.clicked();
    until(|| visible(first_hidden));
    assert_eq!(pos(), origin);
    let tools = ["start", "search"];
    let first = Shortcut::Tool("start".into());
    let second = Shortcut::Tool("search".into());
    assert!(launcher.move_shortcut(&tools, &first, &second));
    until(|| start.is_ancestor(&strip.scroll));
    assert!(launcher.move_shortcut(&tools, &first, &second));
    until(|| start.is_ancestor(&strip.start));
    assert_eq!(pos(), origin);
    host.close();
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
    strip.bind_panel_context(host);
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
    // KWin delivers two synthetic button transitions to the nested
    // compositor. Distinguish a delayed press from an immediately
    // dismissed popover before checking the menu's final allocation.
    until(|| menu_events.get() > 0);
    assert_eq!(
        menu_events.get(),
        1,
        "the right-click dismissed its own menu"
    );
    let menu = popup(&strip);
    assert!(strip.menu_open());
    let anchor = buttons(&strip.content)[0].clone();
    gio::AppInfoMonitor::get().emit_by_name::<()>("changed", &[]);
    pump(90);
    assert_eq!(buttons(&strip.content)[0], anchor);
    assert!(
        strip.menu_open(),
        "an unchanged catalog closed the pin menu"
    );
    action(&menu, "Move Right");
    assert!(!strip.menu_open());
    action(&menu, "Unpin from Taskbar");
    assert_eq!(launcher.pins().len(), 4, "closed menu cannot act twice");
    assert_eq!(menu_events.get(), 2);
    assert_eq!(Launcher::new().pins()[0], "tests.desktop");
    let menu = context(&strip, &buttons(&strip.content)[1]);
    action(&menu, "Unpin from Taskbar");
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
        action(&group, "Activate Window · Source editor");
        assert!(windows.list()[0].active && !windows.list()[0].minimized);
        // A grouped menu must never offer a stale action after an app
        // closes a member itself. The strip is stable, its buttons are not.
        let third = fixture("Temporary window");
        until(|| windows.list().len() == 3);
        let stale = context(&strip, &buttons(&strip.content)[0]);
        // Unmap the surface directly. A GTK close request within the
        // same fixture process would be blocked by the modal popover.
        third.hide();
        until(|| windows.list().len() == 2);
        until(|| !strip.menu_open());
        assert!(!stale.is_sensitive());
        third.close();
        windows.activate(windows.list()[0].id);
        until(|| windows.list()[0].active);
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
        action(&menu, "Close Window · New source");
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
    action(&menu, "Unpin from Taskbar");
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
