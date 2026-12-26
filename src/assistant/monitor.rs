//! A read-only view of the local Ollama service. GET /api/ps describes
//! allocation, not utilization. Completed Aster replies provide output speed
//! without sending a benchmark prompt or observing another client's chats.
//! See https://docs.ollama.com/api/ps and https://docs.ollama.com/api/usage.

use super::ollama;
use crate::{config, locale::tr, shell::Shell, ui};
use gtk::prelude::*;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};

const AUTOMATIC: &str = "model-monitor-refresh";
const REFRESH_SECONDS: u32 = 10;
const MAX_MODELS: usize = 32;
const DENIED: &str =
    "Local AI is off for this workspace. Enable it in Workspace & AI to see loaded models.";
const OFFLINE: &str = "Ollama status is unavailable. Check the local service and try Refresh.";
const EMPTY: &str =
    "No local models are loaded. Use a model in Assistant or Agent Center, then refresh.";

thread_local! {
    // GTK serializes delivery callbacks. Never persist these measurements,
    // share a project's timing with another project, or keep answer text.
    static SPEEDS: RefCell<VecDeque<(u64, Measurement)>> = const { RefCell::new(VecDeque::new()) };
    static VISIBLE: RefCell<Weak<Monitor>> = const { RefCell::new(Weak::new()) };
}

pub(crate) struct Measurement {
    model: String,
    rate: Option<f64>,
}

pub(crate) fn measurement(model: String, reply: &Value) -> Option<Measurement> {
    if reply["done"] != true
        || reply["done_reason"].as_str().is_some_and(|s| s != "stop")
        || reply["model"].as_str() != Some(model.as_str())
    {
        return None;
    }
    // eval_duration is nanoseconds spent generating the output tokens.
    // Prompt ingestion, model loading and transport are excluded. A later
    // completed reply with no usable timing must clear any previous speed.
    let rate = reply["eval_count"]
        .as_u64()
        .zip(reply["eval_duration"].as_u64())
        .filter(|&(tokens, ns)| tokens > 0 && ns > 0)
        .map(|(tokens, ns)| tokens as f64 * 1e9 / ns as f64);
    Some(Measurement { model, rate })
}

pub(crate) fn record(workspace: u64, measurement: Option<Measurement>) {
    let Some(sample) = measurement else {
        return;
    };
    // A persistent monitor can stay mapped beside Agent Center. Update
    // an existing row directly. If the reply loaded a previously absent
    // model, take one fresh snapshot to get its actual allocation.
    let visible = VISIBLE
        .with_borrow(Weak::upgrade)
        .filter(|view| view.workspace == workspace && view.list.is_mapped() && view.allowed());
    let new_model = visible.filter(|view| !view.update_speed(&sample));
    SPEEDS.with_borrow_mut(|recent| {
        recent.retain(|(id, old)| *id != workspace || old.model != sample.model);
        if sample.rate.is_some() {
            recent.push_front((workspace, sample));
            recent.truncate(MAX_MODELS);
        }
    });
    if let Some(view) = new_model {
        view.read();
    }
}

/// Clicking the uncovered background of a preview tool can reorder two
/// layers without moving keyboard focus or activating a new GtkWindow.
pub(crate) fn tool_changed() {
    if let Some(view) = VISIBLE.with_borrow(Weak::upgrade) {
        view.activity();
    }
}

/// Permissions can be changed without closing a visible tool. Immediately
/// discard an outstanding read and any figures from the revoked workspace.
pub(super) fn permission(workspace: u64, allowed: bool) {
    if !allowed {
        SPEEDS.with_borrow_mut(|recent| recent.retain(|(id, _)| *id != workspace));
    }
    if let Some(view) = VISIBLE
        .with_borrow(Weak::upgrade)
        .filter(|view| view.workspace == workspace && view.list.is_mapped())
    {
        if !allowed {
            view.deny();
        } else if !view.refresh.is_sensitive() {
            view.refresh.set_sensitive(true);
            view.status
                .set_text(tr("Refresh to check for loaded models."));
        }
    }
}

#[derive(Debug, PartialEq)]
struct Loaded {
    name: String,
    total: Option<u64>,
    vram: Option<u64>,
    context: Option<u64>,
    rate: Option<f64>,
}

impl Loaded {
    fn outside(&self) -> Option<u64> {
        // Some backends report incomplete or inconsistent figures. Never
        // turn an unknown allocation into a claimed zero or a RAM reading.
        self.total?.checked_sub(self.vram?)
    }

    fn fraction(&self) -> Option<f64> {
        self.outside()?;
        Some(self.vram? as f64 / self.total? as f64)
    }
}

fn loaded(workspace: u64, response: &Value) -> Option<Vec<Loaded>> {
    let records = response["models"].as_array()?;
    if records.len() > 1024 || records.iter().any(|record| !record["name"].is_string()) {
        return None;
    }
    // Match the other local AI surfaces' cloud exclusions and duplicate
    // handling. Strict caps also bound the number of GTK widgets a local
    // service can cause us to allocate from a single status response.
    let names = ollama::models(response).ok()?;
    let mut rows = Vec::new();
    for name in names.into_iter().take(MAX_MODELS) {
        let item = records.iter().find(|record| record["name"] == name)?;
        let rate = SPEEDS.with_borrow(|recent| {
            recent
                .iter()
                .find(|(id, sample)| *id == workspace && sample.model == name)
                .and_then(|(_, sample)| sample.rate)
        });
        rows.push(Loaded {
            name,
            total: item["size"].as_u64().filter(|n| *n > 0),
            vram: item["size_vram"].as_u64(),
            context: item["context_length"].as_u64().filter(|n| *n > 0),
            rate,
        });
    }
    Some(rows)
}

fn size(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || tr("Unknown").to_owned(),
        |n| glib::format_size_full(n, glib::FormatSizeFlags::IEC_UNITS).to_string(),
    )
}

fn show_speed(label: &gtk::Label, rate: Option<f64>) {
    let style = label.style_context();
    if let Some(rate) = rate {
        style.remove_class("pref-help");
        style.add_class("pref-value");
        label.set_text(&format!("{rate:.1} {}", tr("tokens/s")));
    } else {
        style.remove_class("pref-value");
        style.add_class("pref-help");
        label.set_text(tr("No speed sample"));
    }
}

fn card(model: &Loaded) -> (gtk::Box, gtk::Label) {
    let card = ui::vbox(9);
    card.style_context().add_class("pref-group");
    let heading = ui::hbox(10);
    let name = ui::short(&model.name, "pref-title", 54);
    name.set_widget_name("model-monitor-name");
    heading.pack_start(&name, true, true, 0);
    let reading = gtk::Label::new(None);
    show_speed(&reading, model.rate);
    reading.set_widget_name("model-monitor-speed");
    heading.add(&reading);
    card.add(&heading);
    if let Some(count) = model.context {
        card.add(&ui::label(
            &format!("{}  ·  {count} tokens", tr("Context Length")),
            "pref-help",
        ));
    }
    let mut gpu = size(model.vram);
    if let Some(fraction) = model.fraction() {
        let bar = gtk::ProgressBar::new();
        bar.style_context().add_class("system-ollama");
        bar.set_fraction(fraction);
        ui::accessible_name(&bar, tr("Share of loaded size in VRAM"));
        card.add(&bar);
        gpu.push_str(&format!("  ·  {:.0}%", fraction * 100.));
    }
    let columns = ui::hbox(10);
    columns.set_homogeneous(true);
    for (key, title, value) in [
        ("model-monitor-total", "Loaded Size", size(model.total)),
        ("model-monitor-vram", "GPU Memory", gpu),
        (
            "model-monitor-outside",
            "Outside VRAM (est.)",
            size(model.outside()),
        ),
    ] {
        let column = ui::vbox(4);
        column.add(&ui::paragraph(tr(title), "pref-help"));
        let reading = ui::paragraph(&value, "system-title");
        reading.set_widget_name(key);
        ui::accessible_name(&reading, &format!("{} · {value}", tr(title)));
        column.add(&reading);
        columns.pack_start(&column, true, true, 0);
    }
    card.add(&columns);
    (card, reading)
}

type Snapshot = Vec<(Loaded, gtk::Label)>;

struct WindowWatch {
    host: glib::WeakRef<gtk::Window>,
    active: glib::SignalHandlerId,
    focus: Option<glib::SignalHandlerId>,
}

struct Monitor {
    shell: Weak<Shell>,
    workspace: u64,
    status: gtk::Label,
    refresh: gtk::Button,
    list: gtk::Box,
    // None means no current snapshot (canceled, denied or unavailable).
    // A successful empty list is different: the next reply can load a model.
    rendered: RefCell<Option<Snapshot>>,
    active: Cell<bool>,
    // A requested snapshot should resume after an interruption. A periodic
    // refresh instead follows the latest preference when focus returns.
    pending: Cell<bool>,
    window_watch: RefCell<Option<WindowWatch>>,
    automatic: Cell<bool>,
    generation: Cell<u64>,
    child: RefCell<Option<gio::Subprocess>>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Monitor {
    fn foreground(&self) -> bool {
        self.list.is_mapped()
            && self
                .shell
                .upgrade()
                .is_some_and(|shell| shell.in_front(&self.list))
            && self
                .window_watch
                .borrow()
                .as_ref()
                .and_then(|watch| watch.host.upgrade())
                .is_some_and(|window| window.is_active())
    }

    fn allowed(&self) -> bool {
        self.shell.upgrade().is_some_and(|shell| {
            let project = shell.project();
            project.id == self.workspace && project.access.local_ai
        })
    }

    fn cancel(&self) {
        // An old process may already have queued a successful reply when
        // the user hides the panel, presses Cancel or revokes local AI.
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(child) = self.child.take() {
            child.force_exit();
        }
        self.refresh.set_label(tr("Refresh"));
    }

    fn deny(&self) {
        self.pending.set(false);
        self.cancel();
        self.refresh.set_sensitive(false);
        self.display(DENIED, None);
    }

    fn display(&self, status: &str, rows: Option<Vec<Loaded>>) {
        self.status.set_text(tr(status));
        self.set_rows(rows);
    }

    /// Return false only if a previously unseen model needs a fresh
    /// allocation reading. Keep the list and scroll position stable.
    fn update_speed(&self, sample: &Measurement) -> bool {
        let mut snapshot = self.rendered.borrow_mut();
        let Some(rows) = snapshot.as_mut() else {
            return true;
        };
        let Some((current, label)) = rows.iter_mut().find(|(row, _)| row.name == sample.model)
        else {
            return false;
        };
        current.rate = sample.rate;
        show_speed(label, sample.rate);
        true
    }

    fn set_rows(&self, rows: Option<Vec<Loaded>>) {
        if let (Some(old), Some(new)) = (self.rendered.borrow().as_ref(), rows.as_ref()) {
            if old.iter().map(|(model, _)| model).eq(new) {
                return;
            }
        }
        for child in self.list.children() {
            self.list.remove(&child);
        }
        let snapshot = rows.map(|rows| {
            rows.into_iter()
                .map(|model| {
                    let (card, label) = card(&model);
                    self.list.add(&card);
                    (model, label)
                })
                .collect()
        });
        if snapshot.is_some() {
            self.list.show_all();
        }
        self.rendered.replace(snapshot);
    }

    /// A one-shot after completion prevents overlapping requests. Changes
    /// in a simultaneously open Settings window also take effect here.
    fn schedule(self: &Rc<Self>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if !self.list.is_mapped() || self.child.borrow().is_some() {
            return;
        }
        let Some(count) = self.rendered.borrow().as_ref().map(Vec::len) else {
            return;
        };
        let foreground = self.foreground();
        let status = if count == 0 {
            EMPTY
        } else if count == MAX_MODELS {
            "Showing up to 32 loaded models."
        } else if self.automatic.get() && !foreground {
            "Loaded models on this computer. Automatic refresh paused."
        } else if self.automatic.get() {
            "Loaded models on this computer. Refreshing every 10 seconds."
        } else {
            "Loaded models on this computer. Refresh for a new reading."
        };
        self.status.set_text(tr(status));
        if self.automatic.get() && foreground {
            let weak = Rc::downgrade(self);
            self.timer
                .replace(Some(glib::timeout_add_seconds_local_once(
                    REFRESH_SECONDS,
                    move || {
                        if let Some(view) = weak.upgrade() {
                            view.timer.take();
                            view.fetch();
                        }
                    },
                )));
        }
    }

    /// GTK 3 on Wayland sends set_minimized but does not synthesize an
    /// ICONIFIED state. A native window can stay mapped on the taskbar.
    /// Follow activation instead, conservatively pausing in the background
    /// too. Neither the request nor a periodic source survives a pause.
    fn activity(self: &Rc<Self>) {
        let active = self.foreground();
        let changed = self.active.replace(active) != active;
        if !active && changed {
            self.cancel();
            if self.pending.get() {
                self.status
                    .set_text(tr("Refresh to check for loaded models."));
            } else {
                self.schedule();
            }
        } else if active && self.pending.get() {
            self.fetch();
        } else if changed {
            self.schedule();
        }
    }

    fn map(self: &Rc<Self>, root: &gtk::Box) {
        self.automatic.set(config::load(AUTOMATIC));
        if let Some(host) = root
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        {
            let active = host.connect_is_active_notify(
                glib::clone!(@weak self as view => move |_| view.activity()),
            );
            // All frames share the preview window. Its activation alone
            // does not tell us when another tool takes the keyboard.
            let focus = self.shell.upgrade().filter(|s| !s.nested).map(|_| {
                host.connect_set_focus(
                    glib::clone!(@weak self as view => move |_, _| view.activity()),
                )
            });
            self.window_watch.replace(Some(WindowWatch {
                host: host.downgrade(),
                active,
                focus,
            }));
        }
        self.pending.set(true);
        self.activity();
    }

    fn unmap(&self) {
        self.active.set(false);
        self.pending.set(false);
        self.cancel();
        // A workspace change can retire this frame before permission()
        // runs. Invalidate any surviving controls and discard its model
        // names now. Mapping again checks policy before enabling Refresh.
        self.refresh.set_sensitive(false);
        self.status.set_text("");
        self.set_rows(None);
        if let Some(watch) = self.window_watch.take() {
            if let Some(window) = watch.host.upgrade() {
                window.disconnect(watch.active);
                if let Some(focus) = watch.focus {
                    window.disconnect(focus);
                }
            }
        }
    }

    fn read(self: &Rc<Self>) {
        // An Agent Center reply can load a new model while this tool is
        // parked. Coalesce all such events into one read on reactivation.
        self.pending.set(true);
        self.fetch();
    }

    fn fetch(self: &Rc<Self>) {
        if !self.list.is_mapped() || self.child.borrow().is_some() {
            return;
        }
        if !self.allowed() {
            self.deny();
            return;
        }
        if !self.foreground() {
            return;
        }
        self.cancel();
        self.refresh.set_sensitive(true);
        self.refresh.set_label(tr("Cancel"));
        self.status.set_text(tr("Checking loaded models…"));
        let generation = self.generation.get();
        let weak = Rc::downgrade(self);
        let result = ollama::Query::Running.send(move |reply| {
            let Some(view) = weak
                .upgrade()
                .filter(|v| v.generation.get() == generation && v.list.is_mapped())
            else {
                return;
            };
            view.child.take();
            view.refresh.set_label(tr("Refresh"));
            if !view.allowed() {
                view.deny();
                return;
            }
            if !view.foreground() {
                return;
            }
            view.pending.set(false);
            let Some(rows) = reply.ok().and_then(|value| loaded(view.workspace, &value)) else {
                // Stop automatic retries until an explicit Refresh. Do not
                // display arbitrary server error text as trusted UI copy.
                view.display(OFFLINE, None);
                return;
            };
            view.set_rows(Some(rows));
            view.schedule();
        });
        match result {
            Ok(child) => {
                self.child.replace(Some(child));
            }
            Err(_) => {
                self.pending.set(false);
                self.refresh.set_label(tr("Refresh"));
                self.display("Install curl to check the local Ollama service.", None);
            }
        }
    }
}

pub(crate) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let header = ui::window::header(
        tr("Model Monitor"),
        "aster-model-monitor",
        tr("Close Model Monitor"),
    );
    let body = ui::vbox(12);
    body.style_context().add_class("system-page");
    let top = ui::hbox(12);
    let summary = ui::vbox(4);
    summary.add(&ui::label("Ollama  ·  127.0.0.1:11434", "pref-title"));
    let status = ui::paragraph("", "pref-help");
    status.set_widget_name("model-monitor-status");
    summary.add(&status);
    top.pack_start(&summary, true, true, 0);
    let refresh = ui::button(tr("Refresh"), "secondary");
    refresh.set_widget_name("model-monitor-refresh");
    refresh.set_valign(gtk::Align::Center);
    top.add(&refresh);
    body.add(&top);
    let list = ui::vbox(10);
    list.set_widget_name("model-monitor-list");
    let content = ui::vbox(12);
    content.add(&list);
    content.add(&ui::paragraph(tr("GPU memory shows the allocation Ollama reports. Outside VRAM estimates the remaining size. Actual system RAM use and GPU activity can differ."), "pref-help"));
    content.add(&ui::paragraph(tr("Speed comes from the last completed Aster reply for this model in this workspace. Refresh sends no prompts."), "pref-help"));
    body.pack_start(&ui::scroll(&content), true, true, 0);
    let root = ui::window::wrap(&header, &body);
    root.set_widget_name("model-monitor");
    let view = Rc::new(Monitor {
        shell: Rc::downgrade(shell),
        workspace: shell.project().id,
        status,
        refresh,
        list,
        rendered: RefCell::default(),
        active: Cell::default(),
        pending: Cell::default(),
        window_watch: RefCell::default(),
        automatic: Cell::default(),
        generation: Cell::default(),
        child: RefCell::default(),
        timer: RefCell::default(),
    });
    view.refresh
        .connect_clicked(glib::clone!(@weak view => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            if view.child.borrow().is_some() {
                view.pending.set(false);
                view.cancel();
                view.display("Refresh canceled. Select Refresh to try again.", None);
            } else {
                view.read();
            }
        }));
    root.connect_unmap(glib::clone!(@weak view => move |_| view.unmap()));
    root.connect_map(move |root| {
        VISIBLE.with_borrow_mut(|visible| *visible = Rc::downgrade(&view));
        view.map(root);
    });
    root.upcast()
}

/// Show the cadence in Settings without creating the monitor or contacting
/// Ollama. A one-time snapshot on open is the lightweight default.
pub(crate) fn preferences(parent: &gtk::Box) {
    let label = tr("Refresh Model Monitor every 10 seconds while active");
    let toggle = gtk::CheckButton::new();
    toggle.set_widget_name("settings-model-monitor-refresh");
    toggle.style_context().add_class("pref-check");
    toggle.set_active(config::load(AUTOMATIC));
    ui::accessible_name(&toggle, label);
    toggle.add(&ui::paragraph(label, "pref-caption"));
    let failure = ui::paragraph(tr("Could not save the refresh setting."), "warning");
    failure.set_no_show_all(true);
    toggle.connect_toggled(glib::clone!(@weak failure => move |toggle| {
        if !toggle.is_mapped() { return; }
        let value = toggle.is_active();
        let saved: bool = config::load(AUTOMATIC);
        if value == saved { return; }
        let failed = config::save(AUTOMATIC, &value).is_err();
        failure.set_visible(failed);
        if failed {
            toggle.set_active(saved);
        } else if let Some(view) = VISIBLE.with_borrow(Weak::upgrade) {
            view.automatic.set(value);
            view.schedule();
        }
    }));
    parent.add(&toggle);
    parent.add(&failure);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rates_require_complete_matching_replies_in_the_same_workspace() {
        let data = json!({"models":[{"name":"studio"},{"name":"studio:latest"}]});
        let mut reply = json!({"model":"studio","done":true,"done_reason":"stop",
            "eval_count":48,"eval_duration":1_500_000_000_u64,
            "prompt_eval_count":3500,"total_duration":3_000_000_000_u64});
        record(7, measurement("studio".into(), &reply));
        let rows = loaded(7, &data).unwrap();
        assert_eq!(rows[0].rate, Some(32.));
        assert_eq!(rows[1].rate, None);
        assert_eq!(loaded(8, &data).unwrap()[0].rate, None);
        assert!(measurement("studio:latest".into(), &reply).is_none());
        reply["done_reason"] = "length".into();
        assert!(measurement("studio".into(), &reply).is_none());
        reply["done_reason"] = "stop".into();
        reply["done"] = false.into();
        assert!(measurement("studio".into(), &reply).is_none());
        reply["done"] = true.into();
        reply["eval_duration"] = 0.into();
        record(7, measurement("studio".into(), &reply));
        assert_eq!(loaded(7, &data).unwrap()[0].rate, None);
        reply["eval_duration"] = 100.into();
        record(7, measurement("studio".into(), &reply));
        permission(7, false);
        assert_eq!(loaded(7, &data).unwrap()[0].rate, None);
    }

    #[test]
    fn unknown_and_inconsistent_memory_are_never_reported_as_zero() {
        let rows = loaded(
            2,
            &json!({"models":[
                {"name":"a","size":8192,"size_vram":6144,"context_length":4096},
                {"name":"b","size":1024,"size_vram":0},
                {"name":"c","size":128},
                {"name":"d","size":1,"size_vram":64},
                {"name":"e","size":0,"size_vram":0},
                {"name":"f","remote_host":"provider"},
                {"name":"cloud-model"}
            ]}),
        )
        .unwrap();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].context, Some(4096));
        assert_eq!(rows[0].outside(), Some(2048));
        assert_eq!(rows[0].fraction(), Some(0.75));
        assert_eq!(rows[1].outside(), Some(1024));
        assert_eq!(rows[1].fraction(), Some(0.));
        for row in &rows[2..] {
            assert_eq!(row.outside(), None);
            assert_eq!(row.fraction(), None);
        }
        assert_eq!(loaded(2, &json!({})), None);
        assert_eq!(loaded(2, &json!({"models":[{"size":2}]})), None);
        assert_eq!(loaded(2, &json!({"models":[]})), Some(Vec::new()));
    }
}
