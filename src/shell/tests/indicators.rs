//! Drive the real GTK strip and service over a fresh daemon. The enclosing
//! KWin or COSMIC suite supplies only the display and disposable profile.
//! All bus peers connect to the explicit socket of this test's own child.
use super::*;
use crate::indicators::{attach_fixture, fixture_popup, menu_open};
use glib::Variant;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

const DBUS: &str = "org.freedesktop.DBus";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const APP: &str = "org.aster.Fixture";

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Fixture {
    _daemon: Daemon,
    _shell: Rc<Shell>,
    address: String,
    strip: gtk::Widget,
    owner: gio::DBusConnection,
}

fn peer(address: &str) -> gio::DBusConnection {
    let c = glib::MainContext::default()
        .block_on(gio::DBusConnection::for_address_future(
            address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
        ))
        .unwrap();
    c.set_exit_on_close(false);
    c
}

fn call(
    conn: &gio::DBusConnection,
    name: &str,
    path: &str,
    iface: &str,
    method: &str,
    args: Variant,
) -> Result<Variant, glib::Error> {
    glib::MainContext::default().block_on(conn.call_future(
        Some(name),
        path,
        iface,
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1500,
    ))
}

fn daemon(c: &gio::DBusConnection, method: &str, args: Variant) -> Variant {
    call(c, DBUS, "/org/freedesktop/DBus", DBUS, method, args).unwrap()
}

fn own(c: &gio::DBusConnection, name: &str) {
    assert_eq!(
        daemon(c, "RequestName", (name, 4u32).to_variant()).get::<(u32,)>(),
        Some((1,))
    );
}

fn watcher(c: &gio::DBusConnection) -> Option<String> {
    call(
        c,
        DBUS,
        "/org/freedesktop/DBus",
        DBUS,
        "GetNameOwner",
        (WATCHER,).to_variant(),
    )
    .ok()?
    .get::<(String,)>()
    .map(|v| v.0)
}

fn property(c: &gio::DBusConnection, field: &str) -> Variant {
    call(
        c,
        WATCHER,
        PATH,
        "org.freedesktop.DBus.Properties",
        "Get",
        (WATCHER, field).to_variant(),
    )
    .unwrap()
    .child_value(0)
    .as_variant()
    .unwrap()
}

fn register(c: &gio::DBusConnection, path: &str) -> Result<Variant, glib::Error> {
    call(
        c,
        WATCHER,
        PATH,
        WATCHER,
        "RegisterStatusNotifierItem",
        (path,).to_variant(),
    )
}

impl Fixture {
    fn new(profile: &str) -> Self {
        let shell = private_shell(profile);
        let strip = all_widgets(&shell)
            .into_iter()
            .find(|w| w.widget_name() == "app-indicators")
            .unwrap();
        assert!(!strip.is_visible());
        let mut daemon = Daemon(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        assert!(address.starts_with("unix:path=/tmp/dbus-"));
        let owner = peer(&address);
        own(&owner, "io.asterdesktop.Shell");
        Self {
            _daemon: daemon,
            _shell: shell,
            address,
            strip,
            owner,
        }
    }

    fn start(&self) {
        attach_fixture(&self.strip, self.address.clone());
    }

    fn icon(&self) -> Option<gtk::Button> {
        tree(&self.strip)
            .into_iter()
            .find(|w| w.widget_name() == "app-indicator" && w.is_mapped())?
            .downcast()
            .ok()
    }

    fn action(&self, label: &str) -> Option<gtk::Button> {
        let menu = fixture_popup(&self.strip)?;
        tree(&menu)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.is_mapped()
                    && b.accessible()
                        .is_some_and(|a| a.name().as_deref() == Some(label))
            })
    }
}

const APP_XML: &str = r#"<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <method name="Activate"><arg type="i"/><arg type="i"/></method>
    <method name="SecondaryActivate"><arg type="i"/><arg type="i"/></method>
    <method name="ContextMenu"><arg type="i"/><arg type="i"/></method>
    <method name="Scroll"><arg type="i"/><arg type="s"/></method>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <method name="AboutToShow"><arg type="i"/><arg type="b" direction="out"/></method>
    <method name="GetLayout">
      <arg type="i"/><arg type="i"/><arg type="as"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="Event"><arg type="i"/><arg type="s"/><arg type="v"/><arg type="u"/></method>
  </interface>
</node>"#;

#[derive(Default)]
struct App {
    tray_marks: bool,
    passive: bool,
    menu_only: bool,
    changed: bool,
    extra_rows: i32,
    disabled_tail: bool,
    anonymous: bool,
    renamed: bool,
    clicks: Vec<String>,
}

fn export(c: &gio::DBusConnection, count: usize) -> Arc<Mutex<App>> {
    let app = Arc::new(Mutex::new(App::default()));
    let xml = gio::DBusNodeInfo::for_xml(APP_XML).unwrap();
    for number in 0..count {
        let path = if number == 0 {
            "/StatusNotifierItem".into()
        } else {
            format!("/Indicator{number}")
        };
        let calls = app.clone();
        let info = app.clone();
        c.register_object(
            &path,
            &xml.lookup_interface(ITEM).unwrap(),
            move |_, _, _, _, method, _, inv| {
                calls.lock().unwrap().clicks.push(method.into());
                inv.return_value(Some(&().to_variant()));
            },
            move |_, _, _, _, property| {
                let info = info.lock().unwrap();
                if info.tray_marks {
                    let (id, title, icon) = [
                        ("blueman", "Bluetooth", "blueman-disabled"),
                        ("chrome_status_icon_1", "ChatGPT", ""),
                        ("steam", "Steam", "steam_tray"),
                    ][number];
                    match property {
                        "Status" => return "Active".to_variant(),
                        "Id" => return id.to_variant(),
                        "Title" => return title.to_variant(),
                        "IconName" => return icon.to_variant(),
                        _ => (),
                    }
                }
                match property {
                    "Status" if info.passive => "Passive".to_variant(),
                    "Status" if number == 0 => "NeedsAttention".to_variant(),
                    "Status" => "Active".to_variant(),
                    "Id" if info.anonymous => "".to_variant(),
                    "Id" => format!("test-studio-{number}").to_variant(),
                    "Title" if number == 0 => "Studio".to_variant(),
                    "Title" if number == 3 && info.renamed => "Build finished".to_variant(),
                    "Title" => format!("Service {number}").to_variant(),
                    "ItemIsMenu" => info.menu_only.to_variant(),
                    "Menu" => glib::variant::ObjectPath::try_from(if number == 0 {
                        "/Menu"
                    } else {
                        "/NO_DBUSMENU"
                    })
                    .unwrap()
                    .to_variant(),
                    "IconPixmap" => vec![(1i32, 1i32, vec![255u8, 25, 180, 220])].to_variant(),
                    "IconName" if number == 0 => "/not/an/icon.png".to_variant(),
                    _ => "folder-symbolic".to_variant(),
                }
            },
            |_, _, _, _, _, _| false,
        )
        .unwrap();
    }
    let menu = app.clone();
    c.register_object(
        "/Menu",
        &xml.lookup_interface(MENU).unwrap(),
        move |_, _, _, _, method, args, inv| {
            let mut state = menu.lock().unwrap();
            let id = args.child_value(0).get::<i32>().unwrap();
            let reply = match method {
                "AboutToShow" => {
                    state.clicks.push(format!("show {id}"));
                    (true,).to_variant()
                }
                "GetLayout" => {
                    let row = |id: i32, title: &str, extra: &str, value: Variant| {
                        (
                            id,
                            HashMap::from([("label", title.to_variant()), (extra, value)]),
                            vec![] as Vec<Variant>,
                        )
                            .to_variant()
                    };
                    let mut children = if id == 0 {
                        vec![
                            row(1, "_Options", "children-display", "submenu".to_variant()),
                            row(2, "Locked", "enabled", false.to_variant()),
                            row(3, "Hidden", "visible", false.to_variant()),
                            row(
                                4,
                                if state.changed { "Stop" } else { "Start" },
                                "enabled",
                                true.to_variant(),
                            ),
                        ]
                    } else {
                        vec![row(5, "Open _editor", "enabled", true.to_variant())]
                    };
                    if id == 0 {
                        for index in 0..state.extra_rows {
                            children.push(row(
                                10 + index,
                                &format!("Extra {index}"),
                                "enabled",
                                (!state.disabled_tail || index <= 30).to_variant(),
                            ));
                        }
                    }
                    (1u32, (id, HashMap::<String, Variant>::new(), children)).to_variant()
                }
                _ => {
                    state
                        .clicks
                        .push(format!("{} {id}", args.child_value(1).str().unwrap()));
                    ().to_variant()
                }
            };
            inv.return_value(Some(&reply));
        },
        |_, _, _, _, _| ().to_variant(),
        |_, _, _, _, _, _| false,
    )
    .unwrap();
    app
}

fn press_button(button: &gtk::Button, mouse: u32) {
    let mut event = gdk::Event::new(gdk::EventType::ButtonPress);
    event
        .downcast_mut::<gdk::EventButton>()
        .unwrap()
        .as_mut()
        .button = mouse;
    assert!(button.emit_by_name::<bool>("button-press-event", &[&event]));
}

#[test]
#[ignore = "private virtual Wayland display"]
fn app_indicators_choices_survive_only_stable_registrations() {
    let fixture = Fixture::new("indicator-choices");
    fixture.start();
    until("watcher", || watcher(&fixture.owner).is_some());
    let register_studio = |anonymous| {
        let app = peer(&fixture.address);
        own(&app, APP);
        export(&app, 1).lock().unwrap().anonymous = anonymous;
        register(&fixture.owner, APP).unwrap();
        until("registered", || {
            property(&fixture.owner, "RegisteredStatusNotifierItems")
                .get::<Vec<String>>()
                .is_some_and(|items| items.len() == 1)
        });
        app
    };
    let unregister = |app: gio::DBusConnection| {
        app.close_sync(gio::Cancellable::NONE).unwrap();
        until("unregistered", || {
            property(&fixture.owner, "RegisteredStatusNotifierItems")
                .get::<Vec<String>>()
                .is_some_and(|items| items.is_empty())
        });
        pump(70);
    };
    let shell = &fixture._shell;
    shell.show_setting("panel");
    pump(200);
    click(shell, "Items");
    let choices = || {
        tree(&named(shell, "tray-app-choices").unwrap())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
            .collect::<Vec<_>>()
    };
    let saved = || crate::config::load::<Vec<String>>("hidden-indicators");
    assert!(choices().is_empty());
    let app = register_studio(false);
    until("studio", || fixture.icon().is_some());
    // An app-provided title can include private information. Hiding the
    // icons also covers an existing Settings view without changing choices.
    shell.toggle_presentation_mode();
    assert!(choices().is_empty() && fixture.icon().is_none());
    shell.toggle_presentation_mode();
    assert!(fixture.icon().is_some() && saved().is_empty());
    let toggle = choices().pop().unwrap();
    toggle.grab_focus();
    toggle.clicked();
    assert!(toggle.is_focus() && !toggle.is_active());
    assert!(fixture.icon().is_none());
    assert_eq!(saved(), ["test-studio-0"]);
    click(shell, "Show App Icons");
    assert!(!toggle.is_sensitive());
    click(shell, "Show App Icons");
    assert!(toggle.is_sensitive() && fixture.icon().is_none());
    unregister(app);
    assert_eq!(
        choices()[0].tooltip_text().as_deref(),
        Some("test-studio-0 (closed)")
    );
    let app = register_studio(false);
    assert!(!choices()[0].is_active() && fixture.icon().is_none());
    choices()[0].clicked();
    until("studio restored", || fixture.icon().is_some());
    assert!(saved().is_empty());
    unregister(app);
    let app = register_studio(true);
    assert_eq!(
        choices()[0].tooltip_text().as_deref(),
        Some("Studio (this session)")
    );
    choices()[0].clicked();
    assert!(fixture.icon().is_none() && saved().is_empty());
    unregister(app);
    assert!(choices().is_empty());
    let app = register_studio(true);
    until("new instance visible", || fixture.icon().is_some());
    assert!(choices()[0].is_active());
    unregister(app);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] app_indicators_"]
fn app_indicators_watch_items_and_relay_user_actions() {
    let fixture = Fixture::new("indicator-app");
    let app = peer(&fixture.address);
    own(&app, APP);
    let model = export(&app, 5);
    fixture.start();
    until("watcher name", || watcher(&app).is_some());
    assert_eq!(property(&app, "ProtocolVersion").get::<i32>(), Some(0));
    assert_eq!(
        property(&app, "IsStatusNotifierHostRegistered").get::<bool>(),
        Some(true)
    );
    assert!(register(&app, "/bad path").is_err());
    // KDE can register on another connection owned by the same process.
    register(&fixture.owner, APP).unwrap();
    register(&fixture.owner, APP).unwrap();
    until("first icon", || fixture.icon().is_some());
    let icon = fixture.icon().unwrap();
    assert_eq!(icon.tooltip_text().as_deref(), Some("Studio"));
    assert!(icon.style_context().has_class("indicator-attention"));
    assert_eq!(
        icon.child()
            .unwrap()
            .downcast::<gtk::Image>()
            .unwrap()
            .storage_type(),
        gtk::ImageType::Surface
    );
    assert_eq!(
        property(&app, "RegisteredStatusNotifierItems")
            .get::<Vec<String>>()
            .unwrap(),
        [format!("{APP}/StatusNotifierItem")]
    );

    icon.clicked();
    press_button(&icon, 2);
    press_button(&icon, 3);
    until("DBusMenu layout", || fixture.action("Options").is_some());
    pump(180);
    let popup = fixture_popup(&fixture.strip).unwrap();
    assert!(popup.is_mapped());
    assert!(
        popup.allocated_height() > 115,
        "menu clipped to {}px",
        popup.allocated_height()
    );
    assert!(popup.allocated_width() >= 246);
    let frame = tree(&popup)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        .unwrap();
    let check_scroll = |overflow: bool| {
        let range = frame.vadjustment();
        assert_eq!(range.upper() > range.page_size() + 0.5, overflow);
        assert_eq!(frame.vscrollbar().unwrap().is_mapped(), overflow);
    };
    check_scroll(false);
    // A live DBusMenu can grow past the old 320px limit, overflow the
    // output, then shrink again without closing or losing a focused row.
    let first = fixture.action("Options").unwrap();
    assert!(first.is_focus());
    for (extra, overflow, disabled_tail) in [
        (9, false, false),
        (80, true, false),
        (81, true, true),
        (9, false, false),
        (0, false, false),
    ] {
        {
            let mut state = model.lock().unwrap();
            state.extra_rows = extra;
            state.disabled_tail = disabled_tail;
        }
        app.emit_signal(
            None,
            "/Menu",
            MENU,
            "LayoutUpdated",
            Some(&(2u32, 0i32).to_variant()),
        )
        .unwrap();
        until("changed DBusMenu length", || {
            tree(&popup)
                .into_iter()
                .filter(|widget| widget.widget_name() == "app-indicator-action")
                .count()
                == 3 + extra as usize
        });
        pump(185);
        if extra > 0 {
            assert!(frame.allocated_height() > 320);
        }
        check_scroll(overflow);
        assert!(first.is_focus());
        if overflow {
            let jump = |key: gdk::keys::Key| {
                let mut event = gdk::Event::new(gdk::EventType::KeyPress);
                event
                    .downcast_mut::<gdk::EventKey>()
                    .unwrap()
                    .as_mut()
                    .keyval = *key;
                assert!(popup.emit_by_name::<bool>("key-press-event", &[&event]));
                pump(130);
            };
            jump(key::End);
            let range = frame.vadjustment();
            if disabled_tail {
                // A long disabled tail must not hide the final focusable row.
                let last = fixture.action("Extra 30").unwrap();
                assert!(last.is_focus());
                let (_, y) = last.translate_coordinates(&frame, 0, 0).unwrap();
                assert!(y >= 0 && y + last.allocated_height() <= frame.allocated_height());
            } else {
                assert!(fixture.action("Extra 79").unwrap().is_focus());
                assert!(range.value() + range.page_size() >= range.upper() - 1.);
            }
            jump(key::Home);
            assert!(first.is_focus());
            assert_eq!(range.value(), range.lower());
            jump(key::Down);
            assert!(fixture.action("Start").unwrap().is_focus());
            jump(key::Up);
            assert!(first.is_focus());
        }
    }
    drop(frame);
    drop(popup);
    assert!(!fixture.action("Locked").unwrap().is_sensitive());
    assert!(fixture.action("Hidden").is_none());
    assert!(menu_open(&fixture.strip));
    assert_eq!(
        model.lock().unwrap().clicks,
        ["Activate", "SecondaryActivate", "show 0"]
    );
    let options = fixture.action("Options").unwrap();
    let old_start = fixture.action("Start").unwrap();
    options.grab_focus();
    assert!(options.is_focus());
    model.lock().unwrap().changed = true;
    app.emit_signal(
        None,
        "/Menu",
        MENU,
        "LayoutUpdated",
        Some(&(2u32, 0i32).to_variant()),
    )
    .unwrap();
    until("live layout refresh", || fixture.action("Stop").is_some());
    // The client has reused the action ID for Stop. Neither a detached
    // Start button nor the explicitly disabled row can activate it.
    assert!(!old_start.is_mapped());
    old_start.clicked();
    fixture.action("Locked").unwrap().clicked();
    pump(95);
    assert!(menu_open(&fixture.strip));
    assert_eq!(
        model.lock().unwrap().clicks,
        ["Activate", "SecondaryActivate", "show 0"]
    );
    assert_eq!(fixture.action("Options").unwrap(), options);
    assert!(options.is_focus());
    fixture.action("Options").unwrap().clicked();
    until("submenu", || fixture.action("Open editor").is_some());
    fixture.action("Open editor").unwrap().clicked();
    until("user-triggered event", || {
        model
            .lock()
            .unwrap()
            .clicks
            .ends_with(&["show 1".into(), "clicked 5".into()])
    });
    assert!(!menu_open(&fixture.strip));

    // Check passive, menu-only and client disappearance with a popup live.
    model.lock().unwrap().passive = true;
    app.emit_signal(
        None,
        "/StatusNotifierItem",
        ITEM,
        "NewStatus",
        Some(&("Passive",).to_variant()),
    )
    .unwrap();
    until("hide idle application", || !fixture.strip.is_visible());
    {
        let mut state = model.lock().unwrap();
        state.passive = false;
        state.menu_only = true;
    }
    app.emit_signal(None, "/StatusNotifierItem", ITEM, "NewMenu", None)
        .unwrap();
    until("show active application", || fixture.icon().is_some());
    fixture.icon().unwrap().clicked();
    until("menu-only item", || fixture.action("Options").is_some());
    fixture.action("Stop").unwrap().clicked();
    until("root action", || {
        model
            .lock()
            .unwrap()
            .clicks
            .last()
            .is_some_and(|s| s == "clicked 4")
    });

    for number in 1..4 {
        register(&app, &format!("/Indicator{number}")).unwrap();
    }
    until("compact overflow", || {
        tree(&fixture.strip)
            .iter()
            .any(|w| w.widget_name() == "app-indicators-more" && w.is_mapped())
    });
    assert!(fixture.strip.allocated_width() < 155);
    let visible = tree(&fixture.strip)
        .into_iter()
        .filter(|w| w.widget_name() == "app-indicator")
        .count();
    assert_eq!(visible, 3);
    button(&fixture._shell, "app-indicators-more").clicked();
    until("first extra application", || {
        fixture.action("Service 3").is_some()
    });
    let focused = fixture.action("Service 3").unwrap();
    focused.grab_focus();
    assert!(focused.is_focus());
    // A live title or icon change must not replace the focused button.
    model.lock().unwrap().renamed = true;
    app.emit_signal(None, "/Indicator3", ITEM, "NewTitle", None)
        .unwrap();
    until("updated overflow title", || {
        fixture.action("Build finished").is_some()
    });
    assert_eq!(fixture.action("Build finished").unwrap(), focused);
    assert!(focused.is_focus());
    // A new registration must update an already-open overflow menu.
    register(&app, "/Indicator4").unwrap();
    until("two extra applications", || {
        fixture.action("Service 4").is_some()
    });
    assert_eq!(fixture.action("Build finished").unwrap(), focused);
    assert!(focused.is_focus());
    press_button(&fixture.action("Service 4").unwrap(), 3);
    until("native context fallback", || {
        model
            .lock()
            .unwrap()
            .clicks
            .last()
            .is_some_and(|s| s == "ContextMenu")
    });
    fixture.icon().unwrap().clicked();
    until("open while exiting", || fixture.action("Options").is_some());
    app.close_sync(gio::Cancellable::NONE).unwrap();
    until("all app state removed", || {
        !fixture.strip.is_visible() && !menu_open(&fixture.strip)
    });
    assert!(property(&fixture.owner, "RegisteredStatusNotifierItems")
        .get::<Vec<String>>()
        .unwrap()
        .is_empty());
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] app_indicators_"]
fn app_indicators_follow_an_existing_watcher_and_release_names() {
    let fixture = Fixture::new("indicator-host");
    let service = peer(&fixture.address);
    let app = peer(&fixture.address);
    own(&app, APP);
    let _model = export(&app, 1);
    let xml = gio::DBusNodeInfo::for_xml(
        r#"<node><interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierHost"><arg type="s"/></method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    </interface></node>"#,
    )
    .unwrap();
    let hosts = Arc::new(Mutex::new(Vec::new()));
    let log = hosts.clone();
    let keys = Arc::new(Mutex::new(vec![format!("{APP}/StatusNotifierItem")]));
    let props = keys.clone();
    service
        .register_object(
            PATH,
            &xml.lookup_interface(WATCHER).unwrap(),
            move |_, _, _, _, _, args, inv| {
                log.lock()
                    .unwrap()
                    .push(args.child_value(0).str().unwrap().to_owned());
                inv.return_value(Some(&().to_variant()));
            },
            move |_, _, _, _, _| props.lock().unwrap().to_variant(),
            |_, _, _, _, _, _| false,
        )
        .unwrap();
    own(&service, WATCHER);
    fixture.start();
    until("attach to existing watcher", || fixture.icon().is_some());
    assert_eq!(watcher(&app).unwrap(), service.unique_name().unwrap());
    assert_eq!(
        hosts.lock().unwrap().as_slice(),
        [format!("org.kde.StatusNotifierHost-{}", std::process::id())]
    );
    keys.lock().unwrap().clear();
    service
        .emit_signal(
            None,
            PATH,
            WATCHER,
            "StatusNotifierItemUnregistered",
            Some(&(format!("{APP}/StatusNotifierItem"),).to_variant()),
        )
        .unwrap();
    until("watcher removal", || !fixture.strip.is_visible());
    service.close_sync(gio::Cancellable::NONE).unwrap();
    until("recover private watcher", || {
        watcher(&app).is_some_and(|id| Some(id) != service.unique_name().map(|v| v.to_string()))
    });
    register(&app, APP).unwrap();
    until("new registration", || fixture.icon().is_some());
    // A layer can be temporarily hidden while its monitor changes.
    let host = fixture.strip.toplevel().unwrap();
    host.hide();
    until("private name released on hide", || watcher(&app).is_none());
    host.show();
    until("private name restored on show", || watcher(&app).is_some());
    register(&app, APP).unwrap();
    until("resumed tray", || fixture.icon().is_some());
    fixture._shell.window.close();
    until("panel released private name", || watcher(&app).is_none());
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] app_indicators_"]
fn app_indicators_decline_a_plasma_bus() {
    let fixture = Fixture::new("indicator-guard");
    own(&fixture.owner, "org.kde.KWin");
    fixture.start();
    pump(370);
    assert!(watcher(&fixture.owner).is_none());
    assert!(!fixture.strip.is_visible());
    let names = daemon(&fixture.owner, "ListNames", ().to_variant())
        .child_value(0)
        .get::<Vec<String>>()
        .unwrap();
    assert!(!names
        .iter()
        .any(|n| n.starts_with("org.kde.StatusNotifierHost-")));
}

#[test]
#[ignore = "scripts/test-wayland app_indicators_tray_art"]
fn app_indicators_tray_art() {
    let fixture = Fixture::new("indicator-tray-art");
    let app = peer(&fixture.address);
    let model = export(&app, 3);
    model.lock().unwrap().tray_marks = true;
    fixture.start();
    until("private indicator watcher", || watcher(&app).is_some());
    for path in ["/StatusNotifierItem", "/Indicator1", "/Indicator2"] {
        register(&app, path).unwrap();
    }
    let icons = || {
        tree(&fixture.strip)
            .into_iter()
            .filter(|w| w.widget_name() == "app-indicator" && w.is_mapped())
            .map(|w| w.downcast::<gtk::Button>().unwrap())
            .collect::<Vec<_>>()
    };
    until("three tray icons", || icons().len() == 3);
    pump(160);
    crate::ui::capture_widget(&fixture.strip, "tray-art");
    for name in ["Bluetooth", "ChatGPT", "Steam"] {
        let button = icons()
            .into_iter()
            .find(|w| w.tooltip_text().as_deref() == Some(name))
            .unwrap();
        assert_eq!(button.accessible().unwrap().name().as_deref(), Some(name));
        let image = button.child().unwrap().downcast::<gtk::Image>().unwrap();
        assert_eq!(image.storage_type(), gtk::ImageType::Surface);
        assert!(image.allocated_width() >= 18);
        button.clicked();
    }
    until("all activations preserved", || {
        model
            .lock()
            .unwrap()
            .clicks
            .iter()
            .filter(|c| *c == "Activate")
            .count()
            == 3
    });
}
