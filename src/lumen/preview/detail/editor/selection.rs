//! Studio selects rectangles in the visible orientation. Nothing is exported
//! until the user applies the pending selection and asks for a copy.
use super::*;

impl Editor {
    /// Keep common tools together and reflow the transform group on small
    /// screens. Measure the localized controls rather than assuming a font.
    fn adaptive_row(&self, first: &gtk::Box, last: &gtk::Box) -> gtk::Box {
        let row = ui::hbox(8);
        first.set_halign(gtk::Align::Start);
        last.set_halign(gtk::Align::End);
        row.add(first);
        row.pack_start(last, true, true, 0);
        self.canvas.area.connect_size_allocate(
            glib::clone!(@weak row, @weak first, @weak last => move |_, rect| {
                let full = first.preferred_width().0 + last.preferred_width().0 + 38;
                row.set_orientation(if rect.width() < full {
                    gtk::Orientation::Vertical
                } else {
                    gtk::Orientation::Horizontal
                });
            }),
        );
        row
    }

    pub(super) fn studio_actions(
        self: &Rc<Self>,
        draw: &gtk::Button,
        crop: &gtk::Button,
        transforms: &gtk::Box,
    ) {
        let main = ui::hbox(5);
        main.add(draw);
        main.add(crop);
        self.controls
            .add_named(&self.adaptive_row(&main, transforms), "pan");
        for (mode, page, title, apply_label, hint) in [
            (
                Mode::Highlight,
                "highlight",
                "Highlight",
                "Apply Highlight",
                "Emphasize an area while keeping its text readable",
            ),
            (
                Mode::Redact,
                "redact",
                "Redact",
                "Apply Redaction",
                "Permanently cover private details in exported copies",
            ),
            (
                Mode::Text,
                "text",
                "Extract Text",
                "Read Text",
                "Read selected text on this device with offline OCR",
            ),
        ] {
            // Report attachments deliberately have no clipboard or text action.
            if self.attachment() && mode == Mode::Text {
                continue;
            }
            let button = action(page, title, None);
            button.set_tooltip_text(Some(tr(hint)));
            button.connect_clicked(glib::clone!(@weak self as editor => move |button| {
                editor.return_to.set(Some(button));
                editor.mode(mode);
            }));
            main.add(&button);

            let left = ui::hbox(6);
            let right = ui::hbox(6);
            let bounds = action(&format!("{page}-bounds"), "Set Bounds…", None);
            bounds.connect_clicked(glib::clone!(@weak self as editor => move |_| editor.bounds()));
            left.add(&bounds);
            if mode == Mode::Highlight {
                let color = self.highlight.get().combo("studio-highlight-color");
                color.connect_changed(glib::clone!(@weak self as editor => move |combo| {
                    editor.highlight.set(studio::Highlight::selected(combo));
                    editor.canvas.area.queue_draw();
                }));
                left.add(&color);
            }
            if mode == Mode::Text {
                let language = self.language.get().combo("studio-text-language");
                language.connect_changed(glib::clone!(@weak self as editor => move |combo| {
                    editor.language.set(studio::Language::selected(combo));
                }));
                left.add(&language);
            }
            let cancel = action(&format!("{page}-cancel"), "Cancel", None);
            cancel.connect_clicked(
                glib::clone!(@weak self as editor => move |_| editor.mode(Mode::Pan)),
            );
            let apply = action(&format!("{page}-apply"), apply_label, None);
            apply.style_context().remove_class("secondary");
            apply.style_context().add_class("primary");
            apply.connect_clicked(glib::clone!(@weak self as editor => move |_| editor.apply()));
            right.add(&cancel);
            right.add(&apply);
            self.controls
                .add_named(&self.adaptive_row(&left, &right), page);
        }
    }

    pub(super) fn selection_key(
        self: &Rc<Self>,
        keyval: gdk::keys::Key,
        modifiers: gdk::ModifierType,
    ) -> bool {
        use gdk::ModifierType as M;
        let Some(area) = self.selection.get() else {
            return false;
        };
        if !(modifiers - (M::CONTROL_MASK | M::SHIFT_MASK)).is_empty() {
            return false;
        }
        let r = self.plan.borrow().region;
        let step = if modifiers.contains(M::CONTROL_MASK) {
            10
        } else {
            1
        };
        let delta = match keyval.to_lower() {
            key::Return | key::KP_Enter if modifiers.is_empty() => {
                self.apply();
                return true;
            }
            key::a if modifiers == M::CONTROL_MASK => {
                self.selection.set(Some(Rect {
                    x: 0,
                    y: 0,
                    width: r.width,
                    height: r.height,
                }));
                self.update(false);
                return true;
            }
            key::Left | key::KP_Left => (-step, 0),
            key::Right | key::KP_Right => (step, 0),
            key::Up | key::KP_Up => (0, -step),
            key::Down | key::KP_Down => (0, step),
            _ => return false,
        };
        self.selection.set(Some(area.nudge(
            (r.width, r.height),
            delta,
            modifiers.contains(M::SHIFT_MASK),
        )));
        self.update(false);
        true
    }

    pub(super) fn mark(&self) -> Option<Mark> {
        match self.mode.get() {
            Mode::Redact => Some(Mark::Redact),
            Mode::Highlight => Some(Mark::Highlight(self.highlight.get().channels())),
            _ => None,
        }
    }

    pub(super) fn apply(self: &Rc<Self>) {
        let Some(rect) = self.selection.get() else {
            return;
        };
        if self.busy.get() {
            return;
        }
        if self.mode.get() == Mode::Text {
            self.read_text(rect);
            return;
        }
        {
            let mut plan = self.plan.borrow_mut();
            if let Some(mark) = self.mark() {
                plan.mark(mark, rect);
            } else if let Some(region) = plan.region.crop(rect) {
                plan.set(region);
            }
        }
        self.mode(Mode::Pan);
        self.canvas.zoom(1.);
    }

    /// The result lives only in the dialog. No automatic clipboard update,
    /// file, history entry or call to Assistant on completion.
    fn read_text(self: &Rc<Self>, selection: Rect) {
        const REVIEW: &str =
            "Check and edit the text. Copy Text copies everything. Use Ctrl+C for a selection.";
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = view::dialog(
            &window,
            tr("Extract Text"),
            "edit-select-all-symbolic",
            (560, 350),
            &[
                (tr("Close"), Response::Close),
                (tr("Copy Text"), Response::Accept),
            ],
        );
        dialog.set_widget_name("studio-text-review");
        dialog.set_response_sensitive(Response::Accept, false);
        if let Some(copy) = dialog.widget_for_response(Response::Accept) {
            copy.style_context().add_class("primary");
        }
        let status = ui::paragraph(
            tr("Reading text on this device… Close to cancel."),
            "caption",
        );
        status.set_widget_name("studio-text-status");
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        let text = gtk::TextView::new();
        text.set_wrap_mode(gtk::WrapMode::WordChar);
        text.set_accepts_tab(false);
        text.set_widget_name("studio-text-result");
        text.set_left_margin(12);
        text.set_right_margin(12);
        text.set_top_margin(10);
        text.set_bottom_margin(10);
        ui::accessible_name(&text, tr("Recognized text"));
        ui::private_selection(&text);
        let scroll = ui::scroll(&text);
        scroll.set_widget_name("studio-text-scroll");
        text.connect_has_focus_notify(glib::clone!(@weak scroll => move |text| {
            let style = scroll.style_context();
            if text.has_focus() {
                style.add_class("focused");
            } else {
                style.remove_class("focused");
            }
        }));
        scroll.set_no_show_all(true);
        text.show();
        dialog.content_area().set_spacing(10);
        dialog.content_area().add(&status);
        dialog.content_area().pack_start(&scroll, true, true, 0);
        let buffer = text.buffer().expect("TextView has a default buffer");
        let result = Rc::new(Cell::new(false));
        let cancel = Cancel::default();
        self.busy.set(true);
        let owner = Rc::downgrade(self);
        dialog.connect_destroy(glib::clone!(@strong cancel, @strong result => move |_| {
            cancel.stop();
            if let Some(editor) = owner.upgrade().filter(|e| !e.token.stopped()) {
                editor.busy.set(false);
                if result.get() { editor.mode(Mode::Pan); }
                else { editor.canvas.area.grab_focus(); }
            }
        }));
        buffer.connect_changed(glib::clone!(@weak dialog, @weak status => move |buffer| {
            dialog.set_response_sensitive(Response::Accept, buffer.char_count() != 0);
            if status.text() == tr("Copied") {
                status.set_text(tr(REVIEW));
            }
        }));
        dialog.connect_response(
            glib::clone!(@strong result, @weak buffer, @weak status => move |dialog, response| {
                if response != Response::Accept {
                    dialog.close();
                    return;
                }
                if !result.get() || !dialog.is_mapped() { return; }
                let (start, end) = buffer.bounds();
                if let Some(content) = buffer.text(&start, &end, false).filter(|s| !s.is_empty()) {
                    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&content);
                    status.set_text(tr("Copied"));
                }
            }),
        );
        dialog.show_all();
        let source = self.source.clone();
        let plan = self.plan.borrow().clone();
        let language = self.language.get().resolved();
        glib::spawn_future_local(glib::clone!(@weak dialog => async move {
            if cancel.stopped() { return; }
            let worker = cancel.clone();
            let recognized = gio::spawn_blocking(move || studio::recognize(&source, plan, selection, language, &worker))
                .await.unwrap_or(Err("Could not read the text. Try a clearer area or another language."));
            if cancel.stopped() { return; }
            match recognized {
                Ok(content) => {
                    buffer.set_text(&content);
                    result.set(true);
                    scroll.show();
                    text.grab_focus();
                    buffer.place_cursor(&buffer.start_iter());
                    status.set_text(tr(REVIEW));
                }
                Err(error) => {
                    status.set_text(tr(error));
                    status.style_context().add_class("warning");
                    if let Some(close) = dialog.widget_for_response(Response::Close) { close.grab_focus(); }
                }
            }
        }));
    }
}
