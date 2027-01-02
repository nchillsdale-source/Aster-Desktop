//! Hiding a tray icon is a presentation choice. Keep the item registered,
//! continue tracking its state, and let Settings bring it back even after
//! the application has gone away. Only stable SNI identifiers are saved.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

use crate::locale::tr;

const FILE: &str = "hidden-indicators";
// Bound saved choices independently of the 32 live registrations.
const MAX_SAVED: usize = 128;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Key {
    Id(String),
    Registration(String),
}

impl Key {
    fn of(item: &Item, info: &Info) -> Self {
        info.id
            .as_ref()
            .map_or_else(|| Self::Registration(item.id()), |id| Self::Id(id.clone()))
    }
}

#[derive(Default)]
pub(super) struct Visibility {
    disabled: Cell<bool>,
    presenting: Cell<bool>,
    hidden: RefCell<BTreeSet<String>>,
    pub(super) editors: ui::preferences::Observers,
}

impl Visibility {
    pub(super) fn load(&self) {
        let saved = crate::config::load::<Vec<String>>(FILE);
        self.hidden.replace(
            saved
                .into_iter()
                .filter(|id| data::valid_id(id))
                .take(MAX_SAVED)
                .collect(),
        );
    }

    pub(super) fn enabled(&self) -> bool {
        !self.disabled.get() && !self.presenting.get()
    }

    pub(super) fn shown(&self, item: &Item) -> bool {
        let info = item.info.borrow();
        match info.as_ref().and_then(|info| info.id.as_ref()) {
            Some(id) => !self.hidden.borrow().contains(id),
            None => !item.hide_for_session.get(),
        }
    }

    fn change(&self, strip: &Strip, key: &Key, show: bool) -> Result<(), &'static str> {
        let Key::Id(id) = key else {
            for item in strip.imp().items.borrow().iter() {
                if item
                    .info
                    .borrow()
                    .as_ref()
                    .is_some_and(|info| Key::of(item, info) == *key)
                {
                    item.hide_for_session.set(!show);
                    break;
                }
            }
            return Ok(());
        };
        let mut next = self.hidden.borrow().clone();
        let changed = if show {
            next.remove(id)
        } else {
            next.insert(id.clone())
        };
        if !changed {
            return Ok(());
        }
        if next.len() > MAX_SAVED {
            return Err("Show another hidden icon before hiding more.");
        }
        crate::config::save(FILE, &next)
            .map_err(|_| "Couldn’t save the tray icon choice. Try again.")?;
        self.hidden.replace(next);
        Ok(())
    }

    fn choices(&self, strip: &Strip) -> BTreeMap<Key, (String, bool)> {
        let mut apps = BTreeMap::new();
        // A status notifier title can itself be a document or chat name.
        // Keep it out of open tray editors as well as the actual panel.
        if self.presenting.get() {
            return apps;
        }
        for item in strip.imp().items.borrow().iter() {
            if let Some(info) = item.info.borrow().as_ref() {
                let title = if info.id.is_some() {
                    info.title.clone()
                } else {
                    tr("{title} (this session)").replace("{title}", &info.title)
                };
                apps.insert(Key::of(item, info), (title, self.shown(item)));
            }
        }
        for id in self.hidden.borrow().iter() {
            apps.entry(Key::Id(id.clone()))
                .or_insert_with(|| (tr("{id} (closed)").replace("{id}", id), false));
        }
        apps
    }
}

pub(crate) fn set_enabled(widget: &gtk::Widget, enabled: bool, presenting: bool) {
    if let Some(strip) = widget.downcast_ref::<Strip>() {
        let prefs = &strip.imp().preferences;
        let preference_changed = prefs.disabled.replace(!enabled) == enabled;
        let mode_changed = prefs.presenting.replace(presenting) != presenting;
        if mode_changed || preference_changed {
            if presenting {
                // Skip the closing animation of an open app menu.
                let menu = strip.imp().popup.borrow().clone();
                if let Some(menu) = menu {
                    menu.window.hide();
                }
            }
            strip.render();
        }
    }
}

pub(crate) fn preferences(widget: &gtk::Widget) -> gtk::Widget {
    let root = ui::vbox(5);
    let Some(strip) = widget.downcast_ref::<Strip>() else {
        return root.upcast();
    };
    root.set_widget_name("tray-app-choices");
    let list = ui::vbox(3);
    let hint = ui::paragraph("", "pref-help");
    let error = ui::paragraph("", "warning");
    error.set_no_show_all(true);
    root.add(&hint);
    root.add(&list);
    root.add(&error);
    let controls = RefCell::new(BTreeMap::<Key, gtk::CheckButton>::new());
    let updating = Rc::new(Cell::new(false));
    let update = glib::clone!(@weak strip, @weak list, @weak hint, @weak error => move || {
        let prefs = &strip.imp().preferences;
        let apps = prefs.choices(&strip);
        let help = tr(if prefs.presenting.get() {
            "Hidden during presentation"
        } else if apps.is_empty() {
            "Individual icons appear here when apps add them to the tray."
        } else if !prefs.enabled() {
            "Turn on application icons to show your selection in the tray."
        } else {
            "Choose which app icons to show. Hiding an icon leaves the app running."
        });
        if hint.text() != help {
            hint.set_text(help);
        }
        list.set_sensitive(prefs.enabled());
        // Keep focus on existing checkboxes during live status updates.
        updating.set(true);
        let mut rows = controls.borrow_mut();
        rows.retain(|id, _| apps.contains_key(id));
        let mut widgets = Vec::with_capacity(apps.len());
        for (id, (label, shown)) in apps {
            let button = rows.entry(id.clone()).or_insert_with(|| {
                let toggle = gtk::CheckButton::new();
                toggle.style_context().add_class("pref-check");
                toggle.set_halign(gtk::Align::Start);
                toggle.add(&ui::short("", "indicator-choice", 34));
                toggle.connect_toggled(glib::clone!(
                    @weak strip, @weak error, @strong updating => move |b| {
                        if updating.get() || !b.is_mapped() || !b.is_sensitive() { return; }
                        if let Err(message) = strip.imp().preferences.change(&strip, &id, b.is_active()) {
                            updating.set(true);
                            b.set_active(!b.is_active());
                            updating.set(false);
                            error.set_text(tr(message));
                            error.show();
                            return;
                        }
                        error.hide();
                        strip.render();
                    }
                ));
                toggle
            });
            if let Some(text) = button.child().and_downcast::<gtk::Label>() {
                if text.text() != label {
                    text.set_text(&label);
                    ui::accessible_name(button, &label);
                    button.set_tooltip_text(Some(&label));
                }
            }
            button.set_active(shown);
            widgets.push(button.clone().upcast());
        }
        sync_buttons(&list, &widgets, 0);
        updating.set(false);
    });
    strip.imp().preferences.editors.observe(&root, update);
    root.upcast()
}
