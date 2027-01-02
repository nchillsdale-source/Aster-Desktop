//! Modal prompts are transient children of the Lumen window. Waiting for
//! a response must never run a nested GTK loop or occupy a worker thread.

use super::{
    display,
    engine::{name_error, Action, Item, Planned},
    transfers::conflict::{Replacement, Review, Version},
    Operations,
};
use crate::{locale::tr, lumen::view, ui};
use gtk::{prelude::*, ResponseType};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

#[derive(Clone)]
pub(super) enum Choice {
    KeepBoth,
    Rename(String),
    Replace(Replacement),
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
            (if id == "lumen-conflict" { 528 } else { 422 }, -1),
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

    fn stopped(&self) -> bool {
        self.parent.upgrade().is_none()
            || self
                .active
                .borrow()
                .as_ref()
                .is_some_and(|token| token.is_cancelled())
    }

    async fn ask(&self, dialog: &gtk::Dialog) -> ResponseType {
        // Several batches can need a decision in the same window. Avoid
        // stacking modal dialogs or dismissing another job's question.
        while self.prompt.borrow().is_none() && self.current_dialog().is_some() {
            if self.stopped() {
                dialog.close();
                return ResponseType::Cancel;
            }
            glib::timeout_future(Duration::from_millis(75)).await;
        }
        if self.stopped() {
            dialog.close();
            return ResponseType::Cancel;
        }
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
            // gtk_window_close queues a delete event. A second modal can
            // otherwise absorb that event, leaving the old review behind.
            dialog.hide();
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

    pub(super) async fn conflict(&self, item: &Arc<Item>, remaining: usize) -> (Choice, bool) {
        while !self.stopped() {
            if let Some(choice) = self.conflict_prompt(item, remaining).await {
                return choice;
            }
        }
        (Choice::Cancel, false)
    }

    async fn conflict_prompt(&self, item: &Arc<Item>, remaining: usize) -> Option<(Choice, bool)> {
        let Some(path) = &item.target else {
            return Some((Choice::Cancel, false));
        };
        let worker = item.clone();
        let review = gio::spawn_blocking(move || Review::inspect(&worker))
            .await
            .ok()
            .flatten();
        let Some(dialog) =
            self.dialog("lumen-conflict", tr("Name Already in Use"), tr("Keep Both"))
        else {
            return Some((Choice::Cancel, false));
        };
        let area = dialog.content_area();
        let body = ui::vbox(8);
        let compare = gio::Cancellable::new();
        let mut replace = None;
        if matches!(item.action, Action::Copy | Action::Move) {
            show_version(
                &body,
                "Incoming",
                &item.source,
                review.as_ref().map(|r| &r.incoming),
            );
            show_version(
                &body,
                "Existing",
                path,
                review.as_ref().map(|r| &r.existing),
            );
            if let Some(review) = review {
                replace = review.replacement.clone();
                compare_button(&body, review, &compare);
            }
            decision_button(
                &body,
                &dialog,
                "lumen-conflict-rename",
                "Choose Another Name…",
                1,
            );
            if replace.is_some() {
                decision_button(
                    &body,
                    &dialog,
                    "lumen-conflict-replace",
                    "Replace and Keep Previous…",
                    2,
                );
            }
        } else {
            let name = ui::paragraph(&display(path), "title");
            name.set_selectable(true);
            body.add(&name);
        }
        body.add(&ui::paragraph(
            tr("Keep both adds a number to the new name. Skip leaves this item in place."),
            "muted",
        ));
        let scroll = ui::scroll(&body);
        scroll.set_max_content_height(404);
        scroll.set_propagate_natural_height(true);
        area.pack_start(&scroll, true, true, 0);
        let apply =
            gtk::CheckButton::with_label(tr("Repeat Keep Both or Skip for remaining conflicts"));
        if let Some(label) = apply.child().and_downcast::<gtk::Label>() {
            label.set_line_wrap(true);
            label.set_line_wrap_mode(pango::WrapMode::WordChar);
        }
        if remaining > 0 {
            area.add(&apply);
        }
        dialog.add_button(tr("Skip"), ResponseType::Reject);
        let answer = self.ask(&dialog).await;
        compare.cancel();
        let decision = match answer {
            ResponseType::Accept => Choice::KeepBoth,
            ResponseType::Reject => Choice::Skip,
            ResponseType::Other(1) => {
                return self.choose_name(path).await.map(|choice| (choice, false))
            }
            ResponseType::Other(2) => {
                return self
                    .replace_file(&replace?)
                    .await
                    .map(|choice| (choice, false))
            }
            _ => Choice::Cancel,
        };
        Some((decision, apply.is_active()))
    }

    async fn choose_name(&self, path: &Path) -> Option<Choice> {
        let dialog = self.dialog(
            "lumen-incoming-name",
            tr("Choose Another Name"),
            tr("Use Name"),
        )?;
        let area = dialog.content_area();
        let entry = gtk::Entry::new();
        entry.set_widget_name("lumen-incoming-name-field");
        ui::accessible_name(&entry, tr("New name for incoming item"));
        let current = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let warning = ui::paragraph("", "warning");
        dialog.set_default_response(ResponseType::Accept);
        dialog.set_response_sensitive(ResponseType::Accept, false);
        entry.set_activates_default(true);
        entry.connect_changed(glib::clone!(@weak warning,@weak dialog,@strong current=>move|entry|{
            let value=entry.text();
            let reason=name_error(&value);
            warning.set_text(tr(reason.unwrap_or_default()));
            dialog.set_response_sensitive(ResponseType::Accept,reason.is_none() && value.as_str()!=current);
        }));
        entry.set_text(&current);
        area.add(&entry);
        area.add(&warning);
        entry.grab_focus();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map_or(-1, |s| s.chars().count() as i32);
        entry.select_region(0, stem);
        let answer = self.ask(&dialog).await;
        let value = entry.text();
        if answer == ResponseType::Accept
            && name_error(&value).is_none()
            && value.as_str() != current
        {
            Some(Choice::Rename(value.to_string()))
        } else {
            None
        }
    }

    async fn replace_file(&self, review: &Replacement) -> Option<Choice> {
        let dialog = self.dialog("lumen-replace", tr("Replace This File?"), tr("Replace"))?;
        let area = dialog.content_area();
        area.add(&ui::paragraph(tr("Lumen will save the previous file here before putting the incoming file in its place."),"transfer-detail"));
        let name = ui::paragraph(&display(&review.backup), "muted");
        name.set_selectable(true);
        let scroll = ui::scroll(&name);
        scroll.set_max_content_height(132);
        scroll.set_propagate_natural_height(true);
        area.add(&scroll);
        if let Some(cancel) = dialog.widget_for_response(ResponseType::Cancel) {
            cancel.grab_focus();
        }
        (self.ask(&dialog).await == ResponseType::Accept).then(|| Choice::Replace(review.clone()))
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

fn show_version(body: &gtk::Box, title: &str, path: &Path, version: Option<&Version>) {
    let mut text = tr(title).to_owned();
    if let Some(version) = version {
        text.push_str(&format!("  ·  {}", glib::format_size(version.size)));
        if let Some(when) = version
            .modified
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|s| glib::DateTime::from_unix_local(s.as_secs() as i64).ok())
            .and_then(|d| d.format("%x %H:%M").ok())
        {
            text.push_str(&format!("  ·  {when}"));
        }
    }
    body.add(&ui::paragraph(&text, "transfer-version"));
    let name = ui::paragraph(&display(path), "muted");
    name.set_selectable(true);
    body.add(&name);
}

fn decision_button(body: &gtk::Box, dialog: &gtk::Dialog, id: &str, label: &str, response: u16) {
    let button = ui::button(tr(label), "secondary");
    button.set_widget_name(id);
    button.set_height_request(44);
    super::transfers::wrap_button(&button);
    button.connect_clicked(
        glib::clone!(@weak dialog=>move |_|dialog.response(ResponseType::Other(response))),
    );
    body.add(&button);
}

fn compare_button(body: &gtk::Box, review: Review, cancel: &gio::Cancellable) {
    let button = ui::button(tr("Compare File Contents"), "secondary");
    button.set_widget_name("lumen-conflict-compare");
    button.set_height_request(44);
    super::transfers::wrap_button(&button);
    let review = Arc::new(review);
    let result = ui::paragraph("", "muted");
    result.set_widget_name("lumen-conflict-comparison");
    result.set_no_show_all(true);
    if let Some(info) = result.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    button.connect_clicked(glib::clone!(@weak result,@strong cancel=>move |button|{
        button.set_sensitive(false);
        result.set_text(tr("Comparing files…"));
        result.show();
        let review=review.clone();
        glib::spawn_future_local(glib::clone!(@weak result,@weak button,@strong cancel=>async move{
            let token=cancel.clone();
            let compared=gio::spawn_blocking(move||review.compare(&token)).await;
            if cancel.is_cancelled(){return}
            button.set_sensitive(true);
            result.set_text(tr(match compared{
                Ok(Ok(true))=>"Contents match.",
                Ok(Ok(false))=>"Contents differ.",
                _=>"Could not compare the files. They may have changed.",
            }));
        }));
    }));
    body.add(&button);
    body.add(&result);
}
