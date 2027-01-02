//! Bind only on the verified Aster login bus or the one created by ./run --nested.
//! Never request the default session bus, replace a desktop's existing
//! service, join a name queue, or activate an external helper.

use super::{
    model::{Closed, Notice},
    Notifications, Status,
};
use gio::prelude::*;
use glib::{BoxedAnyObject, SendWeakRef, Variant};
use std::{
    env, fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const INVALID: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const MAX_MESSAGE: usize = 4 * 1024 * 1024;
const MAX_HINTS: usize = 32;

// No action, markup, sound or icon capabilities. The positional arguments
// are still part of the standard signature, including the ignored fields.
const XML: &str = r#"<node>
<interface name="org.freedesktop.Notifications">
  <method name="GetCapabilities">
    <arg direction="out" type="as" name="capabilities"/>
  </method>
  <method name="GetServerInformation">
    <arg direction="out" type="s" name="name"/>
    <arg direction="out" type="s" name="vendor"/>
    <arg direction="out" type="s" name="version"/>
    <arg direction="out" type="s" name="spec_version"/>
  </method>
  <method name="Notify">
    <arg direction="in" type="s" name="app_name"/>
    <arg direction="in" type="u" name="replaces_id"/>
    <arg direction="in" type="s" name="app_icon"/>
    <arg direction="in" type="s" name="summary"/>
    <arg direction="in" type="s" name="body"/>
    <arg direction="in" type="as" name="actions"/>
    <arg direction="in" type="a{sv}" name="hints"/>
    <arg direction="in" type="i" name="expire_timeout"/>
    <arg direction="out" type="u" name="id"/>
  </method>
  <method name="CloseNotification">
    <arg direction="in" type="u" name="id"/>
  </method>
  <signal name="NotificationClosed">
    <arg type="u" name="id"/>
    <arg type="u" name="reason"/>
  </signal>
</interface>
</node>"#;

fn owned(path: &Path, directory: bool) -> bool {
    // SAFETY: geteuid has no arguments or side effects.
    let uid = unsafe { libc::geteuid() };
    path.is_absolute()
        && fs::symlink_metadata(path).is_ok_and(|meta| {
            meta.uid() == uid
                && if directory {
                    meta.is_dir() && meta.mode() & 0o077 == 0
                } else {
                    meta.file_type().is_socket()
                }
        })
}

fn private_runtime(host: &Path, runtime: &Path, display: &str) -> bool {
    let suffix = runtime
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("aster."));
    runtime.parent() == Some(host)
        && suffix.is_some_and(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        && display.starts_with("wayland-")
        && !display.contains('/')
        && owned(host, true)
        && owned(runtime, true)
        && owned(&runtime.join(display), false)
}

/// dbus-run-session creates a Unix domain socket with a fresh GUID.
/// Accept exactly one address. A semicolon-separated fallback could
/// otherwise contact a host service when the first socket has gone away.
fn socket_path(address: &str) -> Option<&Path> {
    let (socket, guid) = address.strip_prefix("unix:path=")?.split_once(",guid=")?;
    let suffix = socket.strip_prefix("/tmp/dbus-")?;
    if suffix.is_empty()
        || !suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        || guid.len() != 32
        || !guid.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(Path::new(socket))
}

pub(crate) fn private_address(nested: bool) -> Option<String> {
    if nested {
        if let Some(address) = crate::session::bus() {
            return Some(address.to_owned());
        }
    }
    if !nested
        || env::var_os("ASTER_TEST_MODE").is_some()
        || env::var("ASTER_NESTED").as_deref() != Ok("1")
        || env::var("COSMIC_BACKEND").as_deref() != Ok("winit")
    {
        return None;
    }
    let address = env::var("ASTER_PRIVATE_BUS").ok()?;
    if address != env::var("DBUS_SESSION_BUS_ADDRESS").ok()? {
        return None;
    }
    let host = PathBuf::from(env::var_os("ASTER_HOST_RUNTIME_DIR")?);
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let display = env::var("WAYLAND_DISPLAY").ok()?;
    if !private_runtime(&host, &runtime, &display) || !owned(socket_path(&address)?, false) {
        return None;
    }
    Some(address)
}

pub(super) struct Server {
    connection: gio::DBusConnection,
    object: Option<gio::RegistrationId>,
    // GIO delivers registered methods on the registration context. Its
    // Send + Sync closures hold a SendWeakRef, so GTK and Rc never leave
    // the main thread and the connection cannot keep its UI alive.
    _target: BoxedAnyObject,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(id) = self.object.take() {
            let _ = self.connection.unregister_object(id);
        }
        // This private connection owns only this name. Closing it releases
        // the name even if the shell goes away during asynchronous startup.
        self.connection.close(gio::Cancellable::NONE, |_| {});
    }
}

impl Server {
    pub fn closed(&self, item: Closed) {
        let _ = self.connection.emit_signal(
            Some(&item.sender),
            PATH,
            NAME,
            "NotificationClosed",
            Some(&(item.id, item.reason as u32).to_variant()),
        );
    }
}

async fn daemon(
    conn: &gio::DBusConnection,
    method: &str,
    args: Variant,
) -> Result<Variant, Status> {
    conn.call_future(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1500,
    )
    .await
    .map_err(|_| Status::Unavailable)
}

fn target(weak: &SendWeakRef<BoxedAnyObject>) -> Option<Rc<Notifications>> {
    weak.upgrade()?.borrow::<Weak<Notifications>>().upgrade()
}

pub(super) async fn listen(address: &str, service: Weak<Notifications>) -> Result<Server, Status> {
    let connection = gio::DBusConnection::for_address_future(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await
    .map_err(|_| Status::Unavailable)?;
    connection.set_exit_on_close(false);
    let holder = BoxedAnyObject::new(service);
    let mut server = Server {
        connection,
        object: None,
        _target: holder,
    };
    let conn = &server.connection;
    let owned = daemon(conn, "NameHasOwner", (NAME,).to_variant()).await?;
    if owned.get::<(bool,)>() != Some((false,)) {
        return Err(Status::Occupied);
    }
    // A copied launch environment must not be enough to claim a service.
    // GtkApplication owns its name before building Shell. Ask this bus's
    // daemon for the registered process, and explicitly decline a KWin bus
    // even if its notification provider has not started yet. Neither query
    // invokes any methods on an application or activates another service.
    let shell = daemon(
        conn,
        "GetConnectionUnixProcessID",
        ("io.asterdesktop.Shell",).to_variant(),
    )
    .await?;
    if shell.get::<(u32,)>() != Some((std::process::id(),)) {
        return Err(Status::Unavailable);
    }
    let kwin = daemon(conn, "NameHasOwner", ("org.kde.KWin",).to_variant()).await?;
    if kwin.get::<(bool,)>() != Some((false,)) {
        return Err(Status::Inactive);
    }
    let interface = gio::DBusNodeInfo::for_xml(XML)
        .ok()
        .and_then(|info| info.lookup_interface(NAME))
        .ok_or(Status::Unavailable)?;
    let weak: SendWeakRef<_> = server._target.downgrade().into();
    if target(&weak).is_none() {
        return Err(Status::Unavailable);
    }
    let lost = weak.clone();
    server.object = Some(
        conn.register_object(
            PATH,
            &interface,
            move |_, sender, _, _, method, parameters, invocation| {
                if let Some(service) = target(&weak) {
                    dispatch(&service, sender, method, parameters, invocation);
                } else {
                    invocation.return_dbus_error(
                        "org.freedesktop.DBus.Error.Disconnected",
                        "Service stopped",
                    );
                }
            },
            |_, _, _, _, _| ().to_variant(),
            |_, _, _, _, _, _| false,
        )
        .map_err(|_| Status::Unavailable)?,
    );
    // Register first, then atomically acquire without replacing or waiting.
    // A competing server can still appear after the NameHasOwner check.
    const DO_NOT_QUEUE: u32 = 4;
    const PRIMARY_OWNER: u32 = 1;
    let reply = daemon(conn, "RequestName", (NAME, DO_NOT_QUEUE).to_variant()).await?;
    if reply.get::<(u32,)>() != Some((PRIMARY_OWNER,)) {
        return Err(Status::Occupied);
    }
    conn.connect_closed(move |_, _, _| {
        if let Some(service) = target(&lost) {
            service.status.set(Status::Unavailable);
            service.hide_banner();
            service.refresh();
        }
    });
    Ok(server)
}

/// Take a bounded prefix before normalizing. Incoming strings may exceed
/// the display limit many times over. Keep markup as inert literal text.
fn plain(value: &str, limit: usize) -> String {
    let mut result = String::new();
    let mut space = false;
    let mut used = 0;
    for ch in value.chars().take(limit * 5) {
        if ch.is_whitespace() || ch.is_control() {
            space = !result.is_empty();
            continue;
        }
        if matches!(ch, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        {
            continue;
        }
        if used + usize::from(space) >= limit {
            result.push('…');
            break;
        }
        if space {
            result.push(' ');
            used += 1;
            space = false;
        }
        result.push(ch);
        used += 1;
    }
    result
}

fn parse(parameters: &Variant) -> (u32, Notice) {
    let text = |index, limit| {
        plain(
            parameters.child_value(index).str().unwrap_or_default(),
            limit,
        )
    };
    let mut notice = Notice {
        app: text(0, 56),
        heading: text(3, 104),
        body: text(4, 560),
        urgency: 1,
        transient: false,
        requested: parameters.child_value(7).get().unwrap_or(-1),
    };
    if notice.app.is_empty() {
        notice.app = "Application".into();
    }
    if notice.heading.is_empty() {
        notice.heading = "Notification".into();
    }
    // Never deserialize the entire hints dictionary. Skip arbitrary image
    // bytes, sound paths and activation data, even from a local application.
    let hints = parameters.child_value(6);
    // A transient hint can be the last key. For an unusually long list,
    // respect the work limit *and* err on the side of forgetting the
    // message on expiry. Never downgrade a true hint on a duplicate key.
    let count = hints.n_children();
    notice.transient = count > MAX_HINTS;
    for i in 0..count.min(MAX_HINTS) {
        let pair = hints.child_value(i);
        match pair.child_value(0).str() {
            Some("transient") => {
                // If a client tried to opt out of retention with a
                // non-boolean hint, err on the side of discarding it.
                notice.transient |= pair
                    .child_value(1)
                    .as_variant()
                    .and_then(|v| v.get())
                    .unwrap_or(true);
            }
            Some("urgency") => {
                notice.urgency = pair
                    .child_value(1)
                    .as_variant()
                    .and_then(|v| v.get::<u8>())
                    .filter(|v| *v <= 2)
                    .unwrap_or(1);
            }
            _ => {}
        }
    }
    (parameters.child_value(1).get().unwrap_or(0), notice)
}

fn dispatch(
    service: &Rc<Notifications>,
    sender: &str,
    method: &str,
    parameters: Variant,
    invocation: gio::DBusMethodInvocation,
) {
    if parameters.size() > MAX_MESSAGE {
        return invocation.return_dbus_error(
            "org.freedesktop.DBus.Error.LimitsExceeded",
            "Notification too large",
        );
    }
    // GIO validates the complete method signature against XML before
    // entering this callback. No caller-supplied markup is interpreted.
    let result = match method {
        "GetCapabilities" => Some((vec!["body"],).to_variant()),
        "GetServerInformation" => {
            Some(("Aster Desktop", "Aster", env!("CARGO_PKG_VERSION"), "1.3").to_variant())
        }
        "Notify" => {
            let (replacement, notice) = parse(&parameters);
            service
                .receive(sender, replacement, notice)
                .map(|id| (id,).to_variant())
        }
        "CloseNotification" => parameters
            .get::<(u32,)>()
            .and_then(|(id,)| service.withdraw(sender, id))
            .map(|()| ().to_variant()),
        _ => {
            return invocation
                .return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "Unknown method")
        }
    };
    if let Some(reply) = result {
        invocation.return_value(Some(&reply));
    } else {
        invocation.return_dbus_error(INVALID, "No active notification for this caller");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{
        fs::{symlink, PermissionsExt},
        net::UnixListener,
    };

    #[test]
    fn a_nested_flag_alone_never_contacts_a_host_or_an_alternate_bus() {
        assert!(private_address(false).is_none());
        let guid = "01100110011001100110011001100110";
        assert!(socket_path(&format!("unix:path=/tmp/dbus-ABC123,guid={guid}")).is_some());
        for rest in [
            "unix:path=/run/user/1000/bus",
            "autolaunch:",
            "unix:path=/tmp/dbus-1;autolaunch:",
            "unix:path=/tmp/dbus-1/../host",
            "unix:path=/tmp/dbus-1%2fhost",
            "tcp:host=example",
        ] {
            assert!(socket_path(&format!("{rest},guid={guid}")).is_none());
        }
        let root = tempfile::tempdir().unwrap();
        let outer = root.path();
        let inner = outer.join("aster.XY9786Ak");
        fs::set_permissions(outer, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(&inner).unwrap();
        fs::set_permissions(&inner, fs::Permissions::from_mode(0o700)).unwrap();
        let _socket = UnixListener::bind(inner.join("wayland-1")).unwrap();
        assert!(private_runtime(outer, &inner, "wayland-1"));
        assert!(!private_runtime(outer, &inner, "../wayland-1"));
        symlink(inner.join("wayland-1"), inner.join("wayland-2")).unwrap();
        assert!(!private_runtime(outer, &inner, "wayland-2"));
        let alias = outer.join("aster.abcdefgh");
        symlink(&inner, &alias).unwrap();
        assert!(!private_runtime(outer, &alias, "wayland-1"));
        fs::set_permissions(&inner, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!private_runtime(outer, &inner, "wayland-1"));
    }

    #[test]
    fn ambiguous_transient_hints_are_not_retained_after_expiry() {
        for (value, expected) in [
            (false.to_variant(), false),
            (true.to_variant(), true),
            (1u32.to_variant(), true),
            ("true".to_variant(), true),
        ] {
            let request = (
                "Example",
                0u32,
                "",
                "Notice",
                "Private",
                Vec::<String>::new(),
                std::collections::BTreeMap::from([("transient", value)]),
                10i32,
            )
                .to_variant();
            assert_eq!(parse(&request).1.transient, expected);
        }
    }

    #[test]
    fn a_long_hint_list_cannot_silently_turn_a_transient_into_history() {
        let mut hints = std::collections::BTreeMap::new();
        for index in 0..MAX_HINTS {
            hints.insert(format!("example-{index}"), 0u32.to_variant());
        }
        hints.insert("transient".to_string(), true.to_variant());
        let request = (
            "Test",
            0u32,
            "",
            "Summary",
            "Details",
            Vec::<String>::new(),
            hints,
            10i32,
        )
            .to_variant();
        assert_eq!(request.type_().as_str(), "(susssasa{sv}i)");
        assert!(parse(&request).1.transient);
    }

    #[test]
    fn plain_text_has_bounded_unicode_content_and_no_directional_overrides() {
        assert_eq!(
            plain("  alpha\r\n\u{202e}<b>β</b>\t ", 80),
            "alpha <b>β</b>"
        );
        assert_eq!(plain(&"🪴".repeat(10_000), 3), "🪴🪴🪴…");
        assert!(plain(&" ".repeat(100_000), 30).is_empty());
    }
}
