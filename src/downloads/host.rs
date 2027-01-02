//! Native messaging endpoint. Each profile gets a random, session-only
//! bus name and its own in-memory list. The browser owns the process.
//! No listener, local HTTP service, history database or login daemon.
use super::{
    protocol::{Message, Request, Snapshot, MAX_FRAME},
    registration::Browser,
    IFACE, PATH, PREFIX,
};
use crate::{lumen::APP_ID, session::peers::peer, SHELL_ID};
use gio::{prelude::*, DBusConnection, DBusMethodInvocation, UnixInputStream, UnixOutputStream};
use glib::{MainLoop, Priority, Variant};
use std::{
    cell::{Cell, RefCell},
    os::fd::AsFd,
    rc::Rc,
    time::Duration,
};

struct Host {
    browser: Browser,
    bus: DBusConnection,
    output: UnixOutputStream,
    state: RefCell<Snapshot>,
    serial: Cell<u32>,
    pending: RefCell<Option<(u32, DBusMethodInvocation)>>,
    main: MainLoop,
}

// GDBus method handlers are dispatched on the registration context.
// Keep all GTK-free browser state local to this short-lived main loop.
thread_local! {
    static CURRENT: RefCell<Option<Rc<Host>>> = const { RefCell::new(None) };
}

async fn read(input: &UnixInputStream, size: usize) -> Option<Vec<u8>> {
    if !(1..=MAX_FRAME).contains(&size) {
        return None;
    }
    let (data, n, error) = input
        .read_all_future(vec![0u8; size], Priority::DEFAULT)
        .await
        .ok()?;
    (size == n && error.is_none()).then_some(data)
}

async fn receive(input: &UnixInputStream) -> Option<Message> {
    let size = u32::from_ne_bytes(read(input, 4).await?.try_into().ok()?) as usize;
    let body = read(input, size).await?;
    serde_json::from_slice(&body).ok()
}

impl Host {
    async fn send(&self, value: serde_json::Value) -> bool {
        let Ok(data) = serde_json::to_vec(&value) else {
            return false;
        };
        if data.len() > MAX_FRAME {
            return false;
        }
        let mut bytes = (data.len() as u32).to_ne_bytes().to_vec();
        bytes.extend(data);
        matches!(self.output.write_all_future(bytes,Priority::DEFAULT).await,
            Ok((v,n,None)) if v.len()==n)
    }

    fn summary(&self, clear: bool) {
        let stats = if clear {
            Snapshot::default().summary()
        } else {
            self.state.borrow().summary()
        };
        // File names, download IDs and browser identity never go to
        // the shell. Browser-native completion notifications stay in control.
        let _ = self.bus.emit_signal(
            Some(SHELL_ID),
            PATH,
            IFACE,
            "TransfersChanged",
            Some(&stats.to_variant()),
        );
    }

    fn acknowledge(&self, serial: u32, ok: bool) {
        let mut pending = self.pending.borrow_mut();
        if pending.as_ref().is_some_and(|(s, _)| *s == serial) {
            if let Some((_, call)) = pending.take() {
                call.return_value(Some(&(ok,).to_variant()));
            }
        }
    }

    async fn listen(&self, input: UnixInputStream) {
        if !self.send(serde_json::json!({"type":"ready"})).await {
            return;
        }
        while let Some(message) = receive(&input).await {
            if !self.browser.granted() {
                break;
            }
            let next = match message {
                Message::Snapshot { items, more } => Snapshot {
                    items,
                    more,
                    unavailable: false,
                },
                Message::Unavailable {} => Snapshot {
                    unavailable: true,
                    ..Default::default()
                },
                Message::Ack { serial, ok } => {
                    self.acknowledge(serial, ok);
                    continue;
                }
            };
            if !next.valid() {
                break;
            }
            let changed = next.summary() != self.state.borrow().summary();
            self.state.replace(next);
            if changed {
                self.summary(false);
            }
        }
    }

    async fn handle(self: &Rc<Self>, method: &str, args: &Variant, call: DBusMethodInvocation) {
        if method == "Snapshot" {
            if let Ok(text) = serde_json::to_string(&(self.browser, &*self.state.borrow())) {
                call.return_value(Some(&(text,).to_variant()));
                return;
            }
        } else if method == "Control" && self.pending.borrow().is_none() && args.size() <= 512 {
            let request = args
                .get::<(String,)>()
                .and_then(|(v,)| serde_json::from_str::<Request>(&v).ok());
            if let Some(request) = request.filter(|r| self.state.borrow().accepts(r)) {
                let serial = self.serial.get().wrapping_add(1);
                self.serial.set(serial);
                let mut value = serde_json::json!(request);
                value["serial"] = serial.into();
                self.pending.replace(Some((serial, call)));
                let weak = Rc::downgrade(self);
                glib::timeout_add_local_once(Duration::from_secs(4), move || {
                    if let Some(host) = weak.upgrade() {
                        host.acknowledge(serial, false);
                    }
                });
                if !self.send(value).await {
                    self.acknowledge(serial, false);
                    self.main.quit();
                }
                return;
            }
        }
        unavailable(call);
    }
}

fn unavailable(call: DBusMethodInvocation) {
    call.return_dbus_error("io.asterdesktop.Lumen.Unavailable", "Download unavailable");
}

const XML: &str = r#"<node><interface name="io.asterdesktop.Lumen.Downloads">
<method name="Snapshot"><arg type="s" direction="out"/></method>
<method name="Control"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
<signal name="TransfersChanged"><arg type="u"/><arg type="u"/><arg type="u"/><arg type="u"/><arg type="t"/><arg type="t"/></signal>
</interface></node>"#;

fn serve(browser: Browser) -> Option<()> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let iface = gio::DBusNodeInfo::for_xml(XML)
        .ok()?
        .lookup_interface(IFACE)?;
    let object = bus
        .register_object(
            PATH,
            &iface,
            |bus, sender, _, _, method, args, call| {
                let sender = sender.to_owned();
                let method = method.to_owned();
                glib::spawn_future_local(async move {
                    if args.size() <= 512
                        && peer(&bus, APP_ID).await.as_deref() == Some(sender.as_str())
                    {
                        let current = CURRENT.with_borrow(Clone::clone);
                        if let Some(host) = current.filter(|h| h.browser.granted()) {
                            host.handle(&method, &args, call).await;
                            return;
                        }
                    }
                    unavailable(call);
                });
            },
            |_, _, _, _, _| false.to_variant(),
            |_, _, _, _, _, _| false,
        )
        .ok()?;

    let name = format!("{PREFIX}{}", glib::uuid_string_random().replace('-', ""));
    let reply = bus
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name, 4u32).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    if reply.get::<(u32,)>() != Some((1,)) {
        return None;
    }
    let stdin = std::io::stdin().as_fd().try_clone_to_owned().ok()?;
    let stdout = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    // SAFETY: both descriptors are fresh owned duplicates. Only the GIO
    // streams ever read, write or close these copies.
    let (input, output) = unsafe {
        (
            UnixInputStream::take_fd(stdin),
            UnixOutputStream::take_fd(stdout),
        )
    };
    let main = MainLoop::new(None, false);
    let host = Rc::new(Host {
        browser,
        bus,
        output,
        main: main.clone(),
        serial: Cell::new(0),
        state: RefCell::new(Snapshot::default()),
        pending: RefCell::new(None),
    });
    CURRENT.replace(Some(host.clone()));
    let reader = host.clone();
    glib::spawn_future_local(async move {
        reader.listen(input).await;
        reader.main.quit();
    });
    let check = host.clone();
    let timer = glib::timeout_add_local(Duration::from_secs(2), move || {
        if !check.browser.granted() {
            check.main.quit();
        } else if check.state.borrow().summary() != Default::default() {
            check.summary(false);
        }
        glib::ControlFlow::Continue
    });
    main.run();
    timer.remove();
    CURRENT.take();
    host.summary(true);
    let _ = host.bus.unregister_object(object);
    Some(())
}

pub(crate) fn host() -> glib::ExitCode {
    let args = std::env::args_os().skip(2).collect::<Vec<_>>();
    match Browser::invocation(&args).and_then(serve) {
        Some(()) => glib::ExitCode::SUCCESS,
        None => glib::ExitCode::FAILURE,
    }
}
