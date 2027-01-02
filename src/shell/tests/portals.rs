//! Real GIO signals and file-descriptor passing, but an isolated session
//! bus, fake chooser, and socket pair. No screen or host portal is touched.
//! Run scripts/test-wayland [--cosmic] portal_controls.
use super::*;
use crate::portals::TestSession;
use glib::{
    variant::{Handle, ObjectPath},
    Variant,
};
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const SHOT: &str = "org.freedesktop.portal.Screenshot";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const API: &str = r#"<node>
    <interface name="org.freedesktop.host.portal.Registry">
        <method name="Register"><arg type="s"/><arg type="a{sv}"/></method>
    </interface>
    <interface name="org.freedesktop.portal.Screenshot">
        <property name="version" type="u" access="read"/>
        <method name="Screenshot"><arg type="s"/><arg type="a{sv}"/><arg type="o" direction="out"/></method>
    </interface>
    <interface name="org.freedesktop.portal.ScreenCast">
        <property name="version" type="u" access="read"/>
        <property name="AvailableSourceTypes" type="u" access="read"/>
        <method name="CreateSession"><arg type="a{sv}"/><arg type="o" direction="out"/></method>
        <method name="SelectSources"><arg type="o"/><arg type="a{sv}"/><arg type="o" direction="out"/></method>
        <method name="Start"><arg type="o"/><arg type="s"/><arg type="a{sv}"/><arg type="o" direction="out"/></method>
        <method name="OpenPipeWireRemote"><arg type="o"/><arg type="a{sv}"/><arg type="h" direction="out"/></method>
    </interface>
    <interface name="org.freedesktop.portal.Request"><method name="Close"/></interface>
    <interface name="org.freedesktop.portal.Session"><method name="Close"/></interface>
</node>"#;
type Dict = HashMap<String, Variant>;

#[derive(Default, Clone, Copy, PartialEq)]
enum Response {
    #[default]
    Accept,
    Cancel,
    Hold,
    ForeignPath,
    RejectRegistration,
}

#[derive(Default)]
struct Trace {
    response: Response,
    requests_closed: usize,
    sessions_closed: usize,
    calls: Vec<String>,
    clients: HashSet<String>,
    latest: String,
    session: String,
    peer: Option<UnixStream>,
    invalid: bool,
    old_version: bool,
}

struct Bus {
    daemon: Child,
    owner: gio::DBusConnection,
    trace: Arc<Mutex<Trace>>,
    session: TestSession,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn register_close(
    bus: &gio::DBusConnection,
    path: &str,
    name: &'static str,
    state: Arc<Mutex<Trace>>,
) {
    let xml = gio::DBusNodeInfo::for_xml(API).unwrap();
    bus.register_object(
        path,
        &xml.lookup_interface(name).unwrap(),
        move |_, _, _, _, _, _, inv| {
            let mut trace = state.lock().unwrap();
            if name == REQUEST {
                trace.requests_closed += 1;
            } else {
                trace.sessions_closed += 1;
            }
            inv.return_value(Some(&().to_variant()));
        },
        |_, _, _, _, _| false.to_variant(),
        |_, _, _, _, _, _| false,
    )
    .unwrap();
}

fn respond(
    bus: gio::DBusConnection,
    sender: &str,
    method: &str,
    args: Variant,
    invocation: gio::DBusMethodInvocation,
    state: &Arc<Mutex<Trace>>,
) {
    let mut trace = state.lock().unwrap();
    let options = args
        .child_value(args.n_children() - 1)
        .get::<Dict>()
        .unwrap();
    let session = args.child_value(0);
    // A new private D-Bus sender is required for each request. Register
    // it exactly once before *any* properties or capture methods.
    if method == "Register" {
        let fresh = trace.clients.insert(sender.to_string());
        trace.invalid |=
            !fresh || !options.is_empty() || session.str() != Some("io.asterdesktop.Shell");
        if trace.old_version {
            invocation.return_dbus_error(
                "org.freedesktop.DBus.Error.UnknownMethod",
                "Legacy frontend",
            );
        } else if trace.response == Response::RejectRegistration {
            trace.clients.remove(sender);
            invocation.return_dbus_error(
                "org.freedesktop.portal.Error.InvalidArgument",
                "private backend details",
            );
        } else {
            invocation.return_value(Some(&().to_variant()));
        }
        return;
    }
    trace.invalid |= !trace.clients.contains(sender);
    trace.calls.push(method.into());
    if method == "OpenPipeWireRemote" {
        trace.invalid |= !options.is_empty() || session.str() != Some(&trace.session);
        let (local, peer) = UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        trace.peer = Some(peer);
        let fds = gio::UnixFDList::from_array([local]);
        invocation.return_value_with_unix_fd_list(Some(&(Handle(0),).to_variant()), Some(&fds));
        return;
    }

    let token = |key: &str| options.get(key).and_then(Variant::str).unwrap_or("missing");
    let client = sender.trim_start_matches(':').replace('.', "_");
    let request = format!("{ROOT}/request/{client}/{}", token("handle_token"));
    trace.latest = request.clone();
    trace.invalid |=
        !token("handle_token").starts_with("aster_") || options.contains_key("restore_token");
    let mut response = Dict::new();
    match method {
        "Screenshot" => {
            trace.invalid |= options.get("interactive") != Some(&true.to_variant())
                || options.get("modal") != Some(&true.to_variant())
                || session.str() != Some("");
            response.insert("uri".into(), "file:///private/example.png".to_variant());
        }
        "CreateSession" => {
            trace.session = format!("{ROOT}/session/{client}/{}", token("session_handle_token"));
            register_close(&bus, &trace.session, SESSION, state.clone());
            response.insert("session_handle".into(), trace.session.to_variant());
        }
        "SelectSources" => {
            trace.invalid |= session.str() != Some(&trace.session)
                || options.get("types") != Some(&3u32.to_variant())
                || options.get("multiple") != Some(&false.to_variant())
                || options.get("persist_mode") != Some(&0u32.to_variant());
        }
        "Start" => {
            trace.invalid |=
                session.str() != Some(&trace.session) || args.child_value(1).str() != Some("");
            let stream = Dict::from([("source_type".into(), 1u32.to_variant())]);
            response.insert("streams".into(), vec![(42u32, stream)].to_variant());
        }
        _ => trace.invalid = true,
    }
    let waiting = trace.response == Response::Hold && matches!(method, "Start" | "Screenshot");
    if waiting {
        register_close(&bus, &request, REQUEST, state.clone());
    } else {
        // Deliberately emit before replying to catch subscription races.
        let code = u32::from(trace.response == Response::Cancel);
        bus.emit_signal(
            Some(sender),
            &request,
            REQUEST,
            "Response",
            Some(&(code, response).to_variant()),
        )
        .unwrap();
    }
    let returned = if trace.response == Response::ForeignPath {
        "/foreign/request"
    } else {
        &request
    };
    invocation.return_value(Some(
        &(ObjectPath::try_from(returned).unwrap(),).to_variant(),
    ));
}

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim();
        let session = TestSession::new(address);
        let context = glib::MainContext::default();
        let owner = context
            .block_on(gio::DBusConnection::for_address_future(
                address,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None,
            ))
            .unwrap();
        owner.set_exit_on_close(false);
        let claimed = context
            .block_on(owner.call_future(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(PORTAL, 4u32).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                1000,
            ))
            .unwrap();
        assert_eq!(claimed.get::<(u32,)>(), Some((1,)));
        let trace = Arc::new(Mutex::new(Trace::default()));
        let xml = gio::DBusNodeInfo::for_xml(API).unwrap();
        for name in [REGISTRY, SHOT, CAST] {
            let events = trace.clone();
            let properties = trace.clone();
            owner
                .register_object(
                    ROOT,
                    &xml.lookup_interface(name).unwrap(),
                    move |bus, sender, _, _, method, args, invocation| {
                        respond(bus, sender, method, args, invocation, &events);
                    },
                    move |_, sender, _, _, key| {
                        let mut trace = properties.lock().unwrap();
                        trace.invalid |= !trace.clients.contains(sender);
                        match key {
                            "AvailableSourceTypes" => 7u32.to_variant(),
                            _ if name == CAST => 5u32.to_variant(),
                            _ if trace.old_version => 1u32.to_variant(),
                            _ => 2u32.to_variant(),
                        }
                    },
                    |_, _, _, _, _, _| false,
                )
                .unwrap();
        }
        Self {
            daemon,
            owner,
            trace,
            session,
        }
    }

    fn mode(&self, mode: Response) {
        self.trace.lock().unwrap().response = mode;
    }

    fn disconnected(&self) -> bool {
        self.trace
            .lock()
            .unwrap()
            .peer
            .as_ref()
            .is_some_and(|mut peer| match peer.read(&mut [0]) {
                Ok(0) => true,
                Ok(_) => panic!("Aster wrote to the test transport"),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
                Err(e) => panic!("cannot inspect test transport: {e}"),
            })
    }

    fn mount(&self, shell: &Rc<Shell>) -> gtk::ScrolledWindow {
        let page = named(shell, "settings-page-portals")
            .unwrap()
            .downcast::<gtk::Box>()
            .unwrap();
        for old in page.children() {
            page.remove(&old);
        }
        let content = self.session.panel();
        content.set_margin_end(10);
        let scroll = crate::ui::scroll(&content);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        page.pack_start(&scroll, true, true, 0);
        page.show_all();
        until("portal capabilities", || {
            button(shell, "portal-cast").is_sensitive()
        });
        scroll
    }
}

fn status(shell: &Shell) -> String {
    named(shell, "portal-state")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .into()
}

fn active(shell: &Shell) {
    until("test transport", || {
        status(shell).starts_with("Sharing test active")
    });
    assert!(button(shell, "portal-stop").is_sensitive());
}

#[test]
#[ignore = "scripts/test-wayland portal_controls or --cosmic"]
fn portal_controls() {
    let shell = private_shell("portals");
    shell.show_setting("portals");
    until("preview", || named(&shell, "portal-preview").is_some());
    assert!(named(&shell, "portal-shot").is_none());
    assert!(named(&shell, "portal-refresh").is_none());
    assert!(named(&shell, "portal-allow").is_none());
    screenshot(&shell, "screen-sharing-preview");
    use crate::portals::Mode;
    for mode in [Mode::Photo, Mode::Video, Mode::Picture] {
        assert!(
            crate::portals::open_capture(mode, |_| panic!("preview attempted capture")).is_err()
        );
    }
    let mut bus = Bus::start();
    let scroll = bus.mount(&shell);
    click(&shell, "portal-refresh");
    until("refresh capabilities", || {
        button(&shell, "portal-cast").is_sensitive()
    });
    screenshot(&shell, "screen-sharing");
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    assert!(bus.trace.lock().unwrap().calls.is_empty());
    assert_eq!(bus.trace.lock().unwrap().clients.len(), 2);
    assert!(!status(&shell).contains("Unknown Application"));
    bus.mode(Response::RejectRegistration);
    click(&shell, "portal-cast");
    until("rejected app registration", || {
        status(&shell).contains("io.asterdesktop.Shell.desktop")
    });
    assert!(!status(&shell).contains("private"));
    assert!(bus.trace.lock().unwrap().calls.is_empty());
    bus.mode(Response::Accept);
    click(&shell, "portal-shot");
    until("completed", || status(&shell).contains("completed"));
    assert!(!status(&shell).contains("private"));
    bus.mode(Response::Cancel);
    click(&shell, "portal-shot");
    until("picker cancelled", || status(&shell).contains("cancelled"));
    bus.mode(Response::ForeignPath);
    click(&shell, "portal-shot");
    until("foreign handle rejected", || {
        status(&shell).contains("unexpected response")
    });

    bus.mode(Response::Hold);
    let results = Rc::new(RefCell::new(Vec::new()));
    let replies = results.clone();
    bus.session
        .print(move |result| replies.borrow_mut().push(result))
        .unwrap();
    until("held screenshot", || {
        bus.trace.lock().unwrap().calls.len() == 4
    });
    assert!(bus.session.print(|_| panic!("duplicate")).is_err());
    let stale = bus.trace.lock().unwrap().latest.clone();
    bus.session.stop();
    until("request close", || {
        bus.trace.lock().unwrap().requests_closed == 1
    });
    assert!(matches!(&results.borrow()[..], [Err(_)]));

    click(&shell, "portal-cast");
    until("held screen selection", || {
        bus.trace
            .lock()
            .unwrap()
            .calls
            .last()
            .is_some_and(|m| m == "Start")
    });
    bus.owner
        .emit_signal(
            None,
            &stale,
            REQUEST,
            "Response",
            Some(&(0u32, Dict::new()).to_variant()),
        )
        .unwrap();
    pump(80);
    assert!(status(&shell).starts_with("Sharing requested"));
    bus.session.expire();
    until("chooser deadline", || status(&shell).contains("timed out"));
    until("close pending session", || {
        bus.trace.lock().unwrap().sessions_closed == 1
    });
    assert_eq!(results.borrow().len(), 1);

    bus.mode(Response::Accept);
    click(&shell, "portal-cast");
    active(&shell);
    screenshot(&shell, "screen-sharing-active");
    assert!(!bus.disconnected());
    click(&shell, "portal-stop");
    until("stop releases transport", || bus.disconnected());
    until("close stream", || {
        bus.trace.lock().unwrap().sessions_closed == 2
    });
    click(&shell, "portal-cast");
    active(&shell);
    let allow = named(&shell, "portal-allow")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    allow.set_active(false);
    until("disable closes transport", || bus.disconnected());
    assert!(!button(&shell, "portal-shot").is_sensitive());
    assert!(button(&shell, "studio-trim").is_sensitive());
    assert!(bus.session.print(|_| panic!("disabled")).is_err());
    allow.set_active(true);
    click(&shell, "portal-cast");
    active(&shell);
    bus.session.expire();
    until("automatic stop", || bus.disconnected());
    assert!(status(&shell).contains("finished"));
    click(&shell, "portal-cast");
    active(&shell);
    let path = bus.trace.lock().unwrap().session.clone();
    bus.owner
        .emit_signal(
            None,
            &path,
            SESSION,
            "Closed",
            Some(&(Dict::new(),).to_variant()),
        )
        .unwrap();
    until("server closes session", || bus.disconnected());
    assert!(status(&shell).contains("portal ended"));
    click(&shell, "portal-cast");
    active(&shell);
    bus.trace.lock().unwrap().peer.take();
    until("PipeWire loss", || {
        status(&shell).contains("PipeWire connection closed")
    });
    click(&shell, "portal-cast");
    active(&shell);
    for (method, args) in [
        ("ReleaseName", (PORTAL,).to_variant()),
        ("RequestName", (PORTAL, 4u32).to_variant()),
    ] {
        glib::MainContext::default()
            .block_on(bus.owner.call_future(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                method,
                Some(&args),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                1000,
            ))
            .unwrap();
    }
    until("portal service lost", || bus.disconnected());
    assert!(status(&shell).contains("desktop portal disconnected"));
    click(&shell, "portal-cast");
    active(&shell);
    bus.daemon.kill().unwrap();
    until("session bus loss", || bus.disconnected());
    assert!(status(&shell).contains("disconnected"));
    assert!(!bus.trace.lock().unwrap().invalid);
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland portal_controls or --cosmic"]
fn portal_controls_compact() {
    let shell = private_shell("portals-small");
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("portals");
    until("preview", || named(&shell, "portal-preview").is_some());
    let bus = Bus::start();
    bus.trace.lock().unwrap().old_version = true;
    let scroll = bus.mount(&shell);
    assert!(status(&shell).contains("Unknown Application"));
    assert!(!button(&shell, "portal-shot").is_sensitive());
    let error = Rc::new(RefCell::new(None));
    let result = error.clone();
    bus.session
        .print(move |reply| {
            result.replace(reply.err());
        })
        .unwrap();
    until("interactive version", || error.borrow().is_some());
    assert!(error.borrow().as_ref().unwrap().contains("version 2"));
    assert!(bus.trace.lock().unwrap().calls.is_empty());
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    let vertical = scroll.vadjustment();
    vertical.set_value(vertical.upper());
    button(&shell, "portal-cast").grab_focus();
    click(&shell, "portal-cast");
    active(&shell);
    assert!(button(&shell, "portal-stop").is_focus());
    screenshot(&shell, "screen-sharing-compact");
    assert!(scroll.hadjustment().upper() <= scroll.hadjustment().page_size() + 1.);
    let stop = button(&shell, "portal-stop");
    let (_, y) = stop.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(y >= 0 && y + stop.allocated_height() <= scroll.allocated_height());
    shell.close();
    until("unmap closes stream", || bus.disconnected());
    assert!(!bus.trace.lock().unwrap().invalid);
}
