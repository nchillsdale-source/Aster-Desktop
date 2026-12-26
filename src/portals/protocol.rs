//! One dedicated session-bus connection per request. A half-opened
//! session is still tied to this unique D-Bus sender, so disconnecting
//! cleans it up even if a timeout races the method reply.
use super::{Hub, Kind};
use gio::prelude::*;
use glib::{
    variant::{Handle, ObjectPath},
    Variant,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    future::poll_fn,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    task::{Poll, Waker},
};

const BUS: &str = "org.freedesktop.DBus";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const APP_ID: &str = "io.asterdesktop.Shell";
const SHOT: &str = "org.freedesktop.portal.Screenshot";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const UNAVAILABLE: &str = "Desktop portal unavailable. Check the session services and refresh.";
const INVALID: &str = "The portal returned an unexpected response. Try again.";
const LOST: &str = "The desktop portal disconnected. Refresh before trying again.";
const FAILED: &str = "The portal could not complete the request. Check permission and try again.";
const ID_REJECTED: &str = "The portal rejected Aster’s registration. Check that io.asterdesktop.Shell.desktop is installed, then refresh.";

type Dict = HashMap<String, Variant>;
type Reply<T> = Result<T, &'static str>;

#[derive(Default, Clone, Copy)]
pub(super) struct Support {
    pub shot: u32,
    pub cast: u32,
    pub sources: u32,
    pub legacy: bool,
}

impl Support {
    fn parse(shot: &Dict, cast: &Dict) -> Self {
        let number = |map: &Dict, key| map.get(key).and_then(Variant::get::<u32>).unwrap_or(0);
        let version = number(cast, "version");
        Self {
            shot: number(shot, "version"),
            cast: version,
            // Only monitor (1) and window (2). Never request virtual outputs.
            sources: if version > 0 {
                number(cast, "AvailableSourceTypes") & 3
            } else {
                0
            },
            legacy: false,
        }
    }
}

// Do not expose opaque IDs, device metadata, paths or D-Bus exception
// strings in the UI. Only the fixed outcomes and capability flags leave
// this module. Bound dictionary size before converting it to Rust values.
fn dict(value: &Variant) -> Option<Dict> {
    if value.type_().as_str() != "a{sv}" || value.n_children() > 64 || value.size() > 65536 {
        return None;
    }
    value.get()
}

async fn call(
    bus: &gio::DBusConnection,
    destination: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Reply<Variant> {
    let path = if destination == BUS {
        "/org/freedesktop/DBus"
    } else {
        ROOT
    };
    bus.call_future(
        Some(destination),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        5000,
    )
    .await
    .map_err(|_| FAILED)
}

struct Portal {
    bus: gio::DBusConnection,
    owner: String,
    sender: String,
    legacy: bool,
    hooks: Vec<gio::SignalSubscriptionId>,
    request: Option<String>,
    session: Option<String>,
}

impl Portal {
    async fn open(address: &str) -> Reply<Self> {
        let bus = gio::DBusConnection::for_address_future(
            address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None::<&gio::DBusAuthObserver>,
        )
        .await
        .map_err(|_| UNAVAILABLE)?;
        bus.set_exit_on_close(false);
        // The host Registry associates a desktop entry with exactly one
        // D-Bus peer. Register must be the first call to the frontend on
        // this connection, even before the capability queries. This also
        // activates the service, replacing a separate preliminary Ping.
        let register =
            gio::DBusMessage::new_method_call(Some(PORTAL), ROOT, Some(REGISTRY), "Register");
        register.set_body(&(APP_ID, Dict::new()).to_variant());
        let reply = bus
            .send_message_with_reply_future(&register, gio::DBusSendMessageFlags::NONE, 5000)
            .await
            .map_err(|_| UNAVAILABLE)?;
        // Reject a reply from any other peer, including a portal that
        // restarted between activation and lookup. Pin that same owner
        // for every later query, response, and cancellation.
        let (owner,) = call(
            &bus,
            BUS,
            BUS,
            "GetNameOwner",
            Some(&(PORTAL,).to_variant()),
        )
        .await
        .map_err(|_| UNAVAILABLE)?
        .get::<(String,)>()
        .ok_or(INVALID)?;
        if !gio::dbus_is_unique_name(&owner) || reply.sender().as_deref() != Some(&owner) {
            return Err(LOST);
        }
        let legacy = match reply.message_type() {
            gio::DBusMessageType::MethodReturn if reply.signature().is_empty() => false,
            // Older frontends have no Registry. A rejection from a
            // registry that exists must never fall back to anonymous use.
            gio::DBusMessageType::Error => match reply.error_name().as_deref() {
                Some(
                    "org.freedesktop.DBus.Error.UnknownMethod"
                    | "org.freedesktop.DBus.Error.UnknownInterface",
                ) => true,
                _ => return Err(ID_REJECTED),
            },
            _ => return Err(INVALID),
        };
        let sender = bus
            .unique_name()
            .ok_or(LOST)?
            .trim_start_matches(':')
            .replace('.', "_");
        Ok(Self {
            bus,
            owner,
            sender,
            legacy,
            hooks: Vec::new(),
            request: None,
            session: None,
        })
    }

    async fn props(&self, name: &str) -> Dict {
        call(
            &self.bus,
            &self.owner,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(name,).to_variant()),
        )
        .await
        .ok()
        .filter(|v| v.type_().as_str() == "(a{sv})")
        .and_then(|v| dict(&v.child_value(0)))
        .unwrap_or_default()
    }

    fn monitor(&mut self, hub: Weak<Hub>, id: u64, disconnected: Arc<AtomicBool>) {
        // The GIO closed callback may run on a different thread. The
        // request's one-second deadline timer observes this bit on GTK.
        self.bus
            .connect_closed(move |_, _, _| disconnected.store(true, Ordering::Release));
        let owner = self.owner.clone();
        self.hooks.push(self.bus.signal_subscribe(
            Some(BUS),
            Some(BUS),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(PORTAL),
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                if args
                    .get::<(String, String, String)>()
                    .is_some_and(|(name, old, _)| name == PORTAL && old == owner)
                {
                    if let Some(hub) = hub.upgrade() {
                        hub.interrupt(id, LOST);
                    }
                }
            },
        ));
    }

    // XDP posts a Response on a sender-specific object path, potentially
    // before it returns that path from the method. Subscribe first, retain
    // at most the first response and require the two paths to agree.
    async fn ask(&mut self, method: &str, options: Dict) -> Reply<Dict> {
        let token = token()?;
        let path = format!("{ROOT}/request/{}/{token}", self.sender);
        let mut options = options;
        options.insert("handle_token".into(), token.to_variant());
        let session =
            || ObjectPath::try_from(self.session.as_deref().ok_or(INVALID)?).map_err(|_| INVALID);
        let (interface, args) = match method {
            "Screenshot" => (SHOT, ("", options).to_variant()),
            "CreateSession" => (CAST, (options,).to_variant()),
            "SelectSources" => (CAST, (session()?, options).to_variant()),
            "Start" => (CAST, (session()?, "", options).to_variant()),
            _ => return Err(INVALID),
        };

        let signal = Rc::new(RefCell::new(Signal::default()));
        let sink = signal.clone();
        let needs_result = matches!(method, "CreateSession" | "Start");
        let hook = self.bus.signal_subscribe(
            Some(&self.owner),
            Some(REQUEST),
            Some("Response"),
            Some(&path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                let mut state = sink.borrow_mut();
                if state.response.is_none() {
                    state.response = Some(response(args, needs_result));
                    if let Some(wake) = state.wake.take() {
                        wake.wake();
                    }
                }
            },
        );
        self.hooks.push(hook);
        self.request = Some(path.clone());
        let reply = call(&self.bus, &self.owner, interface, method, Some(&args)).await?;
        let (actual,) = reply.get::<(ObjectPath,)>().ok_or(INVALID)?;
        if actual.as_str() != path {
            return Err(INVALID);
        }
        let answer = poll_fn(|cx| {
            let mut state = signal.borrow_mut();
            if let Some(response) = state.response.take() {
                Poll::Ready(response)
            } else {
                state.wake = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
        self.request.take();
        self.bus
            .signal_unsubscribe(self.hooks.pop().expect("request subscription"));
        answer
    }

    async fn share(&mut self, hub: Weak<Hub>, id: u64, support: Support) -> Reply<UnixStream> {
        if support.sources == 0 {
            return Err("This portal does not advertise any screens or windows.");
        }
        let token = token()?;
        let path = format!("{ROOT}/session/{}/{token}", self.sender);
        self.session = Some(path.clone());
        self.hooks.push(self.bus.signal_subscribe(
            Some(&self.owner),
            Some(SESSION),
            Some("Closed"),
            Some(&path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, _| {
                if let Some(hub) = hub.upgrade() {
                    hub.interrupt(id, "The portal ended the sharing test.");
                }
            },
        ));
        let answer = self
            .ask(
                "CreateSession",
                Dict::from([("session_handle_token".into(), token.to_variant())]),
            )
            .await?;
        // The wire format historically used a string for this object path.
        if answer.get("session_handle").and_then(Variant::str) != Some(path.as_str()) {
            return Err(INVALID);
        }
        let mut options = Dict::from([
            ("types".into(), support.sources.to_variant()),
            ("multiple".into(), false.to_variant()),
        ]);
        if support.cast >= 4 {
            options.insert("persist_mode".into(), 0u32.to_variant());
        }
        self.ask("SelectSources", options).await?;
        let result = self.ask("Start", Dict::new()).await?;
        verify_stream(result.get("streams").ok_or(INVALID)?, support.sources)?;

        // Do not start a PipeWire client. Validate the returned transport
        // only, keeping it alive briefly without connecting to media nodes.
        let args = (
            ObjectPath::try_from(path).map_err(|_| INVALID)?,
            Dict::new(),
        )
            .to_variant();
        let msg = gio::DBusMessage::new_method_call(
            Some(&self.owner),
            ROOT,
            Some(CAST),
            "OpenPipeWireRemote",
        );
        msg.set_body(&args);
        let reply = self
            .bus
            .send_message_with_reply_future(&msg, gio::DBusSendMessageFlags::NONE, 5000)
            .await
            .map_err(|_| FAILED)?;
        if reply.message_type() != gio::DBusMessageType::MethodReturn
            || reply.sender().as_deref() != Some(&self.owner)
        {
            return Err(
                "Could not open the PipeWire connection. Check the audio and video services.",
            );
        }
        let (handle,) = reply
            .body()
            .and_then(|body| body.get::<(Handle,)>())
            .ok_or(INVALID)?;
        let list = reply.unix_fd_list().ok_or(INVALID)?;
        socket(&list, handle)
    }
}

impl Drop for Portal {
    fn drop(&mut self) {
        for hook in self.hooks.drain(..) {
            self.bus.signal_unsubscribe(hook);
        }
        if self.bus.is_closed() {
            return;
        }
        // Close first, disconnect second. Dropping the private connection
        // is also the backstop if a session was created while cancelling.
        for (path, interface) in [(&self.request, REQUEST), (&self.session, SESSION)] {
            if let Some(path) = path {
                let close = gio::DBusMessage::new_method_call(
                    Some(&self.owner),
                    path,
                    Some(interface),
                    "Close",
                );
                close.set_flags(
                    gio::DBusMessageFlags::NO_AUTO_START | gio::DBusMessageFlags::NO_REPLY_EXPECTED,
                );
                let _ = self
                    .bus
                    .send_message(&close, gio::DBusSendMessageFlags::NONE);
            }
        }
        let bus = self.bus.clone();
        self.bus.flush(gio::Cancellable::NONE, move |_| {
            bus.close(gio::Cancellable::NONE, |_| {});
        });
    }
}

#[derive(Default)]
struct Signal {
    response: Option<Reply<Dict>>,
    wake: Option<Waker>,
}

fn response(args: &Variant, needs_result: bool) -> Reply<Dict> {
    if args.type_().as_str() != "(ua{sv})" {
        return Err(INVALID);
    }
    match args.child_value(0).get::<u32>() {
        // The screenshot URI is private. Never unpack, display or open it.
        Some(0) if !needs_result => Ok(Dict::new()),
        Some(0) => dict(&args.child_value(1)).ok_or(INVALID),
        Some(1) => Err("Request cancelled."),
        Some(2) => Err(FAILED),
        _ => Err(INVALID),
    }
}

fn verify_stream(streams: &Variant, requested: u32) -> Reply<()> {
    if streams.type_().as_str() != "a(ua{sv})" || streams.n_children() != 1 {
        return Err(INVALID);
    }
    let info = dict(&streams.child_value(0).child_value(1)).ok_or(INVALID)?;
    if let Some(ty) = info.get("source_type") {
        let ty = ty.get::<u32>().ok_or(INVALID)?;
        if !matches!(ty, 1 | 2) || ty & requested == 0 {
            return Err(INVALID);
        }
    }
    Ok(())
}

fn socket(list: &gio::UnixFDList, handle: Handle) -> Reply<UnixStream> {
    if handle.0 != 0 || list.length() != 1 {
        return Err(INVALID);
    }
    let raw = list.get(0).map_err(|_| INVALID)?;
    // SAFETY: g_unix_fd_list_get returns a new owned duplicate. This is
    // its only owner. Even malformed descriptors close on the error path.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut kind: libc::c_int = 0;
    let mut length = std::mem::size_of_val(&kind) as libc::socklen_t;
    // SAFETY: fd remains open, kind and length are writable and length
    // describes the initialized storage supplied for SO_TYPE.
    let result = unsafe {
        libc::getsockopt(
            raw,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            std::ptr::addr_of_mut!(kind).cast(),
            &mut length,
        )
    };
    if result != 0 || kind != libc::SOCK_STREAM {
        return Err(INVALID);
    }
    let stream = UnixStream::from(fd);
    stream.peer_addr().map_err(|_| INVALID)?;
    Ok(stream)
}

fn token() -> Reply<String> {
    let mut bytes = [0u8; 16];
    // SAFETY: bytes is initialized writable memory of exactly bytes.len().
    let n = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), libc::GRND_NONBLOCK) };
    if n != bytes.len() as isize {
        return Err("Could not create a private request token. Please retry.");
    }
    Ok(format!("aster_{:032x}", u128::from_ne_bytes(bytes)))
}

pub(super) async fn inspect(address: &str) -> Reply<Support> {
    let portal = Portal::open(address).await?;
    let mut info = Support::parse(&portal.props(SHOT).await, &portal.props(CAST).await);
    info.legacy = portal.legacy;
    Ok(info)
}

pub(super) async fn run(
    address: &str,
    hub: Weak<Hub>,
    id: u64,
    kind: Kind,
    disconnected: Arc<AtomicBool>,
) -> Reply<()> {
    let mut portal = Portal::open(address).await?;
    portal.monitor(hub.clone(), id, disconnected);
    if kind == Kind::Screenshot {
        let support = Support::parse(&portal.props(SHOT).await, &Dict::new());
        if support.shot < 2 {
            return Err("Interactive screenshots require Screenshot portal version 2 or later.");
        }
        portal
            .ask(
                "Screenshot",
                Dict::from([
                    ("interactive".into(), true.to_variant()),
                    ("modal".into(), true.to_variant()),
                ]),
            )
            .await?;
        return Ok(());
    }
    let support = Support::parse(&Dict::new(), &portal.props(CAST).await);
    let remote = portal.share(hub.clone(), id, support).await?;
    if let Some(hub) = hub.upgrade() {
        hub.mark_live(id);
    }
    // Only watch for hangup or errors. Aster never asks for readable
    // events, consumes bytes or writes to this connection. SourceFuture
    // removes its GLib watch before the descriptor is dropped on abort.
    let fd = remote.as_raw_fd();
    glib::SourceFuture::new(move |send| {
        let mut send = Some(send);
        glib::source::unix_fd_source_new(
            fd,
            glib::IOCondition::HUP | glib::IOCondition::ERR | glib::IOCondition::NVAL,
            Some("Aster sharing test"),
            glib::Priority::DEFAULT,
            move |_, _| {
                if let Some(send) = send.take() {
                    let _ = send.send(());
                }
                glib::ControlFlow::Break
            },
        )
    })
    .await;
    Err("The PipeWire connection closed. Sharing test stopped.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unsupported_sources_and_untyped_capabilities() {
        let mut cast = Dict::from([
            ("version".into(), 5u32.to_variant()),
            ("AvailableSourceTypes".into(), 7u32.to_variant()),
        ]);
        assert_eq!(Support::parse(&Dict::new(), &cast).sources, 3);
        cast.insert("AvailableSourceTypes".into(), 4u32.to_variant());
        assert_eq!(Support::parse(&Dict::new(), &cast).sources, 0);
        cast.insert("AvailableSourceTypes".into(), 1u32.to_variant());
        cast.insert("version".into(), "2".to_variant());
        let info = Support::parse(&cast, &cast);
        assert_eq!((info.shot, info.cast, info.sources), (0, 0, 0));
    }

    #[test]
    fn ignore_screenshot_payload_and_bound_session_metadata() {
        let payload = Dict::from([("uri".into(), "private".repeat(12000).to_variant())]);
        let args = (0u32, payload).to_variant();
        assert_eq!(response(&args, false), Ok(Dict::new()));
        assert_eq!(response(&args, true), Err(INVALID));
        assert_eq!(response(&(0u32, "odd").to_variant(), false), Err(INVALID));
        for code in [1u32, 2, u32::MAX] {
            assert!(response(&(code, Dict::new()).to_variant(), false).is_err());
        }
    }

    #[test]
    fn allow_one_requested_monitor_or_window_only() {
        let stream = |ty: u32| (10u32, Dict::from([("source_type".into(), ty.to_variant())]));
        let value = |types: &[u32]| {
            types
                .iter()
                .copied()
                .map(stream)
                .collect::<Vec<_>>()
                .to_variant()
        };
        assert!(verify_stream(&value(&[1]), 3).is_ok());
        assert!(verify_stream(&value(&[2]), 2).is_ok());
        assert!(verify_stream(&value(&[2]), 1).is_err());
        for invalid in [&[][..], &[1, 2], &[3], &[4]] {
            assert!(verify_stream(&value(invalid), 3).is_err());
        }
        assert!(verify_stream(&"no streams".to_variant(), 3).is_err());
    }

    #[test]
    fn reject_missing_extra_and_unconnected_descriptors() {
        let empty = gio::UnixFDList::new();
        assert!(socket(&empty, Handle(0)).is_err());
        let (a, b) = UnixStream::pair().unwrap();
        let extra = gio::UnixFDList::from_array([a, b]);
        assert!(socket(&extra, Handle(0)).is_err());
        let (a, _b) = UnixStream::pair().unwrap();
        let good = gio::UnixFDList::from_array([a]);
        assert!(socket(&good, Handle(0)).is_ok());
        assert!(socket(&good, Handle(-1)).is_err());
        let wrong =
            gio::UnixFDList::from_array([std::os::unix::net::UnixDatagram::unbound().unwrap()]);
        assert!(socket(&wrong, Handle(0)).is_err());
        let file = gio::UnixFDList::from_array([tempfile::tempfile().unwrap()]);
        assert!(socket(&file, Handle(0)).is_err());
    }

    #[test]
    fn tokens_are_fresh_dbus_path_elements() {
        let a = token().unwrap();
        let b = token().unwrap();
        assert_ne!(a, b);
        assert!(ObjectPath::try_from(format!("{ROOT}/request/1_2/{a}")).is_ok());
    }
}
