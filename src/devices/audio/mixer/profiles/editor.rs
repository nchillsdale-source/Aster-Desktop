//! One persistent editor per Settings view. Playback events refresh the
//! available choices without losing focus or changing an unsaved draft.
mod layout;

use super::{
    super::{panel::caption, App, Key, Snapshot},
    store::{self, Profile, Route, Settings},
    AudioProfiles, Result,
};
use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn message(label: &gtk::Label, text: &str, warning: bool) {
    if label.text() != text {
        label.set_text(text);
        ui::accessible_name(label, text);
    }
    label.set_visible(!text.is_empty());
    if warning {
        label.style_context().add_class("warning");
    } else {
        label.style_context().remove_class("warning");
    }
}

#[derive(Default)]
struct Choices<T> {
    items: Vec<(T, String)>,
}

impl<T: Eq> Choices<T> {
    fn render(&mut self, combo: &gtk::ComboBoxText, items: Vec<(T, String)>, selected: &T) {
        if self.items != items {
            combo.remove_all();
            for (_, text) in &items {
                combo.append_text(text);
            }
            self.items = items;
        }
        let index = self.items.iter().position(|(key, _)| key == selected);
        combo.set_active(index.map(|i| i as u32));
        combo.set_tooltip_text(combo.active_text().as_deref());
    }
}

struct Editor {
    service: Rc<AudioProfiles>,
    automatic: gtk::CheckButton,
    status: gtk::Label,
    refresh: gtk::Button,
    form: gtk::Box,
    application: gtk::ComboBoxText,
    live: gtk::Label,
    outputs: gtk::ComboBoxText,
    level: gtk::Scale,
    value: gtk::Label,
    hint: gtk::Label,
    actions: gtk::Box,
    save: gtk::Button,
    apply: gtk::Button,
    forget: gtk::Button,
    feedback: gtk::Label,
    confirmation: gtk::Box,
    cancel: gtk::Button,
    confirm: gtk::Button,
    updating: Cell<bool>,
    players: RefCell<Choices<Key>>,
    devices: RefCell<Choices<Option<Route>>>,
    draft: RefCell<Option<Profile>>,
    edited: Cell<bool>,
    pending_search: RefCell<Option<gtk::Widget>>,
}

impl Editor {
    fn connect(self: &Rc<Self>, page: &gtk::Box) {
        let service = &self.service;
        let view = self;
        service
            .observers
            .observe(page, clone!(@strong view => move || view.render()));
        page.connect_map(clone!(@weak service => move |_| service.visibility(true)));
        page.connect_unmap(clone!(@weak view => move |_| {
            view.pending_search.take();
            view.service.visibility(false);
        }));
        self.refresh
            .connect_clicked(clone!(@weak view => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    view.service.notice.set(None);
                    view.service.request(None);
                }
            }));
        self.automatic
            .connect_toggled(clone!(@weak view => move |check| {
                if !view.updating.get() && check.is_mapped() && check.is_sensitive() {
                    view.result(view.service.automatic(check.is_active()));
                }
            }));
        self.application.connect_changed(clone!(@weak view => move |combo| {
            if view.updating.get() || !combo.is_mapped() { return; }
            if let Some(i) = combo.active() {
                let key = view.players.borrow().items.get(i as usize).map(|pair| pair.0.clone());
                if let Some(key) = key {
                    let prefs = view.service.prefs.borrow().clone();
                    let data = view.snapshot();
                    let draft = prefs.find(&key).cloned().or_else(|| new_profile(&data, &key));
                    view.draft.replace(draft);
                    view.edited.set(false);
                    view.service.notice.set(None);
                    view.ask(false);
                    view.render();
                }
            }
        }));
        self.level
            .connect_value_changed(clone!(@weak view => move |level| {
                if !view.updating.get() && level.is_mapped() {
                    if let Some(profile) = view.draft.borrow_mut().as_mut() {
                        profile.level = level.value().round().clamp(0., 100.) as u8;
                    }
                    view.changed();
                }
            }));
        self.outputs.connect_changed(clone!(@weak view => move |combo| {
            if view.updating.get() || !combo.is_mapped() { return; }
            if let Some(index) = combo.active() {
                if let Some(profile) = view.draft.borrow_mut().as_mut() {
                    profile.output = view.devices.borrow().items.get(index as usize).and_then(|item| item.0.clone());
                }
                view.changed();
            }
        }));
        self.save
            .connect_clicked(clone!(@weak view => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                let Some(profile) = view.draft.borrow().clone() else { return; };
                view.edited.set(false);
                let result = view.service.save(profile);
                if result.is_err() { view.edited.set(true); }
                view.result(result);
                if button.is_mapped() && !button.is_sensitive() { view.application.grab_focus(); }
            }));
        self.apply
            .connect_clicked(clone!(@weak view => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                let Some(profile) = view.draft.borrow().clone() else { return; };
                if view.service.prefs.borrow().find(&profile.key) == Some(&profile) {
                    view.service.notice.set(Some(("Updating playback…", false)));
                    view.service.request(Some(profile.key));
                    view.render();
                }
            }));
        self.forget
            .connect_clicked(clone!(@weak view => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    view.ask(true);
                    view.cancel.grab_focus();
                    crate::devices::view::reveal(&view.confirmation);
                }
            }));
        self.cancel
            .connect_clicked(clone!(@weak view => move |button| {
                if button.is_mapped() {
                    view.ask(false);
                    view.forget.grab_focus();
                    crate::devices::view::reveal(&view.forget);
                }
            }));
        // The shell resolves Escape before GTK forwards keys to the
        // focused control. Presentation Mode uses this same cancel action.
        ui::picker::bind_cancel(&self.cancel);
        self.confirm.connect_clicked(clone!(@weak view => move |button| {
            if !button.is_mapped() { return; }
            let Some(profile) = view.draft.borrow().clone() else { return; };
            view.ask(false);
            view.edited.set(false);
            view.result(view.service.forget(&profile.key));
            if view.form.is_visible() { view.application.grab_focus(); } else { view.refresh.grab_focus(); }
        }));
        ui::preferences::on_search(
            page,
            clone!(@weak view => move |query| {
                let query = query.to_lowercase();
                let target = if ["volume", "volumen"].iter().any(|s| query.contains(s)) {
                    view.level.upcast_ref::<gtk::Widget>()
                } else if ["output","headphone","routing","salida","auricular"].iter().any(|s| query.contains(s)) {
                    view.outputs.upcast_ref()
                } else {
                    view.automatic.upcast_ref()
                };
                view.pending_search.take();
                if target.is_mapped() && target.is_sensitive() {
                    target.grab_focus();
                } else if view.refresh.is_mapped() && view.refresh.is_sensitive() {
                    // The first asynchronous reading may still be on its
                    // way. Only transfer focus if the user stays here.
                    view.refresh.grab_focus();
                    if view.service.data.borrow().is_none() {
                        view.pending_search.replace(Some(target.clone()));
                    }
                }
            }),
        );
    }

    fn ask(&self, confirm: bool) {
        self.actions.set_visible(!confirm);
        self.confirmation.set_visible(confirm);
        self.application.set_sensitive(!confirm);
        self.level.set_sensitive(!confirm);
        self.outputs.set_sensitive(!confirm);
    }

    fn changed(&self) {
        self.edited.set(true);
        self.service.notice.set(None);
        self.render();
    }

    fn result(&self, result: Result<()>) {
        if let Err(message) = result {
            self.service.notice.set(Some((message, true)));
        }
        self.render();
    }

    fn snapshot(&self) -> Snapshot {
        self.service
            .data
            .borrow()
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .cloned()
            .unwrap_or_default()
    }

    fn render(&self) {
        self.updating.set(true);
        let service = &self.service;
        let prefs = service.prefs.borrow().clone();
        self.automatic
            .set_active(prefs.automatic && service.invalid.get().is_none());
        self.automatic.set_sensitive(service.available());
        self.refresh.set_sensitive(service.available());
        let snapshot = self.snapshot();
        let mut players = players(&prefs, &snapshot);
        let (status, warning) = if let Some(reason) = service.invalid.get() {
            (reason, true)
        } else if !service.allowed {
            ("Use a regular Aster login to manage profiles. Preview and recovery sessions leave playback unchanged.", false)
        } else {
            match service.data.borrow().as_ref() {
                None => ("Checking playback…", false),
                Some(Err(reason)) => (*reason, true),
                Some(Ok(_)) if snapshot.skipped || snapshot.apps.iter().any(|a| !store::stable(&a.key)) =>
                    ("Some players lack a stable app identity. Use Sound → App Mixer for temporary changes.", false),
                Some(Ok(_)) if players.is_empty() => ("Play audio in an app to create its first profile.", false),
                _ => ("", false),
            }
        };
        message(&self.status, tr(status), warning);
        if let Some((notice, warning)) = service.notice.get() {
            message(&self.feedback, tr(notice), warning);
        } else {
            message(&self.feedback, "", false);
        }
        let mut draft = self.draft.borrow().clone();
        if let Some(old) = &draft {
            let disappeared = !players.iter().any(|p| p.0 == old.key);
            // Never switch a focused control to an unrelated player just
            // because the user paused or closed the selected app.
            if self.edited.get() || (disappeared && self.form.focus_child().is_some()) {
                if disappeared {
                    players.push((old.key.clone(), old.name.clone()));
                }
            } else {
                draft = prefs
                    .find(&old.key)
                    .cloned()
                    .or_else(|| new_profile(&snapshot, &old.key));
            }
        }
        if draft.is_none() {
            self.ask(false);
            draft = players.first().and_then(|(key, _)| {
                prefs
                    .find(key)
                    .cloned()
                    .or_else(|| new_profile(&snapshot, key))
            });
        }
        self.draft.replace(draft.clone());
        self.form
            .set_visible(service.available() && draft.is_some());
        if let Some(profile) = draft.filter(|_| service.available()) {
            self.players
                .borrow_mut()
                .render(&self.application, players, &profile.key);
            self.controls(&profile, &snapshot, &prefs);
        }
        self.updating.set(false);
        if service.data.borrow().is_some() {
            if let Some(target) = self.pending_search.take() {
                if self.refresh.is_focus() && target.is_mapped() && target.is_sensitive() {
                    target.grab_focus();
                }
            }
        }
    }

    fn controls(&self, draft: &Profile, data: &Snapshot, prefs: &Settings) {
        let saved = prefs.find(&draft.key);
        let current = data.apps.iter().find(|app| app.key == draft.key);
        let available = draft
            .output
            .as_ref()
            .is_none_or(|route| route.resolve(data).is_some());
        let independent = current.is_none_or(|app| store::independent(data, app));
        let can_apply = available && current.is_some() && independent;
        let live = match current {
            Some(app) => playing(data, app),
            None => tr("No active playback").to_owned(),
        };
        message(&self.live, &live, false);

        let mut devices = vec![(None, tr("Volume only · keep the current output").to_owned())];
        for output in &data.outputs {
            let Some(device) = Route::capture(output).filter(|d| d.resolve(data).is_some()) else {
                continue;
            };
            let duplicate = data
                .outputs
                .iter()
                .any(|o| o.id != output.id && o.label == output.label);
            let value = draft
                .output
                .as_ref()
                .filter(|old| device.same_device(old))
                .cloned()
                .unwrap_or(device);
            devices.push((Some(value), caption(&output.label, output.id, duplicate)));
        }
        if let Some(device) = draft.output.as_ref().filter(|_| !available) {
            devices.push((
                Some(device.clone()),
                format!("{} · {}", tr("Disconnected"), device.label),
            ));
        }
        self.devices
            .borrow_mut()
            .render(&self.outputs, devices, &draft.output);
        self.level.set_value(f64::from(draft.level));
        self.value.set_text(&format!("{}%", draft.level));
        let failed = self.service.failed.borrow().contains(&draft.key);
        let hint = if failed {
            "Could not confirm playback. Review the app and output before applying again."
        } else if !available {
            "Waiting for this output. Aster leaves other devices at their current volume."
        } else if !independent {
            "This output does not support independent app volume. Choose another output in Sound."
        } else if current.is_some_and(|app| {
            app.streams
                .iter()
                .flat_map(|s| &s.levels)
                .any(|v| *v != app.level())
        }) {
            "Levels differ. Applying a profile sets every channel to the selected volume."
        } else if !prefs.automatic {
            "Automatic restore is paused. Apply Now uses a saved profile once."
        } else if saved.is_some() && !can_apply {
            "This profile will apply when playback starts."
        } else {
            ""
        };
        message(&self.hint, tr(hint), failed);
        let save = tr(if can_apply && prefs.automatic {
            "Save & Apply"
        } else {
            "Save Profile"
        });
        if self.save.label().as_deref() != Some(save) {
            self.save.set_label(save);
        }
        self.save.set_sensitive(saved != Some(draft));
        self.apply.set_visible(saved.is_some());
        self.apply.set_sensitive(
            can_apply && saved == Some(draft) && self.service.manual.borrow().is_none(),
        );
        self.forget.set_visible(saved.is_some());
        for (widget, label) in [
            (
                self.level.upcast_ref::<gtk::Widget>(),
                tr("App volume, percent"),
            ),
            (self.outputs.upcast_ref(), tr("Preferred output")),
            (self.save.upcast_ref(), save),
            (self.apply.upcast_ref(), tr("Apply Now")),
            (self.forget.upcast_ref(), tr("Forget Profile")),
        ] {
            ui::accessible_name(widget, &format!("{label} · {}", draft.name));
        }
    }
}

fn playing(data: &Snapshot, app: &App) -> String {
    let output = match app.sink() {
        Some(id) => data
            .outputs
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.label.as_str())
            .unwrap_or_else(|| tr("Unavailable")),
        None => tr("Multiple outputs"),
    };
    let state = if app.muted() {
        tr("Muted")
    } else {
        tr("Playing")
    };
    format!("{state} · {}% · {output}", app.level())
}

fn new_profile(data: &Snapshot, key: &Key) -> Option<Profile> {
    let app = data
        .apps
        .iter()
        .find(|a| a.key == *key && store::stable(key))?;
    let output = data
        .outputs
        .iter()
        .find(|o| Some(o.id) == app.sink())
        .and_then(Route::capture)
        .filter(|device| device.resolve(data).is_some());
    Some(Profile {
        key: app.key.clone(),
        name: app.name.clone(),
        level: app.level().min(100) as u8,
        output,
    })
}

fn players(prefs: &Settings, data: &Snapshot) -> Vec<(Key, String)> {
    let mut apps: Vec<_> = data
        .apps
        .iter()
        .filter(|app| store::stable(&app.key))
        .map(|app| (app.key.clone(), app.name.clone()))
        .collect();
    for profile in &prefs.profiles {
        if !apps.iter().any(|(key, _)| key == &profile.key) {
            apps.push((profile.key.clone(), profile.name.clone()));
        }
    }
    let names = apps.clone();
    for (key, name) in &mut apps {
        if names
            .iter()
            .any(|(other, title)| other != key && title == name)
        {
            let id = match key {
                Key::App(id, program) if !program.is_empty() => format!("{id} · {program}"),
                Key::App(id, _) | Key::Program(id, _) => id.clone(),
                _ => continue,
            };
            *name = format!("{name} · {id}");
        }
        if prefs.find(key).is_some() {
            name.push_str(" · ");
            name.push_str(tr("Saved"));
        }
    }
    apps
}
