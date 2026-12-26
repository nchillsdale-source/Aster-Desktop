//! A single device snapshot, requested on opening and Refresh. No timer,
//! network probes, persistent history or sound connection at shell startup.
mod audio;
mod readings;

use crate::ui;
use gtk::prelude::*;
use readings::{size, App, Apps, Capacity, Snapshot};
use std::{
    env,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// Only local, private runtime directories are eligible. In nested mode
/// the launcher creates a disposable child under the host runtime. Audio
/// still belongs to that same user's shared session, never the compositor.
pub(crate) fn audio_runtime() -> Option<PathBuf> {
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let host = env::var_os("ASTER_HOST_RUNTIME_DIR").map(PathBuf::from);
    choose_runtime(
        &runtime,
        host.as_deref(),
        crate::session::preview_bus(env::var_os("ASTER_NESTED").is_some()),
    )
}

fn choose_runtime(runtime: &Path, host: Option<&Path>, nested: bool) -> Option<PathBuf> {
    let private = |dir: &Path| {
        // SAFETY: geteuid takes no arguments and does not modify process state.
        let uid = unsafe { libc::geteuid() };
        // PulseAudio accepts server lists. A runtime path must represent
        // exactly one Unix socket, with no separators for a second server.
        dir.is_absolute()
            && dir
                .as_os_str()
                .as_encoded_bytes()
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"/.-_".contains(c))
            && !dir
                .components()
                .any(|part| part == std::path::Component::ParentDir)
            && dir
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0)
    };
    if !private(runtime) {
        return None;
    }
    if !nested {
        return Some(runtime.to_owned());
    }
    let host = host?;
    let suffix = runtime.file_name()?.to_str()?.strip_prefix("aster.")?;
    (suffix.len() == 8
        && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        && runtime.parent() == Some(host)
        && private(host))
    .then(|| host.to_owned())
}

pub(crate) fn panel() -> gtk::Widget {
    overview(true)
}

/// Sound settings already have their own page in the Settings index.
/// Keep the quick output controls only in the compact tray panel.
pub(crate) fn preferences() -> gtk::Widget {
    overview(false)
}

fn overview(tray: bool) -> gtk::Widget {
    let root = ui::vbox(12);
    root.set_widget_name("system-page");
    root.style_context().add_class("system-page");
    root.set_width_request(420);
    let head = ui::hbox(8);
    if tray {
        head.pack_start(&ui::label("Device Snapshot", "pref-title"), true, true, 0);
    } else {
        head.pack_start(
            &ui::paragraph(
                "Refresh to see current resource use. Readings stay still while you compare apps.",
                "pref-help",
            ),
            true,
            true,
            0,
        );
    }
    let refresh = if tray {
        ui::icon_button(
            "view-refresh-symbolic",
            "Refresh Device and Memory Snapshot",
        )
    } else {
        let refresh = ui::button("Refresh", "secondary");
        refresh.set_image(Some(&ui::icon("view-refresh-symbolic", 16)));
        refresh.set_always_show_image(true);
        refresh.set_valign(gtk::Align::Center);
        refresh
    };
    refresh.set_widget_name("system-refresh");
    head.add(&refresh);
    root.add(&head);
    let device = ui::vbox(10);
    device.style_context().add_class("system-block");
    device.add(&ui::label("Reading device information…", "caption"));
    root.add(&device);
    if tray {
        root.add(&audio::controls());
    }
    let processes = ui::vbox(8);
    root.add(&processes);
    root.connect_map(
        glib::clone!(@weak refresh, @weak device, @weak processes => move |_| {
            load(&refresh, &device, &processes);
        }),
    );
    refresh.connect_clicked(
        glib::clone!(@weak device, @weak processes => move |button| {
            if button.is_mapped() { load(button, &device, &processes); }
        }),
    );
    root.upcast()
}

fn load(refresh: &gtk::Button, device: &gtk::Box, processes: &gtk::Box) {
    if !refresh.is_sensitive() {
        return;
    }
    refresh.set_sensitive(false);
    let (refresh, device, processes) = (
        refresh.downgrade(),
        device.downgrade(),
        processes.downgrade(),
    );
    glib::MainContext::default().spawn_local(async move {
        let result = gio::spawn_blocking(readings::snapshot).await;
        let (Some(refresh), Some(device), Some(processes)) =
            (refresh.upgrade(), device.upgrade(), processes.upgrade())
        else {
            return;
        };
        refresh.set_sensitive(true);
        for view in [&device, &processes] {
            for child in view.children() {
                view.remove(&child);
            }
        }
        match result {
            Ok(data) => {
                summary(&device, &data);
                memory(&processes, data.apps);
            }
            Err(_) => device.add(&ui::label("No snapshot available. Try Refresh.", "warning")),
        }
        device.show_all();
        processes.show_all();
    });
}

fn summary(root: &gtk::Box, data: &Snapshot) {
    let device = ui::hbox(12);
    let icon = ui::icon("computer-symbolic", 25);
    icon.style_context().add_class("accent");
    device.add(&icon);
    let identity = ui::vbox(3);
    identity.add(&ui::short(&data.system, "system-title", 24));
    let chip = match data.threads {
        Some(n) => format!("{n} logical CPUs · {}", data.chip),
        None => data.chip.clone(),
    };
    identity.add(&ui::short(&chip, "caption", 30));
    device.pack_start(&identity, true, true, 0);
    let cpu = data.cpu.map_or_else(
        || "CPU unavailable".into(),
        |percent| format!("CPU  {percent}%"),
    );
    let usage = ui::label(&cpu, "system-cpu");
    usage.set_tooltip_text(Some(
        "Processor use during this snapshot, excluding IO wait",
    ));
    device.add(&usage);
    root.add(&device);
    let meters = ui::hbox(16);
    meters.set_homogeneous(true);
    meters.add(&meter("Memory", data.ram.as_ref(), false));
    meters.add(&meter("Storage  /", data.disk.as_ref(), true));
    root.add(&meters);
    let status = ui::hbox(7);
    let link_icon = match data.network {
        "Wi-Fi link active" => "network-wireless-symbolic",
        "Network link active" => "network-wired-symbolic",
        _ => "network-offline-symbolic",
    };
    status.add(&ui::icon(link_icon, 15));
    let network = ui::label(data.network, "caption");
    network.set_tooltip_text(Some(
        "Local link state only. No internet test is performed.",
    ));
    status.pack_start(&network, true, true, 0);
    if let Some(power) = &data.power {
        let icon = if power.starts_with("Charging") {
            "battery-good-charging-symbolic"
        } else if power == "Plugged in" {
            "ac-adapter-symbolic"
        } else {
            "battery-symbolic"
        };
        status.add(&ui::icon(icon, 15));
        status.add(&ui::label(power, "caption"));
    }
    root.add(&status);
}

fn meter(title: &str, capacity: Option<&Capacity>, storage: bool) -> gtk::Box {
    let block = ui::vbox(5);
    let row = ui::hbox(4);
    row.pack_start(&ui::label(title, "system-key"), true, true, 0);
    let label = capacity.map_or_else(
        || "Unavailable".into(),
        |value| {
            if storage {
                format!("{} free", size(value.available))
            } else {
                format!("{} used", size(value.total - value.available))
            }
        },
    );
    row.add(&ui::label(&label, "caption"));
    block.add(&row);
    let bar = gtk::ProgressBar::new();
    if storage {
        bar.style_context().add_class("system-storage");
    }
    if let Some(value) = capacity {
        bar.set_fraction(value.fraction());
        block.set_tooltip_text(Some(&format!(
            "{} available of {}",
            size(value.available),
            size(value.total)
        )));
    }
    block.add(&bar);
    block
}

fn memory(root: &gtk::Box, apps: Apps) {
    const FIRST: usize = 5;
    let heading = ui::hbox(8);
    heading.pack_start(&ui::label("Memory by App", "system-title"), true, true, 0);
    heading.add(&ui::label("Resident RAM", "caption"));
    root.add(&heading);
    if apps.rows.is_empty() {
        root.add(&ui::label("No readable process memory data.", "caption"));
        return;
    }
    let largest = apps.rows.iter().map(|row| row.bytes).max().unwrap_or(1);
    for app in apps.rows.iter().take(FIRST) {
        root.add(&group(app, largest));
    }
    if apps.rows.len() > FIRST {
        // Keep the usual tray page small. Build further GTK rows only
        // after an explicit request, using this same immutable snapshot.
        let more = ui::vbox(8);
        more.set_no_show_all(true);
        root.add(&more);
        let toggle = gtk::ToggleButton::with_label("Show More");
        toggle.set_widget_name("system-more");
        toggle.style_context().add_class("system-action");
        toggle.set_halign(gtk::Align::Start);
        toggle.connect_toggled(glib::clone!(@weak more => move |button| {
            if button.is_active() && more.children().is_empty() {
                for app in apps.rows.iter().skip(FIRST) {
                    let row = group(app, largest);
                    more.add(&row);
                    row.show_all();
                }
            }
            more.set_visible(button.is_active());
            button.set_label(if button.is_active() { "Show Less" } else { "Show More" });
        }));
        root.add(&toggle);
    }
    root.add(&ui::paragraph("Short process names can group unrelated apps. Resident memory (RSS) can count shared pages twice and does not measure GPU memory.", "caption"));
    if apps.limited {
        root.add(&ui::paragraph(
            "Showing up to 64 groups from the first 4,096 visible processes.",
            "caption",
        ));
    }
}

fn group(app: &App, largest: u64) -> gtk::Box {
    let row = ui::hbox(10);
    let name = if app.count == 1 {
        app.name.clone()
    } else {
        format!("{} × {}", app.name, app.count)
    };
    let label = ui::short(&name, "system-key", 16);
    label.set_width_chars(16);
    row.add(&label);
    let bar = gtk::ProgressBar::new();
    bar.set_valign(gtk::Align::Center);
    bar.set_fraction(app.bytes as f64 / largest as f64);
    bar.set_tooltip_text(Some(
        "Relative to the largest process group in this snapshot",
    ));
    if app.name == "Ollama" {
        label.style_context().add_class("accent");
        bar.style_context().add_class("system-ollama");
        label.set_widget_name("system-ollama");
        label.set_tooltip_text(Some(
            "Includes visible ollama and ollama_llama runner processes",
        ));
    }
    row.pack_start(&bar, true, true, 0);
    let bytes = ui::label(&size(app.bytes), "system-key");
    bytes.set_width_chars(11);
    bytes.set_xalign(1.);
    row.add(&bytes);
    row
}

#[cfg(test)]
mod tests;
