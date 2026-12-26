//! Launch real disposable desktop entries under the private Wayland bus.
//! No profile, program or window list from the caller is consulted.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn fixture_app(id: &str, exec: &str, dbus: bool) {
    let apps = glib::user_data_dir().join("applications");
    fs::create_dir_all(&apps).unwrap();
    fs::write(
        apps.join(format!("{id}.desktop")),
        format!("[Desktop Entry]\nType=Application\nName={id}\nIcon=web-browser\nExec={exec}\nDBusActivatable={dbus}\n"),
    ).unwrap();
}

fn launch(strip: &Tasks, id: &str) {
    let apps = strip.launcher.apps();
    let app = apps
        .iter()
        .find(|app| app.id == format!("{id}.desktop"))
        .unwrap();
    strip
        .launcher
        .launch(app, &strip.root.display(), &[])
        .unwrap();
}

fn labels(strip: &Tasks) -> Vec<String> {
    buttons(&strip.content)
        .iter()
        .map(|b| {
            let hint = b.tooltip_text().unwrap();
            assert_eq!(b.accessible().unwrap().name().unwrap(), hint);
            hint.to_string()
        })
        .collect()
}

fn preview(case: &str) -> (gtk::Window, Rc<Tasks>) {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok("/case/fixture/runtime")
    );
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    assert!(env::var_os("ASTER_TEST_MODE").is_none());
    // The complete suite shares one temporary home. Keep each case's
    // installed entries and saved pins separate even when run in order.
    let base = Path::new("/case/fixture/launches").join(case);
    env::set_var("XDG_CONFIG_HOME", base.join("config"));
    env::set_var("XDG_DATA_HOME", base.join("data"));
    gtk::init().unwrap();
    crate::install_styles();
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    host.set_default_size(820, 480);
    let launcher = Launcher::new();
    let strip = Tasks::new(&launcher, Windows::new(false));
    strip.preview_apps(true);
    strip.root.set_halign(gtk::Align::Start);
    strip.root.set_valign(gtk::Align::End);
    host.add(&strip.root);
    host.show_all();
    pump(180);
    (host, strip)
}

#[test]
#[ignore = "scripts/test-wayland preview_launched_apps"]
fn preview_launched_apps() {
    let (host, strip) = preview("browser");
    let helper = glib::user_data_dir().join("mock-browser");
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    // Like a single-instance browser, the second launch exits immediately
    // while the process which accepted the first request keeps running.
    fs::write(&helper, "#!/bin/sh\ncd \"$XDG_DATA_HOME\" || exit 1\nif test -f started; then touch handed-off; exit; fi\ntouch started\nexec /usr/bin/sleep 2\n").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    fixture_app("LocalBrowser", helper.to_str().unwrap(), false);
    for id in ["One", "Two", "Three", "Four"] {
        fixture_app(id, "/usr/bin/true", false);
    }

    let browser = "LocalBrowser.desktop";
    launch(&strip, "LocalBrowser");
    until(|| {
        labels(&strip) == ["LocalBrowser · Running on the host desktop"]
            && helper.with_file_name("started").exists()
    });
    let tile = buttons(&strip.content)[0].clone();
    tile.clicked();
    until(|| helper.with_file_name("handed-off").exists());
    pump(110);
    assert_eq!(
        buttons(&strip.content),
        [tile],
        "relaunches retain the live tile"
    );
    assert!(strip.project_windows().is_none());
    assert!(strip.live.borrow().is_empty() && strip.windows.list().is_empty());
    assert!(strip.launcher.set_pin(browser, true));
    strip.style(31, false, false, true, 300);
    pump(110);
    assert_eq!(
        labels(&strip),
        ["LocalBrowser · Running on the host desktop"]
    );
    until(|| labels(&strip) == ["LocalBrowser"]);
    assert!(strip.launcher.set_pin(browser, false));
    assert!(strip.tiles.borrow().is_empty());

    // Short handoffs leave a bounded set of unconfirmed shortcuts, not
    // phantom active windows. Repeating One should evict Two, not One.
    for id in ["One", "Two", "Three", "One", "Four"] {
        launch(&strip, id);
        let expected = format!("{id} · Recently opened on the host desktop");
        until(|| labels(&strip).last() == Some(&expected));
    }
    assert_eq!(
        labels(&strip)
            .iter()
            .map(|s| s.split_once(' ').unwrap().0)
            .collect::<Vec<_>>(),
        ["Three", "One", "Four"]
    );
    // Existing accessible names must follow language changes. Only the
    // status suffix belongs to Aster. The installed app name is literal.
    let existing = buttons(&strip.content)[0].clone();
    for language in ["spanish", "english"] {
        crate::config::save("language", &serde_json::json!({"language": language})).unwrap();
        crate::locale::initialize();
        strip.refresh_language();
        assert_eq!(buttons(&strip.content)[0], existing);
        if language == "spanish" {
            assert_eq!(
                labels(&strip)[0],
                "Three · Abierta recientemente en el escritorio anfitrión"
            );
            assert_eq!(
                strip.next.accessible().unwrap().name().unwrap(),
                "Desplazar las tareas a la derecha"
            );
        }
    }
    let menu = context(&strip, &buttons(&strip.content)[0]);
    action(&menu, "Dismiss Shortcut");
    assert_eq!(labels(&strip).len(), 2);
    assert!(strip.launcher.set_pin(browser, true));
    strip.preview_apps(false);
    launch(&strip, "Two");
    pump(130);
    assert_eq!(labels(&strip), ["LocalBrowser"]);
    strip.preview_apps(true);
    pump(90);
    assert_eq!(
        labels(&strip),
        ["LocalBrowser"],
        "no historical launches are restored"
    );
    // Unlike a redundant monitor notification, a real uninstall and
    // reinstall must update the pin without dropping its saved position.
    let missing = || {
        buttons(&strip.content)[0]
            .style_context()
            .has_class("missing")
    };
    fs::remove_file(glib::user_data_dir().join("applications").join(browser)).unwrap();
    until(missing);
    fixture_app("LocalBrowser", "/usr/bin/true", false);
    until(|| !missing());
    assert_eq!(labels(&strip), ["LocalBrowser"]);
    host.close();
}

const BUS: &str = "org.freedesktop.DBus";

fn own(bus: &gio::DBusConnection, name: &str, claim: bool) {
    let (method, args) = if claim {
        ("RequestName", (name, 4u32).to_variant())
    } else {
        ("ReleaseName", (name,).to_variant())
    };
    let result = bus
        .call_sync(
            Some(BUS),
            "/org/freedesktop/DBus",
            BUS,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1500,
            None::<&gio::Cancellable>,
        )
        .unwrap();
    assert_eq!(result.get::<(u32,)>(), Some((1,)));
}

#[test]
#[ignore = "scripts/test-wayland preview_dbus_activations"]
fn preview_dbus_activations() {
    let (host, strip) = preview("services");
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).unwrap();
    let api = "org.freedesktop.Application";
    let xml = gio::DBusNodeInfo::for_xml(r#"<node><interface name="org.freedesktop.Application"><method name="Activate"><arg type="a{sv}" direction="in"/></method></interface></node>"#).unwrap();
    let names = [
        "test.aster.One",
        "test.aster.Two",
        "test.aster.Three",
        "test.aster.Four",
    ];
    for name in names {
        fixture_app(name, "/usr/bin/false", true);
        own(&bus, name, true);
        bus.register_object(
            &format!("/{}", name.replace('.', "/")),
            &xml.lookup_interface(api).unwrap(),
            |_, _, _, _, _, _, invocation| invocation.return_value(Some(&().to_variant())),
            |_, _, _, _, _| false.to_variant(),
            |_, _, _, _, _, _| false,
        )
        .unwrap();
    }
    pump(110);
    assert!(
        labels(&strip).is_empty(),
        "unrelated services do not become tasks"
    );
    for name in names {
        launch(&strip, name);
    }
    until(|| {
        labels(&strip).len() == names.len()
            && labels(&strip)
                .iter()
                .all(|s| s.ends_with("Running on the host desktop"))
    });
    for name in names {
        own(&bus, name, false);
    }
    until(|| labels(&strip).is_empty());
    // The built-in Lumen has a known GApplication name even on an
    // uninstalled source checkout without an entry in the app catalog.
    own(&bus, crate::lumen::APP_ID, true);
    until(|| labels(&strip) == ["Lumen · Running on the host desktop"]);
    own(&bus, crate::lumen::APP_ID, false);
    until(|| labels(&strip).is_empty());
    host.close();
}

#[test]
#[ignore = "scripts/test-wayland preview_lumen_viewer"]
fn preview_lumen_viewer() {
    let (host, strip) = preview("lumen");
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).unwrap();
    own(&bus, crate::SHELL_ID, true);
    fixture_app("DemoViewer", "/usr/bin/sleep 1.5", false);

    // Even a correctly-shaped, directed signal without the Lumen well-known
    // name must have no effect. A viewer launch is never a window request.
    bus.emit_signal(
        Some(crate::SHELL_ID),
        crate::lumen::APP_PATH,
        crate::lumen::APP_ID,
        crate::lumen::HANDLER_LAUNCHED,
        Some(&("DemoViewer.desktop", std::process::id() as i32).to_variant()),
    )
    .unwrap();
    pump(110);
    assert!(labels(&strip).is_empty());
    let lumen = gio::Application::new(Some(crate::lumen::APP_ID), gio::ApplicationFlags::empty());
    lumen.set_default();
    lumen.register(None::<&gio::Cancellable>).unwrap();
    until(|| labels(&strip) == ["Lumen · Running on the host desktop"]);
    let apps = strip.launcher.apps();
    let handler = apps
        .iter()
        .find(|app| app.id == "DemoViewer.desktop")
        .unwrap();
    let context = crate::lumen::handler_context(&host.display());
    handler.info.launch(&[], context.as_ref()).unwrap();
    until(|| {
        labels(&strip)
            .iter()
            .any(|name| name == "DemoViewer · Running on the host desktop")
    });
    until(|| labels(&strip) == ["Lumen · Running on the host desktop"]);
    // Disabling launch feedback detaches even a still-running Lumen instance.
    strip.preview_apps(false);
    assert!(labels(&strip).is_empty());
    host.close();
}
