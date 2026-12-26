//! Keep filesystem access and sandbox supervision off GTK. A read is tied
//! to the visible review panel. Approved work instead stays with its exact
//! workspace and uses the normal Agent Center activity and shutdown guards.

use super::{Desk, Form, Kind, Plan, Project, Running, Screen, Snapshot};
use crate::agents::{activity::Origin, Status};
use std::{
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

pub(in crate::agents) enum Read {
    Load,
    Review,
    Undo(u64),
}

enum Ready {
    File(Snapshot),
    Plan(Plan),
}

impl Desk {
    fn action_project(&self, kind: Kind) -> Result<Project, String> {
        let project = self.project.borrow().clone();
        if self.shell().is_none_or(|shell| shell.project() != project) || !kind.allowed(&project) {
            return Err(
                "This action is unavailable in the active workspace. Check its permissions.".into(),
            );
        }
        Ok(project)
    }

    pub(in crate::agents) fn ask_proposal(self: &Rc<Self>, kind: Kind) {
        if !self.actions.borrow().form.is_empty() {
            self.warn(
                "Finish or clear the drafts in Edit file and Run checks before asking for a proposal.".into(),
            );
            return;
        }
        if !self.action_project(kind).is_ok_and(|p| p.access.local_ai) {
            self.warn("Enable Local AI and the matching project permission first.".into());
            return;
        }
        {
            let mut draft = self.draft.borrow_mut();
            if !draft.prompt.is_empty() || !draft.context.is_empty() {
                drop(draft);
                self.warn("Finish or clear your existing task before starting a proposal.".into());
                return;
            }
            // Never send an open editor, its path or a previous review
            // automatically. Add context uses the existing attachment UI.
            draft.client = None;
            draft.proposal = Some(kind);
        }
        self.reset_probe();
        // An explicit request to use Ollama may retry a failed lookup.
        self.model_error.take();
        self.go(Screen::New);
    }

    pub(in crate::agents) fn open_proposal(self: &Rc<Self>, id: u64) {
        let proposal = {
            let jobs = self.jobs.borrow();
            let Some(job) = jobs
                .iter()
                .find(|j| j.id == id && j.status == Status::Completed && j.client.is_none())
            else {
                return;
            };
            let Some(kind) = job.proposal else { return };
            self.action_project(kind)
                .and_then(|_| Form::proposal(kind, &job.answer))
        };
        match proposal {
            Err(message) => self.warn(message),
            Ok(form) => {
                let mut state = self.actions.borrow_mut();
                if state.running.is_some() || !state.form.is_empty() {
                    drop(state);
                    self.warn("Finish the current action and clear any drafts in Edit file and Run checks first.".into());
                    return;
                }
                state.form = form;
                state.result.take();
                drop(state);
                self.go(Screen::Actions);
                self.warn("Ollama draft. Verify the file names and content before review.".into());
            }
        }
    }

    pub(in crate::agents) fn release_review(&self) {
        self.actions.borrow_mut().review.take();
        self.stop_read();
    }

    pub(in crate::agents) fn read_action(self: &Rc<Self>, request: Read) {
        let state = self.actions.borrow();
        if state.running.is_some() {
            return;
        }
        // Do not clone a file draft and all undo snapshots on every
        // inspection. Send just the requested material to the worker.
        let (form, undo) = match request {
            Read::Load => (
                Form {
                    path: state.form.path.clone(),
                    ..Form::default()
                },
                None,
            ),
            Read::Review => (state.form.clone(), None),
            Read::Undo(id) => (Form::default(), state.undo.plan(id)),
        };
        let undo_epoch = state.undo.epoch();
        drop(state);
        let kind = if matches!(request, Read::Review) {
            form.kind
        } else {
            Kind::Edit
        };
        let project = match self.action_project(kind) {
            Ok(p) => p,
            Err(e) => {
                self.warn(e);
                return;
            }
        };
        let Some(root) = project.root else { return };
        self.stop_read();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.reader.replace(Some(cancelled.clone()));
        self.notice.take();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let worker = cancelled.clone();
            let result = gio::spawn_blocking(move || {
                // A queued read may outlive a panel or permission change.
                // Check before touching the folder, and between check inputs.
                crate::agents::context::check(&worker)?;
                match request {
                    Read::Load => Snapshot::read(&root, &form.path, false).map(Ready::File),
                    Read::Review => form.prepare(&root, &worker).map(Ready::Plan),
                    Read::Undo(_) => {
                        let Some(plan @ Plan::Edit { .. }) = undo else {
                            return Err("There is no edit to undo.".into());
                        };
                        if let Plan::Edit { file, .. } = &plan {
                            file.verify(&root, true)?;
                        }
                        Ok(Ready::Plan(plan))
                    }
                }
            })
            .await
            .unwrap_or_else(|_| Err("Project inspection stopped unexpectedly.".into()));
            let Some(desk) = weak.upgrade() else { return };
            if cancelled.load(Ordering::Acquire) {
                return;
            }
            desk.reader.take();
            if desk.screen.get() != Screen::Actions || desk.action_project(kind).is_err() {
                return;
            }
            match result {
                Ok(Ready::File(file)) => {
                    let mut state = desk.actions.borrow_mut();
                    state.form.text = file.text.clone().unwrap_or_default();
                    state.form.loaded = Some(file);
                }
                Ok(Ready::Plan(review)) => {
                    let mut state = desk.actions.borrow_mut();
                    if matches!(&review, Plan::Edit { undo: true, .. })
                        && state.undo.epoch() != undo_epoch
                    {
                        desk.notice.replace(Some("Undo data was cleared.".into()));
                    } else {
                        state.result.take();
                        state.review.replace(review);
                    }
                }
                Err(e) => {
                    desk.notice.replace(Some(e));
                }
            }
            desk.render();
        });
        self.render();
    }

    pub(in crate::agents) fn approve_action(self: &Rc<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        // Do not queue a future edit behind other changes. Any conflicting
        // action leaves the current review in place for an explicit retry.
        if owner
            .desks
            .borrow()
            .values()
            .any(|d| d.actions.borrow().running.is_some())
        {
            self.warn("Finish the running project action first.".into());
            return;
        }
        if owner.count(None) >= crate::agents::model::MAX_PENDING {
            self.warn("Finish or stop a queued task before starting another action.".into());
            return;
        }
        let Some(plan) = self.actions.borrow_mut().review.take() else {
            return;
        };
        let undoing = matches!(&plan, Plan::Edit { undo: true, .. });
        let kind = plan.kind();
        let project = match self.action_project(kind) {
            Ok(project) => project,
            Err(error) => {
                self.warn(error);
                return;
            }
        };
        let Some(root) = project.root else { return };
        let summary = plan.summary();
        let path = match &plan {
            Plan::Edit { file, .. } => Some(file.path.clone()),
            Plan::Check { .. } => None,
        };
        let undo_epoch = self
            .journal
            .borrow()
            .prefs
            .undo
            .then(|| self.actions.borrow().undo.epoch());
        self.journal.borrow_mut().record(
            Origin::Project,
            "Project actions",
            summary,
            Status::Running,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        self.actions.borrow_mut().running = Some(Running {
            kind,
            summary,
            cancel: cancel.clone(),
        });
        self.notice.take();
        self.render();
        owner.notify();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let worker = cancel.clone();
            let result = gio::spawn_blocking(move || plan.execute(&root, &worker))
                .await
                .unwrap_or_else(|_| Err("The action worker stopped unexpectedly.".into()));
            let Some(desk) = weak.upgrade() else { return };
            let mut state = desk.actions.borrow_mut();
            if !state
                .running
                .as_ref()
                .is_some_and(|run| Arc::ptr_eq(&run.cancel, &cancel))
            {
                return;
            }
            state.running.take();
            let (outcome, status) = match &result {
                Ok(_) => (Status::Completed, "Action complete"),
                Err(_) if cancel.load(Ordering::Acquire) => (Status::Stopped, "Action stopped"),
                Err(_) => (Status::Failed, "Action failed"),
            };
            desk.journal.borrow_mut().update(Origin::Project, outcome);
            let output = match result {
                Ok((message, undo)) => {
                    if let Some(path) = path {
                        desk.overview.take();
                        state.undo.committed(&path, undo, undo_epoch);
                        // Undo targets an older file. It must leave the new
                        // draft alone. A regular edit consumes only its own
                        // fields, preserving the separate check selection.
                        if !undoing {
                            state.form.path.clear();
                            state.form.text.clear();
                            state.form.loaded.take();
                        }
                    }
                    message
                }
                Err(error) => error,
            };
            state.result = Some((outcome, output));
            drop(state);
            if let Some(center) = desk.owner.upgrade() {
                center.notify();
            }
            if desk.view.upgrade().is_some()
                && matches!(desk.screen.get(), Screen::Actions | Screen::Activity)
            {
                if desk.screen.get() == Screen::Activity {
                    desk.refresh_activity();
                } else {
                    desk.render();
                }
            } else if let Some(shell) = desk.shell() {
                shell.message(&format!("{status} · {}", desk.project.borrow().name));
            }
        });
    }
}
