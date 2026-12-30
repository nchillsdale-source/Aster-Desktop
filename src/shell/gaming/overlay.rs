//! Read-only, click-through overlay. Aster owns the surfaces and counts
//! presentation callbacks, without injecting client libraries into games.
use super::{Corner, Shell};
use crate::{
    locale::tr,
    nested::{self, Layers},
    shell::settings::windows::{display_probe, DisplayTiming},
    tray::system::{Readout, SensorReader},
    ui,
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const SENSOR_STEP: Duration = Duration::from_secs(2);
const GAP: i32 = 14;

#[derive(PartialEq)]
struct Position {
    monitor: Option<gdk::Monitor>,
    right: bool,
    bottom: bool,
    margin: i32,
}

impl Position {
    fn current(shell: &Shell) -> Self {
        let corner = shell.gaming.prefs.get().corner;
        let right = matches!(corner, Corner::TopRight | Corner::BottomRight);
        let bottom = matches!(corner, Corner::BottomLeft | Corner::BottomRight);
        let panel = shell.taskbar();
        let inset = if panel.top() != bottom {
            panel.height()
        } else {
            0
        };
        // The supervised nested preview uses its sole virtual output.
        let monitor = nested::panel_monitor().or_else(|| {
            let display = gdk::Display::default()?;
            shell
                .layers
                .as_ref()?
                .panel
                .window()
                .and_then(|w| display.monitor_at_window(&w))
                .or_else(|| display.primary_monitor())
                .or_else(|| display.monitor(0))
        });
        Self {
            monitor,
            right,
            bottom,
            margin: GAP + inset,
        }
    }
}

pub(super) struct Overlay {
    root: gtk::Box,
    host: Option<gtk::Window>,
    position: RefCell<Option<Position>>,
    fps: gtk::Label,
    average: gtk::Label,
    longest: gtk::Label,
    details: gtk::Box,
    cpu: gtk::Label,
    gpu: gtk::Label,
    vram: gtk::Label,
    device: gtk::Label,
    timer: RefCell<Option<glib::SourceId>>,
    pending: Cell<bool>,
    reader: RefCell<SensorReader>,
    sensor_epoch: Cell<u64>,
    subscribed: Cell<bool>,
}

fn value_row(box_: &gtk::Box, name: &str, class: &str, digits: i32) -> gtk::Label {
    let row = ui::hbox(16);
    let title = ui::label(tr(name), class);
    row.pack_start(&title, true, true, 0);
    let value = ui::label("—", class);
    value.set_xalign(1.);
    // Keep the overlay still when a reading gains a digit. Reserve space
    // in font units, so larger text can grow without clipping the units.
    value.set_width_chars(digits);
    value.set_widget_name(&format!(
        "gaming-value-{}",
        name.to_ascii_lowercase().replace(' ', "-")
    ));
    row.add(&value);
    box_.add(&row);
    value
}

fn update(label: &gtk::Label, value: &str) {
    // Repainting an unchanged HUD would itself produce a new presentation.
    if label.text().as_str() != value {
        label.set_text(value);
    }
}

impl Overlay {
    pub(super) fn show(shell: &Rc<Shell>) -> Option<Rc<Self>> {
        let root = ui::vbox(3);
        root.set_widget_name("performance-overlay");
        ui::accessible_name(&root, tr("Performance Overlay"));
        let fps = value_row(&root, "Display FPS", "hud-rate", 4);
        let average = value_row(&root, "Avg frame", "hud-value", 9);
        let longest = value_row(&root, "Longest frame", "hud-value", 9);
        let details = ui::vbox(3);
        details.style_context().add_class("hud-resources");
        let cpu = value_row(&details, "CPU", "hud-value", 13);
        let gpu = value_row(&details, "GPU", "hud-value", 13);
        let vram = value_row(&details, "VRAM", "hud-value", 13);
        let device = ui::short("", "hud-card", 24);
        device.set_no_show_all(true);
        details.add(&device);
        root.add(&details);
        root.show_all();
        details.set_no_show_all(true);
        let host = if shell.layers.is_some() {
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            window.set_title(tr("Performance Overlay"));
            window.set_resizable(false);
            window.set_default_size(1, 1);
            window.set_accept_focus(false);
            window.set_focus_on_map(false);
            window.style_context().add_class("layer-window");
            if let Some(screen) = gtk::prelude::WidgetExt::screen(&window) {
                window.set_visual(screen.rgba_visual().as_ref());
            }
            if !nested::floating(&window, c"aster-performance", false) {
                window.close();
                return None;
            }
            window.connect_realize(|w| Layers::input(w, None));
            window.connect_map(|w| Layers::input(w, None));
            window.connect_size_allocate(|w, _| Layers::input(w, None));
            window.add(&root);
            Some(window)
        } else {
            shell.stage.add_overlay(&root);
            shell.stage.set_overlay_pass_through(&root, true);
            None
        };
        let hud = Rc::new(Self {
            root,
            host,
            position: RefCell::default(),
            fps,
            average,
            longest,
            details,
            cpu,
            gpu,
            vram,
            device,
            timer: RefCell::default(),
            pending: Cell::default(),
            reader: RefCell::default(),
            sensor_epoch: Cell::default(),
            subscribed: Cell::default(),
        });
        hud.configure(shell);
        if let Some(host) = &hud.host {
            host.show();
        }
        hud.tick(shell);
        Some(hud)
    }

    pub(super) fn configure(&self, shell: &Shell) {
        let compact = shell.gaming.prefs.get().compact;
        if compact && self.details.is_visible() {
            // A worker may still be in flight. Invalidate that sample even
            // if the user expands the HUD again before its callback arrives.
            self.sensor_epoch
                .set(self.sensor_epoch.get().wrapping_add(1));
            self.reader.take();
            self.render_resources(Readout::default());
        }
        self.show_section(&self.details, !compact);
        let next = Position::current(shell);
        if self.position.borrow().as_ref() == Some(&next) {
            return;
        }
        if let Some(host) = &self.host {
            if let Some(monitor) = &next.monitor {
                nested::position_float(host, monitor, next.right, next.bottom, GAP, next.margin);
            }
        } else {
            self.root.set_halign(if next.right {
                gtk::Align::End
            } else {
                gtk::Align::Start
            });
            self.root.set_valign(if next.bottom {
                gtk::Align::End
            } else {
                gtk::Align::Start
            });
            self.root.set_margin_start(GAP);
            self.root.set_margin_end(GAP);
            self.root
                .set_margin_top(if next.bottom { 0 } else { next.margin });
            self.root
                .set_margin_bottom(if next.bottom { next.margin } else { 0 });
        }
        self.position.replace(Some(next));
    }

    fn show_section(&self, section: &impl IsA<gtk::Widget>, visible: bool) {
        if section.is_visible() != visible {
            section.set_visible(visible);
            if let Some(host) = self.host.as_ref().filter(|w| w.is_mapped()) {
                // A mapped layer can retain its previous allocation even
                // after a child is hidden. Request the new content minimum.
                host.resize(1, 1);
            }
        }
    }

    fn tick(self: &Rc<Self>, shell: &Rc<Shell>) {
        self.configure(shell);
        if self.root.is_mapped() {
            self.poll_frames(shell);
            if !shell.gaming.prefs.get().compact {
                self.poll_sensors(shell);
            }
        }
        let timer = glib::timeout_add_local_once(
            Duration::from_secs(1),
            glib::clone!(@weak self as hud, @weak shell => move || {
                hud.timer.take();
                hud.tick(&shell);
            }),
        );
        self.timer.replace(Some(timer));
    }

    fn poll_frames(self: &Rc<Self>, shell: &Rc<Shell>) {
        if self.pending.get() {
            return;
        }
        let Some(output) = nested::current_connector() else {
            self.render_time(None);
            return;
        };
        self.pending.set(true);
        self.subscribed.set(true);
        display_probe(
            Some(output.clone()),
            glib::clone!(@weak self as hud, @weak shell => move |reading| {
                hud.pending.set(false);
                // A third-party lock client may bypass Aster's stop-capture
                // action. Release the sensor timer as well as the frame lease.
                let Ok(reading) = reading else {
                    shell.hide_performance_overlay();
                    return;
                };
                if nested::current_connector().as_ref() == Some(&output) {
                    hud.render_time(reading);
                }
            }),
        );
    }

    fn render_time(&self, timing: Option<DisplayTiming>) {
        let [fps, avg, peak] = pace(timing);
        update(&self.fps, &fps);
        update(&self.average, &avg);
        update(&self.longest, &peak);
    }

    fn poll_sensors(self: &Rc<Self>, shell: &Rc<Shell>) {
        let state = &shell.gaming;
        if state
            .sampled
            .get()
            .is_some_and(|t| t.elapsed() < SENSOR_STEP)
            || state.reading.replace(true)
        {
            return;
        }
        state.sampled.set(Some(Instant::now()));
        let mut reader = self.reader.take();
        let epoch = self.sensor_epoch.get();
        let weak = Rc::downgrade(self);
        let owner = Rc::downgrade(shell);
        glib::MainContext::default().spawn_local(async move {
            let (reader, values) = gio::spawn_blocking(move || {
                let sample = reader.sample();
                (reader, sample)
            })
            .await
            .unwrap_or_default();
            if let Some(shell) = owner.upgrade() {
                shell.gaming.reading.set(false);
            }
            if let Some(hud) = weak.upgrade().filter(|h| h.sensor_epoch.get() == epoch) {
                hud.reader.replace(reader);
                hud.render_resources(values);
            }
        });
    }

    fn render_resources(&self, values: Readout) {
        update(&self.cpu, &load_temp(values.cpu, values.cpu_temp));
        update(&self.gpu, &load_temp(values.gpu, values.gpu_temp));
        update(&self.vram, &memory(values.vram));
        update(&self.device, values.card.as_deref().unwrap_or_default());
        self.show_section(&self.device, values.card.is_some());
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(window) = &self.host {
            window.hide();
            window.close();
        } else if let Some(parent) = self
            .root
            .parent()
            .and_then(|w| w.downcast::<gtk::Overlay>().ok())
        {
            parent.remove(&self.root);
        }
        if self.subscribed.get() {
            display_probe(None, |_| {});
        }
    }
}

fn pace(timing: Option<DisplayTiming>) -> [String; 3] {
    let mut values = ["—".into(), "—".into(), "—".into()];
    if let Some(t) = timing.filter(|t| t.elapsed_us > 0) {
        let count = f64::from(t.frames);
        let millis = f64::from(t.elapsed_us) / 1000.;
        values[0] = format!("{:.0}", count * 1000. / millis);
        if t.average_us > 0 {
            values[1] = format!("{:.1} ms", f64::from(t.average_us) / 1000.);
        }
        if t.longest_us > 0 {
            values[2] = format!("{:.1} ms", f64::from(t.longest_us) / 1000.);
        }
    }
    values
}

fn load_temp(load: Option<u8>, temp: Option<i16>) -> String {
    let rate = load.map_or_else(|| "—".into(), |v| format!("{v}%"));
    let celsius = temp.map_or_else(|| "—".into(), |t| format!("{t} °C"));
    format!("{rate}  ·  {celsius}")
}

fn memory(vram: Option<(u64, u64)>) -> String {
    const GIB: f64 = (1 << 30) as f64;
    vram.map_or_else(
        || "—".into(),
        |(used, total)| format!("{:.1} / {:.1} GiB", used as f64 / GIB, total as f64 / GIB),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_follow_presentations_even_if_the_timer_was_late() {
        assert_eq!(pace(None), ["—", "—", "—"]);
        assert_eq!(pace(Some(DisplayTiming::default())), ["—", "—", "—"]);
        let mut t = DisplayTiming {
            frames: 0,
            elapsed_us: 1_100_000,
            average_us: 0,
            longest_us: 0,
        };
        assert_eq!(pace(Some(t)), ["0", "—", "—"]);
        t.frames = 1;
        assert_eq!(pace(Some(t)), ["1", "—", "—"]);
        t.frames = 264;
        t.average_us = 4_166;
        t.longest_us = 11_305;
        assert_eq!(pace(Some(t)), ["240", "4.2 ms", "11.3 ms"]);
        t.frames = 2;
        t.average_us = 11_122;
        assert_eq!(pace(Some(t)), ["2", "11.1 ms", "11.3 ms"]);
    }

    #[test]
    fn missing_sensors_are_not_zero_and_memory_reports_binary_units() {
        assert_eq!(load_temp(Some(0), None), "0%  ·  —");
        assert_eq!(load_temp(None, Some(48)), "—  ·  48 °C");
        assert_eq!(memory(None), "—");
        assert_eq!(memory(Some((13 << 29, 24 << 30))), "6.5 / 24.0 GiB");
    }
}
