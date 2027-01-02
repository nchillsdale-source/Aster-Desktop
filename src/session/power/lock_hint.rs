//! The locker sends stop-capture immediately after a confirmed lock. Also
//! listen for our own logind session's lock hint on a separate connection.
//! This covers a delayed user bus and lockers that only inform logind. No
//! polling, actions or fallback to another seat or a host preview session.
use super::{call, connect, MANAGER, PATH, SERVICE, SESSION};
use glib::{variant::ObjectPath, ToVariant, Variant, VariantDict};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

fn locked(args: &Variant) -> bool {
    args.type_().as_str() == "(sa{sv}as)"
        && args.child_value(0).str() == Some(SESSION)
        && VariantDict::new(Some(&args.child_value(1)))
            .lookup::<bool>("LockedHint")
            .ok()
            .flatten()
            == Some(true)
}

fn connection() -> Option<(gio::DBusConnection, ObjectPath)> {
    let bus = connect().ok()?;
    bus.set_exit_on_close(false);
    let (path,) = call(
        &bus,
        PATH,
        MANAGER,
        "GetSessionByPID",
        (std::process::id(),).to_variant(),
        false,
    )
    .ok()?
    .get::<(ObjectPath,)>()?;
    Some((bus, path))
}

pub(crate) fn watch(window: &gtk::Window, shell: &Rc<crate::shell::Shell>) {
    if cfg!(test) || !crate::session::standalone() {
        return;
    }
    let owner = window.downgrade();
    let shell = Rc::downgrade(shell);
    glib::spawn_future_local(async move {
        let Ok(Some((bus, path))) = gio::spawn_blocking(connection).await else {
            return;
        };
        let Some(window) = owner.upgrade() else {
            return;
        };
        let hook = bus.signal_subscribe(
            Some(SERVICE),
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some(&path),
            Some(SESSION),
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                if locked(args) {
                    if let Some(shell) = shell.upgrade() {
                        shell.lock_private_tools();
                    }
                }
            },
        );
        let hook = Cell::new(Some(hook));
        window.connect_destroy(move |_| {
            if let Some(id) = hook.take() {
                bus.signal_unsubscribe(id);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revoke_only_on_positive_session_lock_hint() {
        let signal = |what: &str, field: &str, state: Variant| {
            let dict = VariantDict::new(None);
            dict.insert_value(field, &state);
            Variant::tuple_from_iter([
                what.to_variant(),
                dict.end(),
                Vec::<String>::new().to_variant(),
            ])
        };
        assert!(locked(&signal(SESSION, "LockedHint", true.to_variant())));
        assert!(!locked(&signal(SESSION, "LockedHint", false.to_variant())));
        assert!(!locked(&signal(SESSION, "Active", true.to_variant())));
        assert!(!locked(&signal(SESSION, "LockedHint", "true".to_variant())));
        assert!(!locked(&signal(MANAGER, "LockedHint", true.to_variant())));
        assert!(!locked(&"bad".to_variant()));
    }
}
