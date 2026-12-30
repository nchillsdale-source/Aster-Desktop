//! Shared History view for System Monitor and Settings. No startup sampling.
//! The in-memory ring and its opt-in background mode live only in this shell.
mod chart;
mod model;
mod overlay;
mod record;
pub(crate) use overlay::{Readout, SensorReader};

use super::{size, tr, ui};
use chart::Chart;
use glib::clone;
use gtk::prelude::*;
use model::{Metric, RANGES};
use record::{shared, Recorder};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Page {
    updating: Cell<bool>,
    range: gtk::ComboBoxText,
    pause: gtk::Button,
    clear: gtk::Button,
    background: gtk::CheckButton,
    stack: gtk::Stack,
    empty: gtk::Label,
    charts: Vec<Rc<Chart>>,
    cards: RefCell<Vec<(String, String)>>,
    device: gtk::ComboBoxText,
    model: gtk::Label,
}

pub(super) fn panel() -> gtk::Widget {
    let body = ui::vbox(10);
    body.set_widget_name("resource-history");
    body.style_context().add_class("system-page");
    body.set_margin_end(7);
    let range = gtk::ComboBoxText::new();
    range.set_widget_name("history-range");
    ui::accessible_name(&range, tr("Graph time range"));
    for label in ["1 min", "5 min", "15 min", "1 h"] {
        range.append_text(label);
    }
    range.set_active(Some(shared().range.get()));
    let pause = ui::button(tr("Pause"), "secondary");
    pause.set_widget_name("history-pause");
    let clear = ui::button(tr("Clear"), "secondary");
    clear.set_widget_name("history-clear");
    clear.set_tooltip_text(Some(tr("Clear History")));
    ui::accessible_name(&clear, tr("Clear History"));
    let tools = ui::hbox(6);
    tools.add(&ui::label(tr("Range"), "pref-caption"));
    tools.pack_start(&range, true, true, 0);
    tools.add(&pause);
    tools.add(&clear);
    let confirm = ui::hbox(6);
    let cancel = ui::button(tr("Cancel"), "secondary");
    let erase = ui::button(tr("Clear"), "danger");
    erase.set_widget_name("history-erase");
    confirm.pack_start(
        &ui::paragraph(tr("Clear all readings?"), "pref-caption"),
        true,
        true,
        0,
    );
    confirm.add(&cancel);
    confirm.add(&erase);
    let actions = gtk::Stack::new();
    actions.set_homogeneous(false);
    actions.add_named(&tools, "tools");
    actions.add_named(&confirm, "confirm");
    body.add(&actions);
    clear.connect_clicked(clone!(@weak actions, @weak cancel => move |_| {
        actions.set_visible_child_name("confirm");
        cancel.grab_focus();
    }));
    cancel.connect_clicked(clone!(@weak actions, @weak clear => move |_| {
        actions.set_visible_child_name("tools");
        clear.grab_focus();
    }));
    erase.connect_clicked(clone!(@weak actions, @weak range => move |button| {
        if !button.is_mapped() { return; }
        actions.set_visible_child_name("tools");
        shared().clear();
        range.grab_focus();
    }));

    let background = gtk::CheckButton::new();
    background.set_widget_name("history-background");
    background.style_context().add_class("pref-check");
    let text = tr("Keep recording when History is closed");
    let help = tr("Only for this session. Pause stops sampling in every view.");
    background.add(&ui::paragraph(text, "pref-caption"));
    ui::accessible_name(&background, text);
    background.set_tooltip_text(Some(help));
    if let Some(a) = background.accessible() {
        a.set_description(help);
    }
    body.add(&background);

    let stack = gtk::Stack::new();
    stack.set_homogeneous(false);
    let empty = ui::paragraph(tr("Collecting the first reading…"), "caption");
    stack.add_named(&empty, "empty");
    let graphs = ui::vbox(10);
    let mut charts = Vec::new();
    let device = gtk::ComboBoxText::new();
    device.set_widget_name("history-device");
    ui::accessible_name(&device, tr("Graphics card for history"));
    device.set_no_show_all(true);
    let model = ui::paragraph("", "system-title");
    for metric in [
        Metric::Cpu,
        Metric::Ram,
        Metric::CpuTemp,
        Metric::Gpu,
        Metric::Vram,
        Metric::GpuTemp,
    ] {
        if metric == Metric::Gpu {
            let identity = ui::hbox(8);
            identity.add(&device);
            identity.pack_start(&model, true, true, 0);
            graphs.add(&identity);
        }
        let chart = Chart::new(metric);
        graphs.add(&chart.root);
        charts.push(chart);
    }
    stack.add_named(&graphs, "graphs");
    body.add(&stack);
    body.add(&ui::paragraph(
        tr("Up to one hour in memory. CPU and RAM update every 2 seconds, sensors every 6 seconds. Gaps mark missing readings."),
        "caption",
    ));
    let scroll = ui::scroll(&body);
    scroll.set_vexpand(true);
    let page = Rc::new(Page {
        updating: Cell::default(),
        range,
        pause,
        clear,
        background,
        stack,
        empty,
        charts,
        cards: RefCell::default(),
        device,
        model,
    });
    page.range
        .connect_changed(clone!(@weak page => move |combo| {
            if page.updating.get() { return; }
            if let Some(index) = combo.active().filter(|&i| (i as usize) < RANGES.len()) {
                let recorder = shared();
                recorder.range.set(index);
                recorder.update();
            }
        }));
    page.pause.connect_clicked(|_| {
        let recorder = shared();
        recorder.paused.set(!recorder.paused.get());
        recorder.update();
    });
    page.background
        .connect_toggled(clone!(@weak page => move |button| {
            if page.updating.get() { return; }
            let recorder = shared();
            recorder.background.set(button.is_active());
            recorder.update();
        }));
    page.device.connect_changed(clone!(@weak page => move |_| {
        if !page.updating.get() { page.refresh(&shared()); }
    }));
    scroll.connect_unmap(clone!(@weak page, @weak actions => move |_| {
        shared().watch(&page, false);
        actions.set_visible_child_name("tools");
    }));
    scroll.connect_map(move |_| shared().watch(&page, true));
    scroll.upcast()
}

impl Page {
    fn refresh(&self, recorder: &Recorder) {
        self.updating.set(true);
        let paused = recorder.paused.get();
        let index = recorder.range.get();
        self.pause
            .set_label(tr(if paused { "Resume" } else { "Pause" }));
        self.range.set_active(Some(index));
        self.background.set_active(recorder.background.get());
        let frames = recorder.frames.borrow();
        let window = frames.window(RANGES[index as usize]);
        let empty = window.len() == 0;
        self.clear.set_sensitive(!empty);
        if empty {
            self.stack.set_visible_child_name("empty");
            self.empty.set_text(tr(if paused {
                "Recording paused. Resume to collect readings."
            } else {
                "Collecting the first reading…"
            }));
        } else {
            self.stack.set_visible_child_name("graphs");
        }
        let slot = self.select_device(window.devices());
        let sensor = window.cpu_sensor();
        for chart in &self.charts {
            let gpu = matches!(chart.metric, Metric::Gpu | Metric::Vram | Metric::GpuTemp);
            chart.root.set_visible(!gpu || !slot.is_empty());
            chart.update(&window, &slot, sensor);
        }
        self.updating.set(false);
    }

    fn select_device(&self, cards: Vec<(String, String)>) -> String {
        let active = self.device.active().unwrap_or(0) as usize;
        if *self.cards.borrow() != cards {
            let old = self
                .cards
                .borrow()
                .get(active)
                .map(|(slot, _)| slot.clone());
            let chosen = cards
                .iter()
                .position(|(slot, _)| Some(slot) == old.as_ref())
                .unwrap_or(0);
            self.device.remove_all();
            for index in 1..=cards.len() {
                self.device.append_text(&format!("GPU {index}"));
            }
            self.device
                .set_active((!cards.is_empty()).then_some(chosen as u32));
            self.device.set_visible(cards.len() > 1);
            self.cards.replace(cards);
        }
        let index = self.device.active().unwrap_or(0) as usize;
        if let Some((slot, name)) = self.cards.borrow().get(index) {
            self.model.set_text(name);
            slot.clone()
        } else {
            self.model.set_text(tr("GPU readings unavailable"));
            String::new()
        }
    }
}

#[cfg(test)]
mod tests;
