//! Drive the actual Settings controls on a disposable seat. Only the
//! compositor peer is simulated. Its private socket sees real wire requests.
use super::*;
use crate::config;
use serde_json::{json, Value};
use std::os::unix::{fs::PermissionsExt, net::UnixDatagram};

pub(super) fn peer() -> impl FnOnce() -> Vec<Value> {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let dir = tempfile::tempdir_in("/case/fixture").unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("windows");
    let socket = UnixDatagram::bind(&path).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    env::set_var("ASTER_SESSION_DIR", dir.path());
    env::set_var("ASTER_NESTED", "1");
    let thread = std::thread::spawn(move || {
        let mut log = Vec::new();
        let mut rows = json!([
            {"instance":41,"app":"io.asterdesktop.Lumen","output":"DP-1","group":0,"tabs":0,"pin":0},
            {"instance":42,"app":"io.asterdesktop.Lumen","output":"DP-1","group":0,"tabs":0,"pin":0},
            {"instance":43,"app":"org.example.Editor","output":"HDMI-A-1","group":0,"tabs":0,"pin":0}
        ]);
        let mut undo = false;
        let mut data = [0u8; 32768];
        loop {
            let (n, addr) = socket.recv_from(&mut data).unwrap();
            let request = serde_json::from_slice::<Value>(&data[..n]).unwrap();
            if request == "finish" {
                break;
            }
            if request == "inventory" || request.get("restore").is_some() {
                let answer = if request == "inventory" {
                    json!({"windows":[{"instance":41,"slot":{
                        "key":{"app":"io.asterdesktop.Lumen","ordinal":0,"output":"DP-1"},
                        "rect":[0,0,5000,10000]
                    }}]})
                } else {
                    log.push(request);
                    json!({"moved":1})
                };
                socket
                    .send_to_addr(&serde_json::to_vec(&answer).unwrap(), &addr)
                    .unwrap();
                continue;
            }
            let Some(tool) = request.get("manage") else {
                continue;
            };
            let answer = if tool == "list" {
                let visible = if rows[1]["tabs"] == 2 {
                    json!([rows[1], rows[2]])
                } else {
                    rows.clone()
                };
                json!({"roster":{"windows":visible, "undo":undo}})
            } else if tool.get("zones").is_some() {
                json!("configured")
            } else {
                undo = tool != "undo";
                if let Some(pin) = tool.get("pin") {
                    let row = rows
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|w| w["instance"] == pin[0])
                        .unwrap();
                    row["pin"] = pin[1].clone();
                } else if tool.get("link").is_some() || tool.get("unlink").is_some() {
                    let group = if tool.get("link").is_some() { 7 } else { 0 };
                    rows[0]["group"] = json!(group);
                    rows[1]["group"] = json!(group);
                } else if let Some(tabs) = tool.get("add_tab") {
                    // The compositor reports a single frame after combining.
                    assert_eq!(*tabs, json!([42, 41]));
                    rows[1]["tabs"] = json!(2);
                } else if tool.get("separate").is_some() {
                    rows[1]["tabs"] = json!(0);
                }
                json!({"moved":1})
            };
            log.push(tool.clone());
            socket
                .send_to_addr(&serde_json::to_vec(&answer).unwrap(), &addr)
                .unwrap();
        }
        log
    });
    move || {
        UnixDatagram::unbound()
            .unwrap()
            .send_to(br#""finish""#, &path)
            .unwrap();
        let messages = thread.join().unwrap();
        drop(dir);
        messages
    }
}

fn field(shell: &Shell, id: &str) -> gtk::Widget {
    named(shell, id).unwrap_or_else(|| panic!("missing control {id}"))
}
fn combo(shell: &Shell, id: &str) -> gtk::ComboBoxText {
    field(shell, id).downcast().unwrap()
}
fn spin(shell: &Shell, id: &str) -> i32 {
    field(shell, id)
        .downcast::<gtk::SpinButton>()
        .unwrap()
        .value_as_int()
}
fn assert_focus(shell: &Shell, id: &str) {
    let w = field(shell, id);
    assert!(
        w.is_focus()
            || shell
                .focus_host()
                .focused_widget()
                .is_some_and(|f| f.is_ancestor(&w)),
        "focus {id}"
    );
}

fn focus(shell: &Shell, id: &str) -> gtk::Widget {
    let w = field(shell, id);
    assert!(w.is_sensitive(), "insensitive control {id}");
    w.grab_focus();
    pump(105);
    assert_focus(shell, id);
    w
}
fn activate(shell: &Shell, id: &str) {
    focus(shell, id);
    assert!(shell.focus_host().activate_focus(), "activate {id}");
    pump(300);
}
fn snapshot(shell: &Shell, name: &str) {
    pump(175);
    shell.focus_host().check_resize();
    let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
    crate::ui::capture_widget(&surface, name);
}
fn ready(shell: &Shell) {
    until("window roster", || {
        named(shell, "tool-first").is_some_and(|w| w.is_sensitive())
    });
}

fn window_action(shell: &Shell, id: &str) {
    activate(shell, id);
    ready(shell);
    // An action can disable itself as the new roster arrives. Retain
    // focus on a usable control inside the page in either case.
    let page = field(shell, "settings-page-window-tools");
    let focused = shell.focus_host().focused_widget();
    assert!(
        focused.is_some_and(|w| w.is_mapped() && w.is_sensitive() && w.is_ancestor(&page)),
        "lost keyboard focus after {id}"
    );
}

#[test]
#[ignore = "scripts/test-wayland --nested project_layouts_and_zones"]
fn project_layouts_and_zones() {
    let finish = peer();
    let shell = private_shell("project-layouts-zones");
    let folder = tempfile::tempdir_in("/case/fixture/home").unwrap();
    let layouts = || {
        shell.show_setting("windows");
        until("floating inventory", || {
            named(&shell, "window-move").is_some_and(|w| w.is_sensitive())
        });
        click(&shell, "Saved Layouts");
        let scope = field(&shell, "window-workspace")
            .downcast::<gtk::Label>()
            .unwrap();
        assert_eq!(
            scope.text(),
            format!("Workspace · {}", shell.project().name)
        );
        field(&shell, "window-layout-name")
            .downcast::<gtk::Entry>()
            .unwrap()
    };
    let save = |name: &str| {
        let field = layouts();
        assert!(named(&shell, "window-restore").is_none());
        field.set_text(name);
        field.grab_focus();
        send_key(&shell, key::Return);
        until("workspace layout", || {
            named(&shell, "window-restore").is_some()
        });
    };
    save("Reading");
    let home = config::load::<Value>("window-management")["layouts"].clone();
    assert_eq!(home[0]["name"], "Reading");
    shell.window_action("zone-next");
    assert_eq!(config::load::<Value>("snap-zones")["active"], 1);

    shell.open_project(folder.path(), "Field Notes").unwrap();
    let id = shell.project().id;
    let zones = || config::load_for::<Value>(id, "snap-zones");
    let saved = || config::load_for::<Value>(id, "window-layouts");
    shell.show_setting("snap-zones");
    pump(200);
    let layout = combo(&shell, "zones-layout");
    assert_eq!(layout.active_text().as_deref(), Some("Three Columns"));
    let source = field(&shell, "zones-source")
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(source.text().contains("Home"));
    assert!(zones().is_null());
    shell.window_action("zone-next");
    assert_eq!(layout.active_text().as_deref(), Some("Two Columns"));
    assert!(!source.text().contains("Home"));
    assert_eq!(zones()["active"], 2);
    assert_eq!(config::load::<Value>("snap-zones")["active"], 1);
    focus(&shell, "zones-layout");
    snapshot(&shell, "project-snap-zones");
    activate(&shell, "zones-enabled");
    assert_eq!(zones()["enabled"], false);

    // The same layout name is available again. A shared rule changed in a
    // project must preserve Home's original saved layouts.
    save("Reading");
    assert_eq!(saved()[0]["name"], "Reading");
    assert!(!saved().to_string().contains("instance"));
    activate(&shell, "window-restore");
    assert!(field(&shell, "windows-status")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .ends_with("1 / 1"));
    snapshot(&shell, "project-window-layouts");
    click(&shell, "App Rules");
    field(&shell, "window-rule-app")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("org.example.Editor");
    activate(&shell, "window-save-rule");
    let policy = config::load::<Value>("window-management");
    assert_eq!(policy["options"]["rules"][0]["app"], "org.example.Editor");
    assert_eq!(policy["layouts"], home);
    assert!(config::load_for::<Value>(id, "window-management").is_null());
    let query = shell.settings_search.upgrade().unwrap();
    query.set_text("project layouts");
    query.emit_activate();
    until("project layout search", || {
        button(&shell, "Saved Layouts").is_focus()
    });
    let entry = field(&shell, "window-layout-name")
        .downcast::<gtk::Entry>()
        .unwrap();
    activate(&shell, "window-remove-layout");
    activate(&shell, "window-confirm-remove");
    assert!(entry.is_focus());
    assert_eq!(saved(), json!([]));
    // Do not pump GTK between the request and switch. The response to
    // this late inventory must be discarded, including on a quick return.
    entry.set_text("Discarded");
    entry.emit_activate();
    shell.switch_workspace(0).unwrap();
    shell.switch_workspace(id).unwrap();
    pump(300);
    assert_eq!(saved(), json!([]));
    assert_eq!(config::load::<Value>("window-management")["layouts"], home);
    shell.show_setting("window-tools");
    ready(&shell);
    assert!(combo(&shell, "tool-zone")
        .active_text()
        .unwrap()
        .starts_with("Two Columns"));
    window_action(&shell, "tool-snap");
    shell.window.close();
    let requests = finish();
    assert!(requests.contains(&json!({"restore":home[0]["slots"]})));
    assert!(requests.contains(&json!({"snap":[41,[0,0,5000,10000]]})));
    let updates: Vec<_> = requests.iter().filter_map(|r| r.get("zones")).collect();
    let three = json!([
        [0, 0, 3333, 10000],
        [3333, 0, 3334, 10000],
        [6667, 0, 3333, 10000]
    ]);
    assert!(updates.ends_with(&[&three, &json!([])]), "{updates:?}");
}

#[test]
#[ignore = "scripts/test-wayland --nested custom_zones_keyboard"]
fn custom_zones_keyboard() {
    let finish = peer();
    let shell = private_shell("custom-zones-keyboard");
    shell.show_setting("snap-zones");
    pump(250);
    let saved = || config::load::<Value>("snap-zones");
    let layout = combo(&shell, "zones-layout");
    assert_eq!(layout.active_text().as_deref(), Some("Wide Center"));
    activate(&shell, "zones-enabled");
    assert_eq!(saved()["enabled"], false);
    focus(&shell, "zones-layout");
    send_key(&shell, key::Down);
    assert_eq!(layout.active_text().as_deref(), Some("Three Columns"));
    assert_focus(&shell, "zones-layout");
    send_key(&shell, key::Down);
    assert_eq!(layout.active_text().as_deref(), Some("Two Columns"));
    activate(&shell, "zones-add");
    assert!(field(&shell, "zone-x").is_focus());
    send_key(&shell, key::Up);
    let picker = combo(&shell, "zones-picker");
    assert_eq!(picker.active(), Some(2));
    assert!(!layout.is_sensitive());
    assert_eq!(spin(&shell, "zone-x"), 12);
    focus(&shell, "zone-h");
    send_key(&shell, key::Down);
    assert_eq!(spin(&shell, "zone-h"), 39);
    focus(&shell, "zones-picker");
    send_key(&shell, key::Up);
    assert_eq!(spin(&shell, "zone-x"), 50);
    assert_focus(&shell, "zones-picker");
    send_key(&shell, key::Down);
    assert_eq!(spin(&shell, "zone-x"), 12);
    snapshot(&shell, "snap-zones-keyboard");
    activate(&shell, "zones-save");
    assert!(field(&shell, "zones-name").is_focus());
    for k in [key::d, key::e, key::v, key::Return] {
        send_key(&shell, k);
    }
    let regions = json!([
        [0, 0, 5000, 10000],
        [5000, 0, 5000, 10000],
        [1200, 1100, 4000, 3900]
    ]);
    assert_eq!(saved()["custom"], json!([{"name":"dev","regions":regions}]));
    assert_eq!(layout.active_text().as_deref(), Some("dev"));
    assert_eq!(saved()["active"], 4);
    activate(&shell, "zones-enabled");
    assert_eq!(saved()["enabled"], true);
    activate(&shell, "zones-remove");
    activate(&shell, "zones-reset");
    assert_eq!(picker.model().unwrap().iter_n_children(None), 3);
    focus(&shell, "zone-w");
    send_key(&shell, key::Down);
    activate(&shell, "zones-save");
    assert_eq!(saved()["custom"].as_array().unwrap().len(), 1);
    assert_eq!(saved()["custom"][0]["regions"][0][2], 4900);
    snapshot(&shell, "snap-zones-saved");
    shell.show_setting("window-tools");
    ready(&shell);
    focus(&shell, "tool-zone");
    send_key(&shell, key::Down);
    send_key(&shell, key::Down);
    window_action(&shell, "tool-snap");
    activate(&shell, "tool-edit-zones");
    assert_eq!(
        combo(&shell, "zones-layout").active_text().as_deref(),
        Some("dev")
    );
    activate(&shell, "zones-delete");
    assert_eq!(
        button(&shell, "zones-delete").label().as_deref(),
        Some("Confirm Delete")
    );
    assert_eq!(saved()["active"], 4);
    activate(&shell, "zones-delete");
    assert_eq!(saved()["custom"], json!([]));
    shell.window.close();
    let requests = finish();
    assert!(requests.contains(&json!({"zones":[]})));
    assert!(requests.contains(&json!({"zones":regions})));
    assert!(requests.contains(&json!({"snap":[41,[1200,1100,4000,3900]]})));
}

#[test]
#[ignore = "scripts/test-wayland --nested window_tools_roster"]
fn window_tools_roster() {
    let finish = peer();
    let shell = private_shell("tools-roster");
    shell.show_setting("window-tools");
    ready(&shell);
    let first = combo(&shell, "tool-first");
    let second = combo(&shell, "tool-second");
    assert!(!button(&shell, "tool-undo").is_sensitive());
    assert_eq!(second.model().unwrap().iter_n_children(None), 1);
    assert_ne!(first.active_text(), second.active_text());
    focus(&shell, "tool-first");
    send_key(&shell, key::Down);
    assert_eq!(first.active_id().as_deref(), Some("42"));
    assert_eq!(second.active_id().as_deref(), Some("41"));
    let command = |id| {
        window_action(&shell, id);
        assert_eq!(first.active_id().as_deref(), Some("42"));
    };
    command("tool-group");
    assert!(!button(&shell, "tool-tab").is_sensitive());
    assert!(!button(&shell, "tool-group").is_sensitive());
    assert!(button(&shell, "tool-undo").is_sensitive());
    focus(&shell, "tool-ungroup");
    snapshot(&shell, "window-tools-linked");
    command("tool-ungroup");
    command("tool-tab");
    assert!(first.active_text().unwrap().contains("2 Tabs"));
    command("tool-separate");
    command("tool-top");
    focus(&shell, "tool-opacity");
    send_key(&shell, key::Down);
    assert_eq!(spin(&shell, "tool-opacity"), 95);
    command("tool-opacity-apply");
    assert_eq!(spin(&shell, "tool-opacity"), 95);
    assert!(first.active_text().unwrap().contains("95%"));
    snapshot(&shell, "window-tools-pinned");
    command("tool-top");
    assert!(!field(&shell, "tool-opacity").is_sensitive());
    command("tool-undo");
    assert!(!button(&shell, "tool-undo").is_sensitive());
    focus(&shell, "tool-first");
    send_key(&shell, key::Down);
    assert_eq!(first.active_id().as_deref(), Some("43"));
    assert!(!second.is_sensitive() && !button(&shell, "tool-group").is_sensitive());
    assert_eq!(
        second.active_text().as_deref(),
        Some("No other window available")
    );
    assert!(second.active_id().is_none() && !button(&shell, "tool-tab").is_sensitive());
    send_key(&shell, key::Up);
    assert_eq!(second.active_id().as_deref(), Some("41"));
    assert!(second.is_sensitive());
    shell.window.close();
    let events = finish();
    let commands: Vec<_> = events
        .into_iter()
        .filter(|t| t != "list" && t.get("zones").is_none())
        .collect();
    assert_eq!(
        Value::Array(commands),
        json!([{"link":[42,41]},{"unlink":42},{"add_tab":[42,41]},
        {"separate":42},{"pin":[42,100]},{"pin":[42,95]},{"pin":[42,0]},"undo"])
    );
}

/// An accessibility client can move focus synchronously when the page
/// switches, before the first frame allocates the layout name field.
#[test]
#[ignore = "scripts/test-wayland --nested window_layout_early_focus"]
fn window_layout_early_focus() {
    let finish = peer();
    let shell = private_shell("layout-early");
    config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.show_setting("windows");
    until("inventory", || {
        named(&shell, "window-move").is_some_and(|w| w.is_sensitive())
    });
    // No pump between the tab activation and focus request.
    button(&shell, "Distribuciones").clicked();
    let name = field(&shell, "window-layout-name");
    name.grab_focus();
    let view = name.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    until("early focus visible after layout", || {
        name.translate_coordinates(&view, 0, 0)
            .is_some_and(|(x, y)| {
                name.is_focus()
                    && name.allocated_width() > 1
                    && name.allocated_height() > 1
                    && x >= 0
                    && y >= 0
                    && x + name.allocated_width() <= view.allocated_width()
                    && y + name.allocated_height() <= view.allocated_height()
            })
    });
    snapshot(&shell, "window-layout-early-focus");
    let tab = button(&shell, "Distribuciones");
    tab.grab_focus();
    pump(175);
    assert!(tab.is_focus());
    shell.window.close();
    finish();
}

#[test]
#[ignore = "scripts/test-wayland --nested window_tools_compact_spanish"]
fn window_tools_compact_spanish() {
    let finish = peer();
    let shell = private_shell("tools-compact-es");
    config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    let folder = tempfile::tempdir_in("/case/fixture/home").unwrap();
    shell
        .open_project(folder.path(), "Cuaderno de campo y expediciones")
        .unwrap();
    let check = |id: &str, expected: &str| {
        let w = focus(&shell, id);
        assert_eq!(
            w.accessible().unwrap().name().as_deref(),
            Some(expected),
            "{id}"
        );
        let view = w.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
        // GTK scrolls the target into view on a frame clock. Keep the
        // full-rectangle assertion, including for a tab opened by search.
        until(&format!("scroll to focused {id}"), || {
            w.translate_coordinates(&view, 0, 0).is_some_and(|(x, y)| {
                x >= 0
                    && y >= 0
                    && w.allocated_width() > 1
                    && w.allocated_height() > 1
                    && x + w.allocated_width() <= view.allocated_width()
                    && y + w.allocated_height() <= view.allocated_height()
            })
        });
        assert_focus(&shell, id);
        let (x, y) = w.translate_coordinates(&view, 0, 0).unwrap();
        let (width, height) = (w.allocated_width(), w.allocated_height());
        let (vw, vh) = (view.allocated_width(), view.allocated_height());
        assert!(
            x >= 0 && y >= 0 && x + width <= vw && y + height <= vh,
            "{id} at ({x},{y}) size {width}×{height} outside {vw}×{vh}"
        );
    };
    shell.show_setting("snap-zones");
    pump(175);
    check("zones-enabled", "Usar zonas de ajuste personalizadas");
    assert!(field(&shell, "zones-source")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .starts_with("Se usan las zonas"));
    check("zones-layout", "Distribución activa");
    snapshot(&shell, "snap-zones-es-compact");
    check("zones-picker", "Zona seleccionada");
    check("zones-add", "Añadir zona");
    check("zones-remove", "Quitar zona");
    check("zone-x", "Izquierda (%)");
    check("zone-y", "Arriba (%)");
    check("zone-w", "Ancho (%)");
    check("zone-h", "Alto (%)");
    snapshot(&shell, "snap-zones-es-fields");
    check("zones-name", "Nombre de la distribución");
    check("zones-save", "Guardar");
    shell.show_setting("windows");
    until("inventario", || {
        named(&shell, "window-move").is_some_and(|w| w.is_sensitive())
    });
    let query = shell.settings_search.upgrade().unwrap();
    query.set_text("distribuciones de proyecto");
    query.emit_activate();
    until("búsqueda de distribuciones", || {
        button(&shell, "Distribuciones").is_focus()
    });
    check("window-layout-name", "Nombre de la distribución");
    assert!(field(&shell, "window-workspace")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .starts_with("Espacio · Cuaderno"));
    snapshot(&shell, "project-layouts-es-compact");
    field(&shell, "window-layout-name")
        .downcast::<gtk::Entry>()
        .unwrap()
        .set_text("Estudio de mapas y fotografías");
    check("window-save", "Guardar");
    activate(&shell, "window-save");
    until("distribución", || {
        named(&shell, "window-restore").is_some()
    });
    check(
        "window-restore",
        "Restaurar · Estudio de mapas y fotografías",
    );
    check(
        "window-remove-layout",
        "Quitar distribución · Estudio de mapas y fotografías",
    );
    snapshot(&shell, "project-layouts-es-saved");
    shell.show_setting("window-tools");
    ready(&shell);
    check("tool-first", "Ventana");
    check("tool-zone", "Zona de ajuste");
    snapshot(&shell, "window-tools-es-compact");
    check("tool-snap", "Mover ventana");
    check("tool-edit-zones", "Editar zonas");
    check("tool-second", "Segunda ventana");
    check("tool-group", "Agrupar");
    check("tool-tab", "Añadir pestaña");
    snapshot(&shell, "window-tools-es-tabs");
    check("tool-top", "Siempre encima");
    activate(&shell, "tool-top");
    ready(&shell);
    check("tool-opacity", "Opacidad (%)");
    check("tool-opacity-apply", "Aplicar");
    snapshot(&shell, "window-tools-es-pin");
    shell.window.close();
    finish();
}
