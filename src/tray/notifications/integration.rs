//! Use two real D-Bus clients and a disposable GTK window. Never acquire a
//! name unless the private test runner supplied both HOME and the session.
use super::*;
use glib::Variant;
use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::Path,
    process::{Child, Command, Stdio},
};

const NAME: &str = "org.freedesktop.Notifications";
const OBJECT: &str = "/org/freedesktop/Notifications";

/// The enclosing test desktop may itself own org.kde.KWin. Run the service
/// on a fresh bus with no desktop peers, just as ./run --nested does.
struct PrivateBus(Child);

impl PrivateBus {
    fn start() -> (Self, String) {
        let mut bus = Self(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut address = String::new();
        BufReader::new(bus.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        (bus, address.trim_end().to_owned())
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn own_name(connection: &gio::DBusConnection, name: &str) {
    // DO_NOT_QUEUE. Only this fixture's fresh daemon is eligible.
    let result = connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name, 4u32).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1500,
            gio::Cancellable::NONE,
        )
        .unwrap();
    assert_eq!(result.get::<(u32,)>(), Some((1,)));
}

#[track_caller]
fn until(mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !check() {
        assert!(Instant::now() < deadline, "notification fixture timed out");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn pump(ms: u64) {
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(ms));
}

fn click(widget: &gtk::Widget, name: &str) -> bool {
    if widget.widget_name() == name {
        widget.downcast_ref::<gtk::Button>().unwrap().clicked();
        return true;
    }
    widget
        .downcast_ref::<gtk::Container>()
        .is_some_and(|parent| parent.children().iter().any(|child| click(child, name)))
}

fn client(address: &str) -> gio::DBusConnection {
    glib::MainContext::default()
        .block_on(gio::DBusConnection::for_address_future(
            address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
        ))
        .unwrap()
}

fn call(
    conn: &gio::DBusConnection,
    method: &str,
    parameters: Variant,
) -> Result<Variant, glib::Error> {
    glib::MainContext::default().block_on(conn.call_future(
        Some(NAME),
        OBJECT,
        NAME,
        method,
        Some(&parameters),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1500,
    ))
}

fn notify(
    conn: &gio::DBusConnection,
    replace: u32,
    title: &str,
    timeout: i32,
) -> Result<u32, glib::Error> {
    let hints = HashMap::from([
        ("transient", (timeout == 65).to_variant()),
        ("image-path", "file:///not-a-real-image".to_variant()),
        ("urgency", 1u8.to_variant()),
    ]);
    let body = match title {
        "Report exported" => "See the latest comparison in reports/summary.csv.",
        "Training finished" => "All 12 epochs completed. Validation results are ready.",
        _ => "Two files\n<em>ready</em>\u{202e}",
    };
    let request = (
        "Example Studio",
        replace,
        "https://example.invalid/ignored",
        title,
        body,
        vec!["default", "Ignored"],
        hints,
        timeout,
    )
        .to_variant();
    assert_eq!(request.type_().as_str(), "(susssasa{sv}i)");
    call(conn, "Notify", request).map(|v| v.get::<(u32,)>().unwrap().0)
}

/// Reproduce the launcher's private directory checks before GTK starts.
/// The placeholder socket is used only for path validation. GTK later
/// connects to the fixture's actual Wayland display and private bus.
fn startup(address: &str) -> Rc<Notifications> {
    let host = Path::new("/case/fixture/runtime");
    let inner = tempfile::Builder::new()
        .prefix("aster.")
        .rand_bytes(8)
        .tempdir_in(host)
        .unwrap();
    fs::set_permissions(inner.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let _socket = UnixListener::bind(inner.path().join("wayland-test")).unwrap();
    let vars = [
        ("DBUS_SESSION_BUS_ADDRESS", address),
        ("ASTER_PRIVATE_BUS", address),
        ("ASTER_NESTED", "1"),
        ("ASTER_HOST_RUNTIME_DIR", host.to_str().unwrap()),
        ("XDG_RUNTIME_DIR", inner.path().to_str().unwrap()),
        ("WAYLAND_DISPLAY", "wayland-test"),
        ("COSMIC_BACKEND", "winit"),
    ];
    let original = vars.map(|(key, _)| (key, env::var_os(key)));
    for (key, value) in vars {
        env::set_var(key, value);
    }
    assert_eq!(Notifications::new(false).status.get(), Status::Inactive);
    env::set_var("ASTER_PRIVATE_BUS", "different");
    assert_eq!(Notifications::new(true).status.get(), Status::Inactive);
    env::set_var("ASTER_PRIVATE_BUS", address);
    let service = Notifications::new(true);
    assert_eq!(service.status.get(), Status::Starting);
    for (key, previous) in original {
        match previous {
            Some(value) => env::set_var(key, value),
            None => env::remove_var(key),
        }
    }
    service
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] tray::notifications"]
fn private_notifications() {
    for (key, value) in [
        ("ASTER_PRIVATE_TRAY_TEST", "1"),
        ("HOME", "/case/fixture/home"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("ASTER_TEST_OUTPUT", "/case/results"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(
            env::var(key).as_deref(),
            Ok(value),
            "use scripts/test-wayland"
        );
    }
    let (_bus, address) = PrivateBus::start();
    let missing = startup(&address);
    gtk::init().unwrap();
    crate::install_styles();
    // A matching launch marker without this process's application name
    // cannot start the service. A KWin bus is ineligible even with both.
    until(|| missing.status.get() != Status::Starting);
    assert_eq!(missing.status.get(), Status::Unavailable);
    let application = client(&address);
    own_name(&application, "io.asterdesktop.Shell");
    let kwin = client(&address);
    own_name(&kwin, "org.kde.KWin");
    let excluded = Notifications::start(Some(address.clone()));
    until(|| excluded.status.get() != Status::Starting);
    assert_eq!(excluded.status.get(), Status::Inactive);
    assert!(call(&application, "GetCapabilities", ().to_variant()).is_err());
    kwin.close_sync(gio::Cancellable::NONE).unwrap();
    let service = Notifications::start(Some(address.clone()));
    let count = Rc::new(Cell::new(99));
    let banners = Rc::new(RefCell::new(Vec::new()));
    service.connect_count(glib::clone!(@strong count => move |n| count.set(n)));
    service.connect_toast(
        glib::clone!(@strong banners => move |title, body, timeout| {
            banners.borrow_mut().push((title.to_owned(), body.to_owned(), timeout));
        }),
    );
    assert_eq!(count.get(), 0);
    until(|| service.status.get() != Status::Starting);
    assert_eq!(service.status.get(), Status::Ready);
    let competitor = Notifications::start(Some(address.clone()));
    until(|| competitor.status.get() != Status::Starting);
    assert_eq!(competitor.status.get(), Status::Occupied);

    let sender = client(&address);
    let stranger = client(&address);
    let signals = Rc::new(RefCell::new(Vec::new()));
    let subscription = sender.signal_subscribe(
        None,
        Some(NAME),
        Some("NotificationClosed"),
        Some(OBJECT),
        None,
        gio::DBusSignalFlags::NONE,
        glib::clone!(@strong signals => move |_,_,_,_,_,params| {
            signals.borrow_mut().push(params.get::<(u32,u32)>().unwrap());
        }),
    );
    let info = call(&sender, "GetServerInformation", ().to_variant()).unwrap();
    assert_eq!(info.child_value(0).str(), Some("Aster Desktop"));
    let caps = call(&sender, "GetCapabilities", ().to_variant()).unwrap();
    assert_eq!(caps.get::<(Vec<String>,)>().unwrap().0, ["body"]);

    let id = notify(&sender, 0, "Build running", 300).unwrap();
    until(|| count.get() == 1 && banners.borrow().len() == 1);
    assert_eq!(banners.borrow()[0].1, "Two files <em>ready</em>");
    assert_eq!(notify(&sender, id, "Build complete", 0).unwrap(), id);
    assert!(notify(&stranger, id, "Unrelated", 0).is_err());
    assert!(call(&stranger, "CloseNotification", (id,).to_variant()).is_err());
    pump(360);
    assert!(signals.borrow().is_empty());
    assert_eq!(count.get(), 1);
    assert_eq!(banners.borrow().len(), 2);
    call(&sender, "CloseNotification", (id,).to_variant()).unwrap();
    until(|| count.get() == 0 && signals.borrow().contains(&(id, 3)));
    assert_eq!(banners.borrow().last().unwrap().2, 0);
    assert!(call(&sender, "CloseNotification", (id,).to_variant()).is_err());

    let transient = notify(&sender, 0, "Transient", 65).unwrap();
    until(|| signals.borrow().contains(&(transient, 1)) && count.get() == 0);
    assert!(service.inbox.borrow().entries.is_empty());
    let expired = notify(&sender, 0, "Report exported", 100).unwrap();
    until(|| signals.borrow().contains(&(expired, 1)) && count.get() == 1);

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(500, 385);
    let container = ui::vbox(0);
    container.style_context().add_class("surface");
    container.add(&service.center(None));
    window.add(&container);
    window.show_all();
    until(|| window.is_mapped() && count.get() == 0);
    let view = service.open_view().unwrap();
    assert_eq!(view.rows.children().len(), 1);
    view.silent.set_active(true);
    window.hide();
    pump(80);
    let total = banners.borrow().len();
    let silent = notify(&sender, 0, "Training finished", 0).unwrap();
    until(|| count.get() == 1);
    assert_eq!(banners.borrow().len(), total);
    window.show();
    until(|| count.get() == 0 && view.rows.children().len() == 2);
    assert!(view.silent.is_active());
    assert!(view.clear.is_sensitive());
    pump(390);
    window.check_resize();
    assert!(container.preferred_width().0 <= 500 && container.preferred_height().0 <= 385);
    let surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        window.allocated_width(),
        window.allocated_height(),
    )
    .unwrap();
    window.draw(&cairo::Context::new(&surface).unwrap());
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    surface
        .write_to_png(
            &mut fs::File::create(format!("/case/results/{mode}-notifications.png")).unwrap(),
        )
        .unwrap();
    // New arrivals in an open center are already seen. Even after DND
    // is switched off, do not cover this view with a duplicate banner.
    view.silent.set_active(false);
    let focused = view.items.borrow()[&expired].dismiss.clone();
    focused.grab_focus();
    assert!(focused.is_focus());
    let incoming = notify(&sender, 0, "Another result", 0).unwrap();
    until(|| view.rows.children().len() == 3);
    // A progress update replaces precisely one row. Another row keeps
    // the same live GTK widget through insertion, update and removal.
    let old = view.items.borrow()[&incoming].dismiss.clone();
    assert_eq!(
        notify(&sender, incoming, "Result updated", 0).unwrap(),
        incoming
    );
    until(|| !old.is_mapped() && view.rows.children().len() == 3);
    assert!(focused.is_mapped() && focused.is_focus());
    assert_eq!(
        view.rows.children()[0],
        *view.items.borrow()[&incoming]
            .item
            .upcast_ref::<gtk::Widget>()
    );
    assert_eq!(count.get(), 0);
    assert_eq!(banners.borrow().len(), total);
    assert!(click(
        view.rows.upcast_ref(),
        &format!("notification-dismiss-{incoming}")
    ));
    until(|| signals.borrow().contains(&(incoming, 2)) && view.rows.children().len() == 2);
    assert!(focused.is_mapped() && focused.is_focus());
    view.clear.clicked();
    until(|| signals.borrow().contains(&(silent, 2)) && service.inbox.borrow().entries.is_empty());
    assert_eq!(signals.borrow().len(), 5, "each active ID closes only once");
    sender.signal_unsubscribe(subscription);
    window.close();
    drop(view);
    drop(container);
    drop(window);
    drop(service);
    pump(100);
    assert!(
        call(&sender, "GetCapabilities", ().to_variant()).is_err(),
        "server name must be released"
    );
    assert_eq!(
        competitor.status.get(),
        Status::Occupied,
        "never queued behind another server"
    );
}
