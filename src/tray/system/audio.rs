//! Sound is opt-in even for a read. Only the two explicit Set and Mute
//! controls can write. Changing the scale edits a local draft, and the
//! provider is never retried on a second backend after a write.
use crate::{
    devices::quick_audio::{request, Action, Output},
    ui,
};
use gtk::prelude::*;

const FAILED: &str = "The output did not respond. Reload to check its current settings.";

pub(super) fn controls() -> gtk::Box {
    let root = ui::vbox(5);
    root.style_context().add_class("system-block");
    intro(&root, None);
    root
}

fn heading() -> gtk::Box {
    let header = ui::hbox(8);
    header.add(&ui::icon("audio-volume-high-symbolic", 17));
    header.pack_start(&ui::label("Shared output", "system-title"), true, true, 0);
    header
}

fn intro(root: &gtk::Box, error: Option<&str>) {
    let row = heading();
    let enable = ui::button(
        if error.is_some() {
            "Retry"
        } else {
            "Load controls"
        },
        "system-action",
    );
    enable.set_widget_name("system-audio-load");
    enable.set_tooltip_text(Some("Read this user's default desktop audio output"));
    enable.connect_clicked(glib::clone!(@weak root => move |button| {
        if button.is_mapped() { apply(&root, None, Action::Read); }
    }));
    row.add(&enable);
    root.add(&row);
    if let Some(message) = error {
        root.add(&ui::paragraph(message, "warning"));
    }
}

fn display(root: &gtk::Box, output: Output) {
    let header = heading();
    let state = if output.muted() { "Muted" } else { "Volume" };
    let level = ui::label(&format!("{state} · {}%", output.level()), "caption");
    level.set_widget_name("system-audio-state");
    header.add(&level);
    let reload = ui::icon_button("view-refresh-symbolic", "Reload default output settings");
    reload.connect_clicked(glib::clone!(@weak root, @strong output => move |button| {
        if button.is_mapped() { apply(&root, Some(output.clone()), Action::Read); }
    }));
    header.add(&reload);
    root.add(&header);
    let row = ui::hbox(8);
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 1.);
    slider.set_widget_name("system-audio-scale");
    slider.set_draw_value(false);
    slider.set_value(f64::from(output.level().min(100)));
    slider.set_tooltip_text(Some(
        "Set the same level for all channels of the default output",
    ));
    row.pack_start(&slider, true, true, 0);
    let current = output.level();
    let set = ui::button(
        if current > 100 { "Set 100%" } else { "Set" },
        "system-action",
    );
    set.set_widget_name("system-audio-set");
    set.set_sensitive(current > 100);
    slider.connect_value_changed(glib::clone!(@weak set => move |slider| {
        let value = slider.value().round() as u16;
        set.set_label(&format!("Set {value}%"));
        set.set_sensitive(value != current);
    }));
    set.connect_clicked(
        glib::clone!(@weak slider, @weak root, @strong output => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                apply(&root, Some(output.clone()), Action::Set(slider.value().round() as u8));
            }
        }),
    );
    row.add(&set);
    let mute = ui::button(
        if output.muted() { "Unmute" } else { "Mute" },
        "system-action",
    );
    mute.set_widget_name("system-audio-mute");
    mute.connect_clicked(glib::clone!(@weak root => move |button| {
        if button.is_mapped() { apply(&root, Some(output.clone()), Action::Mute(!output.muted())); }
    }));
    row.add(&mute);
    root.add(&row);
    root.add(&ui::label(
        "Set applies to all channels of the desktop’s default output.",
        "caption",
    ));
}

fn apply(root: &gtk::Box, old: Option<Output>, action: Action) {
    for child in root.children() {
        root.remove(&child);
    }
    let loading = ui::label("Checking shared output…", "caption");
    root.add(&loading);
    root.show_all();
    // A queued Set can still be verifying the default when the user
    // closes the panel. Stop the worker before it can submit the write.
    let cancel = gio::Cancellable::new();
    let unmap = root.connect_unmap(glib::clone!(@strong cancel => move |_| cancel.cancel()));
    let root = root.downgrade();
    glib::MainContext::default().spawn_local(async move {
        let result = gio::spawn_blocking(move || request(old, action, cancel))
            .await
            .unwrap_or(Err(FAILED));
        let Some(root) = root.upgrade() else { return };
        root.disconnect(unmap);
        root.remove(&loading);
        match result {
            Ok(output) => display(&root, output),
            Err(error) => intro(&root, Some(error)),
        }
        root.show_all();
    });
}
