//! One keyboard-accessible form in both hosts. The palette embeds it in
//! the current Wayland layer. Lumen provides a modal window and Save action.
use super::{
    filters::{size, size_text, Category, Field, Filters, Period},
    location::Choice,
    Criteria, Location, Preferences,
};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub(crate) struct Form {
    pub body: gtk::Box,
    pub warning: gtk::Label,
    pub query: gtk::Entry,
    scope: gtk::ComboBoxText,
    choices: Rc<RefCell<Vec<Location>>>,
    category: gtk::ComboBoxText,
    modified: gtk::ComboBoxText,
    from: gtk::Entry,
    to: gtk::Entry,
    min: gtk::Entry,
    max: gtk::Entry,
    recursive: Option<gtk::CheckButton>,
}

fn field(
    grid: &gtk::Grid,
    row: i32,
    title: &str,
    id: &str,
    widget: &impl IsA<gtk::Widget>,
) -> gtk::Label {
    let label = ui::label(tr(title), "caption");
    label.set_mnemonic_widget(Some(widget));
    widget.set_widget_name(&format!("search-filter-{id}"));
    widget.set_hexpand(true);
    widget.set_height_request(36);
    ui::accessible_name(widget, tr(title));
    grid.attach(&label, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
    label
}

fn combo(grid: &gtk::Grid, row: i32, title: &str, id: &str) -> gtk::ComboBoxText {
    let c = gtk::ComboBoxText::new();
    for cell in c.cells() {
        if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
            text.set_ellipsize(pango::EllipsizeMode::Middle);
            text.set_max_width_chars(28);
        }
    }
    field(grid, row, title, id, &c);
    c
}

fn entry(text: &str, hint: &str, limit: i32) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_width_chars(9);
    entry.set_max_length(limit);
    entry.set_placeholder_text(Some(tr(hint)));
    entry.set_text(text);
    entry
}

fn locations(
    combo: &gtk::ComboBoxText,
    prefs: Option<Preferences>,
    scope: Option<&Location>,
) -> Rc<RefCell<Vec<Location>>> {
    combo.append_text(tr(if prefs.is_some() {
        "All indexed locations"
    } else {
        "Current folder"
    }));
    let choices = Rc::new(RefCell::new(Vec::new()));
    combo.connect_changed(|c| c.set_tooltip_text(c.active_text().as_deref()));
    if let Some(active) = scope {
        choices.borrow_mut().push(active.clone());
        combo.append_text(&active.title(None));
    }
    combo.set_active(Some(u32::from(scope.is_some())));
    // A slow volume must not block the editor, or reset a selection the
    // user has already made while waiting for the other choices.
    let weak = combo.downgrade();
    let rows = choices.clone();
    let selected = scope.cloned();
    glib::spawn_future_local(async move {
        let Ok((result, unavailable)) = gio::spawn_blocking(move || {
            Choice::load(
                prefs.unwrap_or_else(Preferences::browser),
                selected.as_ref(),
            )
        })
        .await
        else {
            return;
        };
        let Some(combo) = weak.upgrade() else {
            return;
        };
        // A replacement drive can have the same path and label. Mark the
        // original in place so a late reply never changes the active row.
        if unavailable {
            if let (Some(active), Some(model)) = (
                rows.borrow().first(),
                combo.model().and_downcast::<gtk::ListStore>(),
            ) {
                if let Some(iter) = model.iter_nth_child(None, 1) {
                    let label = format!("{} · {}", tr("Unavailable"), active.title(None));
                    model.set(&iter, &[(0, &label)]);
                    if combo.active() == Some(1) {
                        combo.set_tooltip_text(Some(&label));
                    }
                }
            }
        }
        for choice in result {
            let title = choice.location.title(choice.project_name.as_deref());
            if rows.borrow().first() == Some(&choice.location) {
                // Retain a stale selection if it no longer appears. The
                // worker will report it instead of broadening the search.
                continue;
            }
            rows.borrow_mut().push(choice.location);
            combo.append_text(&title);
        }
    });
    choices
}

impl Form {
    pub fn new(criteria: &Criteria, prefs: Option<Preferences>, can_descend: bool) -> Self {
        let body = ui::vbox(8);
        body.set_margin_start(5);
        body.set_margin_end(5);
        body.set_margin_top(4);
        body.set_margin_bottom(4);
        let grid = gtk::Grid::new();
        grid.set_column_spacing(14);
        grid.set_row_spacing(7);
        body.add(&grid);
        let query = entry(
            &criteria.text,
            if prefs.is_some() {
                "Name, extension or path"
            } else {
                "Filter by name"
            },
            if prefs.is_some() { 300 } else { 0 },
        );
        field(&grid, 0, "Name", "name", &query);
        let scope = combo(&grid, 1, "Search in", "location");
        let choices = locations(&scope, prefs, criteria.location.as_ref());
        let filters = &criteria.filters;
        let category = combo(&grid, 2, "File type", "type");
        for (_, title) in Category::ALL {
            category.append_text(tr(title));
        }
        category.set_active(Some(filters.category as u32));
        let modified = combo(&grid, 3, "Modified", "modified");
        for (_, title) in Period::ALL {
            modified.append_text(tr(title));
        }
        let from = entry(&filters.start, "YYYY-MM-DD", 32);
        let to = entry(&filters.end, "YYYY-MM-DD", 32);
        let start = field(&grid, 4, "From", "from", &from);
        let end = field(&grid, 5, "Through", "to", &to);
        for widget in [
            from.upcast_ref::<gtk::Widget>(),
            to.upcast_ref(),
            start.upcast_ref(),
            end.upcast_ref(),
        ] {
            widget.set_no_show_all(true);
        }
        modified.connect_changed(
            glib::clone!(@weak from,@weak to,@weak start,@weak end => move |combo|{
                let custom=combo.active()==Some(Period::Custom as u32);
                from.set_visible(custom); to.set_visible(custom);
                start.set_visible(custom); end.set_visible(custom);
            }),
        );
        modified.set_active(Some(filters.modified as u32));
        let min = entry(
            &filters.min.map(size_text).unwrap_or_default(),
            "No minimum · e.g. 10 MB",
            40,
        );
        let max = entry(
            &filters.max.map(size_text).unwrap_or_default(),
            "No maximum · e.g. 2 GiB",
            40,
        );
        field(&grid, 6, "Minimum size", "min", &min);
        field(&grid, 7, "Maximum size", "max", &max);
        let help = tr(
            "File types use extensions. For size, enter bytes or a unit such as 10 MB or 2 GiB.",
        );
        for control in [
            min.upcast_ref::<gtk::Widget>(),
            max.upcast_ref(),
            category.upcast_ref(),
        ] {
            control.set_tooltip_text(Some(help));
            if let Some(a) = control.accessible() {
                a.set_description(help);
            }
        }
        let recursive = if prefs.is_none() {
            let below = gtk::CheckButton::with_label(tr("Include subfolders on this drive"));
            below.set_widget_name("search-filter-recursive");
            below.set_height_request(36);
            below.set_sensitive(can_descend || criteria.location.is_some());
            below.set_active(criteria.recursive && below.is_sensitive());
            scope.connect_changed(glib::clone!(@weak below=>move |c|{
                let new_location=c.active().is_some_and(|i|i!=0);
                below.set_sensitive(can_descend || new_location);
                if new_location || !can_descend {below.set_active(new_location);}
            }));
            body.add(&below);
            Some(below)
        } else {
            None
        };
        let warning = ui::paragraph("", "warning");
        warning.set_no_show_all(true);
        warning.set_widget_name("search-filter-warning");
        if let Some(a) = warning.accessible() {
            a.set_role(gtk::atk::Role::Alert);
        }
        for control in [&query, &from, &to, &min, &max] {
            control.connect_changed(glib::clone!(@weak warning=>move |_|warning.hide()));
        }
        for control in [&scope, &category, &modified] {
            control.connect_changed(glib::clone!(@weak warning=>move |_|warning.hide()));
        }
        Self {
            body,
            warning,
            query,
            scope,
            choices,
            category,
            modified,
            from,
            to,
            min,
            max,
            recursive,
        }
    }

    fn invalid(&self, why: &str, control: &impl IsA<gtk::Widget>) {
        self.warn(why);
        let field: &gtk::Widget = control.as_ref();
        field.grab_focus();
        // A validation alert can shorten the viewport after GTK already
        // scrolled to the field. Recheck once after the new allocation.
        let weak = field.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(45), move || {
            let Some(field) = weak.upgrade().filter(|f| f.is_mapped() && f.is_focus()) else {
                return;
            };
            let Some(scroll) = field
                .ancestor(gtk::ScrolledWindow::static_type())
                .and_downcast::<gtk::ScrolledWindow>()
            else {
                return;
            };
            if let Some((_, top)) = field.translate_coordinates(&scroll, 0, 0) {
                let adjustment = scroll.vadjustment();
                let top = adjustment.value() + f64::from(top);
                adjustment.clamp_page(top - 4., top + f64::from(field.allocated_height()) + 4.);
            }
        });
    }

    pub fn submit_on_enter(&self, apply: &gtk::Button) {
        for entry in [&self.query, &self.from, &self.to, &self.min, &self.max] {
            entry.connect_activate(glib::clone!(@weak apply=>move |_|{
                if apply.is_mapped() && apply.is_sensitive(){apply.clicked();}
            }));
        }
    }

    pub fn reset(&self) {
        self.warning.hide();
        self.category.set_active(Some(0));
        self.modified.set_active(Some(0));
        self.scope.set_active(Some(0));
        if let Some(c) = &self.recursive {
            c.set_active(false);
        }
        for entry in [&self.from, &self.to, &self.min, &self.max] {
            entry.set_text("");
        }
        self.query.grab_focus();
    }

    pub fn warn(&self, why: &str) {
        self.warning.set_text(tr(why));
        self.warning.show();
    }

    pub fn location_error(&self, why: &str) {
        self.invalid(why, &self.scope);
    }

    pub fn read(&self) -> Option<Criteria> {
        self.warning.hide();
        let modified = Period::ALL[self.modified.active()? as usize].0;
        let date = |entry: &gtk::Entry| {
            if modified == Period::Custom {
                entry.text().trim().to_owned()
            } else {
                String::new()
            }
        };
        let bound = |entry: &gtk::Entry| {
            size(&entry.text())
                .map_err(|why| self.invalid(why, entry))
                .ok()
        };
        let filters = Filters {
            category: Category::ALL[self.category.active()? as usize].0,
            modified,
            start: date(&self.from),
            end: date(&self.to),
            min: bound(&self.min)?,
            max: bound(&self.max)?,
        };
        if let Err((field, why)) = filters.validate() {
            match field {
                Field::Type => self.invalid(why, &self.category),
                Field::Minimum => self.invalid(why, &self.min),
                Field::Start => self.invalid(why, &self.from),
                Field::End => self.invalid(why, &self.to),
                Field::Modified => self.invalid(why, &self.modified),
            }
            return None;
        }
        let location = match self.scope.active()? {
            0 => None,
            n => Some(self.choices.borrow().get(n as usize - 1)?.clone()),
        };
        Some(Criteria {
            text: self.query.text().to_string(),
            location,
            filters,
            recursive: self
                .recursive
                .as_ref()
                .is_some_and(|c| c.is_active() && c.is_sensitive()),
        })
    }
}
