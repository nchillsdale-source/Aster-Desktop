//! Keep clipboard and trash services alive across popup openings. The shell
//! owns each temporary overlay, including its search field, rows and preview
//! labels. Dismissing a popup should release those widgets while leaving the
//! underlying service ready for the next opening.

mod clipboard;
#[cfg(test)]
mod integration;
pub(crate) mod notifications;
pub(crate) use notifications::private_address;
pub(crate) mod system;
pub(crate) mod trash;

use crate::ui::icon;
use gtk::prelude::*;
use gtk::{Box as Row, Orientation as Axis};
use std::rc::Rc;

#[derive(Clone)]
pub struct Tray {
    clipboard: Rc<clipboard::Session>,
    bin: Rc<trash::Bin>,
}

impl Tray {
    pub fn new() -> Self {
        // Smoke tests can run without sampling any real clipboard, filesystem
        // trash or session service, even when a desktop session is available.
        let live = std::env::var_os("ASTER_TEST_MODE").is_none();
        Self {
            clipboard: clipboard::Session::new(live),
            bin: trash::Bin::new(live),
        }
    }

    pub fn clipboard(&self, close: Rc<dyn Fn()>) -> gtk::Widget {
        self.clipboard.popup(close)
    }

    pub fn clipboard_preferences(&self) -> gtk::Widget {
        self.clipboard.preferences()
    }

    pub fn trash(&self, close: Rc<dyn Fn()>) -> gtk::Widget {
        self.bin.popup(close)
    }

    /// Supply the current icon state at registration, then update on changes.
    pub fn connect_trash_changed(&self, f: impl Fn(bool) + 'static) {
        self.bin.connect(f)
    }
}

/// Reuse the same proportions and type hierarchy across both panel menus.
/// Width is a request, never a hard minimum on the text inside a row.
fn panel(title: &str, symbol: &str) -> (Row, Row) {
    let root = Row::new(Axis::Vertical, 12);
    root.set_width_request(344);
    root.style_context().add_class("tray-popup");
    let head = Row::new(Axis::Horizontal, 8);
    let glyph = icon(symbol, 19);
    glyph.style_context().add_class("tray-accent");
    head.pack_start(&glyph, false, false, 0);
    head.pack_start(&label(title, "tray-title"), true, true, 0);
    root.add(&head);
    (root, head)
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.style_context().add_class(class);
    label.set_xalign(0.0);
    label.set_single_line_mode(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}

/// The list has its own scrollbar, so the footer remains reachable for
/// large histories. The shell reserves the rest of the window for widgets.
fn list_in(root: &Row, minimum: i32, maximum: i32) -> (Row, gtk::ScrolledWindow) {
    let rows = Row::new(Axis::Vertical, 3);
    let scroll = crate::ui::scroll(&rows);
    scroll.set_min_content_height(minimum);
    scroll.set_max_content_height(maximum);
    scroll.set_propagate_natural_height(true);
    root.pack_start(&scroll, true, true, 0);
    (rows, scroll)
}

fn empty(rows: &Row, symbol: &str, title: &str, detail: &str) {
    let box_ = Row::new(Axis::Vertical, 6);
    box_.set_halign(gtk::Align::Center);
    box_.set_valign(gtk::Align::Center);
    box_.set_vexpand(true);
    box_.style_context().add_class("tray-empty");
    box_.add(&icon(symbol, 27));
    for (text, class) in [(title, "tray-row-title"), (detail, "tray-detail")] {
        let line = crate::ui::paragraph(text, class);
        line.set_max_width_chars(32);
        line.set_xalign(0.5);
        line.set_justify(gtk::Justification::Center);
        box_.add(&line);
    }
    rows.pack_start(&box_, true, true, 0);
}

fn row(symbol: &str, title: &str, subtitle: &str) -> Row {
    let row = Row::new(Axis::Horizontal, 11);
    let glyph = icon(symbol, 18);
    glyph.style_context().add_class("tray-muted");
    row.add(&glyph);
    let lines = Row::new(Axis::Vertical, 3);
    lines.add(&label(title, "tray-row-title"));
    lines.add(&label(subtitle, "tray-detail"));
    row.pack_start(&lines, true, true, 0);
    row
}

/// Only put short, single-line, plain-text previews in Pango layouts.
/// Never change the underlying value being copied or restored.
fn preview(value: &str) -> String {
    value
        .chars()
        .take(128)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
