//! One private connection owns the host and, when available, the watcher.
//! Every remote method uses NO_AUTO_START. Once an item is registered we
//! pin its unique owner, so a replacement service cannot inherit its clicks.

use super::{data::Info, menu::MENU, Item, Strip};
use glib::{SendWeakRef, Variant};
use gtk::{prelude::*, subclass::prelude::*};
use std::{rc::Rc, time::Duration};

const DAEMON: &str = "org.freedesktop.DBus";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const OBJECT: &str = "/StatusNotifierWatcher";
const PROPS: &str = "org.freedesktop.DBus.Properties";
pub(super) const ITEM: &str = "org.kde.StatusNotifierItem";
const MAX_ITEMS: usize = 32;

const INTERFACE: &str = r#"<node>
<interface name="org.kde.StatusNotifierWatcher">
  <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
  <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
  <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
  <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
  <property name="ProtocolVersion" type="i" access="read"/>
  <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
  <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
  <signal name="StatusNotifierHostRegistered"/>
  <signal name="StatusNotifierHostUnregistered"/>
</interface>
</node>"#;

pub(super) struct Bus {
    conn: gio::DBusConnection,
    host: String,
    registration: Option<gio::RegistrationId>,
    subscriptions: Vec<gio::SignalSubscriptionId>,
}

impl Drop for Bus {
    fn drop(&mut self) {
        for id in self.subscriptions.drain(..) {
            self.conn.signal_unsubscribe(id);
        }
        if let Some(id) = self.registration.take() {
            let _ = self.conn.unregister_object(id);
        }
        self.conn.close(gio::Cancellable::NONE, |_| {});
    }
}

pub(super) async fn call(
    conn: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: Variant,
) -> Option<Variant> {
    conn.call_future(
        Some(name),
        path,
        interface,
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1500,
    )
    .await
    .ok()
}

async fn daemon(conn: &gio::DBusConnection, method: &str, args: Variant) -> Option<Variant> {
    call(conn, DAEMON, "/org/freedesktop/DBus", DAEMON, method, args).await
}

async fn pid(conn: &gio::DBusConnection, name: &str) -> Option<u32> {
    daemon(conn, "GetConnectionUnixProcessID", (name,).to_variant())
        .await?
        .get::<(u32,)>()
        .map(|v| v.0)
}

async fn owner(conn: &gio::DBusConnection, name: &str) -> Option<String> {
    let (id,) = daemon(conn, "GetNameOwner", (name,).to_variant())
        .await?
        .get::<(String,)>()?;
    gio::dbus_is_unique_name(&id).then_some(id)
}

async fn request(conn: &gio::DBusConnection, name: &str) -> Option<bool> {
    // DO_NOT_QUEUE, without REPLACE_EXISTING or ALLOW_REPLACEMENT.
    let (reply,) = daemon(conn, "RequestName", (name, 4u32).to_variant())
        .await?
        .get::<(u32,)>()?;
    Some(matches!(reply, 1 | 4))
}

pub(super) async fn start(
    weak: glib::WeakRef<Strip>,
    address: String,
    generation: u64,
) -> Option<()> {
    let conn = gio::DBusConnection::for_address_future(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await
    .ok()?;
    conn.set_exit_on_close(false);
    let mut bus = Bus {
        conn,
        host: format!("org.kde.StatusNotifierHost-{}", std::process::id()),
        registration: None,
        subscriptions: vec![],
    };
    // Validate the running process on the guarded private bus before
    // requesting any name, even in the absence of a Plasma watcher.
    let c = &bus.conn;
    if pid(c, "io.asterdesktop.Shell").await? != std::process::id()
        || daemon(c, "NameHasOwner", ("org.kde.KWin",).to_variant())
            .await?
            .get::<(bool,)>()?
            .0
        || weak.upgrade().is_none_or(|strip| {
            strip.imp().closed.get() || strip.imp().generation.get() != generation
        })
        || !request(c, &bus.host).await?
    {
        return None;
    }
    let strip = weak.upgrade()?;
    if strip.imp().closed.get() || strip.imp().generation.get() != generation {
        return None;
    }
    let xml = gio::DBusNodeInfo::for_xml(INTERFACE)
        .ok()?
        .lookup_interface(WATCHER)?;
    // GDBus marshals these callbacks to the registration context. Keep
    // only weak references, including in the property getter.
    let methods: SendWeakRef<_> = weak.clone().into();
    let props = methods.clone();
    bus.registration = Some(
        c.register_object(
            OBJECT,
            &xml,
            move |_, sender, _, _, method, args, invocation| {
                let accepted = methods
                    .upgrade()
                    .is_some_and(|strip| strip.register(sender, method, &args));
                if accepted {
                    invocation.return_value(Some(&().to_variant()));
                } else {
                    invocation.return_dbus_error(
                        "org.freedesktop.DBus.Error.InvalidArgs",
                        "Invalid or unavailable indicator",
                    );
                }
            },
            move |_, _, _, _, property| match property {
                "RegisteredStatusNotifierItems" => props
                    .upgrade()
                    .map(|s| s.registered())
                    .unwrap_or_default()
                    .to_variant(),
                "IsStatusNotifierHostRegistered" => true.to_variant(),
                _ => 0i32.to_variant(),
            },
            |_, _, _, _, _, _| false,
        )
        .ok()?,
    );
    // One match per interface, independent of how many apps are running.
    // Bus daemon and watcher traffic is filtered by origin. All client
    // signals are matched against the exact unique name AND object path.
    for (from, iface, member, path, arg0) in [
        (
            Some(DAEMON),
            DAEMON,
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            None,
        ),
        (Some(WATCHER), WATCHER, None, Some(OBJECT), None),
        (None, ITEM, None, None, None),
        (None, PROPS, Some("PropertiesChanged"), None, Some(ITEM)),
        (None, MENU, None, None, None),
    ] {
        let target = weak.clone();
        let id = c.signal_subscribe(
            from,
            Some(iface),
            member,
            path,
            arg0,
            gio::DBusSignalFlags::NONE,
            move |conn, sender, path, iface, method, args| {
                if let Some(strip) = target
                    .upgrade()
                    .filter(|s| s.connection().as_ref() == Some(conn))
                {
                    strip.signal(sender, path, iface, method, args);
                }
            },
        );
        bus.subscriptions.push(id);
    }
    let lost: SendWeakRef<_> = weak.into();
    c.connect_closed(move |conn, _, _| {
        if let Some(strip) = lost
            .upgrade()
            .filter(|s| s.connection().as_ref() == Some(conn))
        {
            strip.release();
        }
    });
    strip.imp().bus.replace(Some(bus));
    strip.acquire();
    Some(())
}

/// Path form uses the authenticated method sender. Service form uses
/// /StatusNotifierItem. Existing watchers return a combined service/path.
fn endpoint(value: &str, sender: Option<&str>) -> Option<(String, String)> {
    if value.len() > 768 {
        return None;
    }
    let (service, path) = match value.find('/') {
        Some(0) => (sender?, value),
        Some(split) if sender.is_none() => value.split_at(split),
        Some(_) => return None,
        None => (value, "/StatusNotifierItem"),
    };
    if service.len() > 255
        || !gio::dbus_is_name(service)
        || matches!(service, DAEMON | WATCHER)
        || path.len() > 512
        || !Variant::is_object_path(path)
    {
        return None;
    }
    Some((service.to_owned(), path.to_owned()))
}

impl Strip {
    pub(super) fn connection(&self) -> Option<gio::DBusConnection> {
        self.imp().bus.borrow().as_ref().map(|b| b.conn.clone())
    }

    fn local_watcher(&self) -> bool {
        self.connection()
            .and_then(|c| c.unique_name())
            .is_some_and(|id| id.as_str() == self.imp().watcher.borrow().as_str())
    }

    fn acquire(&self) {
        let Some(conn) = self.connection() else {
            return;
        };
        let weak = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let Some(owned) = request(&conn, WATCHER).await else {
                return;
            };
            let current = if owned {
                conn.unique_name().map(|s| s.to_string())
            } else {
                owner(&conn, WATCHER).await
            };
            if let (Some(strip), Some(id)) = (weak.upgrade(), current) {
                // NameOwnerChanged may already have installed this owner,
                // or a subsequent one, while the call was in flight.
                if strip.connection().as_ref() == Some(&conn)
                    && strip.imp().watcher.borrow().is_empty()
                {
                    strip.watcher(&id);
                }
            }
        });
    }

    fn watcher(&self, id: &str) {
        if self.imp().watcher.borrow().as_str() == id {
            return;
        }
        self.imp().watcher.replace(id.to_owned());
        self.imp().items.take();
        self.render();
        if id.is_empty() {
            self.acquire();
        } else if self.local_watcher() {
            self.emit("StatusNotifierHostRegistered", ().to_variant());
        } else {
            let Some(conn) = self.connection() else {
                return;
            };
            let Some(host) = self.imp().bus.borrow().as_ref().map(|b| b.host.clone()) else {
                return;
            };
            let id = id.to_owned();
            let weak = self.downgrade();
            glib::MainContext::default().spawn_local(async move {
                let _ = call(
                    &conn,
                    &id,
                    OBJECT,
                    WATCHER,
                    "RegisterStatusNotifierHost",
                    (host,).to_variant(),
                )
                .await;
                if let Some(strip) = weak.upgrade() {
                    strip.snapshot();
                }
            });
        }
    }

    fn emit(&self, name: &str, args: Variant) {
        if let Some(c) = self.connection() {
            let _ = c.emit_signal(None, OBJECT, WATCHER, name, Some(&args));
        }
    }

    fn signal(&self, sender: &str, path: &str, iface: &str, method: &str, args: &Variant) {
        match iface {
            DAEMON => {
                let Some((name, old, new)) = args.get::<(String, String, String)>() else {
                    return;
                };
                if name == WATCHER {
                    self.watcher(&new);
                } else if !old.is_empty() {
                    self.remove_if(|item| item.service == name || item.owner.get() == Some(&name));
                }
            }
            WATCHER if !self.local_watcher() && self.imp().watcher.borrow().as_str() == sender => {
                if matches!(
                    method,
                    "StatusNotifierItemRegistered" | "StatusNotifierItemUnregistered"
                ) {
                    self.snapshot();
                }
            }
            ITEM | PROPS => {
                if let Some(item) = self
                    .imp()
                    .items
                    .borrow()
                    .iter()
                    .find(|i| i.matches(sender, path))
                {
                    self.refresh(item);
                }
            }
            MENU if matches!(method, "LayoutUpdated" | "ItemsPropertiesUpdated") => {
                if let Some(menu) = self.imp().popup.borrow().clone() {
                    menu.updated(sender, path);
                }
            }
            _ => {}
        }
    }

    /// Keep one timer or query outstanding. If the owner or registry
    /// changes during the call, discard that answer and ask once more.
    fn snapshot(&self) {
        if self.local_watcher() {
            return;
        }
        if self.imp().snapshot.replace(true) {
            self.imp().snapshot_changed.set(true);
            return;
        }
        let weak = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            glib::timeout_future(Duration::from_millis(40)).await;
            let Some(strip) = weak.upgrade() else { return };
            strip.imp().snapshot_changed.set(false);
            let Some(conn) = strip.connection() else {
                strip.imp().snapshot.set(false);
                return;
            };
            let watcher = strip.imp().watcher.borrow().clone();
            if watcher.is_empty() || strip.local_watcher() {
                strip.imp().snapshot.set(false);
                return;
            }
            drop(strip);
            let response = call(
                &conn,
                &watcher,
                OBJECT,
                PROPS,
                "Get",
                (WATCHER, "RegisteredStatusNotifierItems").to_variant(),
            )
            .await;
            let Some(strip) = weak.upgrade() else { return };
            strip.imp().snapshot.set(false);
            if strip.imp().snapshot_changed.replace(false) {
                strip.snapshot();
                return;
            }
            let Some(reply) = response else { return };
            if watcher != *strip.imp().watcher.borrow()
                || reply.size() > 65536
                || reply.type_().as_str() != "(v)"
            {
                return;
            }
            let Some(keys) = reply.child_value(0).as_variant() else {
                return;
            };
            if keys.type_().as_str() != "as" {
                return;
            }
            let names: Vec<_> = keys
                .iter()
                .take(MAX_ITEMS)
                .filter_map(|v| endpoint(v.str()?, None))
                .collect();
            strip.remove_if(|entry| {
                !names
                    .iter()
                    .any(|(s, p)| *s == entry.service && *p == entry.path)
            });
            for (service, path) in names {
                strip.add(service, path, None);
            }
        });
    }

    fn register(&self, sender: &str, method: &str, args: &Variant) -> bool {
        if !self.local_watcher() || args.size() > 1024 {
            return false;
        }
        let Some((value,)) = args.get::<(String,)>() else {
            return false;
        };
        if method == "RegisterStatusNotifierHost" {
            // This watcher always has our own live host. Additional hosts
            // do not change IsStatusNotifierHostRegistered.
            return value.len() <= 255 && gio::dbus_is_name(&value);
        }
        let Some((service, path)) = endpoint(&value, Some(sender)) else {
            return false;
        };
        self.add(service, path, Some(sender.to_owned()))
    }

    fn registered(&self) -> Vec<String> {
        self.imp()
            .items
            .borrow()
            .iter()
            .filter(|i| i.info.borrow().is_some())
            .map(|i| i.id())
            .collect()
    }

    fn remove_if(&self, mut matches: impl FnMut(&Item) -> bool) {
        let mut removed = Vec::new();
        self.imp().items.borrow_mut().retain(|item| {
            if !matches(item) {
                return true;
            }
            if item.info.borrow().is_some() {
                removed.push(item.id());
            }
            false
        });
        if removed.is_empty() {
            return;
        }
        if self.local_watcher() {
            for id in removed {
                self.emit("StatusNotifierItemUnregistered", (id,).to_variant());
            }
        }
        self.render();
    }

    fn add(&self, service: String, path: String, sender: Option<String>) -> bool {
        let Some(conn) = self.connection() else {
            return false;
        };
        let mut items = self.imp().items.borrow_mut();
        if items
            .iter()
            .any(|item| item.service == service && item.path == path)
        {
            return true;
        }
        if items.len() >= MAX_ITEMS {
            return false;
        }
        let entry = Rc::new(Item {
            service: service.clone(),
            path,
            ..Default::default()
        });
        let pending = Rc::downgrade(&entry);
        items.push(entry);
        let weak = self.downgrade();
        // Reply to registration before asking for item properties. Some
        // clients block their GUI thread until registration returns.
        glib::MainContext::default().spawn_local(async move {
            let mut authenticated = owner(&conn, &service).await;
            if let (Some(sender), Some(name)) = (sender, authenticated.as_ref()) {
                // KStatusNotifierItem exports each item on a separate
                // connection. Allow a second connection of the same process,
                // but do not let an unrelated peer claim a different app.
                if *name != sender {
                    let a = pid(&conn, &sender).await;
                    if a.is_none() || a != pid(&conn, name).await {
                        authenticated = None;
                    }
                }
            }
            let (Some(strip), Some(item)) = (weak.upgrade(), pending.upgrade()) else {
                return;
            };
            if let Some(name) = authenticated {
                let _ = item.owner.set(name);
                strip.refresh(&item);
            } else {
                strip.remove_if(|i| std::ptr::eq(i, item.as_ref()));
            }
        });
        true
    }

    /// Never overlap requests for the same icon. A burst of signals produces
    /// one refresh, plus at most one more if state changed during the call.
    fn refresh(&self, item: &Rc<Item>) {
        let Some(conn) = self.connection() else {
            return;
        };
        if item.busy.replace(true) {
            item.dirty.set(true);
            return;
        }
        let target = Rc::downgrade(item);
        let weak = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            glib::timeout_future(Duration::from_millis(55)).await;
            let Some(item) = target.upgrade() else { return };
            item.dirty.set(false);
            let Some(name) = item.owner.get().cloned() else {
                return;
            };
            let path = item.path.clone();
            drop(item);
            let request = call(&conn, &name, &path, PROPS, "GetAll", (ITEM,).to_variant());
            // No outstanding reply can revive a disconnected item.
            let response = request.await;
            let (Some(strip), Some(item)) = (weak.upgrade(), target.upgrade()) else {
                return;
            };
            item.busy.set(false);
            let info = response.and_then(|v| Info::read(&v, strip.scale_factor()));
            if let Some(info) = info {
                let first = item.info.replace(Some(info)).is_none();
                if first && strip.local_watcher() {
                    strip.emit("StatusNotifierItemRegistered", (item.id(),).to_variant());
                }
                strip.update(&item);
            } else if item.info.borrow().is_none() {
                strip.remove_if(|i| std::ptr::eq(i, item.as_ref()));
            }
            if item.dirty.replace(false) {
                strip.refresh(&item);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accept_both_kde_registration_forms_but_never_foreign_paths() {
        let path = "/org/acme/Indicator";
        assert_eq!(
            endpoint(path, Some(":1.2")),
            Some((":1.2".into(), path.into()))
        );
        assert_eq!(
            endpoint("app.sample.Item", Some(":1.2")),
            Some(("app.sample.Item".into(), "/StatusNotifierItem".into()))
        );
        assert!(endpoint(":1.4/path", Some(":1.2")).is_none());
        assert_eq!(
            endpoint(":1.4/path", None),
            Some((":1.4".into(), "/path".into()))
        );
        for bad in [
            "",
            " bad.name",
            "bad",
            "/foo/../bad",
            "//x",
            "org.freedesktop.DBus",
            "/foo-bar",
        ] {
            assert!(endpoint(bad, Some(":1.2")).is_none(), "{bad}");
        }
    }
}
