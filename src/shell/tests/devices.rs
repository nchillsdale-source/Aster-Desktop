//! Run with scripts/test-wayland device_controls_ or insert --cosmic.
//! The production request and parsing code runs against the test-only
//! transport in devices/fixture.rs. No test can open the real system bus.
use super::settings::visit;
use super::*;

fn ready(shell: &Shell) {
    until("device response", || {
        named(shell, "devices-refresh").is_some_and(|v| v.is_sensitive())
    });
    pump(60);
}

fn item(shell: &Shell, name: &str) -> gtk::Widget {
    all_widgets(shell)
        .into_iter()
        .find(|w| w.is_mapped() && w.accessible().and_then(|a| a.name()).as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing control {name}"))
}

fn act(shell: &Shell, name: &str) {
    let button = item(shell, name).downcast::<gtk::Button>().unwrap();
    assert!(button.is_sensitive(), "{name}");
    button.clicked();
    pump(60);
    ready(shell);
}

fn approve(shell: &Shell, name: &str) {
    act(shell, name);
    click(shell, "device-confirm");
    ready(shell);
}

fn has(shell: &Shell, text: &str) -> bool {
    all_widgets(shell)
        .into_iter()
        .filter(|w| w.is_mapped())
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .any(|l| l.text().contains(text))
}

fn fits(shell: &Shell, page: &str) {
    let root = named(shell, &format!("settings-page-{page}")).unwrap();
    let view = tree(&root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        .unwrap();
    let x = view.hadjustment();
    assert!(
        x.upper() <= x.page_size() + 1.0,
        "{page} overflows {} vs {}",
        x.upper(),
        x.page_size()
    );
    assert!(view.allocated_width() > 280 && view.allocated_height() > 150);
}

#[test]
#[ignore = "private Wayland, synthetic hardware and GTK focus chain"]
fn device_controls_keyboard() {
    let shell = private_shell("devices-keyboard");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(160);
    }
    shell.show(Page::Status(false));
    pump(180);
    assert!(button(&shell, "status-device").is_focus());
    for (key, tab, content) in [
        (key::Right, "status-tasks", "task-search"),
        (key::Right, "status-history", "history-range"),
        (key::Right, "status-diagnostics", "diagnostics-run"),
        (key::Right, "status-device", "status-links"),
        (key::Left, "status-diagnostics", "diagnostics-run"),
        (key::Left, "status-history", "history-range"),
        (key::End, "status-diagnostics", "diagnostics-run"),
        (key::Home, "status-device", "status-links"),
    ] {
        send_key(&shell, key);
        assert_eq!(opened(&shell), Some(Page::Status(false)));
        let selected = button(&shell, tab).downcast::<gtk::RadioButton>().unwrap();
        assert!(selected.is_focus() && selected.is_active(), "{tab}");
        assert!(named(&shell, content).is_some(), "{content}");
    }
    let links = named(&shell, "status-links").unwrap();
    assert!(links.child_focus(gtk::DirectionType::TabForward));
    assert!(button(&shell, "status-network").is_focus());
    for id in ["bluetooth", "audio", "power", "portals", "network"] {
        send_key(&shell, key::Right);
        assert!(button(&shell, &format!("status-{id}")).is_focus());
    }
    send_key(&shell, key::End);
    assert!(button(&shell, "status-portals").is_focus());
    send_key(&shell, key::Home);
    send_key(&shell, key::Left);
    assert!(button(&shell, "status-portals").is_focus());
    screenshot(&shell, "devices-shortcuts");
    assert!(shell.focus_host().activate_focus());
    until("shortcut opens sharing settings", || {
        named(&shell, "portal-preview").is_some()
    });
    pump(125); // Mapping precedes the compositor's first size allocation.
    fits(&shell, "portals");
    visit(&shell, "audio");
    ready(&shell);
    let scale = item(&shell, "Built-in speakers · percent")
        .downcast::<gtk::Scale>()
        .unwrap();
    scale.grab_focus();
    send_key(&shell, key::Right);
    assert_eq!(scale.value(), 49.);
    assert!(has(&shell, "Draft") && has(&shell, "Default · 48%"));
    let page = named(&shell, "settings-page-audio").unwrap();
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    assert!(item(&shell, "Reset Level · Built-in speakers").is_focus());
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    assert!(button(&shell, "Set 49%").is_focus());
    assert!(shell.focus_host().activate_focus());
    until("confirmed draft", || has(&shell, "Default · 49%"));
    assert!(button(&shell, "devices-refresh").is_focus());
    item(&shell, "Unmute · Internal microphone").grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("review microphone", || {
        named(&shell, "device-cancel").is_some()
    });
    assert!(button(&shell, "device-cancel").is_focus());
    assert_eq!(
        button(&shell, "device-confirm").label().as_deref(),
        Some("Unmute")
    );
    press(&shell, Mod::empty(), key::Escape);
    assert!(item(&shell, "Unmute · Internal microphone").is_focus());
    assert!(has(&shell, "36% · Muted"));
    if shell.nested {
        return_to_settings(&shell);
    }
    shell.close();
}

/// A real click on the exposed titlebar should return keyboard focus
/// without dismissing either window or requiring a special input layer.
fn return_to_settings(shell: &Rc<Shell>) {
    let settings = shell.focus_host();
    let title = named(shell, "aster-title-drag").unwrap();
    let (x, y, _, h) = super::frames::position(shell, &title);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(200, 80);
    window.add(&gtk::Entry::new());
    window.show_all();
    until("client above Settings", || window.is_active());
    assert!(!settings.is_active() && settings.is_mapped());
    super::frames::point(x + 34, y + h / 2);
    super::frames::event(b'b');
    super::frames::event(b'u');
    until("return to Settings without closing the client", || {
        settings.is_active()
    });
    assert!(window.is_mapped() && title.is_mapped());
    window.close();
}

#[test]
#[ignore = "private KWin or COSMIC, fake devices only"]
fn device_controls_roundtrip() {
    let shell = private_shell("devices-controls");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":1040,"height":680}),
    )
    .unwrap();
    shell.show_setting("network");
    ready(&shell);
    assert!(has(&shell, "Aster studio") && !has(&shell, "Orbit headphones"));
    assert!(!has(&shell, "Studio keyboard") && !has(&shell, "Workshop"));
    fits(&shell, "network");
    screenshot(&shell, "devices-network");

    act(&shell, "Scan · Wi-Fi On");
    assert!(has(&shell, "Workshop"));
    screenshot(&shell, "devices-network-scan");
    button(&shell, "devices-hide-nearby").clicked();
    assert!(!has(&shell, "Workshop"), "hide before the next snapshot");
    ready(&shell);
    assert!(!has(&shell, "Workshop") && has(&shell, "Aster studio"));
    assert!(named(&shell, "devices-hide-nearby").is_none());
    act(&shell, "Scan · Wi-Fi On");
    act(&shell, "Join Once · Workshop");
    click(&shell, "device-cancel");
    assert!(has(&shell, "Aster studio"));
    approve(&shell, "Join Once · Workshop");
    assert!(has(&shell, "Network connected."));
    approve(&shell, "Disconnect · Workshop");
    approve(&shell, "Connect · Ethernet");
    visit(&shell, "bluetooth");
    ready(&shell);
    assert!(has(&shell, "Orbit headphones") && !has(&shell, "Studio keyboard"));
    assert!(!has(&shell, "Aster studio") && !has(&shell, "Workshop"));
    fits(&shell, "bluetooth");
    act(&shell, "Scan · Bluetooth On");
    assert!(has(&shell, "Studio keyboard"));
    screenshot(&shell, "devices-bluetooth");
    button(&shell, "devices-hide-nearby").clicked();
    assert!(
        !has(&shell, "Studio keyboard"),
        "hide before the next snapshot"
    );
    ready(&shell);
    assert!(!has(&shell, "Studio keyboard") && has(&shell, "Orbit headphones"));
    act(&shell, "Scan · Bluetooth On");
    approve(&shell, "Pair · Studio keyboard");
    approve(&shell, "Connect · Studio keyboard");
    approve(&shell, "Disconnect · Studio keyboard");

    // A stale confirmation must not issue a write after navigating away.
    act(&shell, "Turn Off · Bluetooth On");
    let old = button(&shell, "device-confirm");
    visit(&shell, "audio");
    ready(&shell);
    assert!(!old.is_mapped());
    old.clicked();
    assert!(!has(&shell, "Not a microphone"));
    assert!(has(&shell, "Internal microphone"));
    fits(&shell, "audio");
    screenshot(&shell, "devices-sound");
    let slider = item(&shell, "Built-in speakers · percent")
        .downcast::<gtk::Scale>()
        .unwrap();
    slider.set_value(64.);
    assert!(has(&shell, "Default · 48%"));
    assert!(has(&shell, "Draft"));
    act(&shell, "Reset Level · Built-in speakers");
    assert_eq!(slider.value(), 48.);
    assert!(!has(&shell, "Draft"));
    slider.set_value(64.);
    click(&shell, "Set 64%");
    ready(&shell);
    assert!(has(&shell, "Default · 64%"));
    act(&shell, "Mute · Built-in speakers");
    assert!(has(&shell, "64% · Muted"));
    approve(&shell, "Unmute · Internal microphone");
    assert!(!has(&shell, "36% · Muted"));
    approve(&shell, "Use · USB microphone");
    approve(&shell, "Use · Studio headphones");
    assert!(has(&shell, "Default · 72%") && has(&shell, "Default · 52%"));

    visit(&shell, "power");
    ready(&shell);
    assert!(has(&shell, "84%") && has(&shell, "On battery"));
    let gauge = named(&shell, "devices-battery")
        .unwrap()
        .downcast::<gtk::LevelBar>()
        .unwrap();
    assert_eq!(gauge.value(), 84.);
    fits(&shell, "power");
    screenshot(&shell, "devices-power");
    let light = item(&shell, "Internal panel · percent")
        .downcast::<gtk::Scale>()
        .unwrap();
    light.set_value(34.);
    click(&shell, "Set 34%");
    ready(&shell);
    assert!(has(&shell, "34% · panel backlight"));
    approve(&shell, "Use · Power Saver");
    assert!(has(&shell, "Active · Reduce energy use"));
    shell.close();
}

#[test]
#[ignore = "private KWin or COSMIC, compact fake-device Settings"]
fn device_controls_compact() {
    let shell = private_shell("devices-compact");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("network");
    ready(&shell);
    act(&shell, "Scan · Wi-Fi On");
    act(&shell, "Connect · Workshop");
    fits(&shell, "network");
    let confirm = button(&shell, "device-confirm");
    let viewport = confirm
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    until("visible confirmation", || {
        let Some((_, y)) = confirm.translate_coordinates(&viewport, 0, 0) else {
            return false;
        };
        y >= 0 && y + confirm.allocated_height() <= viewport.allocated_height()
    });
    screenshot(&shell, "devices-compact");
    assert!(button(&shell, "device-cancel").is_focus());
    press(&shell, Mod::empty(), key::Escape);
    assert!(named(&shell, "device-confirm").is_none());
    assert!(item(&shell, "Connect · Workshop").is_focus());
    assert!(shell.picker_actions().is_none());
    for page in ["bluetooth", "audio", "power"] {
        visit(&shell, page);
        ready(&shell);
        fits(&shell, page);
        screenshot(&shell, &format!("devices-small-{page}"));
    }
    shell.close();
}

#[test]
#[ignore = "private Wayland, fixed synthetic device catalog"]
fn device_controls_spanish() {
    let shell = private_shell("devices-spanish");
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(130);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    visit(&shell, "network");
    ready(&shell);
    fits(&shell, "network");
    assert!(has(&shell, "Wi-Fi activado") && has(&shell, "Conectado · 84% de señal"));
    assert!(has(&shell, "Aster studio"), "retain the actual SSID");
    screenshot(&shell, "devices-es-network");
    act(&shell, "Desconectar · Aster studio");
    assert!(button(&shell, "device-cancel").is_focus());
    assert_eq!(
        button(&shell, "device-confirm").label().as_deref(),
        Some("Desconectar")
    );
    screenshot(&shell, "devices-es-confirm");
    press(&shell, Mod::empty(), key::Escape);
    assert!(item(&shell, "Desconectar · Aster studio").is_focus());
    for (id, label, name) in [
        ("bluetooth", "Bluetooth activado", "Orbit headphones"),
        ("audio", "Por defecto · 48%", "Built-in speakers"),
        ("power", "Con batería", "Internal panel"),
    ] {
        visit(&shell, id);
        ready(&shell);
        fits(&shell, id);
        assert!(has(&shell, label), "{id} missing {label}");
        assert!(has(&shell, name), "{id} must retain {name}");
        screenshot(&shell, &format!("devices-es-{id}"));
    }
    visit(&shell, "graphics");
    pump(90);
    assert!(has(&shell, "Renderizado del fondo"));
    screenshot(&shell, "devices-es-graphics");
    shell.close();
}

#[test]
#[ignore = "isolated desktop with delayed fake hardware"]
fn device_controls_errors() {
    let shell = private_shell("devices-errors");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("network");
    ready(&shell);
    let page = named(&shell, "settings-page-network")
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    for missing in [true, false] {
        for child in page.children() {
            page.remove(&child);
        }
        let controls = crate::devices::mock_network(missing, !missing);
        page.pack_start(&crate::ui::scroll(&controls), true, true, 0);
        page.show_all();
        pump(50);
        assert!(!button(&shell, "devices-refresh").is_sensitive());
        assert!(named(&shell, "devices-busy").is_some());
        ready(&shell);
        assert!(named(&shell, "devices-busy").is_none());
        if missing {
            assert!(has(&shell, "NetworkManager is unavailable"));
        } else {
            item(&shell, "Scan · Wi-Fi On").grab_focus();
            act(&shell, "Scan · Wi-Fi On");
            assert!(has(&shell, "Permission denied"));
            assert!(!has(&shell, "Workshop"));
            assert!(named(&shell, "devices-hide-nearby").is_none());
            assert!(button(&shell, "devices-refresh").is_focus());
            screenshot(&shell, "devices-denied");
        }
        fits(&shell, "network");
    }
    shell.close();
}

#[test]
#[ignore = "requires scripts/test-wayland --cosmic on a private display"]
fn device_controls_external_prompt() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    let shell = private_shell("device-prompt");
    shell.show_setting("network");
    ready(&shell);
    let page = named(&shell, "settings-page-network").unwrap();
    let host = shell.focus_host();
    let windows = shell.taskbar().windows();
    until("Settings available", || {
        host.is_active() && windows.list().len() == 1
    });
    let settings = windows.active_id().unwrap();
    // An unrelated client may take focus without changing the device page.
    let other = gtk::Window::new(gtk::WindowType::Toplevel);
    other.set_default_size(300, 120);
    other.show_all();
    until("unrelated window", || {
        other.is_active() && windows.list().len() == 2
    });
    assert!(page.is_mapped());
    other.close();
    until("unrelated window closed", || {
        windows.unminimized_ids() == [settings]
    });
    let client = gtk::Window::new(gtk::WindowType::Toplevel);
    client.set_title("Test connection dialog");
    client.set_default_size(340, 160);
    client.add(&gtk::Entry::new());

    // An agent may appear after the service accepted the operation.
    // Keeping the page mapped avoids accidentally cancelling a real job.
    let field = gtk::prelude::BinExt::child(&client).unwrap();
    client.show_all();
    until("Settings behind the external prompt", || {
        client.is_active() && !host.is_active() && field.is_focus()
    });
    assert!(page.is_mapped());
    assert!(windows.unminimized_ids().contains(&settings));
    screenshot(&shell, "device-external-prompt");
    client.close();
    until("Settings restored after dialog", || {
        host.is_active() && windows.active_id() == Some(settings)
    });
    assert!(page.is_mapped() && shell.has_popup());
    shell.close();
    shell.window.close();
}

#[test]
#[ignore = "private Wayland, synthetic hardware and GTK focus chain"]
fn device_controls_app_mixer() {
    let shell = private_shell("devices-app-mixer");
    shell.show(Page::Status(false));
    pump(180);
    let mixer = button(&shell, "system-app-mixer");
    assert!(mixer.is_mapped());
    mixer.grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("tray opens the live mixer", || {
        named(&shell, "app-mixer").is_some_and(|w| w.is_mapped())
    });
    ready(&shell);
    fits(&shell, "audio");
    assert!(has(&shell, "Play audio in an app"));
    shell.close();
}
