//! Drag only the drawer title or unused tab-strip space. GtkNotebook still
//! owns tab selection, scrolling and reordering, and VTE owns text selection.
//! GDK's implicit button grab follows the pointer outside the handle. No
//! global grab, extra window or background timer is required.

use super::{settings, Geometry, Inner};
use crate::{locale::tr, ui};
use glib::Propagation;
use gtk::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(super) struct Drag {
    origin: (f64, f64),
    start: (i32, i32),
    position: Option<(i32, i32)>,
}

impl Inner {
    pub(super) fn set_geometry(&self, layout: Geometry) {
        self.geometry.set(layout);
        let style = self.notebook.style_context();
        if layout.attached() {
            style.add_class("attached-top");
            self.notebook.set_tab_pos(gtk::PositionType::Bottom);
        } else {
            self.last_floating.set(layout.vertical);
            style.remove_class("attached-top");
            self.notebook.set_tab_pos(gtk::PositionType::Top);
        }
        self.notebook.queue_resize();
    }

    pub(super) fn toggle_attachment(&self) {
        self.end_drag(None);
        let mut layout = self.geometry.get();
        layout.vertical = if layout.attached() {
            self.last_floating.get()
        } else {
            0
        };
        self.set_geometry(layout);
        settings::commit(self);
    }

    pub(super) fn drawer_rect(&self, width: i32, height: i32) -> gdk::Rectangle {
        let layout = self.geometry.get();
        let Some(position) = self.drag.get().and_then(|drag| drag.position) else {
            return layout.rectangle(width, height);
        };
        layout.dragged(width, height, position).0
    }

    pub(super) fn install_drag(self: &Rc<Self>) {
        let handle = gtk::EventBox::new();
        handle.set_widget_name("terminal-drag");
        handle.set_above_child(true);
        ui::accessible_name(&handle, tr("Move Terminal"));
        handle.set_tooltip_text(Some(tr(
            "Drag the title bar away to detach. Move it back to the top to reattach.",
        )));
        handle.connect_realize(|handle| {
            if let Some(window) = handle.window() {
                window.set_cursor(gdk::Cursor::from_name(&handle.display(), "move").as_ref());
            }
        });
        let brand = ui::window::brand("Terminal", "utilities-terminal-symbolic");
        handle.add(&brand);
        handle.show_all();
        // Leave an icon-sized handle even when the title has to collapse.
        if let Some(label) = brand.children().last() {
            label.set_no_show_all(true);
            self.notebook
                .connect_size_allocate(glib::clone!(@weak label => move |_, area| {
                    label.set_visible(crate::accessibility::reading_width(area.width()) >= 540);
                }));
        }
        self.notebook
            .set_action_widget(&handle, gtk::PackType::Start);
        self.drag_events(handle.upcast_ref(), false);
        self.drag_events(self.notebook.upcast_ref(), true);
        self.notebook
            .connect_unmap(glib::clone!(@weak self as inner => move |_| inner.end_drag(None)));
    }

    /// Limit clicks on the notebook itself to empty header space. The
    /// action boxes and tab labels do not include GTK's tab padding. Leave
    /// a margin around them, and leave overflow arrows to GTK altogether.
    fn blank_header(&self, event: &gdk::EventButton) -> Option<bool> {
        let book = &self.notebook;
        let host = book.toplevel()?;
        let (_, x, y, _) = host.window()?.device_position(&event.device()?);
        let (x, y) = host.translate_coordinates(book, x, y)?;
        let end = book.action_widget(gtk::PackType::End)?;
        let (right, top) = end.translate_coordinates(book, 0, 0)?;
        if !(top - 6..top + end.allocated_height() + 6).contains(&y) || x >= right {
            return Some(false);
        }
        let start = book.action_widget(gtk::PackType::Start)?;
        let mut left = start
            .translate_coordinates(book, start.allocated_width(), 0)?
            .0;
        for tab in self.tabs.borrow().iter() {
            if !tab.label.is_mapped() {
                return Some(false);
            }
            left = left.max(
                tab.label
                    .translate_coordinates(book, tab.label.allocated_width(), 0)?
                    .0
                    + 10,
            );
        }
        Some(x >= left)
    }

    fn drag_events(self: &Rc<Self>, handle: &gtk::Widget, blank_only: bool) {
        handle.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        handle.connect_button_press_event(glib::clone!(@weak self as inner => @default-return Propagation::Proceed, move |_, event| {
            if event.button() != 1 || inner.popup.upgrade().is_some()
                || (blank_only && inner.blank_header(event) != Some(true)) {
                return Propagation::Proceed;
            }
            let Some(parent) = inner.notebook.parent() else { return Propagation::Proceed; };
            let Some((x, y)) = inner.notebook.translate_coordinates(&parent, 0, 0) else { return Propagation::Proceed; };
            inner.opening_since.set(None);
            inner.drag.set(Some(Drag { origin: event.root(), start: (x, y - inner.insets.get().0), position: None }));
            Propagation::Stop
        }));
        handle.connect_motion_notify_event(glib::clone!(@weak self as inner => @default-return Propagation::Proceed, move |_, event| {
            if inner.drag.get().is_none() {
                return Propagation::Proceed;
            }
            if !event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                inner.end_drag(None);
                return Propagation::Proceed;
            }
            inner.move_to(event.root());
            Propagation::Stop
        }));
        handle.connect_button_release_event(glib::clone!(@weak self as inner => @default-return Propagation::Proceed, move |_, event| {
            if event.button() != 1 || inner.drag.get().is_none() {
                return Propagation::Proceed;
            }
            inner.end_drag(Some(event.root()));
            Propagation::Stop
        }));
        handle.connect_grab_broken_event(
            glib::clone!(@weak self as inner => @default-return Propagation::Proceed, move |_, _| {
                inner.end_drag(None);
                Propagation::Proceed
            }),
        );
    }

    fn move_to(&self, point: (f64, f64)) {
        let Some(mut drag) = self.drag.get() else {
            return;
        };
        let dx = (point.0 - drag.origin.0).round() as i32;
        let dy = (point.1 - drag.origin.1).round() as i32;
        if drag.position.is_none() {
            if dx.abs().max(dy.abs()) < 6 {
                return;
            }
            self.notebook
                .set_opacity(f64::from(crate::effects::current().opacity) / 100.);
        }
        // Stay in pixels until release. Percentage rounding on every event
        // would make the mouse skip several pixels on a large display.
        drag.position = Some((drag.start.0 + dx, drag.start.1 + dy));
        self.drag.set(Some(drag));
        self.notebook.queue_resize();
    }

    pub(super) fn end_drag(&self, release: Option<(f64, f64)>) {
        if let Some(point) = release {
            // The final motion can be coalesced on a fast release.
            self.move_to(point);
        }
        let Some(position) = self.drag.take().and_then(|drag| drag.position) else {
            return;
        };
        self.notebook.set_opacity(1.);
        self.notebook.queue_resize();
        if let (Some(_), Some(parent)) = (release, self.notebook.parent()) {
            let (top, bottom) = self.insets.get();
            let width = parent.allocated_width().max(2);
            let height = (parent.allocated_height() - top - bottom).max(2);
            let (_, layout) = self.geometry.get().dragged(width, height, position);
            // Only flip the strip on release so the grab stays beneath the
            // pointer throughout. Interrupted drags leave no saved changes.
            self.set_geometry(layout);
            settings::commit(self);
        }
    }
}
