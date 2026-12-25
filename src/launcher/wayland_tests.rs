//! Run with a Wayland display and a session bus. The ignored test owns its
//! private XDG directory and never maps a visible window. See docs/launcher.md.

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
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Fixture {i:02}\nPath={}\n\
             Icon=application-x-executable-symbolic\nKeywords=term-{i:02};\n\
             Exec=/usr/bin/touch launched-{i:02}\n",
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
    for app in apps.iter() {
        assert!(app.id.starts_with("fixture-"));
        assert_eq!(app.info.executable(), Path::new("/usr/bin/touch"));
    }

    assert!(Rc::ptr_eq(&apps, &launcher.catalog.snapshot()));
    gio::AppInfoMonitor::get().emit_by_name::<()>("changed", &[]);
    assert!(!Rc::ptr_eq(&apps, &launcher.catalog.snapshot()));

    let closed = Rc::new(Cell::new(0));
    let close = Rc::new(glib::clone!(@strong closed => move || closed.set(closed.get() + 1)));
    let window = gtk::OffscreenWindow::new();
    let menu = launcher.menu(close.clone());
    show(&window, &menu);
    assert_eq!(count(&menu), 6);
    assert_eq!(selected(&menu), "Fixture 00");
    press(&menu, key::p, true);
    assert!(launcher.pinned("fixture-0.desktop"));
    click(&menu, "Unpin from taskbar");
    assert!(launcher.pins().is_empty());
    press(&menu, key::p, true);
    press(&menu, key::Down, false);
    press(&menu, key::d, true);
    press(&menu, key::_2, true);
    assert_eq!(count(&menu), 1);
    assert_eq!(selected(&menu), "Fixture 01");
    click(&menu, "Remove from favorites");
    assert_eq!(count(&menu), 0);
    press(&menu, key::_1, true);
    press(&menu, key::Page_Down, false);
    assert_eq!(selected(&menu), "Fixture 06");
    press(&menu, key::Page_Up, false);
    press(&menu, key::d, true);
    click(&menu, "Favorites");
    assert_eq!(selected(&menu), "Fixture 00");

    let old_entry = entry(&menu).downgrade();
    click(&menu, "Customize Start menu");
    assert!(
        old_entry.upgrade().is_none(),
        "the old view should be released"
    );
    for option in ["Grid", "Compact", "Mint", "Bottom", "Stay open", "Done"] {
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
    click(&settings, "All apps");
    assert_eq!(count(&settings), 20);
    click(&settings, "Customize Start menu");
    click(&settings, "Reset defaults");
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
    window.close();
    workspace_round_trip(&launcher);
}

fn workspace_round_trip(launcher: &Launcher) {
    let old_menu = launcher.menu(Rc::new(|| {}));
    let old_settings = launcher.settings(Rc::new(|| {}));
    let home_pins = launcher.pins();
    let apps = launcher.apps();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let taskbar = launcher.clone();
    let _watch = launcher.watch(glib::clone!(@strong taskbar, @strong updates => move || {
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
    press(&menu, key::Down, false);
    press(&menu, key::d, true);
    click(&menu, "Customize Start menu");
    click(&menu, "Grid");
    click(&menu, "Done");
    assert_eq!(count(&menu), 12);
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
    launcher.switch_workspace(73);
    assert_eq!(taskbar.pins(), ["fixture-3.desktop"]);
    assert_eq!(launcher.prefs.borrow().favorites.len(), 1);
    assert!(launcher
        .prefs
        .borrow()
        .favorites
        .contains("fixture-1.desktop"));
    assert!(launcher.prefs.borrow().grid);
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
