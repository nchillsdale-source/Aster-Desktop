use super::*;

pub(in crate::lumen) fn browse(browser: &Rc<Browser>) {
    let owner = Rc::downgrade(browser);
    let epoch = browser.navigation.get();
    glib::spawn_future_local(async move {
        let data = run(Request::Read).await;
        let Some(browser) = owner
            .upgrade()
            .filter(|b| !b.closed.get() && b.navigation.get() == epoch && b.is_current())
        else {
            return;
        };
        let Ok(data) = data else {
            browser.notice(tr("Could not read the saved color tags."));
            return;
        };
        show(&browser, data);
    });
}

fn show(browser: &Rc<Browser>, data: Tags) {
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    let dialog = view::dialog(
        &parent,
        tr("Tagged Items"),
        "user-bookmarks-symbolic",
        (640, 440),
        &[
            (tr("Close"), Response::Close),
            (tr("Remove Tag"), Response::Apply),
            (tr("Show in Folder"), Response::Accept),
        ],
    );
    dialog.set_widget_name("lumen-tagged-items");
    let content = dialog.content_area();
    content.set_spacing(8);
    let filters = ui::hbox(8);
    let colors = gtk::ComboBoxText::new();
    ui::accessible_name(&colors, tr("Filter by color"));
    colors.append_text(tr("All Colors"));
    for color in Color::ALL {
        colors.append_text(color.label());
    }
    colors.set_active(Some(0));
    let search = gtk::SearchEntry::new();
    view::search_escape(&search, &dialog);
    search.set_width_chars(8);
    ui::accessible_name(&search, tr("Filter by name or folder"));
    search.style_context().add_class("aster-search");
    search.set_placeholder_text(Some(tr("Filter by name or folder")));
    filters.add(&colors);
    filters.pack_start(&search, true, true, 0);
    content.add(&filters);
    let (table, store) = batch::file_table(
        "lumen-tagged-table",
        tr("Tagged Items"),
        &[("Name", 174), ("Color", 91), ("Folder", 204)],
    );
    let scroller = ui::scroll(&table);
    scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    content.pack_start(&scroller, true, true, 0);
    let status = ui::paragraph("", "muted");
    status.set_widget_name("lumen-tags-status");
    content.add(&status);
    let data = Rc::new(RefCell::new(data));
    let rows = Rc::new(RefCell::new(Vec::<PathBuf>::new()));
    let refresh = glib::clone!(@strong data,@strong rows,@weak search,@weak colors,@weak store,@weak status=>move ||{
        let color=colors.active().and_then(|n|n.checked_sub(1)).and_then(|n|Color::ALL.get(n as usize));
        let query=search.text().to_lowercase();
        store.clear();
        let mut visible=rows.borrow_mut();
        visible.clear();
        let tags=data.borrow();
        for (path,tag) in tags.iter() {
            if color.is_some_and(|c|c!=tag){continue;}
            let full=display(path);
            if !query.is_empty() && !full.to_lowercase().contains(&query){continue;}
            let folder=display(path.parent().unwrap_or(Path::new("/")));
            store.insert_with_values(None,&[(0,&basename(path)),(1,&tag.label()),(2,&folder),(3,&glib::markup_escape_text(&full))]);
            visible.push(path.clone());
        }
        status.set_text(if tags.is_empty(){tr("Select a file or folder and press Ctrl+Shift+T to add a color tag.")}
            else if visible.is_empty(){tr("No matching tags.")}
            else{tr("Removing a tag leaves the file in place.")});
    });
    search.connect_search_changed(glib::clone!(@strong refresh=>move |_|refresh()));
    colors.connect_changed(glib::clone!(@strong refresh=>move |_|refresh()));
    let selection = table.selection();
    selection.connect_changed(glib::clone!(@weak dialog=>move |s|{
        for response in [Response::Apply,Response::Accept] {
            dialog.set_response_sensitive(response,s.selected().is_some());
        }
    }));
    for response in [Response::Apply, Response::Accept] {
        dialog.set_response_sensitive(response, false);
    }
    table.connect_row_activated(
        glib::clone!(@weak dialog=>move |_,_,_|dialog.response(Response::Accept)),
    );
    refresh();
    dialog.connect_map(glib::clone!(@weak search=>move |_|{search.grab_focus();}));
    let owner = Rc::downgrade(browser);
    glib::spawn_future_local(async move {
        loop {
            let response = view::dialog_response(&dialog).await;
            if matches!(response, Response::None | Response::DeleteEvent) {
                return;
            }
            let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
                break;
            };
            let selected = selection.selected().and_then(|(model, iter)| {
                let index = *model.path(&iter)?.indices().first()?;
                rows.borrow().get(index as usize).cloned()
            });
            match (response, selected) {
                (Response::Apply, Some(path)) => {
                    let Some(color) = data.borrow().get(&path).copied() else {
                        continue;
                    };
                    dialog.set_sensitive(false);
                    let result = run(Request::Remove(path, color)).await;
                    if browser.closed.get() || !dialog.is_mapped() {
                        return;
                    }
                    dialog.set_sensitive(true);
                    let Ok(live) = result else {
                        error(&browser);
                        break;
                    };
                    browser.apply_tags(live.clone());
                    data.replace(live);
                    refresh();
                    table.grab_focus();
                }
                (Response::Accept, Some(path)) => {
                    use std::os::unix::ffi::OsStrExt;
                    if !browser.prefs.borrow().hidden
                        && path
                            .file_name()
                            .is_some_and(|s| s.as_bytes().starts_with(b"."))
                    {
                        status.set_text(tr(
                            "Press Ctrl+H in Lumen to show hidden files before opening this tag.",
                        ));
                        continue;
                    }
                    let item = path.clone();
                    dialog.set_sensitive(false);
                    let available =
                        gio::spawn_blocking(move || fs::symlink_metadata(&item).is_ok())
                            .await
                            .unwrap_or_default();
                    if browser.closed.get() || !dialog.is_mapped() {
                        return;
                    }
                    dialog.set_sensitive(true);
                    if !available {
                        status.set_text(tr("This item is missing or offline. Reconnect the drive or remove the tag."));
                        table.grab_focus();
                        continue;
                    }
                    if let Some(dir) = path.parent() {
                        let mut place = Place::at(dir.to_owned());
                        place.selected = vec![path];
                        browser.go(place);
                    }
                    break;
                }
                _ => break,
            }
        }
        dialog.close();
    });
}
