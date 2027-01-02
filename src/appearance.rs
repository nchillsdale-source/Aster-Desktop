//! Theme Studio manages a profile-wide visual design. Window layout,
//! workspace backgrounds and motion settings have independent owners.
pub(crate) mod blur;
pub(crate) mod decorations;
mod model;
mod style;
use gio::prelude::*;
use model::{Design, Library};
use std::cell::Cell;
pub(crate) use style::{chrome, palette, panel_fill};

thread_local! {
    static ACTIVE: Cell<Design> = Cell::new(Design::default());
    static GAMING: Cell<bool> = const { Cell::new(false) };
    static LUMEN: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn set_gaming(enabled: bool) {
    if GAMING.replace(enabled) != enabled {
        sync_compositor();
    }
}

fn wants_blur() -> bool {
    let glass = ACTIVE.get().glass;
    glass.enabled && glass.blur != 0 && !GAMING.get() && !crate::accessibility::high_contrast()
}

pub(crate) fn sync_compositor() {
    if !LUMEN.get() {
        // Suspend even independent Lumen processes in a game. Otherwise
        // leave the normal compositor policy alone unless glass is enabled.
        let level = if GAMING.get() {
            Some(0)
        } else {
            wants_blur().then_some(ACTIVE.get().glass.blur)
        };
        let design = ACTIVE.get();
        let shadow = (design.glass.enabled && !crate::accessibility::high_contrast())
            .then_some(design.glass.shadow);
        crate::shell::send_appearance(level, design.decorations.radius, shadow);
    }
    blur::refresh();
}

fn activate(value: Design) {
    if value == ACTIVE.get() {
        return;
    }
    ACTIVE.set(value);
    crate::accessibility::restyle();
    value.decorations.apply();
    sync_compositor();
}

// Each Lumen process follows the same small local record. Never poll,
// reload an unvalidated file or write the desktop's settings from Lumen.
pub(crate) fn initialize(lumen: bool) -> Option<gio::FileMonitor> {
    LUMEN.set(lumen);
    // Register before the initial read so a concurrent atomic rename
    // cannot leave a newly started Lumen process on an old design.
    let monitor = lumen.then(watch_profile).flatten();
    let design = Library::load().current;
    ACTIVE.set(design);
    design.decorations.apply();
    monitor
}

fn watch_profile() -> Option<gio::FileMonitor> {
    let dir = crate::config::directory();
    crate::config::ensure_directory(&dir).ok()?;
    let path = dir.join("appearance.json");
    let monitor = gio::File::for_path(&path)
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok()?;
    monitor.connect_changed(move |_, _, _, _| {
        if let Ok(lib) = crate::config::read_limited::<Library>(&path, model::LIBRARY_BYTES) {
            activate(lib.current);
        }
    });
    Some(monitor)
}

pub(crate) fn default_design() -> serde_json::Value {
    serde_json::json!(Design::default())
}

/// Only the current design is portable. A backup cannot transfer or
/// overwrite personal theme names or any other part of the library.
pub(crate) fn valid_backup(value: &serde_json::Value) -> bool {
    serde_json::from_value::<Design>(value.clone()).is_ok_and(|d| {
        d.valid() && serde_json::to_value(d).is_ok_and(|complete| complete == *value)
    })
}

mod preview;
mod studio;
pub(crate) use studio::panel;

#[cfg(test)]
mod tests;
