//! A QEMU virtio-gpu can lose its scanout buffers on wake (QEMU #2520).
//! Recommit only the exact current modes when the VM resumes. No monitor
//! choices cross a command line or D-Bus and no background timer is needed.
//! On physical hardware and in both preview modes there is no subscription.

use super::{
    guard::{endpoint, open},
    layout::{Layout, Scope},
    wire::Result,
};
use gtk::prelude::*;
use std::fs;

fn qemu_virtio() -> bool {
    fs::read_to_string("/sys/class/dmi/id/sys_vendor").is_ok_and(|s| s.trim() == "QEMU")
        && fs::read_dir("/sys/bus/pci/devices").is_ok_and(|mut devices| {
            devices.any(|dev| {
                dev.is_ok_and(|d| {
                    fs::read_to_string(d.path().join("uevent"))
                        .is_ok_and(|info| info.lines().any(|line| line == "PCI_ID=1AF4:1050"))
                })
            })
        })
}

pub(super) fn virtual_only(layout: &Layout) -> bool {
    layout.editable(Scope::Login).is_ok()
        && layout.outputs.iter().all(|o| {
            o.model.trim() == "QEMU Monitor"
                && o.name
                    .strip_prefix("Virtual-")
                    .is_some_and(|num| !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn restore_scanout() -> Result<()> {
    let Some((Scope::Login, path)) = endpoint(true) else {
        return Ok(());
    };
    let mut wire = open(Scope::Login, &path)?;
    let Some(layout) = wire.snapshot().filter(virtual_only) else {
        return Ok(());
    };
    // A replug or changes from elsewhere invalidate the compositor serial.
    // There must be no retry with a layout read before the change.
    wire.refresh_modes(&layout)?;
    Ok(())
}

pub(crate) fn watch_resume(window: &gtk::Window) {
    if cfg!(test) || !crate::session::standalone() || !qemu_virtio() {
        return;
    }
    let window = window.downgrade();
    glib::MainContext::default().spawn_local(async move {
        let Ok(bus) = gio::DBusConnection::for_address_future(
            "unix:path=/run/dbus/system_bus_socket",
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None::<&gio::DBusAuthObserver>,
        )
        .await
        else {
            return;
        };
        let Some(window) = window.upgrade() else {
            return;
        };
        bus.set_exit_on_close(false);
        let hook = bus.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                if args.get::<(bool,)>() == Some((false,)) {
                    glib::MainContext::default().spawn_local(async {
                        if let Ok(Err(why)) = gio::spawn_blocking(restore_scanout).await {
                            eprintln!("Aster could not restore the virtual display. {why}");
                        }
                    });
                }
            },
        );
        let hook = std::cell::Cell::new(Some(hook));
        window.connect_destroy(move |_| {
            if let Some(id) = hook.take() {
                bus.signal_unsubscribe(id);
            }
        });
    });
}
