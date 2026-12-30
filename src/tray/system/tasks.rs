//! A local task list shared by the System Monitor and Settings. A snapshot
//! stays still while the user selects a specific process. Only the review's
//! explicit, mapped End Task button can request termination.
pub(super) mod process;

use super::size;
use crate::{locale::tr, shell::Shell, ui};
use glib::clone;
use gtk::prelude::*;
use process::{Identity, Review, Snapshot};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

struct WindowWatch {
    host: glib::WeakRef<gtk::Window>,
    active: glib::SignalHandlerId,
    focus: Option<glib::SignalHandlerId>,
}

/// A refresh can finish safely in the background. A review must be lost
/// immediately, including a check whose pidfd has not arrived yet.
#[derive(Default)]
struct Requests {
    refresh: Cell<u64>,
    review: RefCell<Option<Rc<()>>>,
}

impl Requests {
    fn next_refresh(&self) -> u64 {
        let next = self.refresh.get().wrapping_add(1);
        self.refresh.set(next);
        next
    }

    // Workers and buttons receive only weak tickets. Replacing or dropping
    // the one owner revokes all pending callbacks, even after a quick remap.
    fn begin_review(&self) -> Weak<()> {
        let owner = Rc::new(());
        let ticket = Rc::downgrade(&owner);
        self.review.replace(Some(owner));
        ticket
    }

    fn cancel_review(&self) {
        self.review.take();
    }
}

struct Page {
    shell: Weak<Shell>,
    window_watch: RefCell<Option<WindowWatch>>,
    stack: glib::WeakRef<gtk::Stack>,
    list: gtk::Box,
    search: gtk::SearchEntry,
    refresh: gtk::Button,
    table: gtk::TreeView,
    rows: gtk::ListStore,
    status: gtk::Label,
    end: gtk::Button,
    data: RefCell<Snapshot>,
    requests: Requests,
}

pub(super) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    stack.style_context().add_class("task-manager");
    stack.set_homogeneous(false);
    stack.set_vexpand(true);
    let list = ui::vbox(8);
    let header = ui::hbox(8);
    let search = gtk::SearchEntry::new();
    search.set_widget_name("task-search");
    search.style_context().add_class("aster-search");
    search.set_placeholder_text(Some(tr("Filter by name or PID")));
    ui::accessible_name(&search, tr("Filter tasks by name or process ID"));
    let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh Tasks"));
    refresh.set_widget_name("task-refresh");
    header.pack_start(&search, true, true, 0);
    header.add(&refresh);
    list.add(&header);

    let (table, rows) = table();
    let scroll = ui::scroll(&table);
    // The full list may have just 150 logical pixels under a large Dock.
    // Keep the actions reachable and leave the table room for a whole row.
    scroll.set_min_content_height(72);
    // Start compact so the first size request already fits on a short
    // desktop. Relax spacing after GTK has allocated the actual page.
    stack.style_context().add_class("compact");
    list.set_spacing(4);
    stack.connect_size_allocate(clone!(@weak list => move |stack, size| {
        let compact = size.height() < 200;
        let style = stack.style_context();
        if compact != style.has_class("compact") {
            glib::idle_add_local_once(clone!(@weak stack, @weak list => move || {
                let style = stack.style_context();
                if stack.allocated_height() < 200 {
                    style.add_class("compact");
                    list.set_spacing(4);
                } else {
                    style.remove_class("compact");
                    list.set_spacing(8);
                }
            }));
        }
    }));
    list.pack_start(&scroll, true, true, 0);

    let footer = ui::hbox(8);
    let status = ui::paragraph(tr("Reading tasks…"), "caption");
    status.set_lines(2);
    status.set_ellipsize(pango::EllipsizeMode::End);
    status.connect_label_notify(|label| label.set_tooltip_text(Some(&label.text())));
    status.set_widget_name("task-status");
    if let Some(info) = status.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    let end = ui::button(tr("End Task…"), "danger");
    end.set_widget_name("task-end");
    end.set_sensitive(false);
    end.set_valign(gtk::Align::Center);
    footer.pack_start(&status, true, true, 0);
    footer.add(&end);
    list.add(&footer);
    stack.add_named(&list, "list");

    let page = Rc::new(Page {
        shell: Rc::downgrade(shell),
        window_watch: RefCell::default(),
        stack: stack.downgrade(),
        list,
        search,
        refresh,
        table,
        rows,
        status,
        end,
        data: RefCell::default(),
        requests: Requests::default(),
    });
    page.search
        .connect_changed(clone!(@weak page => move |_| page.filter()));
    page.search
        .connect_activate(clone!(@weak page => move |_| page.first()));
    page.search.connect_key_press_event(
        clone!(@weak page => @default-return glib::Propagation::Proceed, move |_, event| {
            if event.keyval() == gdk::keys::constants::Down {
                page.first();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }),
    );
    page.table
        .selection()
        .connect_changed(clone!(@weak page => move |_| page.describe()));
    page.refresh
        .connect_clicked(clone!(@weak page => move |button| {
            if button.is_mapped() && button.is_sensitive() { page.load(None); }
        }));
    page.end
        .connect_clicked(clone!(@weak page => move |button| {
            if button.is_mapped() && button.is_sensitive() { page.prepare(); }
        }));
    stack.connect_unmap(clone!(@weak page => move |_| page.unmap()));
    // Only the root retains the state. Workers and children use weak handles.
    stack.connect_map(move |stack| page.map(stack));
    stack.upcast()
}

// Display strings and numeric sort keys are separate. The last column
// identifies a row in this snapshot, independent of filtering and ordering.
const KEY: i32 = 6;

fn table() -> (gtk::TreeView, gtk::ListStore) {
    use gtk::prelude::TreeViewColumnExt as Column;
    let rows = gtk::ListStore::new(&[
        String::static_type(),
        i32::static_type(),
        String::static_type(),
        String::static_type(),
        i64::static_type(),
        u64::static_type(),
        u32::static_type(),
    ]);
    let tree = gtk::TreeView::with_model(&rows);
    tree.set_widget_name("task-list");
    ui::accessible_name(
        &tree,
        tr("Your tasks, sortable by name, PID, CPU or memory"),
    );
    tree.selection().set_mode(gtk::SelectionMode::Single);
    tree.set_enable_search(false);
    for (text, field, sort, help) in [
        ("Task", 0, 0, "Process name"),
        ("PID", 1, 1, "Process ID"),
        (
            "CPU",
            2,
            4,
            "Recent processor use. 100% is one logical CPU.",
        ),
        ("Memory", 3, 5, "Resident memory, including shared pages"),
    ] {
        let col = gtk::TreeViewColumn::new();
        col.set_title(tr(text));
        col.set_sort_column_id(sort);
        let cell = gtk::CellRendererText::new();
        cell.set_padding(6, 12);
        if field == 0 {
            col.set_expand(true);
            col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            col.set_fixed_width(78);
            cell.set_ellipsize(pango::EllipsizeMode::End);
        } else {
            CellRendererExt::set_alignment(&cell, 1., 0.5);
            col.set_alignment(1.);
        }
        Column::pack_start(&col, &cell, true);
        Column::add_attribute(&col, &cell, "text", field);
        tree.append_column(&col);
        if let Some(header) = col.button() {
            header.set_tooltip_text(Some(tr(help)));
        }
    }
    rows.set_sort_column_id(gtk::SortColumn::Index(5), gtk::SortType::Descending);
    (tree, rows)
}

// Use the visible sort order for names and partial PID searches. A complete
// PID always wins, even when a larger process contains the same digits.
fn preferred_row(term: &str, mut pids: impl Iterator<Item = i32>) -> i32 {
    term.trim()
        .parse::<i32>()
        .ok()
        .and_then(|pid| pids.position(|candidate| candidate == pid))
        .unwrap_or(0) as i32
}

impl Page {
    fn foreground(&self) -> bool {
        self.shell
            .upgrade()
            .zip(self.stack.upgrade())
            .is_some_and(|(shell, stack)| shell.in_front(&stack))
            && self
                .window_watch
                .borrow()
                .as_ref()
                .and_then(|watch| watch.host.upgrade())
                .is_some_and(|host| host.is_active())
    }

    fn activity(&self) {
        if self.requests.review.borrow().is_some() && !self.foreground() {
            self.dismiss();
            self.status.set_text(tr("Task review canceled."));
        }
    }

    fn map(self: &Rc<Self>, stack: &gtk::Stack) {
        // Wayland can keep a minimized Settings window mapped. Track the
        // host's activation as well as tool changes on a shared host.
        if let Some(host) = stack
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        {
            let active = host
                .connect_is_active_notify(clone!(@weak self as page => move |_| page.activity()));
            let focus = self.shell.upgrade().filter(|shell| !shell.nested).map(|_| {
                host.connect_set_focus(clone!(@weak self as page => move |_, _| page.activity()))
            });
            self.window_watch.replace(Some(WindowWatch {
                host: host.downgrade(),
                active,
                focus,
            }));
        }
        self.load(None);
    }

    fn unmap(&self) {
        self.requests.next_refresh();
        if let Some(watch) = self.window_watch.take() {
            if let Some(host) = watch.host.upgrade() {
                host.disconnect(watch.active);
                if let Some(focus) = watch.focus {
                    host.disconnect(focus);
                }
            }
        }
        self.dismiss();
    }

    fn load(self: &Rc<Self>, request: Option<Review>) {
        let generation = self.requests.next_refresh();
        self.refresh.set_sensitive(false);
        self.end.set_sensitive(false);
        self.table.selection().unselect_all();
        self.data.take();
        self.rows.clear();
        self.status.set_text(tr(if request.is_some() {
            "Requesting exit…"
        } else {
            "Reading tasks…"
        }));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                let outcome = request.map(|review| review.end().unwrap_or_else(|err| err));
                (outcome, process::snapshot())
            })
            .await;
            let Some(page) = weak
                .upgrade()
                .filter(|p| p.requests.refresh.get() == generation && p.list.is_mapped())
            else {
                return;
            };
            page.refresh.set_sensitive(true);
            match result {
                Ok((outcome, Ok(data))) => {
                    page.data.replace(data);
                    page.filter();
                    if let Some(message) = outcome {
                        page.status.set_text(tr(message));
                    }
                }
                Ok((outcome, Err(error))) => page.status.set_text(tr(outcome.unwrap_or(error))),
                Err(_) => page
                    .status
                    .set_text(tr("Couldn’t read tasks. Try Refresh.")),
            }
        });
    }

    fn filter(&self) {
        if !self.refresh.is_sensitive() {
            return;
        }
        self.table.selection().unselect_all();
        self.rows.clear();
        let term = self.search.text().trim().to_lowercase();
        for (index, task) in self.data.borrow().tasks.iter().enumerate() {
            if !task.matches(&term) {
                continue;
            }
            let cpu = task.cpu.map_or_else(|| "—".into(), |n| format!("{n}%"));
            let sort_cpu = task.cpu.map_or(-1, i64::from);
            self.rows.insert_with_values(
                None,
                &[
                    (0, &task.id.name),
                    (1, &task.id.pid),
                    (2, &cpu),
                    (3, &size(task.bytes)),
                    (4, &sort_cpu),
                    (5, &task.bytes),
                    (KEY as u32, &(index as u32)),
                ],
            );
        }
        self.describe();
    }

    fn first(&self) {
        if self.rows.iter_first().is_some() {
            self.table.grab_focus();
            let pids = (0..self.rows.iter_n_children(None)).map(|i| {
                self.rows
                    .iter_nth_child(None, i)
                    .and_then(|iter| self.rows.value(&iter, 1).get::<i32>().ok())
                    .unwrap_or_default()
            });
            let row = preferred_row(&self.search.text(), pids);
            let first = gtk::TreePath::from_indicesv(&[row]);
            TreeViewExt::set_cursor(&self.table, &first, gtk::TreeViewColumn::NONE, false);
        }
    }

    fn selected(&self) -> Option<(Identity, bool)> {
        let (model, iter) = self.table.selection().selected()?;
        let index = model.value(&iter, KEY).get::<u32>().ok()? as usize;
        let data = self.data.borrow();
        let task = data.tasks.get(index)?;
        Some((task.id.clone(), task.protected))
    }

    fn describe(&self) {
        if !self.refresh.is_sensitive() {
            return;
        }
        let selected = self.selected();
        let data = self.data.borrow();
        let allowed = !data.read_only && process::allowed();
        self.end
            .set_sensitive(allowed && matches!(selected, Some((_, false))));
        let count = self.rows.iter_n_children(None);
        let message = match selected {
            None if count == 0 && self.search.text().is_empty() => tr("No tasks available.").into(),
            None if count == 0 => tr("No matching tasks.").into(),
            _ if data.read_only => tr("Read only · Can’t verify the session.").into(),
            _ if !allowed => tr("Sign in to Aster to end tasks.").into(),
            Some((_, true)) => tr("Protected session task").into(),
            Some((id, false)) => format!("{} · PID {}", id.name, id.pid),
            None if data.limited => {
                tr("{count} shown · partial list").replace("{count}", &count.to_string())
            }
            None if count == 1 => tr("1 task").into(),
            None => tr("{count} tasks").replace("{count}", &count.to_string()),
        };
        self.status.set_text(&message);
    }

    fn prepare(self: &Rc<Self>) {
        if !self.foreground() || self.data.borrow().read_only || !process::allowed() {
            return;
        }
        let Some((id, false)) = self.selected() else {
            return;
        };
        let ticket = self.requests.begin_review();
        self.list.set_sensitive(false);
        self.status.set_text(tr("Checking task…"));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || Review::prepare(id)).await;
            let Some(page) = weak.upgrade().filter(|_| ticket.upgrade().is_some()) else {
                return;
            };
            if !page.foreground() {
                page.activity();
                return;
            }
            page.list.set_sensitive(true);
            page.describe();
            let message = match result {
                Ok(Ok(review)) if page.selected() == Some((review.id.clone(), false)) => {
                    page.review(review, ticket);
                    return;
                }
                Ok(Err(error)) => error,
                _ => "Couldn’t verify this task. Try Refresh.",
            };
            page.dismiss();
            page.status.set_text(tr(message));
        });
    }

    fn dismiss(&self) {
        self.requests.cancel_review();
        self.list.set_sensitive(true);
        if let Some(stack) = self.stack.upgrade() {
            if let Some(old) = stack.child_by_name("review") {
                stack.set_visible_child_name("list");
                stack.remove(&old);
            }
        }
    }

    fn review(self: &Rc<Self>, review: Review, ticket: Weak<()>) {
        if ticket.upgrade().is_none() || !self.foreground() {
            self.activity();
            return;
        }
        let Some(stack) = self.stack.upgrade() else {
            return;
        };
        let card = ui::vbox(8);
        card.set_valign(gtk::Align::Center);
        let question = tr("End {name} (PID {pid})?")
            .replace("{pid}", &review.id.pid.to_string())
            .replace("{name}", &review.id.name);
        let warning = tr("Unsaved work in this task may be lost.");
        card.add(&ui::paragraph(&question, "pref-title"));
        card.add(&ui::paragraph(warning, "pref-help"));
        let actions = ui::hbox(8);
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.set_widget_name("task-cancel");
        if let Some(info) = cancel.accessible() {
            info.set_description(&format!("{question} {warning}"));
        }
        ui::picker::bind_cancel(&cancel);
        let confirm = ui::button(tr("End Task"), "danger");
        confirm.set_widget_name("task-confirm");
        ui::accessible_name(&confirm, &question);
        actions.add(&cancel);
        actions.add(&confirm);
        card.add(&actions);
        cancel.connect_clicked(clone!(@weak self as page => move |button| {
            if button.is_mapped() {
                page.dismiss();
                page.table.grab_focus();
            }
        }));
        // A fresh button owns this review. A delayed activation can never
        // act on another selection, or consume the same approval twice.
        let pending = RefCell::new(Some(review));
        confirm.connect_clicked(clone!(@weak self as page => move |button| {
            if !button.is_mapped() || !button.is_sensitive() || ticket.upgrade().is_none() {
                return;
            }
            if !page.foreground() {
                page.activity();
                return;
            }
            if let Some(review) = pending.take() {
                page.dismiss();
                page.load(Some(review));
                page.search.grab_focus();
            }
        }));
        let viewport = ui::scroll(&card);
        viewport.set_propagate_natural_height(true);
        stack.add_named(&viewport, "review");
        viewport.show_all();
        stack.set_visible_child_name("review");
        cancel.grab_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_pid_wins_over_sort_order_and_substring_matches() {
        for (rows, expected) in [([1800, 800, 8003], 1), ([8003, 1800, 800], 2)] {
            assert_eq!(preferred_row(" 800 ", rows.into_iter()), expected);
            assert_eq!(preferred_row("80", rows.into_iter()), 0);
            assert_eq!(preferred_row("editor", rows.into_iter()), 0);
        }
    }

    #[test]
    fn losing_focus_retires_review_without_stranding_an_independent_refresh() {
        let work = Requests::default();
        let fresh = work.next_refresh();
        let pending = work.begin_review();
        work.cancel_review();
        assert!(pending.upgrade().is_none());
        assert_eq!(work.refresh.get(), fresh);
        let reopened = work.begin_review();
        assert!(pending.upgrade().is_none());
        assert!(reopened.upgrade().is_some());
        work.cancel_review();
        work.next_refresh();
        assert!(reopened.upgrade().is_none());
        assert_ne!(work.refresh.get(), fresh);
    }
}
