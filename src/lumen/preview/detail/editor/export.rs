//! Explicit user-initiated clipboard and file exports. Encoding runs away
//! from GTK, and a stopped session must never publish a late clipboard.
use super::*;

// A new screenshot's default folder need not exist yet. Show the proposed
// location as text until the user explicitly browses or confirms the save.
fn choose_folder(dialog: &gtk::Dialog, initial: PathBuf) -> Rc<RefCell<PathBuf>> {
    let content = dialog.content_area();
    content.add(&ui::label(tr("Folder"), "caption"));
    let button = gtk::Button::new();
    button.set_widget_name("lumen-image-folder");
    button.style_context().add_class("secondary");
    let row = ui::hbox(8);
    row.add(&ui::icon("folder-open-symbolic", 16));
    let label = ui::short("", "caption", 32);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    row.pack_start(&label, true, true, 0);
    row.add(&ui::icon("go-next-symbolic", 14));
    button.add(&row);
    let update = glib::clone!(@weak label, @weak button => move |path: &std::path::Path| {
        let display = crate::lumen::model::display(path);
        label.set_text(&display);
        label.set_tooltip_text(Some(&display));
        ui::accessible_name(&button, &format!("{} · {display}", tr("Choose Folder")));
    });
    update(&initial);
    let chosen = Rc::new(RefCell::new(initial));
    let update = Rc::new(update);
    button.connect_clicked(glib::clone!(@weak dialog, @strong chosen => move |_| {
        let picker = view::dialog(
            dialog.upcast_ref(), tr("Choose Folder"), "folder-open-symbolic", (780, 480),
            &[(tr("Cancel"), Response::Cancel), (tr("Choose Folder"), Response::Accept)],
        );
        picker.set_widget_name("lumen-image-folder-picker");
        let files = gtk::FileChooserWidget::new(gtk::FileChooserAction::SelectFolder);
        files.set_local_only(true);
        files.set_select_multiple(false);
        let initial = chosen.borrow().clone();
        gio::File::for_path(&initial).query_info_async(
            "standard::type", gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT, gio::Cancellable::NONE,
            glib::clone!(@weak files => move |info| {
                if files.current_folder().is_none() && files.is_mapped() {
                    let path = if info.is_ok_and(|i| i.file_type() == gio::FileType::Directory) {
                        initial
                    } else {
                        glib::home_dir()
                    };
                    files.set_current_folder(path);
                }
            }),
        );
        picker.set_response_sensitive(Response::Accept, false);
        files.connect_selection_changed(glib::clone!(@weak picker => move |files| {
            picker.set_response_sensitive(Response::Accept, files.filename().is_some());
        }));
        if let Some(choose) = picker.widget_for_response(Response::Accept) {
            choose.style_context().add_class("primary");
        }
        if let Some(cancel) = picker.widget_for_response(Response::Cancel) {
            cancel.style_context().add_class("secondary");
        }
        let frame = ui::scroller();
        frame.style_context().add_class("aster-files");
        frame.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        frame.add(&files);
        picker.content_area().pack_start(&frame, true, true, 0);
        picker.connect_response(glib::clone!(@strong chosen, @strong update => move |dialog, response| {
            if response == Response::Accept {
                let Some(path) = files.filename() else { return };
                update(&path);
                chosen.replace(path);
            }
            dialog.close();
        }));
        picker.show_all();
    }));
    content.add(&button);
    chosen
}

impl Editor {
    fn set_exporting(&self, active: bool) {
        self.controls.set_sensitive(!active);
        self.busy.set(active);
        if active {
            self.save.set_sensitive(false);
            self.copy.set_sensitive(false);
        } else {
            self.update(false);
        }
    }

    pub(super) fn copy_to_clipboard(self: &Rc<Self>) {
        if self.attachment() {
            return;
        }
        self.finish();
        if !self.capture() || self.mode.get().selecting() || self.busy.get() {
            return;
        }
        let Some(parent) = self.window.upgrade() else {
            return;
        };
        let source = self.source.clone();
        let plan = self.plan.borrow().clone();
        self.set_exporting(true);
        glib::spawn_future_local(glib::clone!(@strong self as editor => async move {
            if editor.token.stopped() { return; }
            let encoded = gio::spawn_blocking(move || file::capture_png(&source, &plan))
                .await.unwrap_or(Err(FAILED));
            if editor.token.stopped() { return; }
            editor.set_exporting(false);
            if encoded.is_ok_and(screenshot::copy) {
                editor.resolution.set_text(tr("Copied"));
                glib::timeout_add_local_once(
                    std::time::Duration::from_secs(2),
                    glib::clone!(@weak editor => move || {
                        if !editor.token.stopped() && editor.resolution.text() == tr("Copied") {
                            editor.resolution.set_text(&editor.resolution.tooltip_text().unwrap_or_default());
                        }
                    }),
                );
            } else {
                alert(&parent, "Could not copy the screenshot.");
            }
        }));
    }

    pub(super) fn save(self: &Rc<Self>, copy: bool) {
        if self.attachment() {
            return;
        }
        self.finish();
        let replace = match self.origin {
            Origin::File(stamp) if !copy => stamp,
            _ => None,
        };
        if self.mode.get().selecting()
            || (replace.is_some() && !self.plan.borrow().changed())
            || self.busy.get()
        {
            return;
        }
        let Some(parent) = self.window.upgrade() else {
            return;
        };
        self.busy.set(true);
        glib::spawn_future_local(glib::clone!(@strong self as editor => async move {
            // A session lock may have destroyed the owner between the
            // key press and this first main-context dispatch.
            if editor.token.stopped() { return; }
            let target = if replace.is_some() {
                editor.confirm(&parent).await
            } else {
                editor.destination(&parent).await
            };
            if editor.token.stopped() { return; }
            let Some(path) = target else {
                editor.busy.set(false);
                return;
            };
            let source = editor.source.clone();
            let plan = editor.plan.borrow().clone();
            let token = editor.token.clone();
            let capture = editor.capture();
            let default_folder = editor.path.parent() == path.parent();
            editor.set_exporting(true);
            editor.resolution.set_text(tr("Saving…"));
            let result = gio::spawn_blocking(move || {
                if capture {
                    file::save_capture(&source, &plan, &path, default_folder, &token)?;
                } else {
                    file::save(&source, &plan, &path, replace, &token)?;
                }
                Ok(path)
            }).await.unwrap_or(Err(FAILED));
            if editor.token.stopped() { return; }
            editor.busy.set(false);
            match result {
                Ok(path) => {
                    if let Origin::Capture(output) = &editor.origin {
                        output.set(Some(path));
                    }
                    editor.plan.replace(Plan::new(&editor.source));
                    parent.close();
                }
                Err(error) => {
                    editor.set_exporting(false);
                    alert(&parent, error);
                }
            }
        }));
    }

    pub(super) fn attach(self: &Rc<Self>) {
        if !self.attachment() || self.mode.get().selecting() || self.busy.get() {
            return;
        }
        self.finish();
        let Some(parent) = self.window.upgrade() else {
            return;
        };
        let source = self.source.clone();
        let plan = self.plan.borrow().clone();
        self.set_exporting(true);
        glib::spawn_future_local(glib::clone!(@strong self as editor => async move {
            if editor.token.stopped() { return; }
            let result = gio::spawn_blocking(move || plan.render(&source))
                .await.unwrap_or(Err(FAILED));
            if editor.token.stopped() { return; }
            editor.set_exporting(false);
            match result {
                Ok(image) => {
                    if let Origin::Attachment(result) = &editor.origin {
                        result.set(Some(image.pixbuf()));
                        editor.plan.replace(Plan::new(&editor.source));
                        parent.close();
                    }
                }
                Err(error) => alert(&parent, error),
            }
        }));
    }

    async fn confirm(&self, parent: &gtk::Window) -> Option<PathBuf> {
        let dialog = view::dialog(
            parent,
            tr("Replace Original?"),
            "dialog-warning-symbolic",
            (470, 210),
            &[
                (tr("Cancel"), Response::Cancel),
                (tr("Replace"), Response::Accept),
            ],
        );
        dialog.set_widget_name("lumen-image-replace");
        dialog.content_area().add(&ui::paragraph(tr("This replaces the original image. Metadata will be removed and JPEG quality may change. Use Save As to keep both versions."),"caption"));
        dialog.content_area().add(&ui::short(
            &crate::lumen::model::display(&self.path),
            "muted",
            36,
        ));
        dialog.set_default_response(Response::Cancel);
        let response = view::dialog_response(&dialog).await;
        dialog.close();
        (response == Response::Accept).then(|| self.path.clone())
    }

    async fn destination(&self, parent: &gtk::Window) -> Option<PathBuf> {
        let dialog = view::dialog(
            parent,
            tr(if self.capture() {
                "Save Screenshot"
            } else {
                "Save Image As"
            }),
            "document-save-as-symbolic",
            (460, -1),
            &[
                (tr("Cancel"), Response::Cancel),
                (tr("Save"), Response::Accept),
            ],
        );
        dialog.set_widget_name("lumen-image-copy");
        if let Some(save) = dialog.widget_for_response(Response::Accept) {
            save.style_context().add_class("primary");
        }
        if let Some(cancel) = dialog.widget_for_response(Response::Cancel) {
            cancel.style_context().add_class("secondary");
        }
        let body = dialog.content_area();
        body.set_spacing(8);
        let name = gtk::Entry::new();
        name.set_widget_name("lumen-image-file-name");
        name.set_height_request(38);
        name.set_activates_default(true);
        ui::accessible_name(&name, tr("File Name"));
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Image");
        let proposed = if self.capture() {
            format!("{stem}.png")
        } else {
            format!("{stem}-edit.png")
        };
        name.set_text(if file::copy_name(self.path.parent()?, &proposed).is_ok() {
            &proposed
        } else {
            "Image-edit.png"
        });
        body.add(&ui::label(tr("File Name"), "caption"));
        body.add(&name);
        let folder = choose_folder(&dialog, self.path.parent()?.to_owned());
        let hint = if self.capture() {
            "Save as PNG or JPEG."
        } else if self.still_copy() {
            "Save a still PNG or JPEG without motion, HDR or metadata. Your original stays intact."
        } else {
            "Save a new PNG or JPEG without metadata. Use PNG for transparency."
        };
        body.add(&ui::paragraph(tr(hint), "caption"));
        let error = ui::paragraph("", "warning");
        error.set_no_show_all(true);
        body.add(&error);
        dialog.set_default_response(Response::Accept);
        // Give the dialog an initial focus widget before it maps. As in
        // Lumen's Rename dialog, select the stem after GTK selects all on
        // focus. The compositor can activate this window later than map.
        name.grab_focus();
        name.select_region(
            0,
            name.text().trim_end_matches(".png").chars().count() as i32,
        );
        let path = loop {
            if view::dialog_response(&dialog).await != Response::Accept || self.token.stopped() {
                break None;
            }
            let result = file::copy_name(&folder.borrow(), &name.text()).and_then(|path| {
                // Keep the dialog open for an easy correction. The file
                // publisher also refuses collisions and concurrent writes.
                if !self.capture() && path == self.path {
                    Err("Choose a different name to keep the original image.")
                } else {
                    Ok(path)
                }
            });
            match result {
                Ok(path) => break Some(path),
                Err(note) => {
                    error.set_text(tr(note));
                    error.show();
                    name.grab_focus();
                }
            }
        };
        dialog.close();
        path
    }
}
