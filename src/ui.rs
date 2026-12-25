//! Compact GTK helpers shared by the desktop, panels and feature popups.
pub mod picker;
use gtk::prelude::*;

pub fn icon(name: &str, size: i32) -> gtk::Image {
    let image = gtk::Image::from_icon_name(Some(name), gtk::IconSize::Button);
    image.set_pixel_size(size);
    image
}

pub fn icon_button(name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_tooltip_text(Some(tooltip));
    button.style_context().add_class("icon-button");
    button.add(&icon(name, 16));
    button
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class(class);
    label
}

pub fn button(text: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.style_context().add_class(class);
    button
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

/// Keep long paths, model names and untrusted snippets from widening a
/// popup. The full value is available on hover without interpreting markup.
pub fn short(text: &str, class: &str, chars: i32) -> gtk::Label {
    let label = label(text, class);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(chars);
    label.set_tooltip_text(Some(text));
    label
}

pub fn paragraph(text: &str, class: &str) -> gtk::Label {
    let label = label(text, class);
    label.set_line_wrap(true);
    label.set_line_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(50);
    label
}

/// Use a real scroller for dynamic panes so the action row stays reachable
/// on the minimum-height desktop, even when a model returns pages of code.
pub fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_shadow_type(gtk::ShadowType::None);
    scroll.set_can_focus(false);
    scroll.add(child);
    scroll
}
