//! An in-memory collection of references, never file data or clipboard state.
use super::*;
use operations::Stamp;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

const LIMIT: usize = 1_000;
type Entry = (PathBuf, Stamp);
thread_local! {
    static ITEMS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn count() -> usize {
    ITEMS.with_borrow(Vec::len)
}

/// Forget moved or trashed sources and their descendants, including those
/// moved in another window. Failed or cancelled moves keep their entries.
pub(super) fn retire<'a>(gone: impl Iterator<Item = &'a PathBuf>) {
    ITEMS.with_borrow_mut(|items| {
        if items.is_empty() {
            return;
        }
        let roots: HashSet<&Path> = gone.map(PathBuf::as_path).collect();
        items.retain(|(path, _)| !path.ancestors().any(|p| roots.contains(p)));
    });
}

fn collect(items: &mut Vec<Entry>, additions: Vec<Entry>) -> bool {
    // Re-adding a path updates its stamp after an explicit new selection.
    // Reject over-capacity gestures as a unit instead of silently dropping files.
    let mut index = items
        .iter()
        .enumerate()
        .map(|(i, (p, _))| (p.clone(), i))
        .collect::<HashMap<_, _>>();
    if items.len()
        + additions
            .iter()
            .filter(|(p, _)| !index.contains_key(p))
            .count()
        > LIMIT
    {
        return false;
    }
    for (path, stamp) in additions {
        if let Some(&i) = index.get(&path) {
            items[i].1 = stamp;
        } else {
            index.insert(path.clone(), items.len());
            items.push((path, stamp));
        }
    }
    true
}

pub(super) fn add(browser: &Rc<Browser>, paths: Vec<PathBuf>) {
    let Some(rows) = browser.captured_items(&paths) else {
        browser.notice(tr("Select items outside the Recycle Bin."));
        return;
    };
    if !ITEMS.with_borrow_mut(|items| collect(items, rows)) {
        browser.notice(tr(
            "The shelf holds up to 1,000 items. Remove some and try again.",
        ));
    } else if count() == 1 {
        browser.notice(tr("File Shelf  ·  1 item"));
    } else {
        browser
            .notice(&tr("File Shelf  ·  {count} items").replace("{count}", &count().to_string()));
    }
}

/// A modal shows one immutable selection snapshot until the user removes
/// entries. Another window can finish moving files while it is open; never
/// silently replace the selection or include new arrivals in a transfer.
struct Viewer {
    rows: RefCell<Vec<Entry>>,
    table: gtk::TreeView,
    store: gtk::ListStore,
    pages: gtk::Stack,
    status: gtk::Label,
    remove: gtk::Button,
    all: gtk::Button,
    copy: gtk::Widget,
    moving: gtk::Widget,
    destination: Option<Stamp>,
}

impl Viewer {
    fn selected(&self) -> Vec<Entry> {
        let rows = self.rows.borrow();
        self.table
            .selection()
            .selected_rows()
            .0
            .iter()
            .filter_map(|p| rows.get(*p.indices().first()? as usize).cloned())
            .collect()
    }

    fn update(&self) {
        let selected = self.table.selection().count_selected_rows().max(0) as usize;
        let count = self.rows.borrow().len();
        self.remove.set_sensitive(selected > 0);
        self.all.set_sensitive(selected < count);
        let transfer = self.destination.is_some() && selected > 0;
        self.copy.set_sensitive(transfer);
        self.moving.set_sensitive(transfer);
        self.status.set_text(
            &tr("{selected} of {count} selected")
                .replace("{selected}", &selected.to_string())
                .replace("{count}", &count.to_string()),
        );
    }

    fn render(&self, select_all: bool) {
        self.store.clear();
        let rows = ITEMS.with_borrow(Clone::clone);
        for (path, _) in &rows {
            let parent = path.parent().map(display).unwrap_or_default();
            let name = basename(path);
            let tooltip = glib::markup_escape_text(&display(path));
            self.store
                .insert_with_values(None, &[(0, &name), (1, &parent), (2, &tooltip)]);
        }
        self.pages
            .set_visible_child_name(if rows.is_empty() { "empty" } else { "list" });
        self.rows.replace(rows);
        if select_all {
            self.table.selection().select_all();
        }
        self.update();
    }

    fn remove_selected(&self) {
        let selected = self.selected();
        let remove = selected.into_iter().collect::<HashMap<_, _>>();
        ITEMS.with_borrow_mut(|items| {
            items.retain(|(path, stamp)| remove.get(path) != Some(stamp));
        });
        // No automatic reselection after a removal. Repeated Delete must
        // never remove rows the user did not choose.
        self.render(false);
        if self.rows.borrow().is_empty() {
            if let Some(dialog) = self
                .table
                .toplevel()
                .and_then(|w| w.downcast::<gtk::Dialog>().ok())
            {
                if let Some(close) = dialog.widget_for_response(gtk::ResponseType::Close) {
                    close.grab_focus();
                }
            }
        } else {
            self.table.grab_focus();
            self.table.selection().unselect_all();
        }
    }
}

pub(super) fn show(browser: &Rc<Browser>) {
    use gtk::ResponseType;
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    let dir = browser.physical(&browser.folder());
    let generation = browser.navigation.get();
    let in_bin = browser.trash() || operations::in_bin(&dir, &operations::trash_root());
    let stamp = browser
        .listing
        .borrow()
        .folder_stamp
        .filter(|_| !in_bin && browser.loaded.get());
    let dialog = view::dialog(
        &parent,
        tr("File Shelf"),
        "edit-paste-symbolic",
        (672, 472),
        &[
            (tr("Close"), ResponseType::Close),
            (tr("Move Here…"), ResponseType::Apply),
            (tr("Copy Here"), ResponseType::Accept),
        ],
    );
    dialog.set_widget_name("lumen-shelf");
    dialog.set_default_response(ResponseType::Close);
    let copy = dialog
        .widget_for_response(ResponseType::Accept)
        .expect("copy button");
    let moving = dialog
        .widget_for_response(ResponseType::Apply)
        .expect("move button");
    copy.style_context().add_class("primary");
    copy.set_widget_name("lumen-shelf-copy");
    moving.set_widget_name("lumen-shelf-move");
    let area = dialog.content_area();
    let body = ui::vbox(9);
    body.set_border_width(6);
    let destination = if stamp.is_some() {
        ui::paragraph(
            &tr("Destination  ·  {folder}").replace("{folder}", &display(&dir)),
            "title",
        )
    } else if !in_bin {
        ui::paragraph(tr("Cannot check the destination."), "lumen-notice-text")
    } else {
        ui::paragraph(
            tr("Open a folder outside the Recycle Bin to copy or move items."),
            "lumen-notice-text",
        )
    };
    destination.set_selectable(true);
    let dest_scroll = ui::scroll(&destination);
    dest_scroll.set_max_content_height(84);
    dest_scroll.set_propagate_natural_height(true);
    body.add(&dest_scroll);
    body.add(&ui::paragraph(
        tr("The shelf clears when all Lumen windows close. Removing an item here keeps the original."),
        "muted",
    ));
    let (table, store) = batch::file_table(
        "lumen-shelf-items",
        tr("Shelf Items"),
        &[("Name", 158), ("Folder", 188)],
    );
    let selection = table.selection();
    selection.set_mode(gtk::SelectionMode::Multiple);
    let scroll = ui::scroll(&table);
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(145);
    let pages = gtk::Stack::new();
    pages.add_named(&scroll, "list");
    let empty = ui::paragraph(
        tr("Select files or folders and choose Add to Shelf. Then open the destination folder and return here."),
        "muted",
    );
    empty.set_halign(gtk::Align::Center);
    pages.add_named(&empty, "empty");
    pages.show_all();
    body.pack_start(&pages, true, true, 0);

    let actions = ui::hbox(8);
    let status = ui::label("", "caption");
    status.set_widget_name("lumen-shelf-count");
    status.set_line_wrap(true);
    status.set_line_wrap_mode(pango::WrapMode::WordChar);
    let all = ui::button(tr("Select All"), "secondary");
    all.set_widget_name("lumen-shelf-all");
    let remove = ui::button(tr("Remove from Shelf"), "secondary");
    remove.set_widget_name("lumen-shelf-remove");
    actions.pack_start(&status, true, true, 0);
    actions.add(&all);
    actions.add(&remove);
    body.add(&actions);
    area.pack_start(&ui::scroll(&body), true, true, 0);
    let viewer = Rc::new(Viewer {
        rows: RefCell::default(),
        table,
        store,
        pages,
        status,
        remove,
        all,
        copy,
        moving,
        destination: stamp,
    });
    selection.connect_changed(glib::clone!(@weak viewer => move |_| viewer.update()));
    viewer.all.connect_clicked(move |_| selection.select_all());
    viewer
        .remove
        .connect_clicked(glib::clone!(@weak viewer => move |_| viewer.remove_selected()));
    viewer.table.connect_key_press_event(
        glib::clone!(@weak viewer => @default-return glib::Propagation::Proceed, move |_,key|{
            if key.keyval()==gdk::keys::constants::Delete && viewer.remove.is_sensitive() {
                viewer.remove_selected();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }),
    );
    viewer.render(true);
    if let Some(close) = dialog.widget_for_response(ResponseType::Close) {
        close.grab_focus();
    }
    let owner = Rc::downgrade(browser);
    glib::spawn_future_local(async move {
        let response = view::dialog_response(&dialog).await;
        // Escape, the title-bar close button and parent destruction can
        // destroy the TreeView before the response future resumes. GTK's
        // selection is valid only for actions on a live dialog.
        if !dialog.is_mapped() || matches!(response, ResponseType::DeleteEvent | ResponseType::None)
        {
            return;
        }
        if !matches!(response, ResponseType::Accept | ResponseType::Apply) {
            dialog.close();
            return;
        }
        let selected = viewer.selected();
        dialog.close();
        let Some(folder) = viewer.destination else {
            return;
        };
        if selected.is_empty() {
            return;
        }
        let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
            return;
        };
        if browser.navigation.get() != generation
            || browser.physical(&browser.folder()) != dir
            || browser.trash()
            || browser
                .listing
                .borrow()
                .folder_stamp
                .is_none_or(|current| current.id != folder.id)
        {
            browser.notice(tr("The destination changed. Open the shelf again."));
            return;
        }
        let paths = selected.iter().map(|(p, _)| p.clone()).collect();
        let stamps = selected.into_iter().collect::<operations::Cut>();
        let current = ITEMS.with_borrow(|items| {
            items
                .iter()
                .filter(|(p, s)| stamps.get(p) == Some(s))
                .count()
        });
        if current != stamps.len() {
            browser.notice(tr("The shelf changed. Open it again."));
            return;
        }
        if !browser.operations.transfer_checked(
            paths,
            dir,
            response == ResponseType::Apply,
            stamps,
            folder,
        ) {
            browser.notice(tr("Wait for the current operation to finish."));
        }
    });
}
