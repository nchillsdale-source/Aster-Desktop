//! Selecting a preset is a read-only comparison. Only Try Profile asks
//! the same independent worker used by the regular Displays editor.
mod editor;
use super::*;
use crate::{
    displays::{color, diagram, find_field, guard::Trial, rotation, Draft, Page, Request},
    locale::tr,
    ui,
};
use glib::clone;
use gtk::prelude::*;
use std::{path::PathBuf, rc::Rc};

fn path() -> PathBuf {
    config::directory().join("display-profiles.json")
}

fn heading(text: &str) -> gtk::Label {
    let title = ui::paragraph(tr(text), "display-section");
    if let Some(info) = title.accessible() {
        info.set_role(gtk::atk::Role::Heading);
    }
    title
}

fn note(text: &str, style: &str) -> gtk::Label {
    let label = ui::paragraph(text, style);
    label.set_max_width_chars(82);
    label
}

fn message(id: &str, text: &str) -> gtk::Label {
    let label = note(tr(text), "pref-help");
    label.set_widget_name(id);
    if let Some(info) = label.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    label.connect_label_notify(|label| ui::accessible_name(label, &label.text()));
    label
}

fn button(id: &str, label: &str, class: &str) -> gtk::Button {
    let button = ui::button(tr(label), class);
    button.set_widget_name(id);
    button.set_height_request(44);
    ui::accessible_name(&button, tr(label));
    button
}

fn row() -> gtk::Box {
    let row = ui::vbox(8);
    reflow(&row, 435);
    row
}

/// Start stacked so even unusually large system fonts fit a narrow view.
/// Use GTK's actual minimum widths as well as Aster's reading size.
fn reflow(row: &gtk::Box, minimum: i32) {
    row.set_orientation(gtk::Orientation::Vertical);
    let orientation = move |row: &gtk::Box, width: i32| {
        let children = row.children();
        let required = children.iter().map(|c| c.preferred_width().0).sum::<i32>()
            + row.spacing() * (children.len() as i32 - 1).max(0);
        if width < required || crate::accessibility::reading_width(width) < minimum {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        }
    };
    row.connect_size_allocate(move |row, allocation| {
        if row.orientation() != orientation(row, allocation.width()) {
            glib::idle_add_local_once(clone!(@weak row => move || {
                if row.is_mapped() {
                    row.set_orientation(orientation(&row, row.allocated_width()));
                }
            }));
        }
    });
}

impl Setup {
    fn summary(&self, full: bool) -> String {
        self.0
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut parts = vec![format!("{}  ·  {}", i + 1, s.connector)];
                if full && !s.model.is_empty() {
                    parts.push(s.model.clone());
                }
                if let Some(v) = s.active {
                    parts.push(v.mode.resolution());
                    parts.push(if v.mode.mhz == 0 {
                        tr("Automatic").into()
                    } else {
                        v.mode.rate()
                    });
                    parts.push(format!("{}%", f64::from(v.scale) / 10.));
                    if let Some(p) = v.picture {
                        parts.push(if p.hdr {
                            format!("HDR10 {} nits", p.peak)
                        } else {
                            format!("SDR · {}", color::profile_label(p))
                        });
                        parts.push(format!("{} {}%", tr("Brightness"), p.brightness));
                        if full && p.hdr {
                            parts.push(format!("{} {} nits", tr("SDR white"), p.paper_white));
                        }
                    }
                    if full {
                        parts.push(format!("{} {}, {}", tr("Position"), v.x, v.y));
                        parts.push(rotation(v.transform).to_owned());
                        if let Some(sync) = v.sync {
                            parts.push(format!("VRR {}", sync.label()));
                        }
                    }
                } else {
                    parts.push(tr("Disabled").into());
                }
                parts.join("   ·   ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn picture(&self, summary: &str) -> gtk::DrawingArea {
        let choices = self
            .0
            .iter()
            .map(|s| s.active.unwrap_or_default())
            .collect::<Vec<_>>();
        let labels = self.0.iter().map(|s| s.connector.clone()).collect();
        diagram::saved(&choices, labels, summary)
    }
}

impl Page {
    pub(in crate::displays) fn profile_scroller(scroll: &gtk::ScrolledWindow, label: &str) {
        // Long summaries and confirmation reviews contain plain text.
        // Provide one Page Up / Page Down target in each view.
        scroll.set_can_focus(true);
        scroll.style_context().add_class("display-profile-scroll");
        ui::accessible_name(scroll, tr(label));
    }

    pub(in crate::displays) fn profiles_header(actions: &gtk::Box) -> gtk::Box {
        let title = ui::hbox(10);
        title.add(&ui::icon("aster-display-profiles", 22));
        title.pack_start(&heading("Current setup"), true, true, 0);
        let header = row();
        header.pack_start(&title, true, true, 0);
        if !actions.children().is_empty() {
            reflow(actions, 0);
            header.add(actions);
        }
        header
    }

    pub(in crate::displays) fn focus_profiles(&self) {
        let Some(root) = self.root.upgrade().filter(|r| r.is_mapped()) else {
            return;
        };
        for id in [
            "display-profiles-list",
            "display-profiles-save",
            "display-edit-layout",
            "display-refresh",
        ] {
            if let Some(field) = find_field(root.upcast_ref(), id) {
                field.grab_focus();
                return;
            }
        }
    }

    pub(in crate::displays) fn show_profiles(
        self: &Rc<Self>,
        root: &gtk::Box,
        d: &Draft,
        notice: &str,
    ) {
        let Some(footer) = self.footer.upgrade() else {
            return;
        };
        let status = message("display-profiles-status", notice);
        footer.add(&status);
        status.show();
        footer.set_visible(!notice.is_empty());
        let current = Setup::capture(&d.layout);
        match &current {
            Ok(now) => {
                let summary = note(&now.summary(false), "pref-help");
                summary.set_widget_name("display-current-setup");
                root.add(&summary);
            }
            Err(reason) => root.add(&note(tr(reason), "warning")),
        }

        match Library::read(&path()) {
            Err(error) => root.add(&note(tr(error), "warning")),
            Ok(data) => {
                let library = Rc::new(data);
                // A deleted or renamed target must not inherit an editor
                // merely because its former index still exists.
                let stale_name = self
                    .profile_input
                    .borrow()
                    .as_ref()
                    .and_then(|input| input.original.as_ref())
                    .is_some_and(|name| !library.profiles.iter().any(|p| p.name == *name));
                if stale_name {
                    self.profile_input.take();
                }
                if let Some(input) = self.profile_input.borrow().as_ref() {
                    let hint = if input.original.is_some() {
                        "Select the same profile and choose Rename to continue editing its name."
                    } else {
                        "Choose Save As to resume entering a name. Review the current setup again."
                    };
                    let note = note(tr(hint), "pref-help");
                    note.set_widget_name("display-profile-resume");
                    root.add(&note);
                }
                let empty = library.profiles.is_empty();
                let save_row = row();
                let save = button(
                    "display-profiles-save",
                    "Save As…",
                    if empty { "primary" } else { "secondary" },
                );
                ui::accessible_name(&save, tr("Save current setup as a display profile"));
                save.set_sensitive(current.is_ok() && library.profiles.len() < MAX_PROFILES);
                save.connect_clicked(clone!(@weak self as page, @strong library => move |b| {
                    if b.is_mapped() && b.is_sensitive() { page.edit_profile(b, &library, Edit::Save); }
                }));
                save_row.add(&save);
                let hint = if library.profiles.len() >= MAX_PROFILES {
                    FULL
                } else if empty {
                    "Name this setup for Gaming, Productivity or Movie Night. You can change the displays and save another setup later."
                } else {
                    "Save the current layout and picture settings under a new name."
                };
                save_row.pack_start(&note(tr(hint), "pref-help"), true, true, 0);
                root.add(&save_row);
                if empty {
                    if let Ok(now) = &current {
                        root.add(&now.picture(&now.summary(true)));
                    }
                    root.add(&note(tr("After editing your displays, choose Keep Changes before saving a profile."), "pref-help"));
                } else {
                    self.saved_setups(root, &library, d, current.is_ok());
                }
            }
        }
        root.show_all();
        // Wait for the selector to have a real allocation. A search or a
        // page switch during compositor discovery must keep its own focus.
        glib::idle_add_local_once(clone!(@weak self as page, @weak root => move || {
            let searching = root.toplevel()
                .and_then(|top| top.downcast::<gtk::Window>().ok())
                .and_then(|window| window.focused_widget())
                .is_some_and(|field| field.widget_name() == "settings-search");
            if root.is_mapped() && !searching {
                page.focus_profiles();
            }
        }));
    }

    fn saved_setups(
        self: &Rc<Self>,
        root: &gtk::Box,
        library: &Rc<Library>,
        d: &Draft,
        can_save: bool,
    ) {
        let card = ui::preferences::group("");
        card.set_widget_name("display-profiles-saved");
        let caption = heading("Saved profiles");
        card.add(&caption);
        let picker = row();
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name("display-profiles-list");
        combo.set_height_request(44);
        caption.set_mnemonic_widget(Some(&combo));
        ui::accessible_name(&combo, tr("Saved display profile"));
        ui::preferences::scroll_page_first(&combo);
        for cell in combo.cells() {
            if let Ok(text) = cell.downcast::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(26);
            }
        }
        for profile in &library.profiles {
            combo.append_text(&profile.name);
        }
        let selected = library
            .profiles
            .iter()
            .position(|p| self.profile_name.borrow().as_ref() == Some(&p.name))
            .or_else(|| {
                library
                    .profiles
                    .iter()
                    .position(|p| p.setup.matches(&d.layout))
            })
            .unwrap_or(0);
        combo.set_active(Some(selected as u32));
        picker.pack_start(&combo, true, true, 0);
        let apply = button("display-profiles-try", "Try Profile", "primary");
        let hint =
            tr("Confirm within 15 seconds to keep the changes. Esc restores the previous setup.");
        if let Some(info) = apply.accessible() {
            info.set_description(hint);
        }
        picker.add(&apply);
        card.add(&note(hint, "pref-help"));
        card.add(&picker);
        let details = ui::vbox(8);
        let tools = row();
        let rename = button("display-profiles-rename", "Rename…", "secondary");
        let update = button("display-profiles-update", "Update…", "secondary");
        let delete = button("display-profiles-delete", "Delete…", "secondary");
        delete.style_context().add_class("danger");
        for (button, edit) in [
            (&rename, Edit::Rename as fn(usize) -> Edit),
            (&update, Edit::Replace),
            (&delete, Edit::Delete),
        ] {
            button.connect_clicked(
                clone!(@weak self as page, @strong library, @weak combo => move |b| {
                    if !b.is_mapped() || !b.is_sensitive() { return }
                    if let Some(i) = combo.active() {
                        page.edit_profile(b, &library, edit(i as usize));
                    }
                }),
            );
            tools.pack_start(button, true, true, 0);
        }
        card.add(&details);
        card.add(&tools);
        root.add(&card);
        apply.connect_clicked(clone!(@weak self as page, @strong library, @weak combo => move |b| {
            if !b.is_mapped() || !b.is_sensitive() { return }
            let Some(profile) = combo.active().and_then(|i| library.profiles.get(i as usize)) else { return };
            if let Err(error) = page.try_profile(&library, &profile.setup) {
                page.draw(error);
            }
        }));
        let show = clone!(@weak self as page, @strong library, @weak details, @weak apply, @weak update => move |c: &gtk::ComboBoxText| {
            let Some(profile) = c.active().and_then(|i| library.profiles.get(i as usize)) else { return };
            page.profile_name.replace(Some(profile.name.clone()));
            c.set_tooltip_text(Some(&profile.name));
            for child in details.children() { details.remove(&child); }
            // Character count does not predict the space available to
            // the selector. Repeat the full, wrapping name with its settings.
            let name = note(&profile.name, "pref-title");
            name.set_widget_name("display-profile-selected-name");
            details.add(&name);
            let draft = page.draft.borrow();
            let Some(d) = draft.as_ref() else { return };
            let result = profile.setup.resolve(&d.layout);
            let same = profile.setup.matches(&d.layout);
            apply.set_sensitive(!same && result.is_ok());
            update.set_sensitive(!same && can_save);
            let status = message("display-profile-comparison", "");
            let display = match result {
                Ok(_) if same => tr("This profile matches your current setup.").to_owned(),
                Ok(choices) => {
                    let mut preview = Draft::new(d.layout.clone(), 0);
                    preview.choices = choices;
                    details.add(&heading("What will change"));
                    preview.changes().join("\n")
                }
                Err(reason) => {
                    status.style_context().remove_class("pref-help");
                    status.style_context().add_class("warning");
                    tr(reason).to_owned()
                }
            };
            status.set_text(&display);
            if let Some(info) = c.accessible() {
                info.set_description(&format!("{} · {display}", profile.name));
            }
            details.add(&status);
            let summary = profile.setup.summary(true);
            if profile.setup.0.len() > 1 {
                details.add(&profile.setup.picture(&summary));
            }
            let saved = note(&summary,"pref-value");
            saved.set_widget_name("display-profile-summary");
            details.add(&saved);
            details.show_all();
        });
        show(&combo);
        combo.connect_changed(clone!(@weak self as page => move |combo| {
            if let Some(footer) = page.footer.upgrade() {
                footer.hide();
            }
            show(combo);
        }));
    }

    fn try_profile(self: &Rc<Self>, library: &Library, setup: &Setup) -> Check {
        library.unchanged(&path())?;
        let serial = {
            let mut draft = self.draft.borrow_mut();
            let d = draft.as_mut().ok_or(CHANGED)?;
            d.choices = setup.resolve(&d.layout)?;
            d.layout.serial
        };
        self.request(Request::Preview(serial, Trial::Saved(setup.clone())));
        Ok(())
    }
}
