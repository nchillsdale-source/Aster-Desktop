//! Modal prompts are transient children of the Lumen window. Waiting for
//! a response must never run a nested GTK loop or occupy a worker thread.

use super::{
    display,
    engine::{name_error, Action, Item, Planned},
    Operations,
};
use crate::{locale::tr, lumen::view, ui};
use gtk::{prelude::*, ResponseType};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub(super) enum Choice {
    KeepBoth,
    Skip,
    Cancel,
}

impl Operations {
    fn dialog(&self, id: &str, title: &str, accept: &str) -> Option<gtk::Dialog> {
        let parent = self.parent.upgrade()?;
        let icon = match id {
            "lumen-new-file" => "document-new-symbolic",
            "lumen-new-folder" => "folder-new-symbolic",
            "lumen-rename" => "document-edit-symbolic",
            "lumen-move" => "edit-paste-symbolic",
            "lumen-restore" => "edit-undo-symbolic",
            "lumen-trash" | "lumen-empty-confirm" => "user-trash-symbolic",
            _ => "dialog-warning-symbolic",
        };
        let dialog = view::dialog(
            &parent,
            title,
            icon,
            (422, -1),
            &[
                (tr("Cancel"), ResponseType::Cancel),
                (accept, ResponseType::Accept),
            ],
        );
        dialog.set_widget_name(id);
        let area = dialog.content_area();
        area.set_spacing(10);
        area.set_border_width(8);
        if let Some(button) = dialog.widget_for_response(ResponseType::Accept) {
            button.style_context().add_class("primary");
        }
        dialog.set_default_response(ResponseType::Cancel);
        Some(dialog)
    }

    async fn ask(&self, dialog: &gtk::Dialog) -> ResponseType {
        // A worker can discover a conflict just as the user opens a stop
        // prompt. Retire the older question and only let the current one
        // clear the slot when its response future resumes.
        if let Some(previous) = self.prompt.replace(Some(dialog.clone())) {
            previous.response(ResponseType::Cancel);
        }
        let answer = view::dialog_response(dialog).await;
        if self.prompt.borrow().as_ref() == Some(dialog) {
            self.prompt.take();
        }
        // GTK already closes the window for a title bar or Escape request.
        if !matches!(answer, ResponseType::DeleteEvent | ResponseType::None) {
            dialog.close();
        }
        answer
    }

    pub(super) async fn name(&self, action: Action, path: &Path) -> Option<PathBuf> {
        let (id, title, accept, field) = match action {
            Action::NewFile => ("lumen-new-file", "New File", "Create", "File Name"),
            Action::NewFolder => ("lumen-new-folder", "New Folder", "Create", "Folder Name"),
            _ => ("lumen-rename", "Rename", "Rename", "New Name"),
        };
        let dialog = self.dialog(id, title, accept)?;
        let entry = gtk::Entry::new();
        ui::accessible_name(&entry, field);
        entry.set_widget_name("lumen-name");
        entry.set_activates_default(true);
        entry.set_placeholder_text(Some("Name"));
        let area = dialog.content_area();
        let caption = if action.creating() {
            "Create In"
        } else {
            "Rename"
        };
        let path_label = ui::short(&format!("{caption}  ·  {}", display(path)), "muted", 42);
        path_label.set_ellipsize(pango::EllipsizeMode::Middle);
        area.add(&path_label);
        area.add(&entry);
        let warning = ui::paragraph("", "lumen-notice-text");
        area.add(&warning);
        let ok = dialog.widget_for_response(ResponseType::Accept)?;
        ok.set_sensitive(false);
        let current = if action == Action::Rename {
            path.file_name()?.to_str()?.to_owned()
        } else {
            String::new()
        };
        entry.connect_changed(glib::clone!(@strong current => move |entry| {
            let name = entry.text();
            let error = name_error(&name);
            let message = if name.is_empty() { "" } else { error.unwrap_or_default() };
            if warning.text().as_str() != message {
                warning.set_text(message);
                if let Some(accessible) = entry.accessible() {
                    accessible.set_description(message);
                }
            }
            ok.set_sensitive(error.is_none() && name.as_str() != current);
        }));
        entry.set_text(&current);
        dialog.set_default_response(ResponseType::Accept);
        // Select the stem so that renaming a document keeps its suffix.
        // GTK indexes characters, while Path and OsStr index bytes.
        let stem = Path::new(&current)
            .file_stem()
            .and_then(|s| s.to_str())
            .map_or(-1, |s| s.chars().count() as i32);
        entry.grab_focus();
        entry.select_region(0, stem);
        let answer = self.ask(&dialog).await;
        let name = entry.text();
        (answer == ResponseType::Accept && name_error(&name).is_none() && name.as_str() != current)
            .then(|| PathBuf::from(name.as_str()))
    }

    pub(super) async fn conflict(&self, item: &Item, remaining: usize) -> (Choice, bool) {
        let Some(path) = &item.target else {
            return (Choice::Cancel, false);
        };
        let Some(dialog) = self.dialog("lumen-conflict", "Name Already in Use", "Keep Both") else {
            return (Choice::Cancel, false);
        };
        let area = dialog.content_area();
        // Keep all of a deeply nested path available for inspection without
        // pushing the decision buttons below the edge of a small display.
        let name = ui::paragraph(&display(path), "title");
        name.set_selectable(true);
        let scroll = ui::scroll(&name);
        scroll.set_max_content_height(132);
        scroll.set_propagate_natural_height(true);
        area.add(&scroll);
        area.add(&ui::paragraph(
            "Keep both adds a number to the new name. Skip leaves this item in place.",
            "muted",
        ));
        let apply = gtk::CheckButton::with_label("Use this choice for remaining conflicts");
        if remaining > 0 {
            area.add(&apply);
        }
        dialog.add_button("Skip", ResponseType::Reject);
        let decision = match self.ask(&dialog).await {
            ResponseType::Accept => Choice::KeepBoth,
            ResponseType::Reject => Choice::Skip,
            _ => Choice::Cancel,
        };
        (decision, apply.is_active())
    }

    /// A cut claim from another application can request a move. Review the
    /// actual paths before honoring it. A plain URI list always means Copy.
    pub(super) async fn confirm(&self, action: Action, plans: &[Planned]) -> bool {
        let (id, title, accept, description) = match action {
            Action::Restore => (
                "lumen-restore",
                "Restore Items",
                "Restore",
                "Restore to the original locations. Occupied names will be left alone.",
            ),
            Action::Trash => (
                "lumen-trash",
                "Move to Trash",
                "Move to Trash",
                "Items go to the Trash on their volume. Unsupported volumes will be skipped.",
            ),
            _ => (
                "lumen-move",
                "Move Items",
                "Move",
                "Check the original and destination paths before moving these items.",
            ),
        };
        let candidates = plans
            .iter()
            .filter_map(|p| p.item.as_ref().ok())
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return true;
        }
        let Some(dialog) = self.dialog(id, title, accept) else {
            return false;
        };
        let area = dialog.content_area();
        area.add(&ui::paragraph(description, "muted"));
        // A foreign cut can contain thousands of files. Let the user inspect
        // every path before approving it, while shaping only one short page
        // at a time. Show the shared destination once, even on a large cut.
        let destination = candidates[0]
            .target
            .as_deref()
            .and_then(Path::parent)
            .filter(|_| action == Action::Move);
        let pages = candidates
            .chunks(16)
            .map(|page| {
                let mut lines = Vec::new();
                for entry in page {
                    let path = if action == Action::Restore {
                        entry.target.as_ref().unwrap_or(&entry.source)
                    } else {
                        &entry.source
                    };
                    lines.push(display(path));
                }
                lines.join("\n\n")
            })
            .collect::<Vec<_>>();
        let label = ui::paragraph(&pages[0], "");
        label.set_selectable(true);
        label.set_valign(gtk::Align::Start);
        let entries = ui::vbox(10);
        if let Some(dir) = destination {
            entries.add(&ui::paragraph(
                &format!("Move to  ·  {}", display(dir)),
                "title",
            ));
        }
        entries.add(&label);
        let scroll = ui::scroll(&entries);
        scroll.set_min_content_height((candidates.len() as i32 * 50).min(204));
        area.add(&scroll);
        if pages.len() > 1 {
            let previous = ui::icon_button("go-previous-symbolic", "Previous Paths");
            let next = ui::icon_button("go-next-symbolic", "Next Paths");
            let range = ui::label("", "caption");
            let bar = ui::hbox(6);
            bar.set_widget_name("lumen-confirm-pages");
            bar.add(&previous);
            bar.pack_start(&range, true, true, 0);
            bar.add(&next);
            area.add(&bar);
            let total = candidates.len();
            let index = std::cell::Cell::new(0_usize);
            let show = std::rc::Rc::new(
                glib::clone!(@weak previous, @weak next => move |step: isize| {
                    let page = index.get().saturating_add_signed(step).min(pages.len() - 1);
                    index.set(page);
                    previous.set_sensitive(page > 0);
                    next.set_sensitive(page + 1 < pages.len());
                    let first = page * 16 + 1;
                    let last = ((page + 1) * 16).min(total);
                    if first == last {
                        range.set_text(&format!("{last} of {total}"));
                    } else {
                        range.set_text(&format!("{first}–{last} of {total}"));
                    }
                    label.set_text(&pages[page]);
                    scroll.vadjustment().set_value(0.);
                }),
            );
            show(0);
            previous.connect_clicked(glib::clone!(@strong show => move |_| show(-1)));
            next.connect_clicked(move |_| show(1));
        }
        self.ask(&dialog).await == ResponseType::Accept
    }

    pub(super) async fn confirm_empty(&self, question: &str) -> bool {
        let Some(dialog) = self.dialog(
            "lumen-empty-confirm",
            tr("Empty Recycle Bin?"),
            tr("Empty Recycle Bin"),
        ) else {
            return false;
        };
        dialog
            .content_area()
            .add(&ui::paragraph(question, "lumen-bin-question"));
        if let Some(accessible) = dialog.accessible() {
            accessible.set_description(question);
        }
        // The default response and the focused button both need to be
        // Cancel. GTK activates the focused button first on Enter.
        if let Some(button) = dialog.widget_for_response(ResponseType::Accept) {
            let style = button.style_context();
            style.remove_class("primary");
            style.add_class("danger");
            style.add_class("secondary");
        }
        if let Some(cancel) = dialog.widget_for_response(ResponseType::Cancel) {
            cancel.grab_focus();
        }
        self.ask(&dialog).await == ResponseType::Accept
    }

    pub(super) async fn confirm_stop(&self) -> bool {
        let Some(dialog) =
            self.dialog("lumen-stop", "File Operation in Progress", "Stop Operation")
        else {
            return false;
        };
        dialog.content_area().add(&ui::paragraph(
            "Already completed items will stay in place. Wait for the report before closing Lumen.",
            "muted",
        ));
        self.ask(&dialog).await == ResponseType::Accept
    }

    pub(super) async fn report_dialog(&self) {
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        let dialog = view::dialog(
            &parent,
            "Operation Report",
            "dialog-information-symbolic",
            (470, 282),
            &[],
        );
        dialog.set_widget_name("lumen-report");
        let text = ui::paragraph(&self.details.borrow(), "muted");
        text.set_selectable(true);
        text.set_valign(gtk::Align::Start);
        dialog
            .content_area()
            .pack_start(&ui::scroll(&text), true, true, 0);
        self.ask(&dialog).await;
    }
}
