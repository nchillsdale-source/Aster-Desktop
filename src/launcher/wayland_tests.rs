//! Run with a Wayland display and a session bus. The ignored test owns its
//! private XDG directory and never maps a visible window. See docs/launcher.md.

mod folders;

use super::Launcher;
use gdk::keys::constants as key;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    env, fs,
    os::unix::fs::symlink,
    path::Path,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

const FIXTURE: &str = "ASTER_LAUNCHER_TEST_FIXTURE";

#[test]
#[ignore = "requires a Wayland compositor and a D-Bus session"]
fn launcher_on_wayland() {
    // GTK and GIO cache XDG paths globally. Set them *before* library
    // initialization in a child, avoiding races with unrelated Rust tests.
    if let Some(path) = env::var_os(FIXTURE) {
        exercise(Path::new(&path));
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let data = home.join("data");
    let system = home.join("system");
    let apps = data.join("applications");
    fs::create_dir_all(&apps).unwrap();
    fs::create_dir(&system).unwrap();
    // Allow the host's GTK assets and image decoders, never its applications/.
    for name in [
        "glib-2.0",
        "icons",
        "themes",
        "fonts",
        "mime",
        "glycin-loaders",
    ] {
        let source = Path::new("/usr/share").join(name);
        if source.is_dir() {
            symlink(source, system.join(name)).unwrap();
        }
    }
    for i in 0..24 {
        let tags = folders::tags(i);
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Fixture {i:02}\nPath={}\n\
             Icon=application-x-executable-symbolic\nKeywords=term-{i:02};\n\
             {tags}Exec=/usr/bin/touch launched-{i:02}\n",
            home.display()
        );
        fs::write(apps.join(format!("fixture-{i}.desktop")), entry).unwrap();
    }
    fs::write(
        apps.join("hidden.desktop"),
        "[Desktop Entry]\nType=Application\nName=Hidden\nNoDisplay=true\nExec=/usr/bin/false\n",
    )
    .unwrap();

    let full = concat!(module_path!(), "::launcher_on_wayland");
    let (_, name) = full.split_once("::").unwrap(); // strip the test crate name
    let status = Command::new(env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            name,
            "--nocapture",
            "--test-threads=1",
        ])
        .env(FIXTURE, home)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_DATA_HOME", data)
        .env("XDG_DATA_DIRS", system)
        .env("GDK_BACKEND", "wayland")
        .env("NO_AT_BRIDGE", "1")
        .env_remove("ASTER_TEST_MODE")
        .status()
        .unwrap();
    // Also prove the filter matched a test in the child. Rust's test runner
    // otherwise reports success for zero matches after a module rename.
    assert!(status.success() && home.join("launched-14").is_file());
}

fn exercise(home: &Path) {
    gtk::init().unwrap();
    let styles = gtk::CssProvider::new();
    let css = concat!(
        include_str!("../../assets/base.css"),
        include_str!("../../assets/settings.css"),
        include_str!("../../assets/panel.css"),
        include_str!("../../assets/launcher.css")
    );
    styles.load_from_data(css.as_bytes()).unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &styles,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let launcher = Launcher::new();
    let apps = launcher.catalog.snapshot();
    assert_eq!(apps.len(), 24, "NoDisplay and host apps must be excluded");
    let indexed_app = apps.by_id("fixture-10.desktop").unwrap();
    assert!(std::ptr::eq(
        apps.for_window("FIXTURE-10").unwrap(),
        indexed_app
    ));
    assert!(apps.by_id("fixture-10").is_none());
    assert!(apps.by_id("FIXTURE-10.desktop").is_none());
    assert!(apps.for_window("hidden").is_none());
    // The names starting with "Fixture 1" come before the other matches
    // "Fixture 01" and "Fixture 21". Retain order within each rank even
    // when the caller restricts the list to favorites.
    let matches = super::catalog::search(&apps, "fixture 1", false, |app| {
        app.id != "fixture-12.desktop"
    });
    assert_eq!(
        matches,
        (10..20)
            .filter(|&i| i != 12)
            .chain([1, 21])
            .map(super::catalog::Hit::App)
            .collect::<Vec<_>>()
    );
    for app in apps.iter() {
        assert!(app.id.starts_with("fixture-"));
        assert_eq!(app.info.executable(), Path::new("/usr/bin/touch"));
    }

    assert!(Rc::ptr_eq(&apps, &launcher.catalog.snapshot()));
    gio::AppInfoMonitor::get().emit_by_name::<()>("changed", &[]);
    let updated = launcher.catalog.snapshot();
    assert!(!Rc::ptr_eq(&apps, &updated));
    assert!(!std::ptr::eq(
        updated.for_window("fixture-10").unwrap(),
        indexed_app
    ));

    let closed = Rc::new(Cell::new(0));
    let close = Rc::new(glib::clone!(@strong closed => move || closed.set(closed.get() + 1)));
    let window = gtk::OffscreenWindow::new();
    retired_rows(&launcher, &window);
    let menu = launcher.menu(close.clone());
    show(&window, &menu);
    assert_eq!(count(&menu), 6);
    assert_eq!(selected(&menu), "Fixture 00");
    press(&menu, key::p, true);
    assert!(launcher.pinned("fixture-0.desktop"));
    click(&menu, "Unpin from Taskbar");
    assert!(launcher.pins().is_empty());
    press(&menu, key::p, true);
    press(&menu, key::Down, false);
    assert!(entry(&menu)
        .accessible()
        .and_then(|a| a.description())
        .is_some_and(|text| text.contains("Fixture 01, 2 of 24")));
    press(&menu, key::d, true);
    press(&menu, key::_2, true);
    assert_eq!(count(&menu), 1);
    assert_eq!(selected(&menu), "Fixture 01");
    click(&menu, "Remove from Favorites");
    assert_eq!(count(&menu), 0);
    press(&menu, key::_1, true);
    press(&menu, key::Page_Down, false);
    assert_eq!(selected(&menu), "Fixture 06");
    press(&menu, key::Page_Up, false);
    press(&menu, key::d, true);
    click(&menu, "Favorites");
    assert_eq!(selected(&menu), "Fixture 00");

    let old_entry = entry(&menu).downgrade();
    click(&menu, "Customize Start Menu");
    assert!(
        old_entry.upgrade().is_none(),
        "the old view should be released"
    );
    for option in ["Grid", "Compact", "Mint", "Bottom", "Stay Open", "Done"] {
        click(&menu, option);
    }
    assert_eq!(count(&menu), 20);
    press(&menu, key::Right, false);
    press(&menu, key::Down, false);
    assert_eq!(selected(&menu), "Fixture 06");
    press(&menu, key::p, true);
    assert_eq!(launcher.pins(), ["fixture-0.desktop", "fixture-6.desktop"]);
    assert!(launcher.move_pin("fixture-6.desktop", "fixture-0.desktop"));
    assert!(!launcher.set_pin("invented.desktop", true));
    press(&menu, key::Left, false);
    press(&menu, key::Up, false);
    assert_eq!(selected(&menu), "Fixture 00");
    entry(&menu).emit_activate();
    assert_eq!(closed.get(), 0, "Stay open applies to Start");
    window.remove(&menu);

    // Reopen from disk, rather than reusing the same in-memory settings.
    let launcher = Launcher::new();
    let settings = launcher.settings(close.clone());
    show(&window, &settings);
    click(&settings, "Favorites");
    click(&settings, "Done");
    assert_eq!(
        count(&settings),
        1,
        "Open to Favorites should apply immediately"
    );
    click(&settings, "All Apps");
    assert_eq!(count(&settings), 20);
    click(&settings, "Customize Start Menu");
    click(&settings, "Reset Defaults");
    click(&settings, "Done");
    assert_eq!(count(&settings), 6);
    click(&settings, "Favorites");
    assert_eq!(count(&settings), 1, "Reset must preserve stars");
    assert_eq!(
        Launcher::new().pins(),
        ["fixture-6.desktop", "fixture-0.desktop"]
    );
    window.remove(&settings);

    let quick = launcher.quick(close);
    show(&window, &quick);
    let search = entry(&quick);
    assert_eq!(count(&quick), 5);
    search.set_text("Hidden");
    assert_eq!(count(&quick), 0);
    search.emit_activate();
    assert_eq!(closed.get(), 0);
    search.set_text("term-18");
    assert_eq!(selected(&quick), "Fixture 18");
    search.set_text("fIXtuRE 1");
    assert_eq!(selected(&quick), "Fixture 10");
    search.set_text("fixture 14");
    assert_eq!(count(&quick), 1);
    search.emit_activate();
    assert_eq!(closed.get(), 1);

    let deadline = Instant::now() + Duration::from_secs(3);
    for marker in ["launched-00", "launched-14"] {
        while !home.join(marker).is_file() {
            assert!(
                Instant::now() < deadline,
                "GIO launch timed out for {marker}"
            );
            gtk::main_iteration_do(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    window.remove(&quick);
    settings_navigation(&launcher, &window);
    workspace_round_trip(&launcher);
    folders::check(home);
    stale_menu(home, &launcher, &window);
    window.close();
}

fn stale_menu(home: &Path, launcher: &Launcher, window: &gtk::OffscreenWindow) {
    let closed = Rc::new(Cell::new(0));
    let view = launcher.quick(Rc::new(glib::clone!(@strong closed => move || {
        closed.set(closed.get() + 1);
    })));
    show(window, &view);
    let search = entry(&view);
    let apps = home.join("data/applications");
    search.set_text("fixture 23");
    assert_eq!(selected(&view), "Fixture 23");
    fs::remove_file(apps.join("fixture-23.desktop")).unwrap();
    search.emit_activate();
    assert_eq!(closed.get(), 0, "a removed app must not launch");
    assert!(widgets(&view)
        .iter()
        .any(|widget| widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|label| label
                .text()
                .contains(crate::locale::tr("This app is no longer available.")))));

    search.set_text("fixture 22");
    assert_eq!(selected(&view), "Fixture 22");
    let path = apps.join("fixture-22.desktop");
    let command = fs::read_to_string(&path).unwrap();
    fs::write(&path, command.replace("launched-22", "updated-22")).unwrap();
    search.emit_activate();
    assert_eq!(closed.get(), 1);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !home.join("updated-22").is_file() {
        assert!(Instant::now() < deadline, "the new command did not run");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!home.join("launched-22").exists());
    assert!(!home.join("launched-23").exists());
    window.remove(&view);
}

fn retired_rows(launcher: &Launcher, window: &gtk::OffscreenWindow) {
    let closed = Rc::new(Cell::new(false));
    let menu = launcher.menu(Rc::new(
        glib::clone!(@strong closed => move || closed.set(true)),
    ));
    show(window, &menu);
    let search = entry(&menu);
    // These shell shortcuts overlap the pin shortcut. Neither is Ctrl+P.
    // Consume the synthetic event before GTK's keymap handler, which
    // expects a native GDK window and hardware keycode.
    let passed = Rc::new(Cell::new(0));
    let tail = search.connect_key_press_event(glib::clone!(@strong passed => move |_, _| {
        passed.set(passed.get() + 1);
        glib::Propagation::Stop
    }));
    for extra in [gdk::ModifierType::SHIFT_MASK, gdk::ModifierType::MOD1_MASK] {
        let mut event = gdk::Event::new(gdk::EventType::KeyPress);
        let fields = event.downcast_mut::<gdk::EventKey>().unwrap().as_mut();
        fields.keyval = *key::p;
        fields.state = (gdk::ModifierType::CONTROL_MASK | extra).bits();
        search.emit_by_name::<bool>("key-press-event", &[&event]);
        assert!(launcher.pins().is_empty());
    }
    search.disconnect(tail);
    assert_eq!(passed.get(), 2);
    // Retain an entire row while a new query replaces it, then deliver the
    // old signals. The search field is still mapped, but these buttons are not.
    let row = widgets(&menu)
        .into_iter()
        .find(|w| w.is::<gtk::Overlay>() && w.style_context().has_class("launch-active"))
        .unwrap();
    search.set_text("Fixture 07");
    assert_eq!(selected(&menu), "Fixture 07");
    click(&row, "Fixture 00");
    click(&row, "Pin to Taskbar");
    click(&row, "Add to Favorites");
    assert!(!closed.get());
    window.remove(&menu);
    search.emit_activate();
    press(&menu, key::p, true);
    press(&menu, key::d, true);
    assert!(!closed.get(), "dismissing Start invalidates its entry");
    assert!(launcher.pins().is_empty());
    assert!(launcher.prefs.borrow().favorites.is_empty());
}

fn settings_navigation(launcher: &Launcher, window: &gtk::OffscreenWindow) {
    let opened = Rc::new(Cell::new(0));
    launcher.set_open_settings(Rc::new(
        glib::clone!(@strong opened => move || opened.set(opened.get() + 1)),
    ));
    let menu = launcher.menu(Rc::new(|| {}));
    show(window, &menu);
    assert_eq!(count(&menu), 6, "keep every application slot");
    click(&menu, "Aster Settings");
    assert_eq!(opened.get(), 1);
    window.remove(&menu);
    click(&menu, "Aster Settings");
    assert_eq!(opened.get(), 1, "ignore a detached Start button");

    let quick = launcher.quick(Rc::new(|| {}));
    show(window, &quick);
    let search = entry(&quick);
    assert_eq!(count(&quick), 5);
    search.set_text("Aster se");
    assert_eq!(selected(&quick), "Aster Settings");
    search.emit_activate();
    search.set_text("ASTER SETTINGS");
    click(&quick, "Aster Settings");
    assert_eq!(opened.get(), 3, "Enter and click use the shell callback");
    search.set_text("settings");
    assert_eq!(count(&quick), 0);
    search.set_text("Fixture 01");
    assert_eq!(selected(&quick), "Fixture 01");
    window.remove(&quick);

    let preferences = launcher.preferences(None);
    show(window, &preferences);
    assert_eq!(titlebars(&preferences), 0, "Settings owns the only frame");
    assert!(widgets(&preferences)
        .iter()
        .any(|w| w.widget_name() == "start-preview"));
    assert!(!widgets(&preferences)
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Button>())
        .any(|b| b.label().as_deref() == Some("Done")));
    click(&preferences, "Grid");
    assert!(Launcher::new().prefs.borrow().grid, "save immediately");
    click(&preferences, "Show Power Button");
    assert!(Launcher::new().prefs.borrow().hide_power);
    click(&preferences, "Reset Defaults");
    assert!(!Launcher::new().prefs.borrow().grid);
    assert!(!Launcher::new().prefs.borrow().hide_power);
    assert_eq!(count(&preferences), 0, "Reset stays within Aster Settings");
    window.remove(&preferences);

    // In the shell, the gear and Done cross the boundary between an
    // anchored popup and a movable window. Reset stays on the same frame.
    let routed = Launcher::new();
    let routes = Rc::new(RefCell::new(Vec::new()));
    routed.set_open_menu_page(Rc::new(glib::clone!(@strong routes => move |settings| {
        routes.borrow_mut().push(settings);
    })));
    let menu = routed.menu(Rc::new(|| {}));
    show(window, &menu);
    click(&menu, "Customize Start Menu");
    assert_eq!(*routes.borrow(), [true]);
    assert_eq!(titlebars(&menu), 0, "Start remains an anchored popup");
    window.remove(&menu);
    click(&menu, "Customize Start Menu");
    let settings = routed.settings(Rc::new(|| {}));
    show(window, &settings);
    assert_eq!(titlebars(&settings), 1);
    click(&settings, "Reset Defaults");
    assert_eq!(titlebars(&settings), 1);
    assert_eq!(*routes.borrow(), [true]);
    click(&settings, "Done");
    window.remove(&settings);
    click(&settings, "Done");
    assert_eq!(*routes.borrow(), [true, false], "ignore detached controls");
}

fn titlebars(root: &gtk::Widget) -> usize {
    widgets(root)
        .iter()
        .filter(|w| w.widget_name() == "aster-titlebar")
        .count()
}

fn workspace_round_trip(launcher: &Launcher) {
    let old_menu = launcher.menu(Rc::new(|| {}));
    let old_settings = launcher.settings(Rc::new(|| {}));
    let home_pins = launcher.pins();
    let apps = launcher.apps();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let taskbar = launcher.clone();
    let _watch = launcher.watch(glib::clone!(@strong taskbar, @strong updates => move |_| {
        // A taskbar refresh reads the new preferences synchronously.
        updates.borrow_mut().push(taskbar.pins());
    }));
    launcher.switch_workspace(73);
    launcher.switch_workspace(73);
    assert_eq!(
        updates.borrow().len(),
        1,
        "switching to the current project is a no-op"
    );
    assert!(taskbar.pins().is_empty());
    assert!(Rc::ptr_eq(&apps, &launcher.apps()));

    // Simulate events queued just before an overlay was dismissed.
    press(&old_menu, key::p, true);
    press(&old_menu, key::d, true);
    click(&old_settings, "Grid");
    assert!(launcher.pins().is_empty());
    assert!(launcher.prefs.borrow().favorites.is_empty());
    assert!(!launcher.prefs.borrow().grid);

    // A failed atomic replacement must leave the unsaved project intact
    // until a successful preflight. This fixture is private to this test.
    let blocked = crate::config::directory_for(73).join("launcher.json");
    fs::create_dir_all(&blocked).unwrap();
    assert!(!launcher.set_pin("fixture-3.desktop", true));
    assert!(launcher.flush_for_switch().is_err());
    launcher.switch_workspace(0);
    assert_eq!(launcher.pins(), ["fixture-3.desktop"]);
    fs::remove_dir(&blocked).unwrap();
    launcher.flush_for_switch().unwrap();
    let menu = launcher.menu(Rc::new(|| {}));
    // A valid edit comes from a mapped menu. Detached controls above
    // represent delayed events from a previous workspace and are inert.
    let window = gtk::OffscreenWindow::new();
    show(&window, &menu);
    press(&menu, key::Down, false);
    press(&menu, key::d, true);
    click(&menu, "Customize Start Menu");
    click(&menu, "Grid");
    click(&menu, "Show Power Button");
    click(&menu, "Done");
    assert_eq!(count(&menu), 12);
    window.remove(&menu);
    launcher.switch_workspace(0);
    press(&old_menu, key::p, true);
    press(&old_menu, key::d, true);
    assert_eq!(taskbar.pins(), home_pins);
    assert_eq!(launcher.prefs.borrow().favorites.len(), 1);
    assert!(launcher
        .prefs
        .borrow()
        .favorites
        .contains("fixture-0.desktop"));
    assert!(!launcher.prefs.borrow().grid);
    assert!(!launcher.prefs.borrow().hide_power);
    launcher.switch_workspace(73);
    assert_eq!(taskbar.pins(), ["fixture-3.desktop"]);
    assert_eq!(launcher.prefs.borrow().favorites.len(), 1);
    assert!(launcher
        .prefs
        .borrow()
        .favorites
        .contains("fixture-1.desktop"));
    assert!(launcher.prefs.borrow().grid);
    assert!(launcher.prefs.borrow().hide_power);
    let project_pins = vec!["fixture-3.desktop".to_owned()];
    assert_eq!(
        *updates.borrow(),
        [
            Vec::new(),
            project_pins.clone(),
            home_pins.clone(),
            project_pins
        ]
    );
    assert_eq!(Launcher::new().pins(), home_pins);
}

fn show(window: &gtk::OffscreenWindow, view: &gtk::Widget) {
    window.add(view);
    window.show_all();
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

fn widgets(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut list = vec![root.clone()];
    if let Some(parent) = root.downcast_ref::<gtk::Container>() {
        for child in parent.children() {
            list.extend(widgets(&child));
        }
    }
    list
}

fn count(root: &gtk::Widget) -> usize {
    widgets(root)
        .iter()
        .filter(|w| w.style_context().has_class("launch-app"))
        .count()
}

fn entry(root: &gtk::Widget) -> gtk::Entry {
    widgets(root)
        .into_iter()
        .find_map(|w| w.downcast().ok())
        .expect("search entry")
}

fn click(root: &gtk::Widget, label: &str) {
    let button = widgets(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some(label) || b.tooltip_text().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("missing button {label}"));
    button.emit_clicked();
}

fn selected(root: &gtk::Widget) -> String {
    let cell = widgets(root)
        .into_iter()
        .find(|w| w.is::<gtk::Overlay>() && w.style_context().has_class("launch-active"))
        .expect("selected app");
    widgets(&cell)
        .into_iter()
        .find(|w| w.style_context().has_class("launch-app"))
        .unwrap()
        .tooltip_text()
        .unwrap()
        .to_string()
}

/// Inject into the test entry's signal, never the user's active keyboard.
fn press(root: &gtk::Widget, key: gdk::keys::Key, ctrl: bool) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    let fields = event.downcast_mut::<gdk::EventKey>().unwrap().as_mut();
    fields.keyval = *key;
    if ctrl {
        fields.state = gdk::ModifierType::CONTROL_MASK.bits();
    }
    assert!(entry(root).emit_by_name::<bool>("key-press-event", &[&event]));
}
