//! Edit within the same Settings window. The display page drops this
//! review on a real layout change, and Esc always returns without saving.
use super::*;

impl Page {
    pub(super) fn edit_profile(
        self: &Rc<Self>,
        origin: &gtk::Button,
        library: &Rc<Library>,
        change: Edit,
    ) {
        let Some(stack) = self.stack.upgrade() else {
            return;
        };
        if stack.child_by_name("pick").is_some() {
            return;
        }
        let (title, verb, success) = match change {
            Edit::Save => ("Save Display Profile", "Save", "Display profile saved."),
            Edit::Rename(_) => (
                "Rename Display Profile",
                "Rename",
                "Display profile renamed.",
            ),
            Edit::Replace(_) => (
                "Update Display Profile",
                "Update Profile",
                "Display profile updated.",
            ),
            Edit::Delete(_) => (
                "Delete Display Profile",
                "Delete Profile",
                "Display profile deleted.",
            ),
        };
        let owner = ui::vbox(10);
        owner.style_context().add_class("display-panel");
        owner.set_widget_name("display-profile-editor");
        let body = ui::vbox(12);
        body.set_margin_end(10);
        body.add(&heading(title));
        let selected = match change {
            Edit::Rename(i) | Edit::Replace(i) | Edit::Delete(i) => library.profiles.get(i),
            Edit::Save => None,
        };
        let entry = gtk::Entry::new();
        entry.set_widget_name("display-profile-name");
        entry.set_width_chars(12);
        entry.set_height_request(44);
        let editing_name = matches!(change, Edit::Save | Edit::Rename(_));
        if editing_name {
            let title = tr("Profile name");
            let caption = note(title, "pref-title");
            caption.set_mnemonic_widget(Some(&entry));
            body.add(&caption);
            ui::accessible_name(&entry, title);
            entry.set_placeholder_text(Some(tr("For example, Movie Night")));
            entry.set_max_length(NAME_LIMIT + 1);
            let original = selected.map(|profile| profile.name.clone());
            let draft = self.profile_input.borrow();
            if let Some(saved) = draft.as_ref().filter(|name| name.original == original) {
                entry.set_text(&saved.text);
            } else if let Some(name) = &original {
                entry.set_text(name);
            }
            entry.connect_changed(clone!(@weak self as page => move |entry| {
                if !entry.is_mapped() {return}
                let text = entry.text().to_string();
                page.profile_input.replace(
                    (!text.is_empty() && original.as_ref() != Some(&text))
                        .then(|| NameDraft { original: original.clone(), text })
                );
            }));
            body.add(&entry);
        }
        if let Some(profile) = selected.filter(|_| !editing_name) {
            let text = tr(match change {
                Edit::Replace(_) => "Replace “{name}” with your current setup? The saved settings below will be lost.",
                _ => "Delete “{name}”? Your current display settings will stay in place.",
            }).replace("{name}", &profile.name);
            body.add(&note(&text, "pref-title"));
            body.add(&note(&profile.setup.summary(true), "pref-help"));
        }
        if matches!(change, Edit::Save | Edit::Replace(_)) {
            let draft = self.draft.borrow();
            let Some(setup) = draft.as_ref().and_then(|d| Setup::capture(&d.layout).ok()) else {
                return;
            };
            let summary = setup.summary(true);
            let saving = ui::preferences::group("");
            saving.add(&heading("Current setup"));
            saving.add(&note(&summary, "pref-value"));
            saving.add(&setup.picture(&summary));
            body.add(&saving);
        }
        let scroll = ui::scroll(&body);
        scroll.set_widget_name("display-profile-review");
        Self::profile_scroller(&scroll, title);
        owner.pack_start(&scroll, true, true, 0);
        let status = message("display-profile-error", "");
        status.style_context().remove_class("pref-help");
        status.style_context().add_class("warning");
        status.set_no_show_all(true);
        owner.add(&status);
        let actions = ui::hbox(10);
        reflow(&actions, 0);
        let cancel = button("display-profile-cancel", "Cancel", "secondary");
        let submit = button(
            "display-profile-confirm",
            verb,
            if editing_name { "primary" } else { "secondary" },
        );
        if matches!(change, Edit::Delete(_)) {
            submit.style_context().add_class("danger");
        }
        actions.pack_end(&submit, false, false, 0);
        actions.pack_end(&cancel, false, false, 0);
        owner.add(&actions);
        stack.add_named(&owner, "pick");
        ui::picker::bind_cancel(&cancel);
        cancel.connect_clicked(clone!(@weak self as page, @weak origin => move |button| {
            if button.is_mapped() {
                page.close_picker();
                if editing_name {
                    page.profile_input.take();
                    if let Some(root) = page.root.upgrade() {
                        if let Some(note) = find_field(root.upcast_ref(), "display-profile-resume") {
                            root.remove(&note);
                        }
                    }
                }
                origin.grab_focus();
            }
        }));
        if editing_name {
            let validate = clone!(@strong library, @weak submit, @weak status => move |entry: &gtk::Entry| {
                let raw = entry.text();
                let name = raw.trim();
                let valid = name_key(name).and_then(|key| {
                    let used = library.profiles.iter().enumerate().any(|(i,p)|
                        !matches!(change, Edit::Rename(index) if index == i)
                            && name_key(&p.name).as_ref() == Ok(&key)
                    );
                    if used {Err(DUPLICATE)} else {Ok(())}
                });
                let same = matches!(change, Edit::Rename(i) if library.profiles.get(i).is_some_and(|p| p.name == name));
                submit.set_sensitive(valid.is_ok() && !same);
                let error = valid.err().filter(|_| !raw.is_empty());
                status.set_text(tr(error.unwrap_or_default()));
                status.set_visible(error.is_some());
                if let Some(info) = entry.accessible() {
                    info.set_description(tr(error.unwrap_or(NAME)));
                }
            });
            validate(&entry);
            entry.connect_changed(validate);
            entry.connect_activate(clone!(@weak submit => move |_| {
                if submit.is_mapped() && submit.is_sensitive() {submit.clicked();}
            }));
        }
        // Keep the otherwise unused entry for non-name reviews local. The
        // submit callback owns no parent widget and creates no reference cycle.
        submit.connect_clicked(clone!(@weak self as page, @strong library, @weak status, @strong entry => move |button| {
            if !button.is_mapped() || !button.is_sensitive() {return}
            let result = page.draft.borrow().as_ref().ok_or(CHANGED)
                .and_then(|d|library.edit(&path(), change, &entry.text(), &d.layout));
            match result {
                Ok(selected) => {
                    page.profile_input.take();
                    page.profile_name.replace(selected);
                    page.draw(success);
                }
                Err(error) => {
                    status.set_text(tr(error));
                    status.show();
                }
            }
        }));
        owner.show_all();
        stack.set_visible_child_name("pick");
        if editing_name {
            entry.grab_focus_without_selecting();
            entry.set_position(-1);
        } else {
            cancel.grab_focus();
        }
    }
}
