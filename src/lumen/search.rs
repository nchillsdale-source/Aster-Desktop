//! Saved searches are explicit snapshots of criteria, never search history
//! or result lists. Both entry points return through ordinary tab navigation.
mod library;
mod store;

use super::*;
use crate::file_search::{filters::Filters, Criteria, Form, SavedRoot, UNAVAILABLE};
use gtk::ResponseType as Response;
use store::{Change, Saved};

impl Browser {
    pub(super) fn search_state(&self) {
        let tabs = self.tabs.borrow();
        let place = &tabs[self.active.get()].place;
        let button = &self.view.filters;
        let active = place.filters.active() || place.scope.is_some();
        let mut parts = vec![tr("Advanced File Search · Ctrl+G").to_owned()];
        parts.extend(place.filters.summary());
        if let Some((_, scope)) = &place.scope {
            parts.push(scope.title(None));
        }
        let description = parts.join(" · ");
        button.set_tooltip_text(Some(&description));
        ui::accessible_name(button, &description);
        button.set_label(&place.filters.label(place.scope.is_some()));
        view::state(button, active);
    }

    pub(super) fn advanced_search(self: &Rc<Self>) {
        self.search_dialog(false);
    }

    pub(super) fn saved_searches(self: &Rc<Self>) {
        self.search_dialog(true);
    }

    fn search_dialog(self: &Rc<Self>, saved: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.closed.get() || self.search_dialog.replace(true) {
            return;
        }
        let owner = Rc::downgrade(self);
        let epoch = self.navigation.get();
        let mut current = self.tabs.borrow()[self.active.get()].place.clone();
        // SearchEntry emits search-changed after a delay. Capture any text
        // typed immediately before Ctrl+G, including an empty replacement.
        current.query = self.view.search.text().to_string();
        current.recursive = self.view.below.is_active() && !self.trash();
        let recursive = !self.trash();
        glib::spawn_future_local(async move {
            let valid = || {
                owner.upgrade().filter(|browser| {
                    !browser.closed.get()
                        && browser.navigation.get() == epoch
                        && browser.is_current()
                })
            };
            let action = if valid().is_none() {
                library::Action::Cancel
            } else if saved {
                library::show(&window, true).await
            } else {
                library::Action::New
            };
            let selected = match action {
                library::Action::New if valid().is_some() => {
                    edit(&window, current, recursive).await
                }
                library::Action::Open(place) => Some(*place),
                _ => None,
            };
            if let Some(browser) = owner.upgrade() {
                browser.search_dialog.set(false);
            }
            if let (Some(browser), Some(place)) = (valid(), selected) {
                browser.go(place);
            }
        });
    }
}

fn heading(
    parent: &gtk::Window,
    id: &str,
    title: &str,
    size: (i32, i32),
    buttons: &[(&str, Response)],
) -> gtk::Dialog {
    let dialog = view::dialog(parent, tr(title), "edit-find-symbolic", size, buttons);
    dialog.set_widget_name(id);
    let area = dialog.content_area();
    area.set_spacing(8);
    area.set_border_width(4);
    if let Some(button) = dialog.widget_for_response(Response::Accept) {
        button.style_context().add_class("primary");
    }
    dialog
}

// Disabling a modal toplevel drops its GTK grab, preventing a nested
// dialog from closing. Pause only its controls while the worker runs.
fn busy(dialog: &gtk::Dialog, pending: bool) {
    if let Some(body) = dialog.child() {
        body.set_sensitive(!pending);
    }
}

fn alert() -> gtk::Label {
    let label = ui::paragraph("", "warning");
    label.set_widget_name("search-saved-warning");
    if let Some(a) = label.accessible() {
        a.set_role(gtk::atk::Role::Alert);
    }
    label
}

// A newly selected drive or project must still be the volume listed in the
// form. Reapplying a saved search must also retain its directory identity.
fn prepare(current: &Place, criteria: Criteria, saving: bool) -> Result<Place, &'static str> {
    let scope = if let Some((anchor, location)) = current
        .scope
        .as_ref()
        .filter(|(_, live)| Some(live) == criteria.location.as_ref())
    {
        anchor
            .check(&current.folder, location)
            .map_err(|_| UNAVAILABLE)?;
        current.scope.clone()
    } else if criteria.location.is_some() || saving {
        Some(SavedRoot::new(&current.folder, criteria.location.as_ref()).ok_or(UNAVAILABLE)?)
    } else {
        None
    };
    let folder = scope
        .as_ref()
        .map_or_else(|| current.folder.clone(), |(anchor, _)| anchor.path.clone());
    Ok(Place {
        folder,
        scope,
        query: criteria.text,
        recursive: criteria.recursive,
        filters: criteria.filters,
        ..Place::default()
    })
}

async fn edit(parent: &gtk::Window, current: Place, can_descend: bool) -> Option<Place> {
    let criteria = Criteria {
        text: current.query.clone(),
        recursive: current.recursive,
        filters: current.filters.clone(),
        location: current.scope.as_ref().map(|(_, scope)| scope.clone()),
    };
    let form = Rc::new(Form::new(&criteria, None, can_descend));
    let dialog = heading(
        parent,
        "lumen-search-editor",
        "Advanced File Search",
        (530, 485),
        &[
            (tr("Cancel"), Response::Cancel),
            (tr("Save Search…"), Response::Apply),
            (tr("Search"), Response::Accept),
        ],
    );
    let area = dialog.content_area();
    let buttons = ui::hbox(8);
    let saved = ui::button(tr("Saved Searches"), "secondary");
    saved.set_widget_name("search-filter-saved");
    saved.connect_clicked(glib::clone!(@weak dialog=>move |_|dialog.response(Response::Other(1))));
    let reset = ui::button(tr("Reset Filters"), "secondary");
    reset.set_widget_name("search-filter-reset");
    reset.connect_clicked(glib::clone!(@strong form=>move |_|form.reset()));
    buttons.add(&saved);
    buttons.pack_end(&reset, false, false, 0);
    area.add(&buttons);
    area.pack_start(&ui::scroll(&form.body), true, true, 0);
    area.add(&form.warning);
    if let Some(search) = dialog
        .widget_for_response(Response::Accept)
        .and_downcast::<gtk::Button>()
    {
        search.set_widget_name("search-filter-apply");
        form.submit_on_enter(&search);
    }
    if let Some(save) = dialog.widget_for_response(Response::Apply) {
        save.set_widget_name("search-filter-save");
    }
    form.query.grab_focus();
    form.query.select_region(0, -1);
    let selected = loop {
        let response = view::dialog_response(&dialog).await;
        if response == Response::Other(1) {
            if let library::Action::Open(place) = library::show(dialog.upcast_ref(), false).await {
                break Some(*place);
            }
            if !dialog.is_mapped() {
                break None;
            }
            saved.grab_focus();
            continue;
        }
        if !matches!(response, Response::Apply | Response::Accept) {
            break None;
        }
        let Some(criteria) = form.read() else {
            continue;
        };
        let saving = response == Response::Apply;
        if saving && !criteria.active() {
            form.warn("Enter a name or choose a filter before saving.");
            form.query.grab_focus();
            continue;
        }
        busy(&dialog, true);
        let original = current.clone();
        let prepared = gio::spawn_blocking(move || prepare(&original, criteria, saving))
            .await
            .unwrap_or(Err(UNAVAILABLE));
        if !dialog.is_mapped() {
            break None;
        }
        busy(&dialog, false);
        let place = match prepared {
            Ok(place) => place,
            Err(why) => {
                form.location_error(why);
                continue;
            }
        };
        if saving {
            let (root, _) = place.scope.as_ref()?;
            let record = Saved {
                name: String::new(),
                root: root.clone(),
                query: place.query.clone(),
                filters: place.filters.clone(),
                recursive: place.recursive,
            };
            if library::name(dialog.upcast_ref(), record).await.is_none() {
                if !dialog.is_mapped() {
                    break None;
                }
                if let Some(save) = dialog.widget_for_response(Response::Apply) {
                    save.grab_focus();
                }
                continue;
            }
        }
        break Some(place);
    };
    if dialog.is_mapped() {
        dialog.close();
    }
    selected
}
