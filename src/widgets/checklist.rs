//! Each installed checklist belongs to its workspace. Completed items
//! stay in place so ticking a box never moves the next item under the
//! pointer. Removal offers one local undo until the card is rebuilt.
use super::{model::Card, Binding};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, rc::Rc};

const MAX_ITEMS: usize = 100;
const MAX_LENGTH: i32 = 180;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Task {
    text: String,
    done: bool,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct List {
    items: Vec<Task>,
    draft: String,
}

impl List {
    // Keep excess hand-edited items on disk. Only create the supported
    // number of GTK rows, revealing the next item after a deletion.
    fn visible(&self) -> &[Task] {
        &self.items[..self.items.len().min(MAX_ITEMS)]
    }

    fn can_add(&self) -> bool {
        self.items.len() < MAX_ITEMS && !self.draft.trim().is_empty()
    }

    fn add(&mut self) -> bool {
        if !self.can_add() {
            return false;
        }
        let text = self
            .draft
            .trim()
            .chars()
            .take(MAX_LENGTH as usize)
            .collect();
        self.items.insert(0, Task { text, done: false });
        self.draft.clear();
        true
    }

    fn summary(&self) -> String {
        if self.items.is_empty() {
            return tr("Task removed").to_owned();
        }
        if self.items.len() >= MAX_ITEMS {
            return tr("Task limit reached").to_owned();
        }
        let done = self.items.iter().filter(|t| t.done).count();
        tr("{done} of {total} done")
            .replace("{done}", &done.to_string())
            .replace("{total}", &self.items.len().to_string())
    }
}

struct Checklist {
    binding: Binding,
    list: RefCell<List>,
    removed: RefCell<Option<(usize, Task)>>,
    entry: gtk::Entry,
    add: gtk::Button,
    rows: gtk::Box,
    empty: gtk::Box,
    progress: gtk::Box,
    status: gtk::Label,
    undo: gtk::Button,
}

impl Checklist {
    fn sync(&self) {
        let list = self.list.borrow();
        self.empty.set_visible(list.items.is_empty());
        self.progress
            .set_visible(!list.items.is_empty() || self.removed.borrow().is_some());
        self.status.set_text(&list.summary());
        self.status.set_tooltip_text(Some(&self.status.text()));
        self.add.set_sensitive(list.can_add());
        self.undo.set_visible(self.removed.borrow().is_some());
        self.undo.set_sensitive(list.items.len() < MAX_ITEMS);
    }

    fn save(&self) {
        self.binding
            .update(|card| card.checklist = self.list.borrow().clone());
        self.sync();
    }

    fn add(self: &Rc<Self>) {
        if !self.entry.is_mapped() || !self.binding.current() || !self.list.borrow_mut().add() {
            return;
        }
        // Adding inserts a new first item. Restore a previously removed
        // row next to its original neighbors even after further additions.
        if let Some((index, _)) = self.removed.borrow_mut().as_mut() {
            *index += 1;
        }
        self.entry.set_text("");
        self.save();
        self.render(None);
        if let Some(scroll) = self
            .rows
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            scroll.vadjustment().set_value(0.);
        }
        self.entry.grab_focus();
    }

    fn restore(self: &Rc<Self>) {
        if !self.undo.is_mapped()
            || !self.binding.current()
            || self.list.borrow().items.len() >= MAX_ITEMS
        {
            return;
        }
        let Some((index, item)) = self.removed.take() else {
            return;
        };
        self.list.borrow_mut().items.insert(index, item);
        self.save();
        self.render(Some(index));
    }

    fn render(self: &Rc<Self>, focus: Option<usize>) {
        for row in self.rows.children() {
            self.rows.remove(&row);
        }
        let list = self.list.borrow();
        let focus = focus.map(|i| i.min(list.visible().len().saturating_sub(1)));
        for (i, task) in list.visible().iter().enumerate() {
            let row = ui::hbox(4);
            let check = gtk::CheckButton::new();
            check.set_widget_name("widget-task");
            check.set_height_request(44);
            check.set_active(task.done);
            let name = crate::text::preview(&task.text, MAX_LENGTH as usize);
            ui::accessible_name(&check, &name);
            check.set_tooltip_text(Some(&name));
            let text = ui::short(&name, "checklist-text", 1);
            text.set_hexpand(true);
            text.set_line_wrap(true);
            text.set_line_wrap_mode(pango::WrapMode::WordChar);
            text.set_lines(2);
            check.add(&text);
            let strike = move |done| {
                let attrs = pango::AttrList::new();
                attrs.insert(pango::AttrInt::new_strikethrough(done));
                text.set_attributes(Some(&attrs));
            };
            strike(task.done);
            check.connect_toggled(glib::clone!(@weak self as ui => move |check| {
                if !check.is_mapped() || !ui.binding.current() { return; }
                ui.list.borrow_mut().items[i].done = check.is_active();
                strike(check.is_active());
                ui.save();
            }));
            row.pack_start(&check, true, true, 0);
            let remove = ui::icon_button(
                "window-close-symbolic",
                &tr("Remove task “{task}”").replace("{task}", &name),
            );
            remove.set_widget_name("widget-remove-task");
            remove.set_size_request(44, 44);
            remove.connect_clicked(glib::clone!(@weak self as ui => move |remove| {
                if !remove.is_mapped() || !ui.binding.current() { return; }
                let item = ui.list.borrow_mut().items.remove(i);
                ui.removed.replace(Some((i, item)));
                ui.save();
                ui.render(Some(i));
            }));
            row.add(&remove);
            self.rows.add(&row);
            row.show_all();
            if focus == Some(i) {
                check.grab_focus();
            }
        }
        if list.items.is_empty() && focus.is_some() {
            self.entry.grab_focus();
        }
    }
}

pub(super) fn build(outer: &gtk::Box, card: &Card, binding: Binding) {
    let entry = gtk::Entry::new();
    entry.set_widget_name("widget-new-task");
    entry.style_context().add_class("aster-search");
    entry.set_width_chars(1);
    entry.set_max_length(MAX_LENGTH);
    entry.set_placeholder_text(Some(tr("New Task")));
    ui::accessible_name(&entry, tr("New Task"));
    entry.set_text(&crate::text::preview(
        &card.checklist.draft,
        MAX_LENGTH as usize,
    ));
    let add = ui::icon_button("list-add-symbolic", tr("Add Task"));
    add.set_widget_name("widget-add-task");
    add.set_size_request(44, 44);
    add.style_context().add_class("secondary");
    let form = ui::hbox(6);
    form.pack_start(&entry, true, true, 0);
    form.add(&add);
    outer.add(&form);

    let rows = ui::vbox(2);
    let scroll = ui::scroll(&rows);
    scroll.set_widget_name("widget-task-list");
    ui::accessible_name(&scroll, tr("Checklist"));
    let contents = gtk::Overlay::new();
    contents.add(&scroll);
    let empty = ui::vbox(4);
    empty.set_valign(gtk::Align::Center);
    let icon = ui::icon("aster-checklist", 32);
    icon.style_context().add_class("tint");
    icon.set_margin_bottom(4);
    empty.add(&icon);
    for (text, class) in [
        ("Add your first task", "widget-title"),
        ("Type above and press Enter.", "widget-summary"),
    ] {
        let label = ui::paragraph(tr(text), class);
        label.set_xalign(0.5);
        label.set_justify(gtk::Justification::Center);
        empty.add(&label);
    }
    empty.show_all();
    empty.set_no_show_all(true);
    contents.add_overlay(&empty);
    contents.set_overlay_pass_through(&empty, true);
    outer.pack_start(&contents, true, true, 0);
    let status = ui::short("", "widget-summary", 1);
    status.set_widget_name("widget-checklist-status");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    let undo = ui::icon_button("edit-undo-symbolic", tr("Restore Removed Task"));
    undo.set_widget_name("widget-undo-task");
    undo.set_no_show_all(true);
    if let Some(icon) = undo.child() {
        icon.show();
    }
    undo.set_size_request(44, 44);
    let progress = ui::hbox(4);
    progress.set_height_request(44);
    progress.pack_start(&status, true, true, 0);
    progress.add(&undo);
    progress.show_all();
    progress.set_no_show_all(true);
    outer.add(&progress);

    let ui = Rc::new(Checklist {
        binding,
        list: RefCell::new(card.checklist.clone()),
        removed: RefCell::default(),
        entry,
        add,
        rows,
        empty,
        progress,
        status,
        undo,
    });
    ui.sync();
    ui.render(None);
    ui.entry
        .connect_changed(glib::clone!(@weak ui => move |entry| {
            if !ui.binding.current() { return; }
            let text = entry.text();
            if ui.list.borrow().draft != text.as_str() {
                ui.list.borrow_mut().draft = text.to_string();
                ui.binding.update(|card| card.checklist.draft = text.to_string());
                ui.add.set_sensitive(ui.list.borrow().can_add());
            }
        }));
    ui.entry
        .connect_activate(glib::clone!(@weak ui => move |_| ui.add()));
    ui.add
        .connect_clicked(glib::clone!(@weak ui => move |_| ui.add()));
    ui.undo
        .connect_clicked(glib::clone!(@weak ui => move |_| ui.restore()));
    // The root owns the controller and the controller keeps only a weak
    // reference back to that root. A detached row cannot retain the board.
    outer.connect_map(move |_| ui.sync());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checklist_preserves_completion_and_pending_text_without_creating_empty_rows() {
        let mut list = List {
            draft: "   ".into(),
            ..List::default()
        };
        assert!(!list.add());
        list.draft = "  Try 2 < 3  ".into();
        assert!(list.add());
        list.items[0].done = true;
        list.draft = "Sent to João".into();
        let saved = serde_json::to_vec(&list).unwrap();
        assert_eq!(serde_json::from_slice::<List>(&saved).unwrap(), list);
        assert_eq!(list.items[0].text, "Try 2 < 3");
        assert_eq!(list.summary(), "1 of 1 done");
        list.items.resize(MAX_ITEMS, list.items[0].clone());
        assert!(!list.add());
        assert_eq!(list.draft, "Sent to João");
        list.items.push(Task {
            text: "Extra task".into(),
            done: false,
        });
        assert_eq!(list.visible().len(), MAX_ITEMS);
        assert_eq!(list.items.len(), MAX_ITEMS + 1);
        list.items.remove(0);
        assert_eq!(list.visible().last().unwrap().text, "Extra task");
    }
}
