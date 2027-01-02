//! Only disposable profiles. The app-placement peer implements the real
//! compositor protocol without touching the host's windows or devices.
use super::*;
use crate::config;
use serde_json::{json, Value};

fn field(shell: &Shell, id: &str) -> gtk::Widget {
    until(id, || {
        named(shell, id).is_some_and(|w| w.allocated_width() > 5 && w.allocated_height() > 5)
    });
    named(shell, id).unwrap()
}
fn enter(shell: &Shell, text: &str) {
    let input = field(shell, "timeline-name")
        .downcast::<gtk::Entry>()
        .unwrap();
    input.grab_focus();
    input.set_text(text);
}
fn history() -> Value {
    config::load("desktop-checkpoints")
}
fn no_overflow(shell: &Shell) {
    pump(220);
    let scroll = field(shell, "timeline")
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(
        !scroll.hscrollbar().unwrap().is_mapped(),
        "horizontal overflow"
    );
}
fn open(shell: &Rc<Shell>) {
    press(shell, Mod::SHIFT_MASK | Mod::SUPER_MASK, key::t);
    field(shell, "timeline-name");
    assert_eq!(opened(shell), Some(Page::Settings));
}
#[test]
#[ignore = "scripts/test-wayland desktop_time_machine"]
fn desktop_time_machine() {
    let finish = super::window_tools::peer();
    let shell = private_shell("time-machine");
    let _profile = crate::lock_profile(&config::directory()).unwrap();
    config::save(
        "launcher",
        &json!({"grid":true,"accent":"mint","pins":["private"]}),
    )
    .unwrap();
    config::save("mouse", &json!({"speed":8,"smoothing":12})).unwrap();
    open(&shell);
    enter(&shell, "Writing desk");
    assert!(field(&shell, "timeline-positions").is_sensitive());
    click(&shell, "timeline-positions");
    click(&shell, "timeline-save");
    field(&shell, "timeline-open-0");
    assert!(!history().to_string().contains("private"));
    assert!(!history().to_string().contains("instance"));
    assert_eq!(
        history()["points"][0]["arrangement"]["slots"][0]["key"]["output"],
        "DP-1"
    );
    config::save(
        "launcher",
        &json!({"grid":false,"accent":"apricot","pins":["private"]}),
    )
    .unwrap();
    config::save("mouse", &json!({"speed":18,"smoothing":18})).unwrap();
    enter(&shell, "Editing");
    click(&shell, "timeline-save");
    field(&shell, "timeline-open-1");
    no_overflow(&shell);
    screenshot(&shell, "time-machine-timeline");
    click(&shell, "timeline-open-1");
    field(&shell, "timeline-arrange");
    no_overflow(&shell);
    assert!(field(&shell, "timeline-back").is_focus());
    screenshot(&shell, "time-machine-positions");
    click(&shell, "timeline-arrange");
    let status = field(&shell, "timeline-arrange-status")
        .downcast::<gtk::Label>()
        .unwrap();
    until("one window restored", || status.text().contains("1 / 1"));
    assert!(!field(&shell, "timeline-restore").is_sensitive());
    click(&shell, "timeline-select");
    assert!(field(&shell, "timeline-restore").is_sensitive());
    click(&shell, "timeline-select");
    let id = "timeline-field-launcher:grid";
    let control = field(&shell, id);
    assert!(control
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Grid view"));
    control.grab_focus();
    assert!(control.is_focus());
    click(&shell, id);
    assert_eq!(
        field(&shell, "timeline-count")
            .downcast::<gtk::Label>()
            .unwrap()
            .text(),
        "1 setting selected"
    );
    screenshot(&shell, "time-machine-one-setting");
    let ctrl_alt = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, ctrl_alt, key::h);
    assert!(named(&shell, id).is_none());
    press(&shell, ctrl_alt, key::h);
    assert!(field(&shell, id)
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    click(&shell, "timeline-restore");
    field(&shell, "timeline-cancel");
    assert_eq!(config::load::<Value>("launcher")["grid"], false);
    click(&shell, "timeline-cancel");
    field(&shell, "timeline-open-1");
    assert!(crate::backups::startup().is_none());
    click(&shell, "timeline-open-1");
    field(&shell, id);
    click(&shell, id);
    click(&shell, "timeline-restore");
    field(&shell, "timeline-cancel");
    click(&shell, "timeline-backups");
    let pending = field(&shell, "backup-pending")
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(pending.text().contains("1 setting selected"));
    assert!(pending.text().contains("only the selected settings"));
    shell.close();
    assert!(crate::backups::startup().unwrap().contains("restored"));
    let value = config::load::<Value>("launcher");
    assert_eq!(
        value,
        json!({"grid":true,"accent":"apricot","pins":["private"]})
    );
    assert_eq!(config::load::<Value>("mouse")["speed"], 18);
    // Undo from the existing Backup & Restore page is field-limited too.
    config::save("launcher", &json!({"grid":true,"accent":"lilac"})).unwrap();
    shell.show_setting("backups");
    pump(180);
    click(&shell, "backup-undo");
    field(&shell, "backup-confirm");
    click(&shell, "backup-confirm");
    shell.close();
    assert!(crate::backups::startup().unwrap().contains("restored"));
    assert_eq!(
        config::load::<Value>("launcher"),
        json!({"grid":false,"accent":"lilac"})
    );
    let log = finish();
    assert_eq!(log.iter().filter(|r| r.get("restore").is_some()).count(), 1);
}

#[test]
#[ignore = "scripts/test-wayland desktop_time_machine_observer"]
fn desktop_time_machine_observer() {
    let shell = private_shell("time-machine-observer");
    open(&shell);
    assert!(!config::directory()
        .join("desktop-checkpoints.json")
        .exists());
    click(&shell, "timeline-auto");
    field(&shell, "timeline-open-0");
    assert_eq!(history()["automatic"], true);
    shell.close();
    pump(1800);
    let before = history()["points"].as_array().unwrap().len();
    for speed in 1..=8 {
        config::save("mouse", &json!({"speed":speed})).unwrap();
    }
    until("one coalesced point", || {
        history()["points"].as_array().unwrap().len() > before
    });
    let latest = history();
    assert_eq!(latest["points"].as_array().unwrap().len(), before + 1);
    assert_eq!(
        latest["points"][0]["settings"]["settings"]["mouse"]["speed"],
        8
    );
    open(&shell);
    field(&shell, "timeline-open-0");
    click(&shell, "timeline-auto");
    until("automatic disabled", || history()["automatic"] == false);
    config::save("mouse", &json!({"speed":20})).unwrap();
    pump(1900);
    assert_eq!(history()["points"], latest["points"]);
    click(&shell, "timeline-open-0");
    field(&shell, "timeline-earlier");
    press(&shell, Mod::empty(), key::Escape);
    assert!(field(&shell, "timeline-open-0").is_focus());
    click(&shell, "timeline-clear");
    assert!(field(&shell, "timeline-keep").is_focus());
    press(&shell, Mod::empty(), key::Escape);
    field(&shell, "timeline-open-0");
    click(&shell, "timeline-clear");
    click(&shell, "timeline-confirm-delete");
    field(&shell, "timeline-name");
    assert_eq!(history()["points"], json!([]));
    assert_eq!(history()["automatic"], false);
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland time_machine_spanish"]
fn time_machine_spanish() {
    let shell = private_shell("time-es");
    config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save("settings-window", &json!({"width":700,"height":450})).unwrap();
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    open(&shell);
    no_overflow(&shell);
    enter(&shell, "Mis ajustes de la tarde");
    screenshot(&shell, "time-machine-spanish");
    click(&shell, "timeline-save");
    field(&shell, "timeline-open-0");
    config::save("taskbar", &json!({"dock":true,"top":true})).unwrap();
    click(&shell, "timeline-open-0");
    let option = field(&shell, "timeline-field-taskbar:dock");
    option.grab_focus();
    no_overflow(&shell);
    assert!(option.is_focus());
    screenshot(&shell, "time-machine-spanish-changes");
    click(&shell, "timeline-delete");
    no_overflow(&shell);
    assert!(field(&shell, "timeline-keep").is_focus());
    click(&shell, "timeline-confirm-delete");
    field(&shell, "timeline-name");
    assert_eq!(history()["points"], json!([]));
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland alpha_seven_routes"]
fn alpha_seven_routes() {
    let shell = private_shell("routes-seven");
    let ctrl_alt = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    for (key, id) in [(key::d, "display-profiles"), (key::u, "audio-profiles")] {
        press(&shell, ctrl_alt, key);
        field(&shell, &format!("settings-page-{id}"));
    }
    open(&shell);
    enter(&shell, "Private draft");
    press(&shell, ctrl_alt, key::h);
    assert!(shell.presenting());
    assert!(named(&shell, "timeline-name").is_none());
    field(&shell, "presentation-uncover");
    press(&shell, ctrl_alt, key::h);
    assert!(!shell.presenting());
    assert_eq!(
        field(&shell, "timeline-name")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "Private draft"
    );
    shell.show_setting("presentation");
    assert!(!field(&shell, "presentation-mode")
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland time_machine_search_and_reflow"]
fn time_machine_search_and_reflow() {
    let shell = private_shell("time-machine-reflow");
    config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save("settings-window", &json!({"width":660,"height":450})).unwrap();
    shell.show_setting("panel");
    let css = gtk::CssProvider::new();
    css.load_from_data(b"#timeline, #timeline * {font-size:28px;}")
        .unwrap();
    gtk::StyleContext::add_provider_for_screen(&gdk::Screen::default().unwrap(), &css, 1000);
    let search = field(&shell, "settings-search")
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    for (q, id) in [
        ("per app volume", "audio"),
        ("volumen por aplicación", "audio"),
        ("remember app volume", "audio-profiles"),
        ("perfiles de pantalla", "display-profiles"),
        ("modo presentación", "presentation"),
    ] {
        search.grab_focus();
        search.set_text(q);
        search.emit_activate();
        field(&shell, &format!("settings-page-{id}"));
    }
    search.grab_focus();
    search.set_text("puntos de control automáticos");
    search.emit_activate();
    let auto = field(&shell, "timeline-auto");
    until("search selects automatic checkpoints", || auto.is_focus());
    assert_eq!(
        auto.accessible().unwrap().name().as_deref(),
        Some("Puntos de control automáticos")
    );
    assert!(!config::directory()
        .join("desktop-checkpoints.json")
        .exists());
    no_overflow(&shell);
    enter(&shell, "Timeline");
    click(&shell, "timeline-refresh");
    until("draft survives refresh", || {
        named(&shell, "timeline-refresh").is_some_and(|c| c.is_focus())
    });
    assert_eq!(
        field(&shell, "timeline-name")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "Timeline"
    );
    click(&shell, "timeline-auto");
    field(&shell, "timeline-open-0");
    assert_eq!(
        field(&shell, "timeline-name")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "Timeline"
    );
    click(&shell, "timeline-save");
    field(&shell, "timeline-open-1");
    let first = field(&shell, "timeline-open-0");
    first.grab_focus();
    no_overflow(&shell);
    assert!(first
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Timeline"));
    screenshot(&shell, "time-machine-double");
    click(&shell, "timeline-clear");
    no_overflow(&shell);
    assert!(field(&shell, "timeline-keep").is_focus());
    screenshot(&shell, "time-machine-double-confirm");
    // An automatic checkpoint during confirmation requires a fresh
    // decision. Keep the current history and return focus to its first row.
    use crate::backups::timeline::{update, Edit};
    let count = history()["points"].as_array().unwrap().len();
    config::save("mouse", &json!({"speed": 17})).unwrap();
    let current = update(&config::directory(), Edit::Automatic(true)).unwrap();
    assert!(current.history.automatic);
    assert_eq!(current.ids().len(), count + 1);
    let before = history();
    click(&shell, "timeline-confirm-delete");
    assert!(field(&shell, "timeline-open-0").is_focus());
    assert!(named(&shell, "timeline-confirm-delete").is_none());
    let message = field(&shell, "timeline-refreshed")
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(
        message.text(),
        "Historial actualizado. No se ha eliminado nada."
    );
    assert_eq!(history(), before);
    no_overflow(&shell);
    let scroll = message
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    let (_, y) = message.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(
        y >= 0 && y + message.allocated_height() <= scroll.allocated_height(),
        "notice at {y} must be visible with the new selection"
    );
    screenshot(&shell, "time-machine-double-refreshed");
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland time_machine_write_failure_and_navigation"]
fn time_machine_write_failure_and_navigation() {
    let shell = private_shell("time-machine-failure");
    open(&shell);
    enter(&shell, "Leave this draft alone");
    let path = config::directory().join(format!("taskbar.json.{}.tmp", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    shell.taskbar().adjust(crate::panel::Adjustment::Top);
    click(&shell, "timeline-save");
    let message = field(&shell, "timeline-status")
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(message.text().contains("still unsaved"));
    assert!(!config::directory()
        .join("desktop-checkpoints.json")
        .exists());
    std::fs::remove_dir(&path).unwrap();
    shell.taskbar().try_flush().unwrap();
    config::save("mouse", &json!({"speed":101})).unwrap();
    click(&shell, "timeline-auto");
    let auto = field(&shell, "timeline-auto")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    until("failed toggle reverted", || {
        auto.is_sensitive() && !auto.is_active() && auto.is_focus()
    });
    assert!(!config::directory()
        .join("desktop-checkpoints.json")
        .exists());
    let status = field(&shell, "timeline-status");
    assert!(status
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("No checkpoint was saved"));
    assert_eq!(
        field(&shell, "timeline-name")
            .downcast::<gtk::Entry>()
            .unwrap()
            .text(),
        "Leave this draft alone"
    );
    config::save("mouse", &json!({"speed":5})).unwrap();
    auto.clicked();
    // Deliberately close synchronously, before the worker can post back.
    shell.close();
    until("watch enabled after close", || {
        history()["automatic"] == true
    });
    pump(1750);
    config::save("mouse", &json!({"speed":27})).unwrap();
    until("background checkpoint while closed", || {
        history()["points"][0]["settings"]["settings"]["mouse"]["speed"] == 27
    });
    open(&shell);
    let auto = field(&shell, "timeline-auto")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(auto.is_active());
    auto.clicked();
    shell.close();
    until("watch disabled after close", || {
        history()["automatic"] == false
    });
    config::save("mouse", &json!({"speed":11})).unwrap();
    pump(1850);
    assert_eq!(
        history()["points"][0]["settings"]["settings"]["mouse"]["speed"],
        27
    );
}
