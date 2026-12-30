//! Each layout keeps its own font family. The shared chooser mirrors
//! switches between Taskbar and Dock without editing either profile.
use super::{family_name, pref, tr, ui, Form, Panel, Settings};
use gtk::prelude::*;
use std::rc::Rc;

impl Panel {
    pub(super) fn family_picker(self: &Rc<Self>, form: &mut Form, prefs: &Settings) -> gtk::Box {
        let row = ui::hbox(8);
        let label = ui::label(tr("Font Family"), "pref-caption");
        label.set_width_request(100);
        row.add(&label);
        let picker = pref::FontPicker::new(
            "panel",
            tr("Panel Font Family"),
            ("", tr("Aster Default")),
            |_, name| family_name(name),
            |current| tr("{family} (unavailable)").replace("{family}", current),
            glib::clone!(@weak self as panel => move |family| panel.edit(|p| p.look().font_family=family)),
        );
        picker.button.set_halign(gtk::Align::Start);
        label.set_mnemonic_widget(Some(&picker.button));
        row.pack_start(&picker.button, true, true, 0);
        let reflect = move |settings: &Settings| picker.reflect(&settings.style().font_family);
        reflect(prefs);
        form.changes.push(Box::new(reflect));
        row
    }
}
