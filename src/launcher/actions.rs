//! Build app action menus for Start and the taskbar. The selected button
//! supplies the pointing rectangle, while its stable container owns the
//! popover. A pin change can replace the button during dismissal.
//!
//! Start closing the menu before running the action. Detach it on the next
//! idle turn after GTK emits hide so the anchor survives the transition.

use crate::ui;
use gtk::prelude::*;

pub(crate) fn popup(anchor: &impl IsA<gtk::Widget>, target: &gtk::Button) -> gtk::Popover {
    let menu = gtk::Popover::new(Some(anchor));
    menu.set_position(gtk::PositionType::Top);
    if let Some((x, y)) = target.translate_coordinates(anchor, 0, 0) {
        menu.set_pointing_to(&gdk::Rectangle::new(
            x,
            y,
            target.allocated_width(),
            target.allocated_height(),
        ));
    }
    menu.connect_hide(|menu| {
        glib::idle_add_local_once(glib::clone!(@weak menu => move || {
            menu.set_relative_to(gtk::Widget::NONE);
        }));
    });
    menu
}

pub(crate) fn action(
    menu: &gtk::Popover,
    symbol: &str,
    text: &str,
    run: impl Fn() + 'static,
) -> gtk::Button {
    let button = gtk::Button::new();
    let row = ui::hbox(10);
    let label = ui::label(text, "app-action-label");
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_single_line_mode(true);
    label.set_max_width_chars(30);
    row.add(&ui::icon(symbol, 16));
    row.pack_start(&label, true, true, 0);
    button.add(&row);
    button.style_context().add_class("app-action");
    if let Some(accessible) = button.accessible() {
        accessible.set_name(text);
    }
    button.connect_clicked(glib::clone!(@weak menu => move |_| {
        menu.popdown();
        run();
    }));
    button
}

pub(crate) fn present(menu: &gtk::Popover, body: &gtk::Box) {
    body.set_margin(6);
    menu.add(body);
    body.show_all();
    menu.popup();
}
