//! The route is part of the reviewed snapshot. No lookup by the current
//! workspace or by the user's latest client preference is allowed on dequeue.
use super::*;
use crate::{
    assistant::monitor,
    clients::{self, Client, Installation},
    workspaces::Access,
};

#[derive(Clone)]
pub(super) enum Destination {
    Local(String),
    External(Installation),
}

pub(super) struct Review {
    pub destination: Destination,
    pub text: String,
    pub proposal: Option<actions::Kind>,
}

impl Destination {
    pub(super) fn permitted(&self, access: Access) -> bool {
        match self {
            Self::Local(_) => access.local_ai,
            Self::External(_) => access.external_ai,
        }
    }
}

impl Review {
    pub(super) fn matches(&self, draft: &Draft, access: Access) -> bool {
        let same_target = match &self.destination {
            Destination::Local(name) => draft.client.is_none() && draft.model == *name,
            Destination::External(app) => draft.client == Some(app.client) && app.key_present(),
        };
        same_target
            && self.proposal == draft.proposal
            && self.destination.permitted(access)
            && draft.review().as_deref() == Ok(self.text.as_str())
    }
}

pub(super) enum Running {
    Local(gio::Subprocess),
    External(clients::Cancellation),
}

impl Running {
    pub(super) fn stop(self) {
        match self {
            Self::Local(child) => child.force_exit(),
            Self::External(cancel) => cancel.cancel(),
        }
    }
}

impl Center {
    /// The callback belongs to a particular Desk instance. Reopening an
    /// archived workspace restores the same ID and may reuse its job numbers.
    pub(super) fn start(
        self: &Rc<Self>,
        desk: &Rc<Desk>,
        request: Request,
    ) -> Result<Running, String> {
        let key = request.key;
        let weak = Rc::downgrade(self);
        let origin = Rc::downgrade(desk);
        let done = move |answer, measurement| {
            if let Some(owner) = weak.upgrade() {
                owner.complete(key, &origin, answer, measurement);
            }
        };
        match request.review.destination {
            Destination::Local(model) => {
                let nested = self.shell.upgrade().is_some_and(|s| s.nested);
                let project = desk.project.borrow();
                let guide = crate::guidance::Guide::new(&project, nested);
                let mut body = ollama::question(
                    guide.system(),
                    &model,
                    project.access.local_context,
                    &[],
                    &request.review.text,
                );
                let parse = if let Some(kind) = request.review.proposal {
                    if !kind.allowed(&project) {
                        return Err("This project no longer allows that proposal.".into());
                    }
                    body["format"] = kind.schema();
                    ollama::proposal_answer
                } else {
                    ollama::answer
                };
                ollama::request(Some(body), move |response| match response {
                    Ok(value) => done(parse(&value), monitor::measurement(model, &value)),
                    Err(error) => done(Err(error), None),
                })
                .map(Running::Local)
            }
            Destination::External(app) => {
                let cancel = clients::Cancellation::default();
                let flag = cancel.clone();
                glib::MainContext::default().spawn_local(async move {
                    let result = gio::spawn_blocking(move || {
                        if flag.is_cancelled() {
                            return Err("Client handoff stopped.".into());
                        }
                        clients::run(&app, &request.review.text, &flag)
                    })
                    .await
                    .unwrap_or_else(|_| Err("The client worker stopped unexpectedly.".into()));
                    done(result, None);
                });
                Ok(Running::External(cancel))
            }
        }
    }

    fn complete(
        self: &Rc<Self>,
        key: Key,
        origin: &Weak<Desk>,
        result: Result<String, String>,
        measurement: Option<monitor::Measurement>,
    ) {
        // A Stop click can advance the queue before this callback reaches
        // the main loop. Never let a late answer consume a different job.
        let Some(desk) = self.get(key.project) else {
            return;
        };
        if !Rc::downgrade(&desk).ptr_eq(origin)
            || self.active.borrow().as_ref().map(|(k, _)| *k) != Some(key)
        {
            return;
        }
        self.active.take();
        let (status, text) = match result {
            Ok(text) if text.len() > MAX_ANSWER => (
                Status::Failed,
                "Reply exceeds 64 KiB. Ask for a shorter answer.".into(),
            ),
            Ok(text) if text.trim().is_empty() => (
                Status::Failed,
                "The selected client returned no text.".into(),
            ),
            Ok(text) => {
                // The same origin and cancellation checks guard timing
                // information as the actual answer. No discarded replies.
                monitor::record(key.project, measurement);
                // Both client adapters validate GTK text before delivery.
                debug_assert!(!text.contains('\0'));
                (Status::Completed, text)
            }
            Err(error) => (Status::Failed, error),
        };
        desk.finish(key.job, status, text);
        self.dispatch();
    }
}

#[test]
#[ignore = "uses the private profile from scripts/test-wayland"]
fn late_reply_cannot_replace_a_reopened_projects_job() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let owner = Center::new(Weak::new());
    let mut project = crate::workspaces::Registry::default().active().clone();
    project.id = 12345;
    let key = Key {
        project: project.id,
        job: 1,
    };
    // Use an inert cancellation handle. The fixture never starts any client.
    let start = || {
        let desk = owner.desk(&project);
        assert_eq!(desk.next.get(), key.job);
        let row = Job::new(key.job, &desk.draft.borrow());
        desk.jobs.borrow_mut().push_back(row);
        owner
            .active
            .replace(Some((key, Running::External(Default::default()))));
        desk
    };
    let old = start();
    owner.stop(key);
    owner.forget(project.id);
    let new = start();
    owner.complete(key, &Rc::downgrade(&old), Ok("late".into()), None);
    assert_eq!(owner.count(None), 1);
    assert!(new.jobs.borrow()[0].status.pending());
    owner.complete(key, &Rc::downgrade(&new), Ok("current".into()), None);
    assert_eq!(owner.count(None), 0);
    assert_eq!(new.jobs.borrow()[0].answer, "current");
}

impl Desk {
    pub(super) fn select_client(self: &Rc<Self>, client: Option<Client>) {
        if client.is_some() && self.draft.borrow().proposal.is_some() {
            self.warn("Leave proposal mode before choosing a different client.".into());
            return;
        }
        if self.draft.borrow().client == client {
            return;
        }
        if client.is_some() && !self.draft.borrow().context.is_empty() {
            self.warn("Remove the attachments before choosing an external client. Only text can leave Aster.".into());
            return;
        }
        self.notice.take();
        self.reset_probe();
        self.reviewed.take();
        self.draft.borrow_mut().select_client(client);
        // Remember a destination only after an explicit choice, never from
        // restoring a job, a model response, an MCP request or a failure.
        if config::save_for(self.id(), "agent-client", &client).is_err() {
            self.notice
                .replace(Some("Could not remember the selected client.".into()));
        }
        if client.is_some() && self.project.borrow().access.external_ai {
            self.probe();
        } else if client.is_none()
            && self.project.borrow().access.local_ai
            && self.models.borrow().is_empty()
            && self.discovery.borrow().is_none()
        {
            self.discover();
        } else {
            self.render();
        }
    }

    pub(super) fn reset_probe(&self) {
        // Stop an obsolete sandbox as well as discarding its result. The
        // same token prevents a worker still in the pool from starting one.
        if let Some(cancel) = self.client_probe.take() {
            cancel.cancel();
        }
        self.installation.take();
    }

    /// The UI asks about a single explicitly chosen executable. Discovery
    /// never submits a task or uses a provider credential.
    pub(super) fn probe(self: &Rc<Self>) {
        let Some(client) = self.draft.borrow().client else {
            return;
        };
        if !self.project.borrow().access.external_ai || self.client_probe.borrow().is_some() {
            return;
        }
        self.reset_probe();
        self.reviewed.take();
        let cancel = clients::Cancellation::default();
        self.client_probe.replace(Some(cancel.clone()));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let worker = cancel.clone();
            let result = gio::spawn_blocking(move || clients::probe(client, &worker))
                .await
                .unwrap_or_else(|_| Err("Could not check this client.".into()));
            let Some(desk) = weak.upgrade() else { return };
            if cancel.is_cancelled()
                || desk.draft.borrow().client != Some(client)
                || !desk.project.borrow().access.external_ai
            {
                return;
            }
            desk.client_probe.take();
            desk.installation.replace(Some(result));
            if desk.screen.get() == Screen::New {
                desk.render();
            }
        });
        self.render();
    }

    pub(super) fn destination(&self) -> Result<Destination, String> {
        let draft = self.draft.borrow();
        let access = self.project.borrow().access;
        match draft.client {
            None if !access.local_ai => Err("Local AI is disabled in this workspace.".into()),
            None if !self.models.borrow().contains(&draft.model) => {
                Err("Choose a local model first.".into())
            }
            None => Ok(Destination::Local(draft.model.clone())),
            Some(_) if !access.external_ai => {
                Err("External AI clients are off in this workspace.".into())
            }
            Some(client) => match self.installation.borrow().as_ref() {
                Some(Ok(app)) if app.client == client && app.key_present() => {
                    Ok(Destination::External(app.clone()))
                }
                Some(Ok(app)) if app.client == client => Err(format!(
                    "{} is unavailable. Start Aster with {} set for this client.",
                    client.label(),
                    client.key_env()
                )),
                Some(Err(err)) => Err(err.clone()),
                _ => Err("Check the selected client first.".into()),
            },
        }
    }
}
