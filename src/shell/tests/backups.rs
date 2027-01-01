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
        "lock-screen",
        "language",
        "accessibility",
    ] {
        choice(id).set_active(false);
    }
    assert!(!button(&shell, "backup-save").is_sensitive());
    for id in ["launcher", "terminal", "taskbar", "agents-window", "mouse"] {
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
    shell.show_setting("backups");
    pump(130);
    click(&shell, "backup-restore");
    click(&shell, "backup-browse");
    assert!(shell.picker_actions().is_some());
    super::settings::visit(&shell, "start");
    assert!(shell.picker_actions().is_none());
    assert!(crate::backups::startup().is_none());
    shell.close();
}
