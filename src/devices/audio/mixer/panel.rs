//! A live view only while Sound is mapped. Preserve unchanged rows so
//! refreshes never move the keyboard cursor or erase another app's draft.
use super::{poll, read, App, Change, Job, Key, Output, Request, Snapshot, FAILED};
use crate::{devices::model::Session, locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::LazyLock,
    time::Duration,
};

const INTERVAL: Duration = Duration::from_secs(2);
// Settings can recreate Sound while a previous page's accepted group
// change is in flight. Keep all pages' mixer jobs in one ordered queue.
pub(super) static WORKER: LazyLock<Option<glib::ThreadPool>> =
    LazyLock::new(|| glib::ThreadPool::shared(Some(1)).ok());

struct Controls {
    root: gtk::Box,
    title: gtk::Label,
    level: gtk::Scale,
    set: gtk::Button,
    mute: gtk::Button,
    output: gtk::ComboBoxText,
    apply: gtk::Button,
}

/// Put the distinguishing ID first so it survives ellipsizing on narrow
/// screens. Never use this presentation text to locate a playback stream.
pub(super) fn caption(name: &str, id: u32, duplicate: bool) -> String {
    if duplicate {
        format!("#{id} · {name}")
    } else {
        name.to_owned()
    }
}

impl Controls {
    fn rename(&self, name: &str) {
        if self.title.text() == name {
            return;
        }
        self.title.set_text(name);
        self.title.set_tooltip_text(Some(name));
        ui::accessible_name(
            &self.level,
            &format!("{} · {name}", tr("App volume, percent")),
        );
        ui::accessible_name(&self.set, &format!("{} · {name}", tr("Set app volume")));
        ui::accessible_name(
            &self.mute,
            &format!("{} · {name}", self.mute.label().unwrap_or_default()),
        );
        ui::accessible_name(&self.output, &format!("{} · {name}", tr("App output")));
        ui::accessible_name(&self.apply, &format!("{} · {name}", tr("Move app audio")));
    }
}

enum Focus {
    Level,
    Mute,
    Output,
}

struct Mixer {
    session: Session,
    rows: gtk::Box,
    status: gtk::Label,
    refresh: gtk::Button,
    items: RefCell<Vec<(App, Controls)>>,
    outputs: RefCell<Rc<Vec<Output>>>,
    reading: RefCell<Option<gio::Cancellable>>,
    timer: Cell<Option<glib::SourceId>>,
    mapped: Cell<bool>,
    writing: Cell<bool>,
    warning: Cell<Option<&'static str>>,
}

pub(in crate::devices) fn widget(session: Session) -> gtk::Box {
    let body = ui::preferences::group("");
    body.set_widget_name("app-mixer");
    let heading = ui::hbox(9);
    heading.add(&ui::icon("aster-mixer", 22));
    heading.pack_start(&ui::paragraph(tr("App Mixer"), "pref-title"), true, true, 0);
    let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh App Mixer"));
    refresh.set_widget_name("app-mixer-refresh");
    heading.add(&refresh);
    body.add(&heading);
    let status = ui::paragraph(tr("Checking playback…"), "device-status");
    status.set_widget_name("app-mixer-status");
    if let Some(a) = status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    body.add(&status);
    let rows = ui::vbox(9);
    body.add(&rows);
    let view = Rc::new(Mixer {
        session,
        rows,
        status,
        refresh,
        items: RefCell::default(),
        outputs: RefCell::default(),
        reading: RefCell::default(),
        timer: Cell::default(),
        mapped: Cell::default(),
        writing: Cell::default(),
        warning: Cell::default(),
    });
    view.refresh
        .connect_clicked(clone!(@weak view => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                view.warning.set(None);
                view.request(None);
            }
        }));
    body.connect_map(clone!(@strong view => move |_| {
        view.mapped.set(true);
        if !view.writing.get() {
            view.rows.set_sensitive(true);
            view.refresh.set_sensitive(true);
            view.message("Checking playback…", false);
            view.request(None);
        }
    }));
    body.connect_unmap(move |_| {
        view.mapped.set(false);
        // Cancel polling, but never leave an approved mute or route
        // halfway through a group just because Settings changed pages.
        view.stop_reading();
        view.render(Snapshot::default(), None);
        view.warning.set(None);
    });
    body
}

impl Mixer {
    fn stop_reading(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(cancel) = self.reading.take() {
            cancel.cancel();
        }
    }

    fn message(&self, text: &'static str, warning: bool) {
        if self.status.text() != tr(text) {
            self.status.set_text(tr(text));
        }
        if warning {
            self.status.style_context().add_class("warning");
        } else {
            self.status.style_context().remove_class("warning");
        }
    }

    fn request(self: &Rc<Self>, request: Option<Request>) {
        if self.writing.get() || !self.mapped.get() {
            return;
        }
        // A user's gesture takes precedence over a passive read. A write
        // is serialized, never interrupted or retried by a timer.
        self.stop_reading();
        let target = request.as_ref().map(|r| {
            let resume = self.rows.focus_child().is_some().then_some(match r.change {
                Change::Level(_) => Focus::Level,
                Change::Mute(_) => Focus::Mute,
                Change::Move(_) => Focus::Output,
            });
            (r.app.key.clone(), resume)
        });
        let writing = request.is_some();
        self.writing.set(writing);
        if writing {
            self.warning.set(None);
            self.rows.set_sensitive(false);
            self.refresh.set_sensitive(false);
            self.message("Updating playback…", false);
        }
        let cancel = gio::Cancellable::new();
        if !writing {
            self.reading.replace(Some(cancel.clone()));
        }
        let job = Job::new(cancel.clone(), self.session.clone());
        let owner = Rc::downgrade(self);
        let work = WORKER.as_ref().and_then(|pool| {
            pool.push_future(move || match request {
                Some(request) => match request.apply(&job) {
                    Ok(snapshot) => (Ok(snapshot), None),
                    Err(reason) => (read(&job), Some(reason)),
                },
                None => (poll(&job), None),
            })
            .ok()
        });
        glib::spawn_future_local(async move {
            let result = match work {
                Some(future) => future.await.ok(),
                None => None,
            }
            .unwrap_or((Err(FAILED), None));
            let Some(view) = owner.upgrade().filter(|_| !cancel.is_cancelled()) else {
                return;
            };
            view.reading.take();
            view.writing.set(false);
            if !view.mapped.get() {
                return;
            }
            // A brief Pulse restart should not leave a visible mixer empty.
            // Only schedule a fresh read, even if a write's readback failed.
            // Unmapping the page cancels this timer in stop_reading().
            let timer = glib::timeout_add_local_once(
                INTERVAL,
                clone!(@weak view => move || {
                    view.timer.take();
                    view.request(None);
                }),
            );
            view.timer.set(Some(timer));
            view.rows.set_sensitive(true);
            view.refresh.set_sensitive(true);
            let (result, warning) = result;
            let snapshot = match result {
                Ok(snapshot) => snapshot,
                Err(message) => {
                    view.render(Snapshot::default(), None);
                    view.message(message, true);
                    return;
                }
            };
            if warning.is_some() {
                view.warning.set(warning);
            }
            if let Some(message) = view.warning.get() {
                view.message(message, true);
            } else if snapshot.skipped {
                view.message("Some playback streams are unavailable.", true);
            } else if snapshot.apps.is_empty() {
                view.message("Play audio in an app to see it here.", false);
            } else {
                view.message(
                    "Set changes the app’s volume. Move sends its audio to the selected output.",
                    false,
                );
            }
            view.render(snapshot, target);
        });
    }

    fn render(self: &Rc<Self>, snapshot: Snapshot, target: Option<(Key, Option<Focus>)>) {
        // A passive snapshot commonly repeats exactly. Preserve draft
        // controls without touching GTK or constructing duplicate captions.
        let same_outputs = **self.outputs.borrow() == snapshot.outputs;
        if target.is_none()
            && same_outputs
            && self
                .items
                .borrow()
                .iter()
                .map(|(app, _)| app)
                .eq(&snapshot.apps)
        {
            return;
        }
        let outputs = Rc::new(snapshot.outputs);
        self.outputs.replace(outputs.clone());
        let mut old = self.items.take();
        let mut current = Vec::new();
        let focused = self.rows.focus_child();
        // A second player with the same display name can start or stop
        // while editing. Update the labels in place and keep that draft.
        let names: Vec<_> = snapshot
            .apps
            .iter()
            .map(|app| {
                let duplicate = snapshot
                    .apps
                    .iter()
                    .any(|a| a.key != app.key && a.name == app.name);
                caption(&app.name, app.streams[0].id, duplicate)
            })
            .collect();
        for (index, (app, name)) in snapshot.apps.into_iter().zip(names).enumerate() {
            // Clear the attempted draft even on failure. A readback may
            // legitimately show the previous level or a different output.
            let row = if let Some(i) = old.iter().position(|(prior, _)| {
                *prior == app
                    && same_outputs
                    && !target.as_ref().is_some_and(|(key, _)| *key == app.key)
            }) {
                old.swap_remove(i).1
            } else {
                let row = self.row(&app, &outputs);
                self.rows.add(&row.root);
                row
            };
            row.rename(&name);
            if !row.root.is_visible() {
                row.root.show_all();
            }
            self.rows.reorder_child(&row.root, index as i32);
            current.push((app, row));
        }
        let lost = focused.is_some_and(|w| old.iter().any(|(_, row)| row.root == w));
        for (_, row) in old {
            self.rows.remove(&row.root);
        }
        self.items.replace(current);
        if !self.refresh.is_mapped() {
            return;
        }
        // Leave search or another page alone if focus moved during a write.
        if let Some((key, Some(role))) = target {
            if self
                .rows
                .toplevel()
                .and_downcast::<gtk::Window>()
                .is_some_and(|w| w.focused_widget().is_none())
            {
                if let Some((_, row)) = self.items.borrow().iter().find(|(app, _)| app.key == key) {
                    match role {
                        Focus::Level => row.level.grab_focus(),
                        Focus::Mute => row.mute.grab_focus(),
                        Focus::Output => row.output.grab_focus(),
                    }
                } else {
                    self.refresh.grab_focus();
                }
            }
        } else if lost {
            self.refresh.grab_focus();
        }
    }

    fn row(self: &Rc<Self>, app: &App, outputs: &Rc<Vec<Output>>) -> Controls {
        let id = app.streams[0].id;
        let root = ui::vbox(4);
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let heading = ui::hbox(8);
        heading.set_margin_top(4);
        let title = ui::short("", "device-name", 34);
        title.set_widget_name(&format!("app-mixer-title-{id}"));
        heading.pack_start(&title, true, true, 0);
        if app.streams.len() > 1 {
            let count = tr("{count} streams").replace("{count}", &app.streams.len().to_string());
            heading.add(&ui::label(&count, "caption"));
        }
        let mute_label = tr(if app.muted() { "Unmute" } else { "Mute" });
        let mute = ui::button(mute_label, "device-action");
        mute.set_widget_name(&format!("app-mixer-mute-{id}"));
        mute.connect_clicked(clone!(@weak self as view, @strong app => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                view.request(Some(Request { app:app.clone(), change: Change::Mute(!app.muted()) }));
            }
        }));
        heading.add(&mute);
        root.add(&heading);

        let level = app.level();
        // The slider shows the peak. Applying that same value can still
        // raise quieter channels, including when the peak is already 100%.
        let mixed = app
            .streams
            .iter()
            .any(|s| s.levels.iter().any(|n| *n != level));
        let boosted = (level > 100).then(|| {
            tr("The loudest channel is at {level}%. Set applies the slider value up to 100%.")
                .replace("{level}", &level.to_string())
        });
        if let Some(message) = &boosted {
            root.add(&ui::paragraph(message, "pref-help"));
        } else if mixed {
            root.add(&ui::paragraph(
                tr("Levels differ. The slider shows the loudest channel."),
                "pref-help",
            ));
        }
        if !app.muted() && app.streams.iter().any(|s| s.muted) {
            root.add(&ui::paragraph(tr("Some streams are muted."), "pref-help"));
        }
        let line = ui::hbox(8);
        let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 1.);
        slider.set_widget_name(&format!("app-mixer-level-{id}"));
        slider.set_draw_value(false);
        let draft = level.min(100);
        slider.set_value(f64::from(draft));
        if let (Some(message), Some(a)) = (&boosted, slider.accessible()) {
            a.set_description(message);
        }
        line.pack_start(&slider, true, true, 0);
        let value = ui::label(&format!("{draft}%"), "pref-value");
        value.set_widget_name(&format!("app-mixer-value-{id}"));
        value.set_width_chars(5);
        value.set_xalign(1.);
        line.add(&value);
        let set = ui::button(tr("Set"), "device-action");
        set.set_widget_name(&format!("app-mixer-set-{id}"));
        set.set_sensitive(mixed || draft != level);
        slider.connect_value_changed(clone!(@weak value, @weak set => move |slider| {
            let draft = slider.value().round() as u16;
            value.set_text(&format!("{draft}%"));
            set.set_sensitive(mixed || draft != level);
        }));
        set.connect_clicked(
            clone!(@weak self as view, @weak slider, @strong app => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    let change = Change::Level(slider.value().round() as u8);
                    view.request(Some(Request { app:app.clone(), change }));
                }
            }),
        );
        line.add(&set);
        root.add(&line);

        let route = ui::hbox(8);
        route.add(&ui::label(tr("Output"), "pref-help"));
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name(&format!("app-mixer-output-{id}"));
        combo.set_popup_fixed_width(false);
        for cell in combo.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(22);
            }
        }
        for device in outputs.iter() {
            let duplicate = outputs
                .iter()
                .any(|o| o.id != device.id && o.label == device.label);
            combo.append_text(&caption(&device.label, device.id, duplicate));
        }
        let active = outputs.iter().position(|o| Some(o.id) == app.sink());
        if active.is_none() {
            combo.append_text(tr(if app.sink().is_none() {
                "Multiple outputs"
            } else {
                "Unavailable"
            }));
        }
        combo.set_active(Some(active.unwrap_or(outputs.len()) as u32));
        combo.set_sensitive(!outputs.is_empty());
        combo.set_tooltip_text(combo.active_text().as_deref());
        route.pack_start(&combo, true, true, 0);
        let apply = ui::button(tr("Move"), "device-action");
        apply.set_widget_name(&format!("app-mixer-move-{id}"));
        apply.set_sensitive(false);
        let count = outputs.len();
        combo.connect_changed(clone!(@weak apply => move |combo| {
            combo.set_tooltip_text(combo.active_text().as_deref());
            apply.set_sensitive(combo.active().is_some_and(|i| (i as usize) < count && Some(i as usize) != active));
        }));
        apply.connect_clicked(clone!(@weak self as view, @weak combo, @strong app, @strong outputs => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                if let Some(output) = combo.active().and_then(|i| outputs.get(i as usize)) {
                    view.request(Some(Request { app:app.clone(), change: Change::Move(output.clone()) }));
                }
            }
        }));
        route.add(&apply);
        root.add(&route);
        Controls {
            root,
            title,
            level: slider,
            set,
            mute,
            output: combo,
            apply,
        }
    }
}
