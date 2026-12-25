use super::*;

impl Desk {
    pub(super) fn result(self: &Rc<Self>, body: &gtk::Box, id: u64) {
        let jobs = self.jobs.borrow();
        let Some(job) = jobs.iter().find(|j| j.id == id) else {
            body.add(&ui::paragraph(
                "This result is no longer in recent tasks.",
                "muted",
            ));
            return;
        };
        let head = ui::hbox(7);
        head.add(&ui::label(job.role.name(), "chat-heading"));
        head.add(&ui::label(job.status.label(), status_class(job.status)));
        head.pack_end(&ui::label(&job.time, "caption"), false, false, 0);
        body.add(&head);
        body.add(&ui::short(
            &format!("{}  ·  {} attached", job.model, job.attachments),
            "caption",
            40,
        ));
        let log = ui::vbox(12);
        log.set_margin_end(6);
        let question = ui::paragraph(&job.prompt, "job-question");
        question.set_selectable(true);
        log.add(&question);
        let foot = ui::hbox(6);
        if job.status.pending() {
            let status = if job.status == Status::Running {
                "Waiting for a reply from Ollama…"
            } else {
                "Waiting for the current local task to finish…"
            };
            log.add(&ui::paragraph(status, "muted"));
            log.add(&ui::paragraph(
                "You can close Agent Center or switch projects. The result will stay here.",
                "caption",
            ));
            foot.pack_end(
                &self.action("Stop task", "danger", move |d| {
                    if let Some(owner) = d.owner.upgrade() {
                        owner.stop(Key {
                            project: d.id(),
                            job: id,
                        });
                    }
                }),
                false,
                false,
                0,
            );
        } else {
            if job.status == Status::Completed {
                let reply = crate::guidance::reply(&job.answer, self.shell().as_ref());
                reply.set_widget_name("agent-answer");
                log.add(&reply);
                let copy = ui::icon_button("edit-copy-symbolic", "Copy task result");
                let text = crate::guidance::visible_text(&job.answer).to_owned();
                copy.connect_clicked(move |b| {
                    b.clipboard(&gdk::SELECTION_CLIPBOARD).set_text(&text);
                    b.set_tooltip_text(Some("Copied"));
                });
                foot.add(&copy);
            } else {
                let detail = ui::paragraph(&job.answer, "muted");
                detail.set_selectable(true);
                log.add(&detail);
            }
            let remove = ui::icon_button("edit-delete-symbolic", "Remove this result");
            self.bind(&remove, move |d| {
                d.jobs.borrow_mut().retain(|j| j.id != id);
                d.save();
                d.go(Screen::New);
            });
            foot.add(&remove);
            // A retry never silently reattaches files or submits a request.
            // It is just an editable draft, even if the previous job failed.
            let reuse = self.action("Reuse task", "secondary", move |d| d.reuse(id));
            let draft = self.draft.borrow();
            if !draft.prompt.is_empty() || !draft.context.is_empty() {
                reuse.set_sensitive(false);
                reuse.set_tooltip_text(Some("Finish or clear the current draft first"));
            }
            if self.project.borrow().access.local_ai {
                foot.pack_end(&reuse, false, false, 0);
            }
        }
        body.pack_start(&ui::scroll(&log), true, true, 0);
        body.add(&foot);
    }

    fn reuse(self: &Rc<Self>, id: u64) {
        let had_context = {
            let jobs = self.jobs.borrow();
            let Some(job) = jobs.iter().find(|j| j.id == id) else {
                return;
            };
            let mut draft = self.draft.borrow_mut();
            draft.prompt.clone_from(&job.prompt);
            draft.role = job.role;
            if self.models.borrow().contains(&job.model) {
                draft.model.clone_from(&job.model);
            }
            job.attachments > 0
        };
        self.go(Screen::New);
        if had_context {
            self.warn("Review and attach any needed files again.".into());
        }
    }
}
