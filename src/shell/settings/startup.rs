//! Launch choices belong to the profile that is open. Only the supervisor
//! starts the compositor. Changing a checkbox never interrupts applications.
use crate::{
    config,
    locale::tr,
    session,
    ui::{self, preferences::group},
};
use gtk::prelude::*;

fn preference(
    name: &'static str,
    title: &'static str,
    hint: &'static str,
    card: &gtk::Box,
) -> gtk::CheckButton {
    let (toggle, _) =
        ui::preferences::form::explained_check(&format!("settings-{name}"), title, hint);
    let active = config::load::<bool>(name);
    toggle.set_active(active);
    toggle.set_sensitive(!session::safe_mode());
    let status = ui::preferences::form::status(&format!("settings-{name}-status"));
    toggle.connect_toggled(glib::clone!(@weak status => move |button| {
        if !button.is_mapped() || !button.is_sensitive() { return; }
        let chosen = button.is_active();
        if config::save(name, &chosen).is_err() {
            // A blocked control can be restored without a second write.
            button.set_sensitive(false);
            button.set_active(!chosen);
            button.set_sensitive(true);
            status.set_text(tr("Could not save this choice. Check that your profile is writable."));
        } else {
            status.set_text(tr(if chosen { "Enabled for the next session." } else { "Disabled for the next session." }));
        }
        status.show();
    }));
    card.add(&toggle);
    card.add(&status);
    toggle
}

fn info(page: &gtk::Box, icon: &str, label: &str, hint: &str) -> gtk::Label {
    let row = ui::hbox(12);
    let text = ui::vbox(4);
    row.add(&ui::icon(icon, 24));
    text.add(&ui::paragraph(label, "pref-title"));
    let help = ui::paragraph(tr(hint), "pref-help");
    text.add(&help);
    row.pack_start(&text, true, true, 0);
    page.add(&row);
    help
}

// An absent DISPLAY alone cannot distinguish a pending opt-in from a
// failed server at login. Keep this separate from a lost, published display.
fn wayland_only_hint(enabled: bool) -> &'static str {
    if enabled {
        "Sign in again to use XWayland. If you already did, it may have failed to start."
    } else {
        "X11 support is currently off. This choice takes effect when Aster starts."
    }
}

pub(super) fn compatibility(layered: bool) -> gtk::Widget {
    let page = ui::vbox(12);
    let card = group(tr("Older Applications"));
    let x11 = preference(
        "xwayland",
        "Enable XWayland",
        "Run X11 apps and games alongside Wayland apps. Sign out and back in to apply.",
        &card,
    );
    let installed = std::path::Path::new("/usr/bin/Xwayland").is_file();
    let published = layered
        && std::env::var_os("ASTER_SESSION_DIR").is_some()
        && std::env::var_os("DISPLAY").is_some_and(|s| !s.is_empty());
    let (state, help) = if session::safe_mode() {
        (
            "Safe Mode",
            "Normal startup restores your saved preferences.",
        )
    } else if !layered {
        ("Windowed Preview", "Your current desktop manages X11. Use an Aster login or a nested session to manage XWayland.")
    } else if published && session::xwayland_live() {
        (
            "XWayland is running",
            "Native Wayland apps continue to use Wayland.",
        )
    } else if published && installed {
        (
            "XWayland is not responding",
            "Wayland apps can still run. Save your work and sign in again to restart XWayland.",
        )
    } else if !installed {
        (
            "XWayland is unavailable",
            "On Fedora, install xorg-x11-server-Xwayland before starting a new session.",
        )
    } else {
        ("Wayland Only", wayland_only_hint(x11.is_active()))
    };
    let hint = info(&page, "aster-compatibility", tr(state), help);
    if layered && installed && !published && !session::safe_mode() {
        hint.set_widget_name("settings-wayland-only-hint");
        x11.connect_toggled(glib::clone!(@weak hint => move |button| {
            hint.set_text(tr(wayland_only_hint(button.is_active())));
        }));
    }
    card.add(&ui::paragraph(
        tr("KDE’s optional XWayland Video Bridge helps X11 apps share your screen. It starts only when XWayland is available. Games can run without the bridge."),
        "pref-help",
    ));
    page.add(&card);
    let privacy = group(tr("Privacy"));
    privacy.add(&ui::paragraph(tr("X11 apps share one X server and may see each other’s windows or input. Enable this only for apps you trust."), "pref-help"));
    page.add(&privacy);
    page.upcast()
}

pub(super) fn updates() -> gtk::Widget {
    let page = ui::vbox(12);
    info(
        &page,
        "aster-updates",
        // Use the same release identifier as the executable and its bug
        // reports. A second edition label can get out of sync during updates.
        concat!("Aster Desktop  ·  ", env!("CARGO_PKG_VERSION")),
        "Updates are manual. You decide when to verify or install a local package.",
    );
    // Keep the version, local files and Verify action together on short
    // displays. A Safe Mode search still lands directly on its control.
    page.add(&super::verify::panel());
    let recovery = group(tr("Safe Startup"));
    if session::safe_mode() {
        recovery.add(&ui::paragraph(tr("Safe mode is active. Close this session to return to your regular profile. Changes to this temporary profile will be discarded."), "pref-help"));
    } else {
        let once = preference("safe-start", "Use Safe Mode Once", "Start with a temporary profile, a still wallpaper and XWayland off. Your normal settings return the following session.", &recovery);
        ui::preferences::on_search(
            &page,
            glib::clone!(@weak once => move |query| {
                let query = query.to_lowercase();
                if ["safe", "seguro", "arranque"].iter().any(|word| query.contains(word)) {
                    once.grab_focus();
                }
            }),
        );
        recovery.add(&ui::paragraph(tr("If Aster won’t open, choose Aster (Safe Mode) at login or run ./run --safe from the source folder."), "pref-help"));
    }
    page.add(&recovery);
    page.upcast()
}
