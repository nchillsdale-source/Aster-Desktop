//! Overview is a one-shot snapshot. The other pages are built on demand.
//! There is no process, frame, GPU or audio polling at shell startup.
mod audio;
mod diagnostics;
pub(crate) use diagnostics::evidence::{hardware_readings, performance_report};
mod hardware;
mod history;
pub(crate) use history::{Readout, SensorReader};
mod readings;
pub(crate) use readings::{displayable as process_label_safe, memory_sample, storage, Cpu};
mod tasks;
pub(crate) use tasks::process::{process_info, ProcessInfo};

use crate::{locale::tr, ui};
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

fn panel() -> (gtk::Widget, gtk::Button) {
    let mixer = ui::button(tr("App Mixer"), "system-action");
    mixer.set_widget_name("system-app-mixer");
    mixer.set_tooltip_text(Some(tr("Open App Mixer in Sound Settings")));
    (overview(Some(&mixer)), mixer)
}

/// Keep the same task controls in both locations. Each view owns its own
/// vertical scrolling. Building the overview never starts a process poll.
pub(crate) fn monitor(
    shell: &std::rc::Rc<crate::shell::Shell>,
    tray: Option<(&gtk::Box, &gtk::Button)>,
) -> gtk::Widget {
    let root = ui::vbox(10);
    root.set_widget_name("system-monitor");
    ui::accessible_name(&root, tr("System Monitor"));
    // A single tab strip fits both the tray and the narrow Settings pane.
    // Keep the close button outside the arrow-key navigation group.
    let header = ui::hbox(6);
    let strip = ui::hbox(2);
    strip.style_context().add_class("monitor-tabs");
    header.pack_start(&strip, true, true, 0);
    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    let summary = ui::vbox(10);
    let board = if let Some((quick, _)) = tray {
        summary.add(quick);
        let (board, mixer) = panel();
        mixer.connect_clicked(glib::clone!(@weak shell => move |button| {
            if button.is_mapped() {
                shell.show_setting("audio");
            }
        }));
        board
    } else {
        let board = overview(None);
        board.set_margin_end(10);
        board
    };
    if let Some(contents) = board.downcast_ref::<gtk::Box>() {
        let startup = ui::button(tr("Startup Insights"), "system-action");
        startup.set_widget_name("system-startup-insights");
        startup.set_height_request(44);
        startup.set_tooltip_text(Some(tr("Compare sign-ins and inspect current processes")));
        startup.connect_clicked(glib::clone!(@weak shell => move |button| {
            if button.is_mapped() { shell.show_setting("startup-insights"); }
        }));
        contents.add(&startup);
    }
    let details = ui::scroll(&board);
    summary.pack_start(&details, true, true, 0);
    stack.add_named(&summary, "overview");
    let group = gtk::RadioButton::new();
    for (i, (name, id, page)) in [
        ("Overview", "status-device", "overview"),
        ("Tasks", "status-tasks", "tasks"),
        ("History", "status-history", "history"),
        ("Diagnostics", "status-diagnostics", "diagnostics"),
    ]
    .into_iter()
    .enumerate()
    {
        let button = if i == 0 {
            group.clone()
        } else {
            gtk::RadioButton::from_widget(&group)
        };
        button.set_mode(false);
        button.set_widget_name(id);
        button.style_context().add_class("status-tab");
        ui::accessible_name(&button, tr(name));
        let label = gtk::Label::new(Some(tr(name)));
        label.set_ellipsize(pango::EllipsizeMode::End);
        button.set_tooltip_text(Some(tr(name)));
        button.add(&label);
        button.connect_toggled(glib::clone!(@weak stack, @weak shell => move |button| {
            if !button.is_active() { return; }
            if stack.child_by_name(page).is_none() {
                let body = match page {
                    "tasks" => tasks::panel(&shell),
                    "history" => history::panel(),
                    "diagnostics" => diagnostics::panel(Some(&shell)),
                    _ => return,
                };
                stack.add_named(&body, page);
                body.show_all();
            }
            stack.set_visible_child_name(page);
        }));
        button.connect_key_press_event(glib::clone!(@weak strip => @default-return glib::Propagation::Proceed, move |button, event| {
            use gdk::{keys::constants as key, ModifierType as M};
            if !button.is_mapped() || event.state().intersects(M::CONTROL_MASK | M::MOD1_MASK | M::SHIFT_MASK | M::SUPER_MASK) {
                return glib::Propagation::Proceed;
            }
            let tabs = strip.children();
            let count = tabs.len();
            let next = match event.keyval() {
                key::Left => (i + count - 1) % count,
                key::Right => (i + 1) % count,
                key::Home => 0,
                key::End => count - 1,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(tab) = tabs[next].downcast_ref::<gtk::RadioButton>() {
                tab.set_active(true);
                tab.grab_focus();
            }
            glib::Propagation::Stop
        }));
        strip.pack_start(&button, true, true, 0);
    }
    if let Some((_, close)) = tray {
        header.add(close);
    }
    root.add(&header);
    root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.pack_start(&stack, true, true, 0);
    root.upcast()
}

fn overview(mixer: Option<&gtk::Button>) -> gtk::Widget {
    let root = ui::vbox(12);
    root.set_widget_name("system-page");
    root.style_context().add_class("system-page");
    root.set_width_request(420);
    let head = ui::hbox(8);
    if let Some(mixer) = mixer {
        head.pack_start(
            &ui::label(tr("Device Snapshot"), "pref-title"),
            true,
            true,
            0,
        );
        head.add(mixer);
    } else {
        head.pack_start(
            &ui::paragraph(
                tr("Refresh to see current resource use. Readings stay still while you compare apps."),
                "pref-help",
            ),
            true,
            true,
            0,
        );
    }
    let refresh = if mixer.is_some() {
        ui::icon_button(
            "view-refresh-symbolic",
            tr("Refresh Device and Memory Snapshot"),
        )
    } else {
        let refresh = ui::button(tr("Refresh"), "secondary");
        let icon = ui::icon("view-refresh-symbolic", 16);
        icon.set_margin_end(6);
        refresh.set_image(Some(&icon));
        refresh.set_always_show_image(true);
        refresh.set_valign(gtk::Align::Center);
        refresh
    };
    refresh.set_widget_name("system-refresh");
    head.add(&refresh);
    root.add(&head);
    let device = ui::vbox(10);
    device.style_context().add_class("system-block");
    device.add(&ui::paragraph(tr("Reading device information…"), "caption"));
    root.add(&device);
    if mixer.is_some() {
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
            Err(_) => device.add(&ui::paragraph(
                tr("No snapshot available. Try Refresh."),
                "warning",
            )),
        }
        device.show_all();
        processes.show_all();
    });
}

fn summary(root: &gtk::Box, data: &Snapshot) {
    let chip = match data.threads {
        Some(1) => format!("{} · {}", tr("1 logical CPU"), data.chip),
        Some(n) => format!("{n} {} · {}", tr("logical CPUs"), data.chip),
        None => data.chip.clone(),
    };
    root.add(&processor(
        "CPU",
        &data.system,
        &chip,
        data.cpu,
        data.hardware.cpu_temp,
    ));
    if data.hardware.gpus.is_empty() {
        root.add(&ui::paragraph(tr("GPU readings unavailable"), "caption"));
    }
    for gpu in &data.hardware.gpus {
        let memory = gpu.vram.as_ref().map_or_else(
            || tr("VRAM unavailable").into(),
            |v| {
                tr("VRAM · {used} of {total} used")
                    .replace("{used}", &size(v.total - v.available))
                    .replace("{total}", &size(v.total))
            },
        );
        root.add(&processor("GPU", &gpu.name, &memory, gpu.busy, gpu.temp));
    }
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
    let network = ui::paragraph(tr(data.network), "caption");
    network.set_tooltip_text(Some(tr(
        "Local link state only. No internet test is performed.",
    )));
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
        // The worker returns an English state and an optional charge
        // percentage. Keep icon selection independent of the translation.
        let text = match power.split_once(" · ") {
            Some((state, level)) => format!("{} · {level}", tr(state)),
            None => tr(power).to_owned(),
        };
        status.add(&ui::label(&text, "caption"));
    }
    root.add(&status);
}

/// Keep readings in text, including the VRAM total. Let the model name
/// and memory details wrap on a narrow display or with larger type.
fn processor(
    kind: &str,
    name: &str,
    details: &str,
    percent: Option<u8>,
    temp: Option<hardware::Temperature>,
) -> gtk::Box {
    let device = ui::hbox(12);
    let cpu = kind == "CPU";
    device.add(&ui::icon(
        if cpu {
            "aster-computer"
        } else {
            "aster-graphics"
        },
        25,
    ));
    let identity = ui::vbox(3);
    identity.add(&ui::paragraph(name, "system-title"));
    identity.add(&ui::paragraph(details, "caption"));
    device.pack_start(&identity, true, true, 0);
    let values = ui::vbox(3);
    let load = percent.map_or_else(
        || tr("{kind} unavailable").replace("{kind}", kind),
        |p| format!("{kind}  {p}%"),
    );
    let usage = ui::label(&load, "system-cpu");
    usage.set_xalign(1.);
    usage.set_tooltip_text(Some(tr(if cpu {
        "Processor use during this snapshot, excluding IO wait"
    } else {
        "GPU use reported by the graphics driver"
    })));
    values.add(&usage);
    if let Some(t) = temp {
        let label = if t.sensor == "Tctl" {
            format!("Tctl  {} °C", t.degrees)
        } else {
            format!("{} °C", t.degrees)
        };
        let reading = ui::label(&label, "caption");
        reading.set_xalign(1.);
        let description = tr(match t.sensor {
            "Tctl" => "CPU fan control temperature (Tctl), which may include an offset",
            "Die" => "Die temperature",
            "Package" => "Package temperature",
            "Hottest core" => "Hottest core temperature",
            "GPU" => "GPU temperature",
            _ => "CPU temperature",
        });
        reading.set_tooltip_text(Some(description));
        ui::accessible_name(&reading, &format!("{description}, {} °C", t.degrees));
        values.add(&reading);
    }
    device.add(&values);
    device
}

fn meter(title: &str, capacity: Option<&Capacity>, storage: bool) -> gtk::Box {
    let block = ui::vbox(5);
    let row = ui::hbox(4);
    row.pack_start(&ui::label(tr(title), "system-key"), true, true, 0);
    let label = capacity.map_or_else(
        || tr("Unavailable").into(),
        |value| {
            if storage {
                tr("{size} free").replace("{size}", &size(value.available))
            } else {
                tr("{size} used").replace("{size}", &size(value.total - value.available))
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
        block.set_tooltip_text(Some(
            &tr("{free} available of {total}")
                .replace("{free}", &size(value.available))
                .replace("{total}", &size(value.total)),
        ));
    }
    block.add(&bar);
    block
}

fn memory(root: &gtk::Box, apps: Apps) {
    const FIRST: usize = 5;
    let heading = ui::hbox(8);
    heading.pack_start(
        &ui::label(tr("Memory by App"), "system-title"),
        true,
        true,
        0,
    );
    heading.add(&ui::label(tr("Resident RAM"), "caption"));
    root.add(&heading);
    if apps.rows.is_empty() {
        root.add(&ui::paragraph(
            tr("No readable process memory data."),
            "caption",
        ));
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
        let toggle = gtk::ToggleButton::with_label(tr("Show More"));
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
            button.set_label(tr(if button.is_active() { "Show Less" } else { "Show More" }));
        }));
        root.add(&toggle);
    }
    root.add(&ui::paragraph(tr("Short process names can group unrelated apps. Resident memory (RSS) can count shared pages twice and does not measure GPU memory."), "caption"));
    if apps.limited {
        root.add(&ui::paragraph(
            tr("Showing up to 64 groups from the first 4,096 visible processes."),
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
    bar.set_tooltip_text(Some(tr(
        "Relative to the largest process group in this snapshot",
    )));
    if app.name == "Ollama" {
        label.style_context().add_class("accent");
        bar.style_context().add_class("system-ollama");
        label.set_widget_name("system-ollama");
        label.set_tooltip_text(Some(tr(
            "Includes visible ollama and ollama_llama runner processes",
        )));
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
