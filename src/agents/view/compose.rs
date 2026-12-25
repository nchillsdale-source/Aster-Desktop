use super::*;

impl Desk {
    pub(super) fn compose(self: &Rc<Self>, body: &gtk::Box) {
        if !self.project.borrow().access.local_ai {
            body.add(&ui::label("Local AI is off", "title"));
            body.add(&ui::paragraph("Enable Local AI in this workspace to use the assistant and run agent tasks. The project overview works without a model.","muted"));
            body.add(&self.action("Workspace permissions", "secondary", |d| d.permissions()));
            return;
        }
        let roles = ui::hbox(5);
        roles.set_homogeneous(true);
        let selected = self.draft.borrow().role;
        for role in Role::ALL {
            let button = self.action(role.name(), "agent-role", move |d| {
                d.draft.borrow_mut().role = role;
                d.render();
            });
            if selected == role {
                button.style_context().add_class("chosen");
            }
            roles.add(&button);
        }
        body.add(&roles);
        body.add(&ui::paragraph(selected.hint(), "muted"));

        let line = ui::hbox(7);
        let selector = gtk::ComboBoxText::new();
        selector.set_widget_name("agent-model");
        for cell in selector.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::Middle);
                text.set_max_width_chars(24);
            }
        }
        let loading = self.discovery.borrow().is_some();
        let available = !self.models.borrow().is_empty();
        if available {
            for model in self.models.borrow().iter() {
                selector.append(Some(model), model);
            }
            selector.set_active_id(Some(&self.draft.borrow().model));
        } else {
            selector.append_text(if loading {
                "Checking Ollama…"
            } else {
                "No local model"
            });
            selector.set_active(Some(0));
        }
        selector.set_sensitive(available);
        selector.connect_changed(glib::clone!(@weak self as desk => move |menu|{
            if let Some(name)=menu.active_id(){
                desk.draft.borrow_mut().model=name.to_string();
                if config::save_for(desk.id(),"agent-model",name.as_str()).is_err(){
                    desk.warn("Could not save model preference.".into());
                }
            }
        }));
        line.pack_start(&selector, true, true, 0);
        let reload = ui::icon_button("view-refresh-symbolic", "Refresh agent models");
        reload.set_sensitive(!loading);
        self.bind(&reload, |d| d.discover());
        line.add(&reload);
        line.add(&ui::label("Local · Ollama", "task-done"));
        body.add(&line);
        if let Some(error) = self.model_error.borrow().as_ref() {
            body.add(&ui::paragraph(error, "warning"));
        }

        let title = ui::hbox(8);
        title.pack_start(
            &ui::label("What should the agent do?", "workspace-title"),
            true,
            true,
            0,
        );
        let reset = self.action("Clear", "agent-small", |d| {
            let mut draft = d.draft.borrow_mut();
            draft.prompt.clear();
            draft.context.clear();
            drop(draft);
            d.go(Screen::New);
        });
        let prompt = gtk::TextView::new();
        prompt.set_widget_name("agent-prompt");
        prompt.set_wrap_mode(gtk::WrapMode::WordChar);
        prompt.set_accepts_tab(false);
        let buffer = prompt.buffer().expect("GTK text buffer");
        let draft = self.draft.borrow();
        buffer.set_text(&draft.prompt);
        reset.set_sensitive(!draft.context.is_empty() || !draft.prompt.is_empty());
        title.add(&reset);
        body.add(&title);
        let field = ui::scroll(&prompt);
        field.set_min_content_height(50);
        field.style_context().add_class("field");
        body.pack_start(&field, true, true, 0);

        if !draft.context.is_empty() {
            let files = ui::hbox(4);
            files.set_homogeneous(true);
            for (index, item) in draft.context.iter().enumerate() {
                let chip = gtk::Button::new();
                chip.style_context().add_class("context-tag");
                chip.set_tooltip_text(Some(&format!("Remove {}", item.name)));
                let line = ui::hbox(3);
                line.pack_start(&ui::short(&item.name, "caption", 12), true, true, 0);
                line.add(&ui::icon("window-close-symbolic", 12));
                chip.add(&line);
                self.bind(&chip, move |d| {
                    d.draft.borrow_mut().context.remove(index);
                    d.render();
                });
                files.add(&chip);
            }
            body.add(&files);
        }

        let foot = ui::hbox(8);
        let add = self.action("Add context", "secondary", |d| d.choose());
        add.set_sensitive(draft.context.len() < 3);
        foot.add(&add);
        let review = self.action("Review task", "primary", |d| d.review());
        review.set_sensitive(available && !draft.prompt.trim().is_empty());
        drop(draft);
        foot.pack_end(&review, false, false, 0);
        body.add(&foot);
        buffer.connect_changed(
            glib::clone!(@weak self as desk,@weak review,@weak reset => move |buf|{
                let value=buf.text(&buf.start_iter(),&buf.end_iter(),true).unwrap_or_default();
                let mut draft=desk.draft.borrow_mut();
                draft.prompt=value.into();
                review.set_sensitive(available && !draft.prompt.trim().is_empty());
                reset.set_sensitive(!draft.context.is_empty()||!draft.prompt.is_empty());
            }),
        );
        glib::idle_add_local_once(
            glib::clone!(@weak prompt=>move||if prompt.is_mapped(){prompt.grab_focus();}),
        );
    }

    pub(super) fn review_view(self: &Rc<Self>, body: &gtk::Box) {
        let draft = self.draft.borrow();
        body.add(&ui::label("Review before sending", "title"));
        body.add(&ui::short(
            &format!(
                "{}  ·  {}  ·  127.0.0.1:11434",
                draft.role.name(),
                draft.model
            ),
            "task-done",
            44,
        ));
        body.add(&ui::paragraph("This request and the built-in Aster guide will go to your local Ollama service. Check for sensitive details. The agent can suggest actions but cannot run commands or edit files.","muted"));
        if let Some(text) = self.reviewed.borrow().as_ref() {
            body.pack_start(&plain(text, "agent-request"), true, true, 0);
        }
        let foot = ui::hbox(7);
        foot.add(&self.action("Edit task", "secondary", |d| d.go(Screen::New)));
        foot.pack_end(
            &self.action("Run task", "primary", |d| d.submit()),
            false,
            false,
            0,
        );
        body.add(&foot);
    }
}
