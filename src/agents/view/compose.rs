use super::*;

impl Desk {
    fn retire_empty_report(&self) -> bool {
        let empty = {
            let draft = self.draft.borrow();
            draft.prompt.is_empty() && draft.context.is_empty()
        };
        empty && self.retire_report()
    }

    pub(super) fn compose(self: &Rc<Self>, body: &gtk::Box) {
        let access = self.project.borrow().access;
        if !access.local_ai && !access.external_ai {
            body.add(&ui::label("AI requests are off", "title"));
            body.add(&ui::paragraph("Choose Local AI for Ollama or allow external clients for reviewed text. Desktop controls and project overview work without a model.","muted"));
            body.add(&self.action("Workspace Permissions", "secondary", |d| d.permissions()));
            return;
        }
        if let Some(kind) = self.draft.borrow().proposal {
            let row = ui::hbox(8);
            let label = format!("Ollama proposal · {}", kind.title());
            row.pack_start(&ui::label(&label, "chat-heading"), true, true, 0);
            row.add(&self.action("Leave Proposal", "secondary", |desk| {
                desk.draft.borrow_mut().proposal = None;
                desk.render();
            }));
            body.add(&row);
            body.add(&ui::paragraph("Describe the change or check. Attach files explicitly. You can inspect the reply before choosing a separate action.", "muted"));
        } else {
            let roles = ui::hbox(5);
            roles.set_homogeneous(true);
            let selected = self.draft.borrow().role;
            for role in Role::ALL {
                let button = self.action(role.name(), "agent-role", move |d| {
                    d.draft.borrow_mut().select_role(role);
                    d.render();
                });
                if selected == role {
                    button.style_context().add_class("chosen");
                }
                roles.add(&button);
            }
            body.add(&roles);
            body.add(&ui::paragraph(selected.hint(), "muted"));
        }

        self.destination_controls(body);
        let available = self.destination().is_ok();

        let title = ui::hbox(8);
        let draft = self.draft.borrow();
        let report = draft.report_pending();
        let diagnostic = draft.prompt.starts_with(DIAGNOSTIC_TEMPLATE);
        let caption = if diagnostic {
            tr("Paste or Edit the Error")
        } else {
            tr("What should the agent do?")
        };
        let label = ui::label(caption, "workspace-title");
        title.pack_start(&label, true, true, 0);
        let reset = self.action("Clear", "agent-small", |d| {
            d.clear_draft();
            d.go(Screen::New);
        });
        reset.set_widget_name("agent-clear-draft");
        let prompt = gtk::TextView::new();
        prompt.set_widget_name("agent-prompt");
        label.set_mnemonic_widget(Some(&prompt));
        ui::accessible_name(&prompt, caption);
        prompt.set_wrap_mode(gtk::WrapMode::WordChar);
        prompt.set_accepts_tab(false);
        let buffer = prompt.buffer().expect("GTK text buffer");
        buffer.set_text(&draft.prompt);
        // The empty diagnostic has a trailing newline. Put Ctrl+V on that
        // line even when model discovery has just rebuilt the editor.
        if diagnostic {
            buffer.place_cursor(&buffer.end_iter());
        }
        reset.set_sensitive(draft.occupied());
        title.add(&reset);
        body.add(&title);
        let field = ui::wrapped_scroll(&prompt);
        field.set_min_content_height(50);
        field.style_context().add_class("field");
        body.pack_start(&field, true, true, 0);
        self.protect_report(&prompt, body);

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
                    d.retire_empty_report();
                    d.render();
                });
                files.add(&chip);
            }
            body.add(&files);
        }

        let foot = ui::hbox(8);
        let copy = self.action("Review Copy", "secondary", |d| d.go(Screen::Copy));
        copy.set_widget_name("agent-review-copy");
        copy.set_tooltip_text(Some(
            "Review a text prompt to paste yourself. No client is started.",
        ));
        let can_copy = access.external_ai && draft.client.is_some() && draft.context.is_empty();
        if draft.client.is_none() {
            let add = self.action("Add Context", "secondary", |d| d.choose());
            add.set_sensitive(access.local_ai && draft.context.len() < 3);
            foot.add(&add);
        } else {
            if can_copy {
                copy.set_sensitive(draft.has_task());
                foot.add(&copy);
            }
            // The copy approval is on the opposite edge of its review page.
            foot.add(&ui::label("Text only · No files or chat", "caption"));
        }
        let review = self.action("Review Task", "primary", |d| d.review());
        review.set_widget_name("agent-review-task");
        review.set_sensitive(available && draft.has_task());
        drop(draft);
        foot.pack_end(&review, false, false, 0);
        body.add(&foot);
        buffer.connect_changed(
            glib::clone!(@weak self as desk,@weak review,@weak reset,@weak prompt => move |buf|{
                // GTK clipboard delivery can finish after Clear or after
                // switching workspaces. Never resurrect a retired editor.
                if !prompt.is_mapped() || report != desk.draft.borrow().report_pending() { return; }
                let value=buf.text(&buf.start_iter(),&buf.end_iter(),true).unwrap_or_default();
                let mut draft=desk.draft.borrow_mut();
                draft.prompt=value.into();
                review.set_sensitive(available && draft.has_task());
                copy.set_sensitive(can_copy && draft.has_task());
                reset.set_sensitive(draft.occupied());
                if report && draft.prompt.is_empty() && draft.context.is_empty() {
                    // Replacing a selection first deletes the old text. Wait
                    // until the insertion has completed before interpreting
                    // an empty editor as a new task.
                    glib::idle_add_local_once(glib::clone!(@weak desk => move || {
                        if desk.retire_empty_report() && desk.screen.get() == Screen::New {
                            desk.go(Screen::New);
                        }
                    }));
                }
            }),
        );
        glib::idle_add_local_once(glib::clone!(@weak prompt=>move||if prompt.is_mapped(){
            prompt.grab_focus();
            if diagnostic {
                if let Some(mark) = prompt.buffer().and_then(|buffer| buffer.get_insert()) {
                    prompt.scroll_mark_onscreen(&mark);
                }
            }
        }));
    }

    pub(super) fn review_view(self: &Rc<Self>, body: &gtk::Box) {
        let reviewed = self.reviewed.borrow();
        let Some(review) = reviewed.as_ref() else {
            return;
        };
        body.add(&ui::label("Review Before Sending", "title"));
        let role = review
            .proposal
            .map_or(self.draft.borrow().role.name(), actions::Kind::title);
        let submit = match &review.destination {
            Destination::Local(model) => {
                body.add(&ui::short(
                    &format!("{role}  ·  {model}  ·  127.0.0.1:11434"),
                    "task-done",
                    44,
                ));
                body.add(&ui::paragraph(if review.proposal.is_some() {
                    "This request and the Aster guide go to local Ollama. The reply stays in this session. Any proposed action needs a separate review and approval."
                } else {
                    "This request and the built-in Aster guide will go to local Ollama. Check for sensitive details. The agent cannot run commands or edit files."
                },"muted"));
                "Run Task".to_owned()
            }
            Destination::External(app) => {
                body.add(&ui::short(
                    &format!("{role}  ·  {}  ·  {}", app.client.label(), app.model),
                    "task-running",
                    44,
                ));
                let identity = ui::paragraph(
                    &format!("{}  ·  {}", app.path.display(), app.version),
                    "caption",
                );
                identity.set_selectable(true);
                body.add(&identity);
                body.add(&ui::paragraph("This sends the text below, including the Aster guide, to a new client session. Its cloud provider may store the request and charge your account. Check for sensitive details.", "muted"));
                format!("Send to {}", app.client.label())
            }
        };
        self.draft_preview(body, &review.text, "agent-request");
        let foot = ui::hbox(7);
        let edit = self.action("Edit Task", "secondary", |d| d.go(Screen::New));
        // Leave Edit at the old Review position. A double-click must never
        // approve a send before the user has read the reviewed text.
        foot.pack_end(&edit, false, false, 0);
        let button = self.action(&submit, "primary", |d| d.submit());
        button.set_widget_name("agent-submit");
        foot.add(&button);
        body.add(&foot);
        // Pressing Return repeatedly while entering review must never send
        // an external request or incur a charge without an explicit choice.
        glib::idle_add_local_once(
            glib::clone!(@weak edit=>move||if edit.is_mapped(){edit.grab_focus();}),
        );
    }
}
