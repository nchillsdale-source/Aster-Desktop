//! Display only the services requested by aster-session.target. A status
//! check must never start anything or query a preview's host desktop.
use super::{ui, App};
use crate::{locale::tr, session};
use glib::{variant::ObjectPath, ToVariant, Variant};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

struct Helper {
    key: &'static str,
    unit: &'static str,
    desktop: Option<&'static str>,
    icon: &'static str,
    title: &'static str,
    detail: &'static str,
}

const HELPERS: [Helper; 5] = [
    Helper {
        key: "nm-applet",
        unit: r"app-nm\x2dapplet@autostart.service",
        desktop: Some("nm-applet.desktop"),
        icon: "aster-wifi",
        title: "Wi-Fi and wired networks",
        detail: "NetworkManager Applet",
    },
    Helper {
        key: "blueman-applet",
        unit: "app-blueman@autostart.service",
        desktop: Some("blueman.desktop"),
        icon: "aster-bluetooth",
        title: "Bluetooth",
        detail: "Blueman Applet",
    },
    Helper {
        key: "xwaylandvideobridge",
        unit: "app-org.kde.xwaylandvideobridge@autostart.service",
        desktop: Some("org.kde.xwaylandvideobridge.desktop"),
        icon: "aster-share",
        title: "XWayland Video Bridge",
        detail: "Screen sharing for X11 apps when XWayland is available",
    },
    Helper {
        key: "idle",
        unit: "aster-idle.service",
        desktop: None,
        icon: "aster-lock",
        title: "Automatic Lock",
        detail: "Watches for inactivity and sleep",
    },
    Helper {
        key: "authentication",
        unit: "aster-authentication.service",
        desktop: None,
        icon: "aster-privacy",
        title: "Authentication prompts",
        detail: "Asks for permission when apps need administrator access",
    },
];

/// Match exact service names from the process's user-manager cgroup.
/// Executable names alone are not evidence of a sign-in helper.
pub(super) fn title_for_unit(unit: &str) -> Option<&'static str> {
    HELPERS.iter().find(|h| h.unit == unit).map(|h| h.title)
}

// Some packages expose the same executable under another launcher ID.
// Do not request a second applet or bypass the bridge's XWayland check.
pub(super) fn managed(id: &str, app: Option<&App>) -> bool {
    let executable = app.map(|app| app.info.executable());
    let name = executable.as_ref().and_then(|p| p.file_name()?.to_str());
    HELPERS.iter().any(|helper| {
        helper.desktop.is_some() && (helper.desktop == Some(id) || name == Some(helper.key))
    })
}

pub(super) fn group() -> gtk::Box {
    let group = ui::preferences::group("");
    group.set_widget_name("startup-helpers");
    let header = ui::hbox(8);
    header.pack_start(
        &ui::paragraph(tr("Aster Session Helpers"), "pref-title"),
        true,
        true,
        0,
    );
    group.add(&header);
    group.add(&ui::paragraph(
        tr("Aster starts these services at sign-in when available. They’re managed separately from your apps."),
        "pref-help",
    ));
    let address = session::bus();
    let labels = HELPERS.each_ref().map(|helper| {
        let row = ui::hbox(10);
        row.add(&ui::icon(helper.icon, 22));
        let text = ui::vbox(2);
        text.add(&ui::paragraph(tr(helper.title), "pref-caption"));
        text.add(&ui::paragraph(tr(helper.detail), "pref-help"));
        row.pack_start(&text, true, true, 0);
        let label = ui::paragraph("", "pref-caption");
        label.set_xalign(1.0);
        label.set_widget_name(&format!("startup-status-{}", helper.key));
        row.add(&label);
        group.add(&row);
        label
    });
    let Some(address) = address else {
        render(&labels, ["Preview only"; HELPERS.len()]);
        return group;
    };

    // Read on page entry or explicit refresh. No polling in the desktop,
    // and no change to keyboard focus when an asynchronous reply arrives.
    let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh helper status"));
    refresh.set_widget_name("startup-refresh-helpers");
    refresh.set_size_request(44, 44);
    header.add(&refresh);
    let busy = Rc::new(Cell::new(false));
    refresh.connect_clicked(move |_| {
        if busy.replace(true) {
            return;
        }
        render(&labels, ["Checking…"; HELPERS.len()]);
        let labels = labels.clone();
        let busy = busy.clone();
        glib::MainContext::default().spawn_local(async move {
            let statuses = read(address)
                .await
                .unwrap_or(["Status unknown"; HELPERS.len()]);
            render(&labels, statuses);
            busy.set(false);
        });
    });
    group.connect_map(move |_| refresh.clicked());
    group
}

type Labels = [gtk::Label; HELPERS.len()];
type Statuses = [&'static str; HELPERS.len()];

fn render(labels: &Labels, statuses: Statuses) {
    for ((label, helper), status) in labels.iter().zip(&HELPERS).zip(statuses) {
        let text = tr(status);
        label.set_text(text);
        ui::accessible_name(label, &format!("{} · {text}", tr(helper.title)));
    }
}

const SERVICE: &str = "org.freedesktop.systemd1";
const ROOT: &str = "/org/freedesktop/systemd1";
type Unit = (
    String,
    String,
    String,
    String,
    String,
    String,
    ObjectPath,
    u32,
    String,
    ObjectPath,
);

async fn query(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Variant,
) -> Option<Variant> {
    bus.call_future(
        Some(SERVICE),
        path,
        interface,
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1000,
    )
    .await
    .ok()
}

async fn read(address: &str) -> Option<Statuses> {
    let bus = gio::DBusConnection::for_address_future(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await
    .ok()?;
    let statuses = read_units(&bus).await;
    bus.close(gio::Cancellable::NONE, |_| {});
    statuses
}

async fn read_units(bus: &gio::DBusConnection) -> Option<Statuses> {
    let names = HELPERS.each_ref().map(|h| h.unit);
    let (units,) = query(
        bus,
        ROOT,
        "org.freedesktop.systemd1.Manager",
        "ListUnitsByNames",
        (names.as_slice(),).to_variant(),
    )
    .await?
    .get::<(Vec<Unit>,)>()?;
    let mut statuses = ["Unavailable"; HELPERS.len()];
    for (unit, _, load, active, sub, _, path, _, _, _) in units {
        let Some(index) = HELPERS.iter().position(|h| h.unit == unit) else {
            continue;
        };
        // Inactive could mean a normal exit. Only report a skipped
        // autostart when the service actually failed an ExecCondition.
        let skipped = load == "loaded"
            && active == "inactive"
            && query(
                bus,
                &path,
                "org.freedesktop.DBus.Properties",
                "Get",
                ("org.freedesktop.systemd1.Service", "Result").to_variant(),
            )
            .await
            .and_then(|v| v.get::<(Variant,)>())
            .is_some_and(|(result,)| result.str() == Some("exec-condition"));
        statuses[index] = status(&load, &active, &sub, skipped);
    }
    Some(statuses)
}

fn status(load: &str, active: &str, sub: &str, skipped: bool) -> &'static str {
    match (active, sub) {
        ("active", "running") | ("reloading", _) => "Running",
        ("activating", _) => "Starting",
        ("failed", _) => "Service failed",
        _ if load != "loaded" => "Unavailable",
        ("inactive", _) if skipped => "Skipped",
        _ => "Not running",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_helper_matches_a_service_requested_at_sign_in() {
        let target = include_str!("../../../../packaging/session/aster-session.target");
        let mut wanted: Vec<_> = target
            .lines()
            .filter_map(|line| line.strip_prefix("Wants="))
            .flat_map(str::split_whitespace)
            .filter(|name| name.ends_with(".service"))
            .collect();
        let mut shown: Vec<_> = HELPERS.iter().map(|h| h.unit).collect();
        wanted.sort_unstable();
        shown.sort_unstable();
        assert_eq!(wanted, shown);
        assert!(managed("blueman.desktop", None));
        assert!(managed("nm-applet.desktop", None));
        assert!(managed("org.kde.xwaylandvideobridge.desktop", None));
        assert!(!managed("blueman-manager.desktop", None));
        assert!(!managed("nm-connection-editor.desktop", None));
    }

    #[test]
    fn distinguish_running_services_from_disabled_missing_or_finished_helpers() {
        assert_eq!(status("loaded", "active", "running", false), "Running");
        assert_eq!(status("loaded", "activating", "start", false), "Starting");
        assert_eq!(status("loaded", "active", "exited", false), "Not running");
        assert_eq!(status("loaded", "inactive", "dead", false), "Not running");
        assert_eq!(status("loaded", "inactive", "dead", true), "Skipped");
        assert_eq!(
            status("loaded", "failed", "failed", false),
            "Service failed"
        );
        for load in ["not-found", "masked", "error"] {
            assert_eq!(status(load, "inactive", "dead", false), "Unavailable");
        }
    }
}
