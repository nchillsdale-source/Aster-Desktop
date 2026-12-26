//! No timers or polling. The existing queue, bridge and worker completion
//! signals update only this pane, leaving the title bar and scroller intact.
use super::*;
use crate::{
    agents::{
        actions::{Kind, Read},
        activity::Origin,
    },
    locale::{self, tr},
};

impl Desk {
    pub(super) fn activity_page(self: &Rc<Self>, body: &gtk::Box) {
        let top = ui::hbox(8);
        let heading = ui::vbox(3);
        heading.add(&ui::label(tr("Activity"), "title"));
        heading.add(&ui::paragraph(
            tr("This workspace · This session"),
            "caption",
        ));
        top.pack_start(&heading, true, true, 0);
        let settings = self.action(tr("Activity Settings"), "secondary", |desk| {
            if let Some(shell) = desk.shell() {
                shell.show_setting("agent-activity");
            }
        });
        settings.set_widget_name("activity-settings");
        settings.set_valign(gtk::Align::Center);
        top.add(&settings);
        body.add(&top);

        let rows = ui::vbox(7);
        rows.set_widget_name("activity-rows");
        rows.set_margin_end(6);
        let scroll = ui::scroll(&rows);
        scroll.set_widget_name("activity-scroll");
        body.pack_start(&scroll, true, true, 0);
        self.activity_rows.set(Some(&rows));
        self.activity_settings.set(Some(&settings));
        self.refresh_activity();
    }

    pub(in crate::agents) fn refresh_activity(self: &Rc<Self>) {
        if self.screen.get() != Screen::Activity {
            return;
        }
        let Some(rows) = self.activity_rows.upgrade() else {
            return;
        };
        // A background completion must not move focus to the next Stop
        // button. Keep the same action or move back to the safe header.
        let focused = rows
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
            .and_then(|w| w.focused_widget())
            .filter(|w| w.is_ancestor(&rows) && w.is_mapped())
            .map(|w| w.widget_name());
        for child in rows.children() {
            rows.remove(&child);
        }
        self.live_actions(&rows);
        self.undo_actions(&rows);
        self.approved_actions(&rows);
        rows.show_all();
        if let Some(name) = focused {
            let previous = rows
                .children()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Box>().ok())
                .flat_map(|row| row.children())
                .find(|b| b.widget_name() == name && b.is_sensitive());
            if let Some(button) = previous {
                button.grab_focus();
            } else if let Some(settings) = self.activity_settings.upgrade() {
                settings.grab_focus();
            }
        }
    }

    /// The live list is independent of retention. Clearing history should
    /// never take away the ability to stop an approved task or check.
    fn live_actions(self: &Rc<Self>, rows: &gtk::Box) {
        let actions = self.actions.borrow();
        let jobs = self.jobs.borrow();
        if actions.running.is_none() && !jobs.iter().any(|j| j.status.pending()) {
            return;
        }
        section(rows, "In progress");
        if let Some(run) = &actions.running {
            let stopping = run.cancel.load(Ordering::Acquire);
            let row = activity_row(
                tr(run.summary),
                tr(if stopping { "Stopping…" } else { "Running" }),
            );
            if run.kind == Kind::Check {
                let token = run.cancel.clone();
                let stop = self.action(tr("Stop Check"), "danger", move |desk| {
                    token.store(true, Ordering::Release);
                    desk.refresh_activity();
                });
                stop.set_widget_name("activity-stop-check");
                stop.set_sensitive(!stopping);
                row.add(&stop);
            }
            rows.add(&row);
        }
        for job in jobs.iter().filter(|j| j.status.pending()) {
            let key = Key {
                job: job.id,
                project: self.id(),
            };
            let provider = job.client.map_or("Ollama", |app| app.label());
            let label = format!("{} · {} {}", tr(job.role.name()), tr("Task"), job.id);
            let row = activity_row(&label, &format!("{} · {provider}", tr(job.status.label())));
            let text = if job.status == Status::Queued {
                tr("Cancel")
            } else {
                tr("Stop")
            };
            let stop = self.action(text, "danger", move |desk| {
                if let Some(owner) = desk.owner.upgrade() {
                    owner.stop(key);
                }
            });
            stop.set_widget_name(&format!("activity-stop-{}", job.id));
            if let Some(a) = stop.accessible() {
                a.set_name(&format!("{text} {label}"));
            }
            row.add(&stop);
            rows.add(&row);
        }
    }

    fn undo_actions(self: &Rc<Self>, rows: &gtk::Box) {
        let state = self.actions.borrow();
        if !Kind::Edit.allowed(&self.project.borrow()) || state.undo.entries().next().is_none() {
            return;
        }
        section(rows, "Undo File Changes");
        for (id, path) in state.undo.entries() {
            let row = ui::hbox(10);
            row.style_context().add_class("activity-row");
            let name = ui::short(path, "workspace-title", 24);
            name.set_ellipsize(pango::EllipsizeMode::Middle);
            row.pack_start(&name, true, true, 0);
            let review = self.action(tr("Review Undo"), "secondary", move |desk| {
                // The ordinary project action review rechecks the installed
                // snapshot on disk now and again at explicit Undo once.
                desk.go(Screen::Actions);
                desk.read_action(Read::Undo(id));
            });
            review.set_widget_name(&format!("activity-undo-{id}"));
            review.set_sensitive(state.running.is_none());
            if let Some(a) = review.accessible() {
                a.set_name(&format!("{} {path}", tr("Review undo for")));
            }
            row.add(&review);
            rows.add(&row);
        }
    }

    fn approved_actions(&self, rows: &gtk::Box) {
        let journal = self.journal.borrow();
        section(rows, "Approved Actions");
        if !journal.prefs.record {
            rows.add(&ui::paragraph(
                tr("Activity history is off for this workspace."),
                "caption",
            ));
            return;
        }
        let completed = journal
            .entries
            .iter()
            .filter(|entry| !entry.status.pending());
        if completed.clone().next().is_none() {
            rows.add(&ui::paragraph(
                tr("Completed actions will appear here with the time you approved them. Prompts, file contents and command output stay out of this list."),
                "caption",
            ));
        }
        for entry in completed {
            let date = entry.approved.as_ref().map_or_else(String::new, |d| {
                format!(
                    " · {} · {}",
                    locale::date(d, "%b %-d"),
                    locale::timestamp(d)
                )
            });
            let title = match entry.origin {
                Origin::Task(id) => format!("{} · {} {id}", tr(entry.summary), tr("Task")),
                _ => tr(entry.summary).to_owned(),
            };
            let row = activity_row(&title, &format!("{}{date}", tr(entry.source)));
            row.add(&ui::label(
                tr(entry.status.label()),
                status_class(entry.status),
            ));
            rows.add(&row);
        }
    }
}

fn section(rows: &gtk::Box, title: &str) {
    let heading = ui::label(tr(title), "pref-title");
    heading.set_margin_top(5);
    rows.add(&heading);
}

fn activity_row(title: &str, detail: &str) -> gtk::Box {
    let row = ui::hbox(10);
    row.style_context().add_class("activity-row");
    let details = ui::vbox(3);
    details.add(&ui::paragraph(title, "workspace-title"));
    details.add(&ui::paragraph(detail, "caption"));
    row.pack_start(&details, true, true, 0);
    row
}
