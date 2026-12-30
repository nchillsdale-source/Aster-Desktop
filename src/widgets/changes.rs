//! A three-row, memory-only activity feed for one explicitly enabled card.
//! No saved history, inherited paths, file contents or recursive inventory.
use super::watch::{Batch, Change, Feed, Scope};
use crate::ui;
use gtk::prelude::*;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

#[derive(Default)]
pub(super) struct Changes {
    root: RefCell<Option<PathBuf>>,
    feed: RefCell<Option<Rc<Feed>>>,
    rows: glib::WeakRef<gtk::Box>,
    clear: glib::WeakRef<gtk::Button>,
    recent: RefCell<Vec<Change>>,
}

impl Changes {
    pub fn enabled(&self) -> bool {
        self.root.borrow().is_some()
    }

    pub fn configure(self: &Rc<Self>, root: Option<&PathBuf>) {
        if self.root.borrow().as_ref() != root {
            self.root.replace(root.cloned());
            self.restart();
        }
    }

    pub fn attach(self: &Rc<Self>, outer: &gtk::Box) {
        let rows = ui::vbox(5);
        rows.set_widget_name("file-changes-events");
        rows.set_valign(gtk::Align::Center);
        self.rows.set(Some(&rows));
        rows.connect_map(glib::clone!(@weak self as state => move |row| {
            if state.rows.upgrade().as_ref() == Some(row) { state.restart(); }
        }));
        rows.connect_unmap(glib::clone!(@weak self as state => move |row| {
            if state.rows.upgrade().as_ref() == Some(row) { state.stop(); }
        }));
        outer.pack_start(&rows, true, true, 0);
        let footer = ui::hbox(3);
        let scope = ui::short("Root · src · app · lib · tests", "changes-scope", 1);
        scope.set_tooltip_text(Some("Root · src · app · lib · tests\nDirect files in these folders only. Follows Project overview filters and never reads contents."));
        footer.pack_start(&scope, true, true, 0);
        let clear = ui::button("Clear", "widget-link");
        clear.set_widget_name("file-changes-clear");
        clear.set_tooltip_text(Some("Forget the displayed events and start a fresh watch"));
        clear.connect_clicked(glib::clone!(@weak self as state => move |button| {
            if button.is_mapped() && state.clear.upgrade().as_ref() == Some(button) {
                // Restart the descriptor so events already queued by the
                // kernel or an older worker cannot refill the cleared list.
                state.restart();
            }
        }));
        self.clear.set(Some(&clear));
        footer.add(&clear);
        outer.add(&footer);
    }

    pub fn detach(&self) {
        self.stop();
        self.rows.set(None);
        self.clear.set(None);
    }

    fn stop(&self) {
        self.feed.take();
        self.recent.borrow_mut().clear();
        if let Some(button) = self.clear.upgrade() {
            button.set_sensitive(false);
        }
        if let Some(rows) = self.rows.upgrade() {
            Self::clear_rows(&rows);
        }
    }

    fn clear_rows(rows: &gtk::Box) {
        // Retained accessibility references must not reveal a previous
        // workspace's filenames, even after the GTK subtree is removed.
        for child in rows.children() {
            if let Some(row) = child.downcast_ref::<gtk::Box>() {
                for cell in row.children() {
                    if let Some(label) = cell.downcast_ref::<gtk::Label>() {
                        label.set_text("");
                        label.set_tooltip_text(None);
                    }
                }
            }
            rows.remove(&child);
        }
    }

    fn restart(self: &Rc<Self>) {
        self.stop();
        let Some(rows) = self.rows.upgrade().filter(|rows| rows.is_mapped()) else {
            return;
        };
        let Some(root) = self.root.borrow().clone() else {
            hint(&rows, "Project overview is off");
            return;
        };
        hint(&rows, "Starting watch…");
        let feed = Feed::start(
            root,
            Scope::Files,
            glib::clone!(@weak self as state => move |result| {
                match result {
                    Ok(batch) => state.display(batch),
                    Err(reason) => {
                        state.stop();
                        if let Some(rows) = state.rows.upgrade() { hint(&rows, reason); }
                        if let Some(button) = state.clear.upgrade() {
                            button.set_label("Retry");
                            button.set_sensitive(true);
                        }
                    }
                }
            }),
        );
        self.feed.replace(Some(feed));
    }

    fn display(&self, batch: Batch) {
        let Some(rows) = self.rows.upgrade() else {
            return;
        };
        let mut recent = self.recent.borrow_mut();
        if batch.edits.is_empty() && !recent.is_empty() && !batch.overflow {
            return;
        }
        for change in batch.edits.into_iter().rev() {
            recent.retain(|old| old.path != change.path);
            recent.insert(0, change);
            recent.truncate(3);
        }
        Self::clear_rows(&rows);
        if recent.is_empty() {
            let folders = if batch.folders == 1 {
                "folder"
            } else {
                "folders"
            };
            hint(
                &rows,
                &format!("Watching {} {folders} for edits", batch.folders),
            );
        }
        for change in recent.iter() {
            let row = ui::hbox(7);
            let action = ui::label(change.action, "changes-action");
            action.style_context().add_class("tint");
            action.set_width_chars(8);
            row.add(&action);
            let name = ui::short(&change.path, "changes-name", 1);
            name.set_ellipsize(pango::EllipsizeMode::Middle);
            row.pack_start(&name, true, true, 0);
            rows.add(&row);
        }
        if let Some(button) = self.clear.upgrade() {
            button.set_label("Clear");
            button.set_sensitive(!recent.is_empty());
        }
        rows.set_tooltip_text(
            batch
                .overflow
                .then_some("Some events were skipped during a large update."),
        );
        rows.show_all();
    }
}

fn hint(rows: &gtk::Box, text: &str) {
    rows.add(&ui::short(text, "gauge-label", 1));
    rows.show_all();
}

impl Drop for Changes {
    fn drop(&mut self) {
        self.detach();
    }
}
