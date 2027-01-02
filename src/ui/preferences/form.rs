//! Responsive Settings controls. Share one keyboard and wrapping policy
//! across wide Settings pages, compact reviews and high text scales.
use crate::{locale::tr, ui};
use gtk::prelude::*;

pub(crate) fn note(text: &str) -> gtk::Label {
    let label = ui::paragraph(tr(text), "pref-help");
    label.set_max_width_chars(86);
    label
}

pub(crate) fn status(id: &str) -> gtk::Label {
    let label = note("");
    label.set_widget_name(id);
    label.set_no_show_all(true);
    if let Some(info) = label.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    label.connect_label_notify(|label| ui::accessible_name(label, &label.text()));
    label
}

pub(crate) fn row() -> gtk::Box {
    fn layout(width: i32) -> gtk::Orientation {
        if crate::accessibility::reading_width(width) < 490 {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        }
    }
    let line = ui::vbox(8);
    line.connect_size_allocate(|row, area| {
        // A change of orientation invalidates GTK's measurement. Doing it
        // during size_allocate can strand the next page at 1 × 1 on Wayland.
        if row.orientation() != layout(area.width()) {
            glib::idle_add_local_once(glib::clone!(@weak row => move || {
                if row.is_mapped() {
                    row.set_orientation(layout(row.allocated_width()));
                }
            }));
        }
    });
    line
}

pub(crate) fn action(id: &str, text: &str, primary: bool) -> gtk::Button {
    let button = ui::button(tr(text), if primary { "primary" } else { "secondary" });
    button.set_widget_name(id);
    button.set_height_request(44);
    if let Some(label) = button.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
        label.set_justify(gtk::Justification::Center);
    }
    ui::accessible_name(&button, tr(text));
    button
}

pub(crate) fn check(id: &str, text: &str, enabled: bool) -> gtk::CheckButton {
    let check = gtk::CheckButton::new();
    check.set_widget_name(id);
    check.set_height_request(44);
    check.style_context().add_class("pref-check");
    check.add(&ui::paragraph(tr(text), "pref-caption"));
    check.set_active(enabled);
    ui::accessible_name(&check, tr(text));
    check
}

/// Keep the description inside the native control. Focusing the checkbox
/// in a short scroller then reveals the explanation as well as its title,
/// and the whole row is clickable.
pub(crate) fn explained_check(
    id: &str,
    label: &str,
    description: &str,
) -> (gtk::CheckButton, gtk::Label) {
    let button = gtk::CheckButton::new();
    button.set_widget_name(id);
    button.style_context().add_class("explained-check");
    button.style_context().add_class("pref-check");
    button.set_height_request(44);
    let text = ui::vbox(3);
    text.set_valign(gtk::Align::Center);
    text.add(&ui::paragraph(tr(label), "pref-caption"));
    let hint = ui::paragraph(tr(description), "pref-help");
    text.add(&hint);
    button.add(&text);
    if let Some(a) = button.accessible() {
        a.set_name(tr(label));
        a.set_description(tr(description));
    }
    (button, hint)
}
