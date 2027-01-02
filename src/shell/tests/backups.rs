//! Check export, native chooser lifetime and review using real Settings.
//! The tests run entirely inside the disposable Wayland namespace.
use super::*;
use crate::config;
use serde_json::{json, Value};

#[test]
#[ignore = "scripts/test-wayland [--cosmic] portable_preferences"]
fn portable_preferences() {
    let shell = private_shell("portable-preferences");
    // The same lock used by normal first-run initialization surrounds
    // the explicit simulated restarts below. Tests don't restart the
    // compositor and never write the session outside this private profile.
    let _profile = crate::lock_profile(&config::directory()).unwrap();
    config::save(
        "launcher",
        &json!({"accent":"mint","favorites":["fixture-private"]}),
    )
    .unwrap();
    config::save("terminal", &json!({"height":65})).unwrap();
    config::save("mouse", &json!({"speed":-20,"smoothing":21})).unwrap();
    config::save("taskbar", &json!({"dock":true})).unwrap();
    config::save("alt-tab", &json!({"carousel":false,"live_previews":true})).unwrap();
    config::save("canvas", &json!({"zoom":80,"titles":false})).unwrap();
    config::save(
        "lumen-transfers",
        &json!({"limit_mib":8,"history":true,"recovery":true}),
    )
    .unwrap();
    config::save("browser-downloads", &json!({"enabled":false})).unwrap();
    let path = Path::new("/case/fixture/home/portable-preferences.json");
    let entry = || {
        named(&shell, "backup-path")
            .unwrap()
            .downcast::<gtk::Entry>()
            .unwrap()
    };
    let choice = |id: &str| {
        named(&shell, &format!("backup-check-{id}"))
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let status = || {
        named(&shell, "backup-notice")
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .unwrap_or_default()
    };
    let review = || {
        click(&shell, "backup-restore");
        entry().set_text("~/portable-preferences.json");
        click(&shell, "backup-review");
        until("backup review", || {
            named(&shell, "backup-confirm").is_some()
        });
    };
    shell.show_setting("backups");
    pump(230);
    assert!(entry().text().starts_with("~/aster-settings-"));
    screenshot(&shell, "backups");
    for id in [
        "wallpaper",
        "launcher",
        "terminal",
        "taskbar",
        "agents-window",
        "desktop-effects",
        "switching-effects",
        "appearance",
        "mouse",
        "lumen-views",
        "canvas",
        "lumen-transfers",
        "lock-screen",
        "language",
        "accessibility",
    ] {
        choice(id).set_active(false);
    }
    assert!(!button(&shell, "backup-save").is_sensitive());
    for id in [
        "launcher",
        "terminal",
        "taskbar",
        "agents-window",
        "mouse",
        "canvas",
        "lumen-transfers",
        "switching-effects",
    ] {
        choice(id).set_active(true);
    }
    assert!(button(&shell, "backup-save").is_sensitive());
    choice("wallpaper").set_active(false);
    click(&shell, "backup-browse");
    assert!(shell.picker_actions().is_some());
    press(&shell, Mod::empty(), key::Escape);
    pump(100);
    assert!(shell.picker_actions().is_none());
    assert!(!choice("wallpaper").is_active());
    entry().set_text("~/portable-preferences.json");
    click(&shell, "backup-save");
    until("saved backup", || status().contains("Backup saved"));
    let data = std::fs::read_to_string(path).unwrap();
    assert!(!data.contains("fixture-private"));
    assert!(!data.contains("wallpaper"));
    let settings = &serde_json::from_str::<Value>(&data).unwrap()["settings"];
    assert_eq!(settings["canvas"]["zoom"], 80);
    assert_eq!(settings["alt-tab"]["carousel"], false);
    assert!(settings["alt-tab"].get("live_previews").is_none());
    assert_eq!(settings["lumen-transfers"]["limit_mib"], 8);
    assert!(settings["lumen-transfers"].get("history").is_none());
    assert!(settings["lumen-transfers"].get("recovery").is_none());
    assert!(settings.get("browser-downloads").is_none());
    click(&shell, "backup-save");
    until("existing file refusal", || {
        status().contains("already exists")
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), data);

    config::save(
        "launcher",
        &json!({"accent":"sky","pins":["fixture-private"]}),
    )
    .unwrap();
    config::save("terminal", &json!({"height":51})).unwrap();
    config::save("mouse", &json!({"speed":15,"smoothing":21})).unwrap();
    config::save("canvas", &json!({"zoom":140,"titles":false})).unwrap();
    config::save("alt-tab", &json!({"carousel":true,"live_previews":false})).unwrap();
    let local = json!({"limit_mib":0,"history":false,"recovery":false});
    config::save("lumen-transfers", &local).unwrap();
    review();
    assert!(named(&shell, "backup-check-wallpaper").is_none());
    let diff = |id: &str| {
        named(&shell, &format!("backup-diff-{id}"))
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    assert_eq!(diff("launcher"), "1 change");
    assert_eq!(diff("terminal"), "1 change");
    assert_eq!(diff("mouse"), "1 change");
    assert_eq!(diff("taskbar"), "Matches");
    for id in ["canvas", "lumen-transfers", "switching-effects"] {
        assert_eq!(diff(id), "1 change", "{id}");
    }
    screenshot(&shell, "backup-review");
    click(&shell, "backup-confirm");
    assert!(named(&shell, "backup-pending").is_some());
    click(&shell, "backup-cancel");
    assert!(crate::backups::startup().is_none());
    review();
    choice("terminal").set_active(false);
    click(&shell, "backup-confirm");
    let menu = || config::load::<Value>("launcher");
    assert_eq!(menu()["accent"], "sky");
    shell.close();
    assert!(crate::backups::startup().unwrap().contains("restored"));
    assert_eq!(menu()["accent"], "mint");
    assert_eq!(config::load::<Value>("mouse")["speed"], -20);
    assert_eq!(menu()["pins"], json!(["fixture-private"]));
    assert_eq!(config::load::<Value>("terminal")["height"], 51);
    assert_eq!(config::load::<Value>("canvas")["zoom"], 80);
    assert_eq!(config::load::<Value>("alt-tab")["carousel"], false);
    assert_eq!(config::load::<Value>("alt-tab")["live_previews"], false);
    let mut changed = local.clone();
    changed["limit_mib"] = json!(8);
    assert_eq!(config::load::<Value>("lumen-transfers"), changed);
    assert_eq!(config::load::<Value>("browser-downloads")["enabled"], false);
    assert!(crate::backups::startup().is_none());

    // The compact view must also expose the undo action, and selecting
    // a new page must tear down an open chooser without staging anything.
    config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    shell.show_setting("backups");
    pump(190);
    screenshot(&shell, "backups-compact");
    let view = button(&shell, "backup-save")
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(!view.hscrollbar().unwrap().is_mapped());
    click(&shell, "backup-undo");
    until("undo comparison", || {
        named(&shell, "backup-confirm").is_some()
    });
    click(&shell, "backup-confirm");
    shell.close();
    assert!(crate::backups::startup().unwrap().contains("restored"));
    assert_eq!(menu()["accent"], "sky");
    assert_eq!(config::load::<Value>("mouse")["speed"], 15);
    assert_eq!(config::load::<Value>("canvas")["zoom"], 140);
    assert_eq!(config::load::<Value>("alt-tab")["carousel"], true);
    assert_eq!(config::load::<Value>("alt-tab")["live_previews"], false);
    assert_eq!(config::load::<Value>("lumen-transfers"), local);
    shell.show_setting("backups");
    pump(130);
    click(&shell, "backup-restore");
    click(&shell, "backup-browse");
    assert!(shell.picker_actions().is_some());
    super::settings::visit(&shell, "start");
    assert!(shell.picker_actions().is_none());
    assert!(crate::backups::startup().is_none());
    shell.close();

    // The comparison is read on a worker, but the display language
    // belongs to the main thread. Check the three grouped controls at
    // larger text, including the meaning of a zero transfer limit.
    config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.show_setting("backups");
    pump(150);
    review();
    let canvas = choice("canvas");
    canvas.grab_focus();
    pump(150);
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert_eq!(
        (frame.allocated_width(), frame.allocated_height()),
        (700, 450)
    );
    assert!(canvas.is_focus());
    assert_eq!(
        canvas.accessible().unwrap().description().as_deref(),
        Some("Zoom, títulos de ventanas y animación")
    );
    let view = canvas
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(!view.hscrollbar().unwrap().is_mapped());
    screenshot(&shell, "backup-review-compact-es");
    let details = all_widgets(&shell)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|w| w.label().as_deref() == Some("Comparar con los ajustes guardados"))
        .unwrap();
    details.set_expanded(true);
    let text = tree(&details)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = text.buffer().unwrap();
    let rows = buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .unwrap();
    for choice in [
        "Zoom inicial",
        "Carrusel 3D",
        "Clásico",
        "Sin límite de velocidad",
        "8 MiB/s",
    ] {
        assert!(rows.contains(choice), "{choice} missing in {rows}");
    }
    assert!(!rows.contains("fixture-private"));
    assert!(crate::backups::startup().is_none());
    shell.close();
}
