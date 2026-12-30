//! Aster Settings and Lumen can be separate processes. Give this shared
//! preference its own document so toggling it cannot replace window state,
//! open tabs or the user's preview divider in lumen.json.
use crate::{config, locale::tr, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, io, rc::Rc};

const KEY: &str = "lumen-thumbnails";

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    enabled: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { enabled: true }
    }
}

pub(crate) fn enabled() -> bool {
    config::load::<Preferences>(KEY).enabled
}

pub(crate) fn set_enabled(enabled: bool) -> io::Result<()> {
    config::save(KEY, &Preferences { enabled })
}

/// Watch the preference even before the first save. Install the watch
/// before reading the initial value so a concurrent rename cannot be lost.
/// Keep the monitor only for the lifetime of the view that needs updates.
pub(crate) fn watch(on_change: impl Fn(bool) + 'static) -> Option<gio::FileMonitor> {
    observe(KEY, move || on_change(enabled()))
}

pub(super) fn observe(
    key: &'static str,
    on_change: impl Fn() + 'static,
) -> Option<gio::FileMonitor> {
    let dir = config::directory();
    config::ensure_directory(&dir).ok()?;
    let monitor = gio::File::for_path(dir.join(format!("{key}.json")))
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok()?;
    // One atomic save can generate several events. Always compare with the
    // consumer's live value, since it can also change via a local click.
    monitor.connect_changed(move |_, _, _, _| on_change());
    Some(monitor)
}

pub(crate) fn panel() -> gtk::Widget {
    let page = ui::vbox(12);
    let icons = ui::preferences::group(tr("File Icons"));
    let title = tr("Show File Thumbnails");
    let help = tr("Lumen previews visible local images, videos, album covers and PDFs in grid and list views. If a preview is unavailable, the file keeps its usual icon.");
    let toggle = gtk::CheckButton::with_label(title);
    toggle.set_widget_name("settings-lumen-thumbnails");
    toggle.style_context().add_class("pref-check");
    toggle.set_height_request(44);
    if let Some(info) = toggle.accessible() {
        info.set_name(title);
        info.set_description(help);
    }
    icons.add(&toggle);
    let hint = ui::paragraph(help, "pref-help");
    hint.set_margin_start(24);
    icons.add(&hint);
    let error = ui::paragraph(tr("Could not save thumbnail settings."), "warning");
    error.set_widget_name("settings-lumen-error");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    icons.add(&error);
    page.add(&icons);
    page.add(&super::views::panel());
    page.add(&super::dividers::panel());
    page.add(&super::settings::panel());

    // GTK emits toggled for programmatic updates too. Reflecting F10 or
    // undoing a failed save must never trigger a second write.
    let syncing = Rc::new(Cell::new(false));
    let reflect = glib::clone!(@weak toggle, @strong syncing, @weak error => move |value: bool| {
        if toggle.is_active() != value {
            syncing.set(true);
            toggle.set_active(value);
            syncing.set(false);
            error.hide();
        }
    });
    toggle.connect_toggled(glib::clone!(@strong reflect, @weak error => move |button| {
        if syncing.get() || !button.is_mapped() || !button.is_sensitive() {
            return;
        }
        if set_enabled(button.is_active()).is_ok() {
            error.hide();
        } else {
            reflect(enabled());
            error.show();
        }
    }));

    // A minimized page keeps its widgets. Stop watching while it is hidden
    // and pick up any menu changes on the next map, without saving defaults.
    let observer = Rc::new(Cell::new(None));
    toggle.connect_map(glib::clone!(@strong observer => move |_| {
        observer.set(watch(reflect.clone()));
        reflect(enabled());
    }));
    toggle.connect_unmap(move |_| {
        if let Some(monitor) = observer.take() {
            monitor.cancel();
        }
    });
    page.upcast()
}
