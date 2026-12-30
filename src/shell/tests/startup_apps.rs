//! The fixture advertises harmless launchers only inside a private
//! desktop. Editing a list or running a preview must never execute one.
use super::*;
use std::fs;

const VISIBLE: &str = "aster-startup-editor.desktop";
const MISSING: &str = "missing-test-app.desktop";

#[test]
#[ignore = "scripts/test-wayland [--nested] startup_manager"]
fn startup_manager() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let root = Path::new("/case/fixture/startup-manager");
    let dir = root.join("applications");
    fs::create_dir_all(&dir).unwrap();
    env::set_var("XDG_DATA_HOME", root);
    let mark = root.join("unexpected-launch");
    for (id, hidden) in [(VISIBLE, false), ("aster-startup-hidden.desktop", true)] {
        fs::write(dir.join(id), format!(
            "[Desktop Entry]\nType=Application\nName=Editor Lab\nKeywords=Zebra;\nNoDisplay={hidden}\nExec=/usr/bin/touch {}\n",
            mark.display()
        )).unwrap();
    }

    let shell = private_shell_at("startup-manager-config", 860, 610);
    assert!(!crate::session::standalone());
    let path = crate::config::directory().join("startup-apps.json");
    let read = || crate::config::read::<serde_json::Value>(&path).unwrap();
    let show = || {
        shell.show_setting("startup-apps");
        until("Startup Manager", || {
            named(&shell, "startup-apps").is_some()
        });
        pump(180);
    };
    let search = || {
        named(&shell, "startup-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    let checkbox = |id: &str| {
        named(&shell, &format!("startup-enable-{id}"))
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let choose = format!("startup-choose-{VISIBLE}");
    let check = format!("startup-enable-{VISIBLE}");
    let remove = format!("startup-remove-{VISIBLE}");

    show();
    assert!(
        !path.exists(),
        "visiting settings must not create an opt-in"
    );
    click(&shell, "startup-add");
    assert!(search().is_focus());
    search().set_text("zEbRa");
    pump(120);
    assert!(named(&shell, "startup-choose-aster-startup-hidden.desktop").is_none());
    let stale = button(&shell, &choose);
    assert!(stale
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Editor Lab"));
    search().emit_activate();
    assert!(stale.is_focus(), "Enter moves to the explicit Add action");
    assert!(!path.exists());
    click(&shell, &choose);
    assert!(checkbox(VISIBLE).is_active() && checkbox(VISIBLE).is_focus());
    assert_eq!(
        read(),
        serde_json::json!({"apps":[{"desktop_id": VISIBLE, "enabled":true}]})
    );
    stale.clicked();
    assert_eq!(read()["apps"].as_array().unwrap().len(), 1);

    // Neither a preview nor a second call may dispatch startup programs.
    shell.start_login_apps();
    shell.start_login_apps();
    pump(180);
    assert!(!mark.exists());
    assert!(named(&shell, "startup-summary").is_none());
    click(&shell, "startup-add");
    search().set_text(VISIBLE);
    pump(90);
    assert!(named(&shell, &choose).is_none(), "no duplicate entries");
    press(&shell, Mod::empty(), key::Escape);
    assert!(button(&shell, "startup-add").is_focus());
    click(&shell, &check);
    assert!(!checkbox(VISIBLE).is_active());
    assert!(checkbox(VISIBLE).is_focus());
    assert_eq!(read()["apps"][0]["enabled"], false);

    let retired = button(&shell, &remove);
    shell.close();
    pump(140);
    retired.clicked();
    assert_eq!(read()["apps"].as_array().unwrap().len(), 1);

    // A missing application remains manageable after restart. No launcher,
    // installer, browser or raw command is offered to resolve it.
    let mut value = read();
    value["apps"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"desktop_id":MISSING,"enabled":true}));
    crate::config::write(&path, &value).unwrap();
    show();
    assert!(!checkbox(VISIBLE).is_active());
    assert!(checkbox(MISSING).is_active());
    assert!(checkbox(MISSING)
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Unavailable"));
    screenshot(&shell, "startup-manager");
    click(&shell, &format!("startup-remove-{MISSING}"));
    assert!(checkbox(VISIBLE).is_focus());
    click(&shell, &remove);
    assert_eq!(read(), serde_json::json!({"apps":[]}));
    assert!(button(&shell, "startup-add").is_focus());

    click(&shell, "startup-add");
    search().set_text("startup-edItor");
    pump(90);
    fs::write(&path, b"{broken").unwrap();
    click(&shell, &choose);
    assert_eq!(fs::read(&path).unwrap(), b"{broken");
    assert!(!button(&shell, "startup-add").is_sensitive());
    assert!(named(&shell, "startup-retry").is_some());
    crate::config::write(&path, &value).unwrap();
    click(&shell, "startup-retry");
    assert_eq!(read(), value);
    assert!(button(&shell, "startup-add").is_sensitive());
    assert!(named(&shell, "startup-error").is_none());
    assert!(!mark.exists());
    shell.window.close();
    pump(80);
}
