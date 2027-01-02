//! The fixture advertises harmless launchers only inside a private
//! desktop. Editing a list or running a preview must never execute one.
use super::*;
use std::fs;

const VISIBLE: &str = "aster-startup-editor.desktop";
const MISSING: &str = "missing-test-app.desktop";
const HELPER_ALIAS: &str = "aster-test-applet.desktop";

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
    // A Plasma setting can create a completely unrestricted launch entry.
    // Aster's own list must stay empty and leave that file untouched.
    let shared = Path::new("/case/fixture/startup-manager-config/autostart");
    fs::create_dir_all(shared).unwrap();
    let plasma = shared.join("org.kde.yakuake.desktop");
    let original = format!(
        "[Desktop Entry]\nType=Application\nName=Yakuake\nExec=/usr/bin/touch {}\n",
        mark.display()
    );
    fs::write(&plasma, &original).unwrap();
    for (id, hidden) in [(VISIBLE, false), ("aster-startup-hidden.desktop", true)] {
        fs::write(dir.join(id), format!(
            "[Desktop Entry]\nType=Application\nName=Editor Lab\nKeywords=Zebra;\nNoDisplay={hidden}\nExec=/usr/bin/touch {}\n",
            mark.display()
        )).unwrap();
    }
    let helper = root.join("blueman-applet");
    std::os::unix::fs::symlink("/usr/bin/touch", &helper).unwrap();
    fs::write(
        dir.join(HELPER_ALIAS),
        format!(
            "[Desktop Entry]\nType=Application\nName=Zebra Helper\nExec={} {}\n",
            helper.display(),
            mark.display()
        ),
    )
    .unwrap();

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
    assert!(named(&shell, "startup-scope")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .contains("KDE Plasma"));
    assert!(named(&shell, "startup-enable-org.kde.yakuake.desktop").is_none());
    assert!(named(&shell, "startup-helpers").is_some());
    assert!(named(&shell, "startup-refresh-helpers").is_none());
    for (key, title) in [
        ("nm-applet", "Wi-Fi and wired networks"),
        ("blueman-applet", "Bluetooth"),
        ("xwaylandvideobridge", "XWayland Video Bridge"),
        ("idle", "Automatic Lock"),
        ("authentication", "Authentication prompts"),
    ] {
        let status = named(&shell, &format!("startup-status-{key}")).unwrap();
        assert!(status.accessible().unwrap().name().unwrap().contains(title));
        assert_eq!(
            status.downcast::<gtk::Label>().unwrap().text(),
            "Preview only"
        );
    }
    screenshot(&shell, "startup-helpers");

    assert!(
        !path.exists(),
        "visiting settings must not create an opt-in"
    );
    click(&shell, "startup-add");
    assert!(search().is_focus());
    assert!(named(&shell, "startup-helpers").is_none());
    search().set_text("zEbRa");
    pump(120);
    assert!(named(&shell, "startup-choose-aster-startup-hidden.desktop").is_none());
    assert!(named(&shell, &format!("startup-choose-{HELPER_ALIAS}")).is_none());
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
    assert!(named(&shell, "startup-helpers").is_some());
    crate::config::write(&path, &value).unwrap();
    click(&shell, "startup-retry");
    assert_eq!(read(), value);
    assert!(button(&shell, "startup-add").is_sensitive());
    assert!(named(&shell, "startup-error").is_none());
    // A launcher can change after being added. A session helper stays
    // removable without generating a second startup request.
    shell.close();
    pump(100);
    value["apps"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"desktop_id":HELPER_ALIAS,"enabled":true}));
    crate::config::write(&path, &value).unwrap();
    show();
    assert!(!checkbox(HELPER_ALIAS).is_sensitive());
    assert!(!checkbox(HELPER_ALIAS).is_active());
    assert!(checkbox(HELPER_ALIAS)
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Managed separately by Aster"));
    click(&shell, &format!("startup-remove-{HELPER_ALIAS}"));
    value["apps"].as_array_mut().unwrap().pop();
    assert_eq!(read(), value);
    // Read-only helper rows must remain reachable when no app is
    // present to receive keyboard focus, even with larger Spanish text.
    shell.close();
    pump(120);
    crate::config::write(&path, &serde_json::json!({"apps":[]})).unwrap();
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(180);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    show();
    let scroller = named(&shell, "startup-list")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let page = named(&shell, "settings-page-startup-apps").unwrap();
    assert_eq!(
        named(&shell, "startup-status-idle")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text(),
        "Solo vista previa",
    );
    button(&shell, "startup-add").grab_focus();
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    assert!(scroller.is_focus());
    send_key(&shell, key::Page_Down);
    let adjustment = scroller.vadjustment();
    until("keyboard scroll", || adjustment.value() > 0.);
    send_key(&shell, key::End);
    until("last service", || {
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 1.
    });
    screenshot(&shell, "startup-helpers-es");
    assert_eq!(fs::read_to_string(&plasma).unwrap(), original);
    assert!(!mark.exists());
    shell.window.close();
    pump(80);
}

/// The only readable task list here is compiled into the test binary.
/// Never inspect a host or guest account, or launch a desktop app.
#[test]
#[ignore = "scripts/test-wayland [--nested] startup_insights"]
fn startup_insights() {
    let shell = private_shell_at("startup-insights-config", 860, 610);
    assert!(!crate::session::standalone());
    let dir = crate::config::directory();
    let pref = dir.join("startup-insights.json");
    let history = dir.join("startup-insights-history.json");
    let label = |id: &str| {
        named(&shell, id)
            .unwrap_or_else(|| panic!("Missing label {id}"))
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .to_string()
    };
    let show = || {
        shell.show_setting("startup-insights");
        until("Startup Insights", || {
            named(&shell, "startup-insights").is_some()
        });
        pump(150);
    };
    let enabled = || {
        named(&shell, "insights-enable")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let filter = || {
        named(&shell, "insights-filter")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    let verify_fit = |name: &str| {
        let scroll = named(&shell, name)
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let horizontal = scroll.hadjustment();
        assert!(
            horizontal.upper() <= horizontal.page_size() + 1.,
            "layout overflows {name}"
        );
    };
    shell.show_setting("startup-apps");
    until("Startup Manager link", || {
        named(&shell, "startup-open-insights").is_some()
    });
    click(&shell, "startup-open-insights");
    assert!(named(&shell, "startup-insights").is_some());
    assert!(!enabled().is_active());
    assert_eq!(
        enabled().accessible().unwrap().name().unwrap(),
        "Compare memory at sign-in"
    );
    assert!(!pref.exists() && !history.exists());
    screenshot(&shell, "startup-insights-empty");
    let signins = button(&shell, "insights-signins");
    signins.grab_focus();
    assert!(signins
        .parent()
        .unwrap()
        .child_focus(gtk::DirectionType::Right));
    assert!(button(&shell, "insights-processes").is_focus());
    if named(&shell, "insights-inspect").is_none() {
        assert!(shell.focus_host().activate_focus());
        until("keyboard switch", || {
            named(&shell, "insights-inspect").is_some()
        });
    }
    let preview = button(&shell, "insights-inspect");
    assert!(!preview.is_sensitive());
    preview.clicked();
    assert!(label("insights-process-status").contains("Previews"));
    assert!(named(&shell, "insights-filter").is_none());
    assert!(!pref.exists() && !history.exists());
    click(&shell, "insights-signins");
    let hidden = enabled();
    click(&shell, "insights-enable");
    assert!(crate::config::read::<bool>(&pref).unwrap());
    shell.start_login_apps();
    assert!(
        !history.exists(),
        "a preview collects nothing, even when enabled"
    );
    shell.close();
    pump(110);
    hidden.clicked();
    assert!(crate::config::read::<bool>(&pref).unwrap());

    crate::shell::settings::startup_apps::install_fixture();
    let original = fs::read(&history).unwrap();
    show();
    assert!(enabled().is_active());
    assert!(label("insights-total").contains("473.0 MiB"));
    assert_eq!(label("insights-change"), "-25.0");
    assert!(label("insights-startup-change").contains("-25.0 MiB"));
    let earlier = named(&shell, "insights-earlier")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    earlier.grab_focus();
    screenshot(&shell, "startup-insights-compare");
    earlier.set_active(Some(1));
    pump(120);
    assert!(
        earlier.is_focus()
            || shell
                .focus_host()
                .focused_widget()
                .is_some_and(|w| w.is_ancestor(&earlier))
    );
    assert!(named(&shell, "insights-change").is_none());
    assert!(label("insights-partial").contains("Partial reading"));
    assert!(label("insights-startup-change").contains("-11.0 MiB"));
    assert_eq!(label("insights-group-0"), "-11.0");
    assert!(named(&shell, "insights-group-5").is_none());
    assert!(label("insights-group-5-1").contains("1/3"));
    screenshot(&shell, "startup-insights-partial");
    earlier.set_active(Some(2));
    pump(80);
    assert!(named(&shell, "insights-startup-change").is_none());
    assert!(named(&shell, "insights-group-3").is_none());
    assert_eq!(label("insights-group-0"), "-8.0");
    earlier.set_active(Some(3));
    pump(80);
    assert!(label("insights-partial").contains("Scan limit"));
    assert!(named(&shell, "insights-group-0").is_none());
    assert!(named(&shell, "insights-startup-change").is_none());
    verify_fit("insights-history-list");
    click(&shell, "insights-enable");
    assert!(!crate::config::read::<bool>(&pref).unwrap());
    assert_eq!(fs::read(&history).unwrap(), original);

    click(&shell, "insights-processes");
    let inspect = button(&shell, "insights-inspect");
    assert!(inspect.is_sensitive());
    assert!(named(&shell, "insights-filter").is_none());
    inspect.grab_focus();
    click(&shell, "insights-inspect");
    until("manual snapshot", || {
        named(&shell, "insights-source-205").is_some()
    });
    assert!(inspect.is_focus());
    assert_eq!(label("insights-process-120"), "aster-desktop · PID 120");
    assert_eq!(
        label("insights-process-205"),
        "Study Notes · editor · PID 205"
    );
    assert_eq!(
        label("insights-process-206"),
        "Lumen · aster-desktop · PID 206"
    );
    assert!(label("insights-source-205").contains("Startup Manager"));
    assert!(label("insights-source-206").contains("Project Apps"));
    assert!(label("insights-source-210").contains("Trigger unknown"));
    assert!(label("insights-source-219").contains("205"));
    assert!(label("insights-process-status").contains("PSS unavailable for 1 process"));
    verify_fit("insights-process-list");
    screenshot(&shell, "startup-insights-processes");
    click(&shell, "insights-more");
    assert_eq!(label("insights-pss-250"), "PSS restricted");
    assert_eq!(
        label("insights-source-250"),
        "Other processes · Origin unknown"
    );
    assert!(named(&shell, "insights-more").is_none());
    filter().grab_focus();
    filter().set_text("lUMen");
    pump(100);
    assert!(named(&shell, "insights-source-206").is_some());
    assert!(named(&shell, "insights-source-120").is_none());
    filter().set_text("study notes");
    pump(90);
    assert!(named(&shell, "insights-source-205").is_some());
    assert!(named(&shell, "insights-source-206").is_none());
    filter().set_text("eDiToR");
    pump(130);
    let status = label("insights-process-status");
    assert!(status.contains("1 matching process") && !status.contains("1 matching processes"));
    assert!(
        named(&shell, "insights-source-205").is_some()
            && named(&shell, "insights-source-206").is_none()
    );
    click(&shell, "insights-inspect");
    assert_eq!(filter().text(), "eDiToR");
    filter().set_text("250");
    pump(120);
    assert!(named(&shell, "insights-source-250").is_some());
    assert!(named(&shell, "insights-source-205").is_none());
    click(&shell, "insights-forget");
    assert!(inspect.is_focus());
    assert!(named(&shell, "insights-filter").is_none());
    click(&shell, "insights-inspect");
    assert!(filter().text().is_empty());
    click(&shell, "insights-signins");
    click(&shell, "insights-processes");
    assert!(named(&shell, "insights-filter").is_none());
    assert_eq!(fs::read(&history).unwrap(), original);
    assert!(!crate::config::read::<bool>(&pref).unwrap());

    click(&shell, "insights-signins");
    click(&shell, "insights-clear");
    assert!(button(&shell, "insights-cancel").is_focus());
    let stale = button(&shell, "insights-erase");
    press(&shell, Mod::empty(), key::Escape);
    assert!(button(&shell, "insights-clear").is_focus());
    stale.clicked();
    assert_eq!(fs::read(&history).unwrap(), original);
    click(&shell, "insights-manager");
    assert!(named(&shell, "startup-apps").is_some());
    shell.show_setting("system");
    until("System Monitor link", || {
        named(&shell, "system-startup-insights").is_some()
    });
    click(&shell, "system-startup-insights");
    assert!(named(&shell, "startup-insights").is_some());
    let query = shell.settings_search.upgrade().unwrap();
    query.set_text("why running");
    query.emit_activate();
    until("process search result", || {
        named(&shell, "insights-inspect").is_some()
    });
    assert!(button(&shell, "insights-processes").is_focus());
    assert!(named(&shell, "insights-filter").is_none());
    query.set_text("compare logins");
    query.emit_activate();
    until("comparison search result", || {
        named(&shell, "insights-enable").is_some()
    });
    assert!(button(&shell, "insights-signins").is_focus());
    assert_eq!(fs::read(&history).unwrap(), original);
    shell.close();
    pump(120);

    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(200);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    show();
    assert_eq!(
        enabled().accessible().unwrap().name().unwrap(),
        "Comparar la memoria al iniciar sesión"
    );
    enabled().grab_focus();
    verify_fit("insights-history-list");
    screenshot(&shell, "startup-insights-es");
    named(&shell, "insights-earlier")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
        .set_active(Some(1));
    pump(90);
    let scroller = named(&shell, "insights-history-list")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(scroller.can_focus());
    scroller.grab_focus();
    send_key(&shell, key::Page_Down);
    until("scroll history", || scroller.vadjustment().value() > 0.);
    screenshot(&shell, "startup-insights-table-es");
    send_key(&shell, key::Page_Down);
    verify_fit("insights-history-list");
    screenshot(&shell, "startup-insights-groups-es");
    let query = shell.settings_search.upgrade().unwrap();
    query.set_text("por qué se está ejecutando");
    query.emit_activate();
    until("inspeccionar procesos", || {
        named(&shell, "insights-inspect").is_some()
    });
    assert!(button(&shell, "insights-processes").is_focus());
    assert!(named(&shell, "insights-filter").is_none());
    click(&shell, "insights-inspect");
    filter().grab_focus();
    filter().set_text("proyecto");
    pump(100);
    assert!(label("insights-source-206").contains("Apps del proyecto"));
    assert!(label("insights-process-status").contains("1 proceso coincidente"));
    assert!(named(&shell, "insights-source-205").is_none());
    verify_fit("insights-process-list");
    screenshot(&shell, "startup-insights-processes-es");
    click(&shell, "insights-signins");
    click(&shell, "insights-clear");
    screenshot(&shell, "startup-insights-clear-es");
    let prompt = named(&shell, "insights-confirm").unwrap();
    let (_, top) = prompt.translate_coordinates(&scroller, 0, 0).unwrap();
    assert!(
        top >= 0 && top + prompt.allocated_height() <= scroller.allocated_height(),
        "Clear question and actions must be visible, top={top}, bottom={}, available={}",
        top + prompt.allocated_height(),
        scroller.allocated_height()
    );
    click(&shell, "insights-erase");
    assert!(!history.exists());
    assert!(enabled().is_focus());
    assert_eq!(
        label("insights-status"),
        "Historial de inicio de sesión borrado."
    );
    assert!(!crate::config::read::<bool>(&pref).unwrap());

    shell.close();
    pump(80);
    crate::config::write_bytes(&pref, b"{bad").unwrap();
    crate::config::write_bytes(&history, b"{unreadable").unwrap();
    show();
    assert!(!enabled().is_sensitive());
    assert_eq!(fs::read(&pref).unwrap(), b"{bad");
    assert_eq!(fs::read(&history).unwrap(), b"{unreadable");
    click(&shell, "insights-clear");
    click(&shell, "insights-erase");
    assert!(!history.exists());
    assert_eq!(fs::read(&pref).unwrap(), b"{bad");
    shell.close();
    pump(90);
    env::set_var("ASTER_SAFE_MODE", "1");
    show();
    assert!(named(&shell, "insights-enable").is_none());
    assert!(named(&shell, "insights-processes").is_none());
    assert_eq!(fs::read(&pref).unwrap(), b"{bad");
    assert!(!history.exists());
    shell.window.close();
    pump(80);
}
