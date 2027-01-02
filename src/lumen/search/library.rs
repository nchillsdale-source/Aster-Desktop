//! Keep names, conditions and locations together. Rename and remove operate
//! on saved metadata even while a drive is disconnected. Only Open resolves
//! a folder or asks the browser to read it.
use super::*;

pub(super) enum Action {
    Cancel,
    New,
    Open(Box<Place>),
}

pub(super) async fn name(parent: &gtk::Window, record: Saved) -> Option<Vec<Saved>> {
    let create = record.name.is_empty();
    let (title, action) = if create {
        ("Save Search", "Save")
    } else {
        ("Rename Search", "Rename")
    };
    let dialog = heading(
        parent,
        "lumen-search-name",
        title,
        (420, -1),
        &[
            (tr("Cancel"), Response::Cancel),
            (tr(action), Response::Accept),
        ],
    );
    let area = dialog.content_area();
    let entry = gtk::Entry::new();
    entry.set_widget_name("search-saved-name");
    entry.set_text(&record.name);
    entry.set_activates_default(true);
    ui::accessible_name(&entry, tr("Search name"));
    let label = ui::label(tr("Search name"), "caption");
    label.set_mnemonic_widget(Some(&entry));
    area.add(&label);
    area.add(&entry);
    // A tiled compositor may keep the initial size of this prompt even
    // when an error wraps. Reserve three text lines above the buttons.
    let stack = gtk::Stack::new();
    let summary = ui::vbox(4);
    details(&summary, &record);
    let warning = alert();
    stack.set_height_request(
        warning
            .create_pango_layout(Some("Ag\nAg\nAg"))
            .pixel_size()
            .1,
    );
    stack.add_named(&summary, "summary");
    stack.add_named(&warning, "warning");
    stack.set_visible_child_name("summary");
    entry.connect_changed(
        glib::clone!(@weak stack=>move |_|stack.set_visible_child_name("summary")),
    );
    area.add(&stack);
    dialog.set_default_response(Response::Accept);
    entry.grab_focus();
    entry.select_region(0, -1);
    let result = loop {
        if view::dialog_response(&dialog).await != Response::Accept {
            break None;
        }
        let name = entry.text().trim().to_owned();
        let change = if create {
            Change::Add(Saved {
                name,
                ..record.clone()
            })
        } else {
            Change::Rename(record.clone(), name)
        };
        busy(&dialog, true);
        let update = store::update(change).await;
        if !dialog.is_mapped() {
            break None;
        }
        busy(&dialog, false);
        match update {
            Ok(list) => break Some(list),
            Err(why) => {
                warning.set_text(tr(why));
                stack.set_visible_child_name("warning");
                entry.grab_focus();
                entry.select_region(0, -1);
            }
        }
    };
    if dialog.is_mapped() {
        dialog.close();
    }
    result
}

async fn remove(parent: &gtk::Window, record: &Saved) -> bool {
    let dialog = heading(
        parent,
        "lumen-search-remove",
        "Remove Saved Search?",
        (420, -1),
        &[
            (tr("Cancel"), Response::Cancel),
            (tr("Remove"), Response::Reject),
        ],
    );
    dialog.set_default_response(Response::Cancel);
    let area = dialog.content_area();
    area.add(&ui::paragraph(&record.name, "title"));
    area.add(&ui::paragraph(
        tr("Only this saved search will be removed. Your files stay in place."),
        "caption",
    ));
    let response = view::dialog_response(&dialog).await;
    if dialog.is_mapped() {
        dialog.close();
    }
    response == Response::Reject
}

fn details(container: &gtk::Box, record: &Saved) {
    let summary = record.detail();
    if !summary.is_empty() {
        container.add(&ui::short(&summary, "caption", 42));
    }
    let root = ui::short(
        &crate::file_search::display_path(&record.root.path),
        "caption",
        42,
    );
    root.set_ellipsize(pango::EllipsizeMode::Middle);
    root.set_tooltip_text(Some(&display(&record.root.path)));
    container.add(&root);
}

fn populate(dialog: &gtk::Dialog, rows: &gtk::Box, entries: &[Saved]) -> Vec<[gtk::Button; 3]> {
    let mut controls = Vec::with_capacity(entries.len());
    for child in rows.children() {
        rows.remove(&child);
    }
    if entries.is_empty() {
        rows.add(&ui::paragraph(
            tr("No saved searches yet. Choose Filters and then Save Search to keep a search here."),
            "caption",
        ));
    }
    for (index, record) in entries.iter().enumerate() {
        let row = ui::hbox(5);
        let open = gtk::Button::new();
        open.style_context().add_class("secondary");
        open.set_widget_name(&format!("search-saved-open-{index}"));
        let text = ui::vbox(3);
        let detail = format!("{} · {}", record.detail(), display(&record.root.path));
        text.add(&ui::short(&record.name, "title", 32));
        details(&text, record);
        open.add(&text);
        open.set_tooltip_text(Some(&format!("{}\n{detail}", record.name)));
        ui::accessible_name(
            &open,
            &format!("{} · {} · {detail}", tr("Open"), record.name),
        );
        row.pack_start(&open, true, true, 0);
        let rename = ui::icon_button(
            "document-edit-symbolic",
            &format!("{} · {}", tr("Rename"), record.name),
        );
        rename.set_widget_name(&format!("search-saved-rename-{index}"));
        let delete = ui::icon_button(
            "edit-delete-symbolic",
            &format!("{} · {}", tr("Remove"), record.name),
        );
        delete.set_widget_name(&format!("search-saved-remove-{index}"));
        row.add(&rename);
        row.add(&delete);
        for (offset, b) in [&open, &rename, &delete].into_iter().enumerate() {
            let id = (3 * index + offset) as u16;
            b.connect_clicked(
                glib::clone!(@weak dialog=>move |_|dialog.response(Response::Other(id))),
            );
        }
        rows.add(&row);
        controls.push([open, rename, delete]);
    }
    rows.show_all();
    controls
}

pub(super) async fn show(parent: &gtk::Window, allow_new: bool) -> Action {
    let dialog = heading(
        parent,
        "lumen-saved-list",
        "Saved Searches",
        (520, 410),
        &[(tr("Close"), Response::Cancel)],
    );
    if allow_new {
        dialog.add_button(tr("New Search…"), Response::Accept);
    }
    let area = dialog.content_area();
    area.add(&ui::paragraph(
        tr("Select a search to run it again. Relative dates update when you open it."),
        "caption",
    ));
    let rows = ui::vbox(6);
    area.pack_start(&ui::scroll(&rows), true, true, 0);
    let warning = alert();
    warning.set_no_show_all(true);
    area.add(&warning);
    let mut entries = match store::list().await {
        Ok(entries) => entries,
        Err(why) => {
            warning.set_text(tr(why));
            warning.show();
            Vec::new()
        }
    };
    if !parent.is_mapped() {
        return Action::Cancel;
    }
    let mut controls = if warning.is_visible() {
        Vec::new()
    } else {
        populate(&dialog, &rows, &entries)
    };
    let selected = loop {
        let response = view::dialog_response(&dialog).await;
        let id = match response {
            Response::Accept if allow_new => break Action::New,
            Response::Other(i) => i as usize,
            _ => break Action::Cancel,
        };
        let Some(record) = entries.get(id / 3).cloned() else {
            continue;
        };
        warning.hide();
        let changed = match id % 3 {
            0 => {
                busy(&dialog, true);
                let result = store::open(record).await;
                if !dialog.is_mapped() {
                    break Action::Cancel;
                }
                busy(&dialog, false);
                match result {
                    Ok(place) => break Action::Open(Box::new(place)),
                    Err(why) => Err(why),
                }
            }
            1 => Ok(name(dialog.upcast_ref(), record).await),
            _ => {
                if remove(dialog.upcast_ref(), &record).await {
                    busy(&dialog, true);
                    let result = store::update(Change::Remove(record)).await;
                    busy(&dialog, false);
                    result.map(Some)
                } else {
                    Ok(None)
                }
            }
        };
        if !dialog.is_mapped() {
            break Action::Cancel;
        }
        // Disabling the contents during I/O clears GTK's focus. Keep the
        // exact action on failure or cancel. Never put focus on Remove
        // after a successful deletion, where a repeat could delete more.
        let (row, column) = match changed {
            Ok(Some(next)) => {
                entries = next;
                controls = populate(&dialog, &rows, &entries);
                ((id / 3).min(entries.len().saturating_sub(1)), 0)
            }
            Ok(None) => (id / 3, id % 3),
            Err(why) => {
                warning.set_text(tr(why));
                warning.show();
                (id / 3, id % 3)
            }
        };
        if let Some(buttons) = controls.get(row) {
            buttons[column].grab_focus();
        } else if let Some(close) = dialog.widget_for_response(Response::Cancel) {
            close.grab_focus();
        }
    };
    if dialog.is_mapped() {
        dialog.close();
    }
    selected
}
