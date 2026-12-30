//! Aster holds a single passive inotify queue and its bounded numeric
//! index between launches. The shell never reads events, scans directories
//! or keeps Lumen alive. Standalone Lumen only caches within its process.
//! Never activate a service or send a queue to an unverified bus peer.
use super::cache;
use crate::lumen::{settings, thumbnail_settings, APP_ID};
use gio::{DBusConnection, DBusMessage, UnixFDList};
use glib::{variant::Handle, Variant};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    fs,
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
};

const PATH: &str = "/io/asterdesktop/Shell/FolderSizes";
const IFACE: &str = "io.asterdesktop.Shell.FolderSizes";
const XML: &str = r#"<node><interface name="io.asterdesktop.Shell.FolderSizes">
<method name="Resume"><arg type="h" direction="out"/><arg type="ay" direction="out"/></method>
<method name="Park"><arg type="h" direction="in"/><arg type="ay" direction="in"/></method>
</interface></node>"#;
const MAX_BYTES: usize = 512 * 1024;
const WAIT: i32 = 250;

thread_local! {
    static STORED: RefCell<Option<(OwnedFd, Vec<u8>)>> = const { RefCell::new(None) };
    static RESUMING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn resuming() -> bool {
    RESUMING.get()
}

async fn daemon(bus: &DBusConnection, method: &str, name: &str) -> Option<Variant> {
    bus.call_future(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        method,
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        WAIT,
    )
    .await
    .ok()
    .map(|reply| reply.child_value(0))
}

// A well-known name alone isn't proof of identity. Check its unique
// owner with the bus, require this user and this exact installed executable,
// and address only that unique owner so a replacement cannot take delivery.
async fn peer(bus: &DBusConnection, name: &str) -> Option<String> {
    let unique = daemon(bus, "GetNameOwner", name).await?.get::<String>()?;
    let credentials = daemon(bus, "GetConnectionCredentials", &unique).await?;
    let dict = glib::VariantDict::new(Some(&credentials));
    let uid = dict.lookup::<u32>("UnixUserID").ok()??;
    let pid = dict.lookup::<u32>("ProcessID").ok()??;
    if uid != fs::metadata("/proc/self").ok()?.uid() {
        return None;
    }
    let identity = |m: fs::Metadata| (m.dev(), m.ino());
    let this = identity(fs::metadata("/proc/self/exe").ok()?);
    let other = identity(fs::metadata(format!("/proc/{pid}/exe")).ok()?);
    (this == other).then_some(unique)
}

fn encode(fd: OwnedFd, bytes: &[u8]) -> (UnixFDList, Variant) {
    (
        UnixFDList::from_array([fd]),
        Variant::tuple_from_iter([
            Handle(0).to_variant(),
            Variant::array_from_fixed_array(bytes),
        ]),
    )
}

fn decode(message: &DBusMessage) -> Option<(OwnedFd, Vec<u8>)> {
    let args = message.body()?;
    let fds = message.unix_fd_list()?;
    if args.type_().as_str() != "(hay)"
        || fds.length() != 1
        || args.child_value(0).get::<Handle>()?.0 != 0
    {
        return None;
    }
    let data = args.child_value(1);
    let bytes = data.fixed_array::<u8>().ok()?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    let raw = fds.get(0).ok()?;
    // SAFETY: g_unix_fd_list_get gives us a new owned descriptor. The
    // flags query takes no pointer and runs while that FD is alive.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
    let link = fs::read_link(format!("/proc/self/fd/{raw}")).ok()?;
    if flags < 0
        || flags & libc::O_NONBLOCK == 0
        || link != std::path::Path::new("anon_inode:inotify")
    {
        return None;
    }
    Some((fd, bytes.to_vec()))
}

fn forget() {
    STORED.with_borrow_mut(|s| *s = None);
}

/// Installed only on the primary shell connection. No extra bus name,
/// helper process, filesystem socket, or per-directory polling timer.
pub(crate) fn keep(app: &gtk::Application) {
    if std::env::var_os("ASTER_SAFE_MODE").is_some() {
        return;
    }
    let Some(bus) = app.dbus_connection() else {
        return;
    };
    let Some(interface) = gio::DBusNodeInfo::for_xml(XML)
        .ok()
        .and_then(|i| i.lookup_interface(IFACE))
    else {
        return;
    };
    let Ok(id) = bus.register_object(
        PATH,
        &interface,
        |bus, sender, _, _, method, _, call| {
            let sender = sender.to_owned();
            let method = method.to_owned();
            glib::spawn_future_local(async move {
                if peer(&bus, APP_ID).await.as_deref() == Some(&sender)
                    && settings::options().folder_sizes
                {
                    // Reproduce a busy shell in the private relaunch test.
                    #[cfg(test)]
                    if method == "Resume" && STORED.with_borrow(Option::is_some) {
                        glib::timeout_future(std::time::Duration::from_millis(175)).await;
                    }
                    if method == "Park" {
                        if let Some(data) = decode(&call.message()) {
                            STORED.with_borrow_mut(|slot| *slot = Some(data));
                            call.return_value(Some(&().to_variant()));
                            return;
                        }
                    } else if method == "Resume" {
                        if let Some((fd, bytes)) = STORED.take() {
                            let (fds, args) = encode(fd, &bytes);
                            call.return_value_with_unix_fd_list(Some(&args), Some(&fds));
                            return;
                        }
                    }
                }
                call.return_dbus_error("io.asterdesktop.Shell.Unavailable", "No reusable totals");
            });
        },
        |_, _, _, _, _| false.to_variant(),
        |_, _, _, _, _, _| false,
    ) else {
        return;
    };
    let monitor = thumbnail_settings::observe(settings::KEY, || {
        if !settings::options().folder_sizes {
            forget();
        }
    });
    let registration = RefCell::new(Some(id));
    app.connect_shutdown(move |_| {
        if let Some(m) = &monitor {
            m.cancel();
        }
        if let Some(id) = registration.take() {
            let _ = bus.unregister_object(id);
        }
        forget();
    });
}

fn request(shell: &str, method: &str) -> DBusMessage {
    let call = DBusMessage::new_method_call(Some(shell), PATH, Some(IFACE), method);
    call.set_flags(gio::DBusMessageFlags::NO_AUTO_START);
    call
}

pub(in crate::lumen) fn connect(app: &gtk::Application) {
    if std::env::var_os("ASTER_SAFE_MODE").is_some() {
        return;
    }
    let Some(bus) = app.dbus_connection() else {
        return;
    };
    let weak = app.downgrade();
    // The user can turn totals on in Settings while Lumen is already
    // open. Register the exit hook even if no startup cache is wanted.
    let enabled = settings::options().folder_sizes;
    RESUMING.set(enabled);
    glib::spawn_future_local(async move {
        let shell = peer(&bus, crate::SHELL_ID).await;
        if let Some(shell) = shell
            .as_ref()
            .filter(|_| enabled && settings::options().folder_sizes)
        {
            let reply = bus
                .send_message_with_reply_future(
                    &request(shell, "Resume"),
                    gio::DBusSendMessageFlags::NONE,
                    WAIT,
                )
                .await;
            if let Ok(message) = reply {
                if message.sender().as_deref() == Some(shell) && settings::options().folder_sizes {
                    if let Some((queue, bytes)) = decode(&message) {
                        cache::resume(queue, &bytes);
                    }
                }
            }
        }
        RESUMING.set(false);
        cache::session_ready();
        let (Some(app), Some(shell)) = (weak.upgrade(), shell) else {
            return;
        };
        // A bounded final exchange after the last window closes keeps
        // the application name alive until the shell has verified it.
        app.connect_shutdown(move |_| {
            if !settings::options().folder_sizes {
                return;
            }
            let Some((fd, bytes)) = cache::snapshot() else {
                return;
            };
            if bytes.len() > MAX_BYTES {
                return;
            }
            let (fds, args) = encode(fd, &bytes);
            let call = request(&shell, "Park");
            call.set_unix_fd_list(Some(&fds));
            call.set_body(&args);
            let _ = bus.send_message_with_reply_sync(
                &call,
                gio::DBusSendMessageFlags::NONE,
                WAIT,
                gio::Cancellable::NONE,
            );
        });
    });
}
