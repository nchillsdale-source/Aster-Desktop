//! Navigate the shared Settings window through the same buttons and key
//! handler as the user, including compact-screen and draft ownership cases.
use super::*;
use crate::config;

pub(super) fn visit(shell: &Shell, id: &str) {
    let entry = format!("settings-nav-{id}");
    if named(shell, &entry).is_none() {
        click(shell, "settings-home");
    }
    click(shell, &entry);
    assert!(
        named(shell, &format!("settings-page-{id}")).is_some(),
        "{id}"
    );
}

fn search(shell: &Shell) -> gtk::SearchEntry {
    named(shell, "settings-search").unwrap().downcast().unwrap()
}

fn fits(shell: &Shell) {
    let popup = shell.popup.borrow();
    let surface = &popup.as_ref().unwrap().surface;
    let parent = shell.controls();
    let (x, y) = surface.translate_coordinates(parent, 0, 0).unwrap();
    assert!(x >= 0 && x + surface.allocated_width() <= parent.allocated_width());
    let inset = shell.taskbar().height();
    assert!(y >= if shell.taskbar().top() { inset } else { 0 });
    assert!(
        y + surface.allocated_height()
            <= parent.allocated_height() - if shell.taskbar().top() { 0 } else { inset }
    );
}

fn navigation_fits(shell: &Shell) {
    let Some(last) = named(shell, "settings-group-system") else {
        return;
    };
    let view = last.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (_, y) = last.translate_coordinates(&view, 0, 0).unwrap();
    assert!(y >= 0 && y + last.allocated_height() <= view.allocated_height());
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] shortcut_capture_lifecycle"]
fn shortcut_capture_lifecycle() {
    let shell = private_shell("shortcuts-surface");
    let key_mods = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, key_mods, key::k);
    let tray = shell.capture_button.upgrade().unwrap();
    assert!(shell.capture.borrow().is_some());
    assert!(tray.style_context().has_class("capturing"));
    shell.show_setting("keyboard");
    pump(130);
    let action = button(&shell, "shortcut-capture");
    assert_eq!(action.label().as_deref(), Some("Release shortcuts"));
    // Replace just the private test surface, never a monitor or user setting.
    shell.window.hide();
    shell.window.unrealize();
    assert!(!shell.window.is_realized());
    assert!(shell.capture.borrow().is_none());
    assert!(!tray.style_context().has_class("capturing"));
    shell.window.show();
    pump(180);
    assert!(shell.window.is_mapped() && action.is_mapped());
    assert_eq!(action.label().as_deref(), Some("Capture shortcuts"));
    assert!(shell.capture.borrow().is_none());
    click(&shell, "shortcut-capture");
    assert!(shell.capture.borrow().is_some());
    press(&shell, key_mods, key::k);
    assert!(shell.capture.borrow().is_none());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] preferences_keyboard"]
fn preferences_keyboard() {
    let shell = private_shell("preferences-keyboard");
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("keyboard");
    pump(125);
    assert!(button(&shell, "settings-back").is_sensitive());
    let shortcut = named(&shell, "shortcut-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    let action = button(&shell, "shortcut-capture");
    let shortcuts = named(&shell, "shortcut-results")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let page = named(&shell, "settings-page-keyboard").unwrap();
    action.grab_focus();
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    assert!(shortcuts.is_focus());
    send_key(&shell, key::Page_Down);
    until("keyboard scroll", || shortcuts.vadjustment().value() > 0.);

    // A minimized editor can survive an independent capture and release.
    // The hidden action must do nothing, even with a retained reference.
    shortcut.grab_focus();
    shortcut.set_text("Ctrl+Shift+V");
    shortcut.select_region(11, 12);
    press(&shell, Mod::MOD1_MASK, key::F9);
    action.clicked();
    assert!(shell.capture.borrow().is_none());
    let shortcut_mods = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, shortcut_mods, key::k);
    assert!(shell.capture.borrow().is_some());
    press(&shell, shortcut_mods, key::s);
    assert_eq!(action.label().as_deref(), Some("Release shortcuts"));
    assert!(shortcut.is_focus());
    assert_eq!(shortcut.selection_bounds(), Some((11, 12)));
    // The GTK clipboard here belongs to the disposable Wayland seat.
    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text("P");
    shortcut.emit_by_name::<()>("paste-clipboard", &[]);
    until("paste into restored selection", || {
        shortcut.text() == "Ctrl+Shift+P"
    });
    press(&shell, Mod::MOD1_MASK, key::F9);
    press(&shell, shortcut_mods, key::k);
    press(&shell, shortcut_mods, key::s);
    assert!(shell.capture.borrow().is_none());
    assert_eq!(action.label().as_deref(), Some("Capture shortcuts"));
    press(&shell, Mod::empty(), key::Escape);
    assert!(shortcut.text().is_empty() && shortcut.is_focus());

    // Down goes straight to the first match. Up returns to the query.
    // A successful navigation must not briefly remap the hidden old page.
    press(&shell, Mod::CONTROL_MASK, key::f);
    let field = search(&shell);
    field.set_text("power");
    pump(95);
    send_key(&shell, key::Down);
    assert!(button(&shell, "settings-nav-power").is_focus());
    send_key(&shell, key::Up);
    assert!(field.is_focus());
    send_key(&shell, key::Down);
    let remaps = Rc::new(Cell::new(0));
    shortcut.connect_map(glib::clone!(@strong remaps => move |_| remaps.set(remaps.get()+1)));
    assert!(shell.controls().activate_focus());
    until("open first matched setting", || {
        named(&shell, "settings-page-power").is_some()
    });
    assert_eq!(remaps.get(), 0);
    assert!(field.text().is_empty());
    press(&shell, Mod::MOD1_MASK, key::Home);
    assert!(field.is_focus(), "Home removed the focused page");
    press(&shell, Mod::MOD1_MASK, key::Left);
    assert!(field.is_focus(), "Back must leave a stable keyboard target");
    press(&shell, Mod::MOD1_MASK, key::Right);
    assert!(
        field.is_focus(),
        "Forward must leave a stable keyboard target"
    );
    // Home can already be the current page under the results. The action
    // still removes every result, including the one with keyboard focus.
    for action in [key::Home, key::Right] {
        field.set_text("power");
        pump(90);
        send_key(&shell, key::Down);
        assert!(button(&shell, "settings-nav-power").is_focus());
        press(&shell, Mod::MOD1_MASK, action);
        assert!(field.text().is_empty() && field.is_focus());
    }
    // A preview shares a GtkWindow with the panel, widgets and terminal.
    // Cross both ends of the focus chain without reaching those controls.
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    for direction in [
        gtk::DirectionType::TabBackward,
        gtk::DirectionType::TabForward,
    ] {
        let mut visited_link = false;
        for _ in 0..100 {
            assert!(shell.controls().child_focus(direction));
            let focused = shell.controls().focused_widget().unwrap();
            assert!(
                focused.is_mapped() && focused.is_ancestor(&frame),
                "focus escaped to {}",
                focused.widget_name()
            );
            if field.is_focus() {
                break;
            }
            visited_link |= focused.widget_name().starts_with("settings-nav-");
        }
        assert!(
            visited_link && field.is_focus(),
            "incomplete {direction:?} traversal"
        );
    }
    let home = button(&shell, "settings-nav-audio");
    home.grab_focus();
    for _ in 0..2 {
        press(&shell, Mod::MOD1_MASK, key::F10);
        pump(110);
        assert_eq!(home, button(&shell, "settings-nav-audio"));
        assert!(home.is_focus(), "resizing dropped the focused link");
    }
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland settings_scrollbars on a private test device"]
fn settings_scrollbars() {
    // The surrounding desktop can provide a different GTK theme. Keep
    // the ordinary central_preferences test on the default test theme.
    env::set_var("GTK_THEME", "Breeze-Dark");
    let shell = private_shell("settings-scroll-test");
    // Match the reported System frame, then repeat at the smallest
    // supported Settings size. On COSMIC only the inner frame is resizable.
    for (width, height, shot) in [
        (1136, 789, "settings-system"),
        (700, 450, "settings-system-compact"),
    ] {
        if !shell.nested {
            let (w, h) = if width > 700 { (1196, 896) } else { (760, 560) };
            shell.window.resize(w, h);
            pump(250);
        }
        config::save(
            "settings-window",
            &serde_json::json!({"width":width,"height":height}),
        )
        .unwrap();
        shell.show_setting("system");
        until("system fixture", || {
            named(&shell, "system-ollama").is_some()
        });
        pump(140);
        fits(&shell);
        let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
        assert_eq!(
            (frame.allocated_width(), frame.allocated_height()),
            (width, height)
        );
        let edge = |item: &gtk::Widget| {
            item.translate_coordinates(&frame, 0, 0).unwrap().0 + item.allocated_width()
        };
        let scroller = |page: &str| {
            tree(&named(&shell, &format!("settings-page-{page}")).unwrap())
                .into_iter()
                .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .unwrap()
        };
        let check = |view: &gtk::ScrolledWindow, item: &gtk::Widget| {
            assert!(!view.is_overlay_scrolling());
            let bar = view.vscrollbar().unwrap();
            assert!(bar.is_mapped());
            let size = bar.allocated_width();
            let end = edge(&bar);
            let gap = end - size - edge(item);
            if item.widget_name() != "GtkLabel" {
                eprintln!(
                    "{shot} {} · bar {size}px, outer inset {}px, content gap {gap}px",
                    item.widget_name(),
                    width - end
                );
            }
            assert_eq!(size, 12);
            assert!((6..=8).contains(&(width - end)));
            assert!((8..=12).contains(&gap));
        };

        // Expand the synthetic process list on both displays so the
        // scrollbar appears even in a desktop-sized Settings frame.
        let view = scroller("system");
        click(&shell, "system-more");
        pump(140);
        screenshot(&shell, shot);
        navigation_fits(&shell);
        let refresh = named(&shell, "system-refresh").unwrap();
        check(&view, &refresh);
        let (_, y) = refresh.translate_coordinates(&view, 0, 0).unwrap();
        assert!(y >= 0 && y + refresh.allocated_height() <= view.allocated_height());
        let mut checked_heading = false;
        let mut count = 0;
        for label in tree(&view)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
        {
            if label.text() == "Resident RAM" {
                check(&view, label.upcast_ref());
                checked_heading = true;
            } else if label.width_chars() == 11 && label.is_mapped() {
                check(&view, label.upcast_ref());
                count += 1;
            }
        }
        assert!(checked_heading);
        assert!(count >= 6);
        click(&shell, "system-refresh");
        until("manual refresh", || refresh.is_sensitive());
        // Workspace and MCP keep separate action rows outside their
        // scrolling bodies. Require the same gutter there on overflow.
        for (page, target) in [("workspace", "workspace-name"), ("mcp", "mcp-permissions")] {
            visit(&shell, page);
            pump(120);
            let view = scroller(page);
            if !view.vscrollbar().unwrap().is_mapped() {
                // Keep MCP off. Exercise GTK's scrollbar column without
                // opening a socket just to reveal additional settings.
                view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Always);
                pump(70);
            }
            check(&view, &named(&shell, target).unwrap());
        }
        shell.close();
        pump(100);
    }
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland and private settings"]
fn central_preferences() {
    let shell = private_shell("settings-test");
    let ctrl_alt = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let no_mod = Mod::empty();
    press(&shell, ctrl_alt, key::s);
    assert_eq!(opened(&shell), Some(Page::Settings));
    assert!(named(&shell, "settings-page-home").is_some());
    for item in crate::shell::settings::ENTRIES {
        assert!(named(&shell, &format!("settings-nav-{}", item.id)).is_some());
    }
    assert!(named(&shell, "terminal-preferences").is_none());
    assert!(!shell.bridge.enabled());
    screenshot(&shell, "aster-settings");
    let index = named(&shell, "settings-index")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    // Every home link should be visible on the default laptop-size fixture.
    // Smaller or scaled sessions deliberately scroll without clipping.
    if index.allocated_width() >= 1040 && index.allocated_height() >= 560 {
        let a = index.vadjustment();
        assert!(
            a.upper() <= a.page_size() + 1.,
            "settings home {} > {}",
            a.upper(),
            a.page_size()
        );
    }
    fits(&shell);
    navigation_fits(&shell);
    visit(&shell, "panel");
    screenshot(&shell, "settings-taskbar");
    click(&shell, "Dock");
    assert!(shell.taskbar().is_dock());
    click(&shell, "Taskbar");
    assert!(!shell.taskbar().is_dock());

    // Searching stays in Settings and never invokes Quick Launch or a model.
    press(&shell, Mod::CONTROL_MASK, key::f);
    assert!(search(&shell).has_focus() || search(&shell).is_focus());
    search(&shell).set_text("terminal opacity");
    assert!(named(&shell, "settings-nav-terminal").is_some());
    assert!(named(&shell, "settings-nav-panel").is_none());
    search(&shell).emit_activate();
    pump(120);
    assert!(!shell.terminal.has_running_sessions());
    assert!(named(&shell, "terminal-opacity").is_some());
    search(&shell).set_text("unrecognized-term");
    assert!(named(&shell, "settings-empty").is_some());
    press(&shell, no_mod, key::Escape);
    assert!(search(&shell).text().is_empty());
    screenshot(&shell, "settings-terminal");

    visit(&shell, "start");
    click(&shell, "Grid");
    visit(&shell, "widgets");
    assert!(button(&shell, "Create widget").is_sensitive());
    visit(&shell, "wallpaper");
    click(&shell, "Choose SVG…");
    assert!(shell.controls().action_group("aster-picker").is_some());
    press(&shell, no_mod, key::Escape);
    assert!(shell.controls().action_group("aster-picker").is_none());
    assert!(named(&shell, "wallpaper-done").is_none());
    assert!(button(&shell, "settings-back").is_sensitive());
    click(&shell, "Choose SVG…");
    visit(&shell, "keyboard");
    assert!(shell.controls().action_group("aster-picker").is_none());
    assert!(button(&shell, "Capture shortcuts").is_sensitive());
    visit(&shell, "graphics");
    let status = named(&shell, "graphics-backend")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    click(&shell, "frame-minimize");
    pump(810);
    status.set_text("Stale while hidden");
    click(&shell, "panel-restore-windows");
    assert!(status.is_mapped());
    assert_ne!(status.text(), "Stale while hidden");
    status.set_text("Awaiting next update");
    until("restored graphics observer", || {
        status.text() != "Awaiting next update"
    });
    assert!(!config::load::<bool>("software-rendering"));
    click(&shell, "graphics-acceleration");
    assert!(config::load::<bool>("software-rendering"));
    click(&shell, "graphics-acceleration");
    assert!(!config::load::<bool>("software-rendering"));
    click(&shell, "graphics-check");
    let device = named(&shell, "graphics-device")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(!device.text().is_empty());
    screenshot(&shell, "settings-graphics");
    visit(&shell, "clipboard");
    click(&shell, "settings-clipboard-history");
    let prefs: serde_json::Value = config::load("tray");
    assert_eq!(prefs["paused"], true);
    visit(&shell, "workspace");
    click(&shell, "workspace-external-ai");
    assert!(!shell.project().access.external_ai);
    visit(&shell, "mcp");
    assert!(!shell.bridge.enabled());
    assert!(named(&shell, "settings-mcp").is_some());
    visit(&shell, "workspace");
    assert!(named(&shell, "workspace-external-ai")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    click(&shell, "workspace-save");
    assert!(shell.project().access.external_ai);
    assert_eq!(opened(&shell), Some(Page::Settings));
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    screenshot(&shell, "settings-workspace");
    let stale = button(&shell, "workspace-save");
    click(&shell, "workspace-external-ai");
    press(&shell, no_mod, key::Escape);
    stale.clicked();
    assert!(shell.project().access.external_ai);
    assert_eq!(opened(&shell), None);
    assert!(!shell.terminal.has_running_sessions());

    // The old contextual entry points still share the same stored values.
    shell.show(Page::Clipboard);
    pump(100);
    assert!(button(&shell, "Resume clipboard history").is_sensitive());
    shell.show(Page::Menu);
    pump(150);
    click(&shell, "start-aster-settings");
    assert_eq!(opened(&shell), Some(Page::Settings));
    click(&shell, "settings-close");
    press(&shell, ctrl_alt, key::p);
    assert_eq!(opened(&shell), Some(Page::Taskbar));
    shell.close();
    shell.present("settings");
    pump(120);
    assert!(named(&shell, "aster-settings").is_some());
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(240);
        assert_eq!(shell.window.allocated_width(), 760);
        for entry in [
            "panel",
            "start",
            "terminal",
            "workspace",
            "mcp",
            "wallpaper",
            "graphics",
            "project-apps",
            "system",
            "keyboard",
            "widgets",
            "clipboard",
        ] {
            visit(&shell, entry);
            fits(&shell);
            if matches!(
                entry,
                "workspace" | "terminal" | "mcp" | "wallpaper" | "panel"
            ) {
                screenshot(&shell, &format!("settings-small-{entry}"));
            }
        }
    }
    click(&shell, "settings-close");
    assert!(
        shell.settings_search.upgrade().is_none(),
        "closing settings released the view"
    );
    shell.window.close();
}

#[test]
#[ignore = "requires the private Wayland display"]
fn tray_system_status() {
    let shell = private_shell("status-config");
    let shortcut = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, shortcut, key::n);
    assert_eq!(opened(&shell), Some(Page::Status(false)));
    pump(400);
    assert!(named(&shell, "system-ollama").is_some());
    fits(&shell);
    screenshot(&shell, "system-tray");
    click(&shell, "status-inbox");
    assert_eq!(opened(&shell), Some(Page::Status(true)));
    click(&shell, "notification-dnd");
    fits(&shell);
    screenshot(&shell, "notification-tray");
    shell.banner("Message", "sensitive approval surface", 2000);
    assert!(named(&shell, "notification-banner").is_none());
    press(&shell, shortcut, key::n);
    assert_eq!(opened(&shell), None);
    shell.banner("Plain text", "<b>This must not be markup</b>", 1600);
    pump(120);
    assert!(named(&shell, "notification-banner").is_some());
    shell.banner("", "", 0);
    pump(20);
    assert!(named(&shell, "notification-banner").is_none());
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(200);
        press(&shell, shortcut, key::n);
        fits(&shell);
        click(&shell, "status-inbox");
        fits(&shell);
        screenshot(&shell, "notification-small");
    }
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn shortcut_reference() {
    let shell = private_shell("key-reference");
    let search_keys = || {
        named(&shell, "shortcut-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    let labels = || {
        tree(&named(&shell, "shortcut-results").unwrap())
            .into_iter()
            .filter(|w| w.is_mapped() && w.style_context().has_class("shortcut-label"))
            .map(|w| w.downcast::<gtk::Label>().unwrap().text().to_string())
            .collect::<Vec<_>>()
    };
    click(&shell, "Keyboard shortcuts · Capture with Ctrl+Alt+K");
    let input = search_keys();
    assert!(input.has_focus() || input.is_focus());
    let height = shell
        .popup
        .borrow()
        .as_ref()
        .unwrap()
        .surface
        .allocated_height();
    assert!(labels().len() > 50);
    screenshot(&shell, "shortcut-reference");
    fits(&shell);
    input.set_text("start+a");
    pump(80);
    assert_eq!(labels(), ["Quick launcher"]);
    assert_eq!(
        height,
        shell
            .popup
            .borrow()
            .as_ref()
            .unwrap()
            .surface
            .allocated_height()
    );
    input.set_text("ctrl shift v");
    pump(80);
    assert_eq!(labels(), ["Clipboard history", "Paste clipboard"]);
    input.set_text("Ctrl+A");
    pump(80);
    assert!(labels().is_empty());
    input.set_text("Super+Shift+Left");
    pump(80);
    assert_eq!(
        labels().as_slice(),
        if shell.nested {
            &["Move left"][..]
        } else {
            &[]
        }
    );
    input.set_text("zznoaction");
    pump(80);
    assert!(named(&shell, "shortcut-empty").is_some());
    press(&shell, Mod::empty(), key::Escape);
    assert!(input.text().is_empty());
    assert!(labels().len() > 50);
    press(&shell, Mod::empty(), key::Escape);
    assert!(opened(&shell).is_none());

    shell.show(Page::Settings);
    pump(100);
    visit(&shell, "keyboard");
    let field = search_keys();
    field.set_text("lumen");
    pump(100);
    assert!(labels().iter().any(|label| label == "New file"));
    screenshot(&shell, "shortcut-lumen");
    fits(&shell);
    click(&shell, "frame-minimize");
    shell.show(Page::Keys);
    pump(80);
    assert!(search_keys().text().is_empty());
    shell.show(Page::Settings);
    pump(90);
    assert_eq!(field, search_keys());
    assert_eq!(field.text(), "lumen");
    press(&shell, Mod::empty(), key::Escape);
    assert!(field.text().is_empty());
    assert!(shell.capture.borrow().is_none());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland preferences_navigation on a private display"]
fn preferences_navigation() {
    let shell = private_shell("settings-navigation");
    shell.show(Page::Settings);
    pump(130);
    let visit = |id| visit(&shell, id);
    let here = |id| {
        assert!(
            named(&shell, &format!("settings-page-{id}")).is_some(),
            "{id}"
        );
        fits(&shell);
    };
    here("home");
    assert!(!button(&shell, "settings-back").is_sensitive());
    visit("panel");
    click(&shell, "settings-group-connections");
    assert!(named(&shell, "settings-nav-bluetooth").is_some());
    // Revealing a group must not activate hardware or disturb a draft.
    here("panel");
    click(&shell, "settings-nav-bluetooth");
    here("bluetooth");
    press(&shell, Mod::MOD1_MASK, key::Left);
    here("panel");
    press(&shell, Mod::MOD1_MASK, key::Right);
    here("bluetooth");
    press(&shell, Mod::MOD1_MASK, key::Home);
    here("home");
    search(&shell).set_text("power");
    pump(90);
    assert!(named(&shell, "settings-nav-power").is_some());
    assert!(named(&shell, "settings-page-power").is_none());
    screenshot(&shell, "settings-search");
    click(&shell, "settings-clear");
    here("home");
    visit("session");
    assert!(named(&shell, "session-preview").is_some());
    assert!(named(&shell, "session-timeout").is_none());
    assert!(named(&shell, "session-lock-now").is_none());
    screenshot(&shell, "settings-lock-preview");
    visit("clipboard");
    screenshot(&shell, "settings-clipboard");
    visit("widgets");
    screenshot(&shell, "settings-widgets");
    click(&shell, "Create widget");
    click(&shell, "Cancel");
    here("widgets");
    assert!(button(&shell, "Create widget").is_sensitive());
    visit("workspace");
    click(&shell, "workspace-external-ai");
    let draft = named(&shell, "workspace-external-ai").unwrap();
    click(&shell, "frame-minimize");
    let remaps = Rc::new(Cell::new(0));
    draft.connect_map(glib::clone!(@strong remaps => move |_| remaps.set(remaps.get() + 1)));
    shell.show(Page::Status(false));
    pump(100);
    click(&shell, "status-network");
    here("network");
    assert_eq!(remaps.get(), 0, "a deep link briefly mapped the old page");
    press(&shell, Mod::MOD1_MASK, key::Left);
    here("workspace");
    assert_eq!(remaps.get(), 1);
    assert_eq!(draft, named(&shell, "workspace-external-ai").unwrap());
    assert!(!shell.project().access.external_ai);
    click(&shell, "settings-close");
    shell.window.close();
}

#[test]
#[ignore = "requires the private Wayland fixture"]
fn startup_and_window_preferences() {
    // Use the real client, including a connected datagram and an abstract
    // reply address. A fake peer supplies known rectangles in this GTK
    // test. The packaged KMS exercise covers actual compositor geometry.
    use std::os::unix::net::UnixDatagram;
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let directory = tempfile::tempdir().unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let peer = UnixDatagram::bind(directory.path().join("windows")).unwrap();
    env::set_var("ASTER_SESSION_DIR", directory.path());
    env::set_var("ASTER_NESTED", "1");
    let thread = std::thread::spawn(move || {
        peer.set_read_timeout(Some(Duration::from_secs(12)))
            .unwrap();
        let mut requests = vec![];
        loop {
            let mut data = [0u8; 32768];
            let (len, addr) = peer.recv_from(&mut data).unwrap();
            let req = serde_json::from_slice::<serde_json::Value>(&data[..len]).unwrap();
            if req == "finish" {
                break;
            }
            let answer = if req == "inventory" {
                serde_json::json!({"windows":[
                    {"instance":41,"slot":{"key":{"app":"io.asterdesktop.Lumen","ordinal":0,"output":"DP-1"},
                       "rect":[0,0,5000,10000]}},
                    {"instance":42,"slot":{"key":{"app":"io.asterdesktop.Lumen","ordinal":1,"output":"DP-1"},
                       "rect":[5000,0,5000,10000]}}
                ]})
            } else if req.get("restore").is_some() {
                serde_json::json!({"moved":2})
            } else if req.get("place").is_some() {
                serde_json::json!({"moved":1})
            } else {
                requests.push(req);
                continue;
            };
            peer.send_to_addr(&serde_json::to_vec(&answer).unwrap(), &addr)
                .unwrap();
            requests.push(req);
        }
        requests
    });
    let shell = private_shell("window-controls-test");
    let check = |id: &str| {
        named(&shell, id)
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let field = |id: &str| named(&shell, id).unwrap().downcast::<gtk::Entry>().unwrap();
    shell.show_setting("windows");
    until("window list", || {
        named(&shell, "window-move").is_some_and(|b| b.is_sensitive())
    });
    assert!(check("windows-snap").is_active());
    assert!(crate::shell::settings::windows::snap_enabled());
    let zone = button(&shell, "window-position-5");
    assert_eq!(
        zone.accessible().unwrap().name().as_deref(),
        Some("Right half")
    );
    zone.grab_focus();
    assert!(shell
        .controls()
        .focused_widget()
        .is_some_and(|w| w.widget_name() == "window-position-5"));
    send_key(&shell, key::space);
    send_key(&shell, key::Up);
    assert!(button(&shell, "window-position-2")
        .downcast::<gtk::RadioButton>()
        .unwrap()
        .is_active());
    send_key(&shell, key::Down);
    click(&shell, "window-move");
    screenshot(&shell, "settings-windows");
    click(&shell, "window-remember");
    check("windows-snap").set_active(false);
    assert!(!crate::shell::settings::windows::snap_enabled());
    click(&shell, "Saved layouts");
    field("window-layout-name").set_text("Development");
    click(&shell, "window-save");
    until("saved layout", || named(&shell, "window-restore").is_some());
    click(&shell, "window-restore");
    until("restore count", || {
        named(&shell, "windows-status")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .ends_with("2 / 2")
    });
    screenshot(&shell, "settings-saved-layouts");
    click(&shell, "window-remove-layout");
    assert!(button(&shell, "window-cancel-remove").has_focus());
    click(&shell, "window-cancel-remove");
    click(&shell, "App rules");
    let state: serde_json::Value = config::load("window-management");
    assert_eq!(state["options"]["rules"][0]["zone"], "right");
    assert_eq!(state["layouts"][0]["name"], "Development");
    assert!(!state["layouts"].to_string().contains("instance"));
    assert_eq!(state["layouts"][0]["slots"][1]["rect"][0], 5000);
    assert_eq!(state["options"]["snap"], false);
    field("window-rule-app").set_text("org.example.Editor");
    click(&shell, "window-save-rule");
    screenshot(&shell, "settings-app-rules");
    click(&shell, "window-remove-rule");
    assert!(field("window-rule-app").has_focus());
    visit(&shell, "compatibility");
    let x11 = check("settings-xwayland");
    assert!(!x11.is_active());
    x11.set_active(true);
    assert_eq!(crate::session::startup_mode(), "xwayland");
    screenshot(&shell, "settings-compatibility");
    visit(&shell, "updates");
    let once = check("settings-safe-start");
    once.set_active(true);
    screenshot(&shell, "settings-updates");
    let current = crate::lock_profile(&config::directory()).unwrap();
    assert_eq!(crate::session::startup_mode(), "wayland");
    assert!(config::load::<bool>("safe-start"));
    drop(current);
    assert_eq!(crate::session::startup_mode(), "safe");
    assert_eq!(crate::session::startup_mode(), "xwayland");
    visit(&shell, "agent-activity");
    screenshot(&shell, "settings-agent-activity");
    visit(&shell, "windows");
    until("refreshed live list", || {
        named(&shell, "window-move").is_some_and(|b| b.is_sensitive())
    });
    assert!(!check("windows-snap").is_active());
    click(&shell, "Saved layouts");
    click(&shell, "window-remove-layout");
    click(&shell, "window-confirm-remove");
    assert!(field("window-layout-name").has_focus());
    assert!(named(&shell, "window-restore").is_none());
    let state: serde_json::Value = config::load("window-management");
    assert_eq!(state["layouts"], serde_json::json!([]));
    assert_eq!(state["options"]["rules"].as_array().unwrap().len(), 1);
    shell.window.close();
    let stop = UnixDatagram::unbound().unwrap();
    stop.send_to(br#""finish""#, directory.path().join("windows"))
        .unwrap();
    let requests = thread.join().unwrap();
    assert!(requests.iter().any(|r| r["configure"]["snap"] == false));
    assert!(requests
        .iter()
        .any(|r| r["place"][0] == 41 && r["place"][2] == "right"));
    assert!(requests
        .iter()
        .any(|r| r["restore"][0]["key"]["output"] == "DP-1"));
}
