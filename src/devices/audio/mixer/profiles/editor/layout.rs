//! Persistent, flowing GTK controls for a single Audio Profiles page.
use super::{AudioProfiles, Choices, Editor};
use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn action(id: &str, label: &str, class: &str) -> gtk::Button {
    let button = ui::button(tr(label), class);
    button.set_widget_name(id);
    button.set_height_request(44);
    if let Some(text) = button.child().and_downcast::<gtk::Label>() {
        text.set_line_wrap(true);
        text.set_line_wrap_mode(pango::WrapMode::WordChar);
        text.set_justify(gtk::Justification::Center);
    }
    button
}

fn combo(id: &str, name: &str) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    combo.set_widget_name(id);
    combo.set_popup_fixed_width(false);
    combo.set_height_request(44);
    ui::accessible_name(&combo, tr(name));
    ui::preferences::scroll_page_first(&combo);
    for renderer in combo.cells() {
        if let Some(cell) = renderer.downcast_ref::<gtk::CellRendererText>() {
            cell.set_ellipsize(pango::EllipsizeMode::End);
            cell.set_max_width_chars(20);
            cell.set_width_chars(4);
        }
    }
    combo
}

fn buttons() -> gtk::Box {
    // Keep an active editor reachable with large text in narrow Settings.
    let row = ui::vbox(8);
    let direction = |width| {
        if crate::accessibility::reading_width(width) >= 455 {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        }
    };
    row.connect_size_allocate(move |row, rect| {
        if row.orientation() != direction(rect.width()) {
            glib::idle_add_local_once(clone!(@weak row => move || {
                if row.is_mapped() { row.set_orientation(direction(row.allocated_width())); }
            }));
        }
    });
    row
}

fn note(id: &str) -> gtk::Label {
    let label = ui::paragraph("", "device-status");
    label.set_widget_name(id);
    label.set_no_show_all(true);
    label.set_max_width_chars(80);
    if let Some(a) = label.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    label
}

impl AudioProfiles {
    pub(crate) fn panel(self: &Rc<Self>) -> gtk::Widget {
        let page = ui::vbox(12);
        page.set_widget_name("audio-profiles");
        page.style_context().add_class("devices");
        let automatic = gtk::CheckButton::new();
        automatic.style_context().add_class("pref-check");
        automatic.set_widget_name("audio-profiles-automatic");
        automatic.set_height_request(44);
        let title = tr("Restore saved profiles automatically");
        let hint =
            tr("Apply each app’s volume and output when playback starts or its device reconnects.");
        automatic.add(&ui::paragraph(title, "pref-title"));
        ui::accessible_name(&automatic, title);
        if let Some(a) = automatic.accessible() {
            a.set_description(hint);
        }
        let policy = ui::preferences::group("");
        policy.add(&automatic);
        policy.add(&ui::paragraph(hint, "pref-help"));
        page.add(&policy);

        let card = ui::preferences::group("");
        let heading = ui::hbox(8);
        heading.add(&ui::icon("aster-mixer", 22));
        heading.pack_start(
            &ui::paragraph(tr("App Playback"), "pref-title"),
            true,
            true,
            0,
        );
        let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh audio profiles"));
        refresh.set_widget_name("audio-profiles-refresh");
        refresh.set_size_request(44, 44);
        heading.add(&refresh);
        card.add(&heading);
        let status = note("audio-profiles-status");
        card.add(&status);
        let form = ui::vbox(8);
        let application = combo("audio-profiles-app", "Application");
        let live = note("audio-profiles-live");
        form.add(&application);
        form.add(&live);
        let output_title = ui::paragraph(tr("Preferred output"), "pref-caption");
        let outputs = combo("audio-profiles-output", "Preferred output");
        output_title.set_mnemonic_widget(Some(&outputs));
        form.add(&output_title);
        form.add(&outputs);

        let volume = ui::hbox(8);
        let volume_title = ui::paragraph(tr("App volume"), "pref-caption");
        let level = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0., 100., 1.);
        level.set_widget_name("audio-profiles-level");
        level.set_draw_value(false);
        level.set_round_digits(0);
        level.set_height_request(44);
        ui::preferences::scroll_page_first(&level);
        ui::accessible_name(&level, tr("App volume, percent"));
        volume_title.set_mnemonic_widget(Some(&level));
        let value = ui::label("", "pref-value");
        value.set_widget_name("audio-profiles-value");
        volume.pack_start(&volume_title, true, true, 0);
        volume.add(&value);
        form.add(&volume);
        form.add(&level);
        let hint = note("audio-profiles-hint");
        form.add(&hint);
        let actions = buttons();
        let save = action("audio-profiles-save", "Save Profile", "primary");
        let apply = action("audio-profiles-apply", "Apply Now", "secondary");
        let forget = action("audio-profiles-forget", "Forget…", "device-action");
        actions.add(&save);
        actions.add(&apply);
        actions.pack_end(&forget, false, false, 0);
        form.add(&actions);

        let confirmation = ui::vbox(8);
        confirmation.style_context().add_class("device-confirm");
        confirmation.add(&ui::paragraph(
            tr("Forget this profile? Current playback will stay as it is."),
            "pref-caption",
        ));
        let answer = buttons();
        let cancel = action("audio-profiles-cancel", "Cancel", "secondary");
        let confirm = action("audio-profiles-confirm", "Forget Profile", "danger");
        answer.pack_start(&cancel, true, true, 0);
        answer.pack_start(&confirm, true, true, 0);
        confirmation.add(&answer);
        form.add(&confirmation);
        card.add(&form);
        let feedback = note("audio-profiles-feedback");
        card.add(&feedback);
        page.add(&card);
        page.add(&ui::paragraph(tr("Profiles store app and device names on this computer. Mute, microphones and the default output stay unchanged."), "pref-help"));

        // Show children once. Only render() controls the dynamic sections.
        form.show_all();
        for group in [&form, &actions, &confirmation] {
            group.set_no_show_all(true);
        }
        form.hide();
        confirmation.hide();
        let editor = Rc::new(Editor {
            service: self.clone(),
            automatic,
            status,
            refresh,
            form,
            application,
            live,
            outputs,
            level,
            value,
            hint,
            actions,
            save,
            apply,
            forget,
            feedback,
            confirmation,
            cancel,
            confirm,
            updating: Cell::default(),
            players: RefCell::new(Choices { items: Vec::new() }),
            devices: RefCell::default(),
            draft: RefCell::default(),
            edited: Cell::default(),
            pending_search: RefCell::default(),
        });
        editor.connect(&page);
        page.upcast()
    }
}
