//! Batch rename previews and file shelf actions are anchored to the rows
//! visible at invocation, including their identity and display order.
use super::*;
use operations::Stamp;
use std::collections::HashSet;

impl Browser {
    /// Capture in display order. GTK's icon view reports a selection in
    /// reverse order on some themes; numbering must match the visible list.
    pub(super) fn captured_items(&self, paths: &[PathBuf]) -> Option<Vec<(PathBuf, Stamp)>> {
        if self.closed.get() || self.trash() || paths.is_empty() || paths.len() > listing::PAGE {
            return None;
        }
        let requested = paths.iter().collect::<HashSet<_>>();
        let trash = operations::trash_root();
        let rows = self
            .listing
            .borrow()
            .entries
            .iter()
            .skip(self.page.get() * listing::PAGE)
            .take(listing::PAGE)
            .filter(|entry| requested.contains(&entry.path))
            .filter(|entry| !operations::in_bin(&entry.path, &trash))
            .map(|entry| (self.physical(&entry.path), entry.stamp))
            .filter(|(path, _)| path.is_absolute() && !operations::in_bin(path, &trash))
            .collect::<Vec<_>>();
        (rows.len() == paths.len()).then_some(rows)
    }
}

mod apply;
mod editor;
#[cfg(test)]
pub(super) mod fixture;
mod plan;
#[cfg(test)]
mod tests;

use gtk::ResponseType;

/// Native keyboard navigation and accessible column headers for both the
/// live rename preview and the file shelf. The last field is a tooltip
/// containing the full paths as escaped plain text.
pub(super) fn file_table(
    id: &str,
    name: &str,
    columns: &[(&str, i32)],
) -> (gtk::TreeView, gtk::ListStore) {
    use gtk::prelude::TreeViewColumnExt as Column;
    let store = gtk::ListStore::new(&vec![String::static_type(); columns.len() + 1]);
    let table = gtk::TreeView::with_model(&store);
    table.set_widget_name(id);
    ui::accessible_name(&table, name);
    table.set_tooltip_column(columns.len() as i32);
    table.set_search_column(0);
    for (i, (title, width)) in columns.iter().enumerate() {
        let column = gtk::TreeViewColumn::new();
        column.set_title(tr(title));
        column.set_resizable(true);
        column.set_expand(true);
        column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        column.set_min_width(72);
        column.set_fixed_width(*width);
        let label = gtk::CellRendererText::new();
        label.set_ellipsize(if *title == "Status" {
            pango::EllipsizeMode::End
        } else {
            pango::EllipsizeMode::Middle
        });
        label.set_padding(9, 7);
        Column::pack_start(&column, &label, true);
        Column::add_attribute(&column, &label, "text", i as i32);
        table.append_column(&column);
    }
    table.set_fixed_height_mode(true);
    (table, store)
}

pub(super) fn show(browser: &Rc<Browser>, paths: Vec<PathBuf>) {
    let Some(items) = browser.captured_items(&paths) else {
        browser.notice(tr("Select items outside the Recycle Bin."));
        return;
    };
    if browser.operations.busy() {
        browser.notice(tr("Wait for the current operation to finish."));
        return;
    }
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    let editor = editor::Editor::new(&parent, items);
    let generation = browser.navigation.get();
    let owner = Rc::downgrade(browser);
    glib::spawn_future_local(async move {
        let response = view::dialog_response(&editor.dialog).await;
        if !matches!(response, ResponseType::DeleteEvent | ResponseType::None) {
            editor.dialog.close();
        }
        if response != ResponseType::Accept {
            return;
        }
        let Some(changes) = editor.changes.take() else {
            return;
        };
        drop(editor);
        let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
            return;
        };
        if browser.navigation.get() != generation {
            browser.notice(tr("The folder changed. Select the items again."));
            return;
        }
        let ops = browser.operations.clone();
        let Some(cancel) = ops.begin(tr("Renaming…")) else {
            browser.notice(tr("Wait for the current operation to finish."));
            return;
        };
        ops.track_sources(&changes.iter().map(|c| c.from.clone()).collect::<Vec<_>>());
        drop(browser);
        match gio::spawn_blocking(move || apply::apply(changes, &cancel)).await {
            Ok(result) => finish(&ops, result),
            Err(_) => {
                ops.finish(
                    tr("Rename stopped. Check the affected folders."),
                    String::new(),
                );
                ops.report(operations::Report {
                    changed: true,
                    ..Default::default()
                });
            }
        }
    });
}

fn finish(ops: &Operations, outcome: apply::Outcome) {
    let mut details = String::new();
    let status = match outcome.problem {
        None if outcome.moved.len() == 1 => tr("Renamed 1 item").to_owned(),
        None => tr("Renamed {count} items").replace("{count}", &outcome.moved.len().to_string()),
        Some((path, reason)) => {
            details = format!("{}\n{}", display(&path), tr(reason));
            if outcome.unresolved.is_empty() {
                tr("Rename stopped. No names changed.").to_owned()
            } else {
                details.push_str(&format!(
                    "\n\n{}",
                    tr("Check these paths. Lumen could not restore every original name.")
                ));
                for (from, to) in &outcome.unresolved {
                    details.push_str(&format!("\n{} → {}", display(from), display(to)));
                }
                tr("Some names could not be restored. See Details.").to_owned()
            }
        }
    };
    if !outcome.moved.is_empty() {
        tags::relocate(&outcome.moved);
        shelf::retire(outcome.moved.iter().map(|(from, _)| from));
    }
    ops.finish(&status, details);
    // Also refresh after a failure. The original files may have changed
    // externally or been rolled back, updating the source stamps.
    ops.report(operations::Report {
        changed: true,
        created: outcome.moved.into_iter().map(|(_, to)| to).collect(),
    });
}
