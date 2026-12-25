//! Agent Center has no daemon. The GTK owner creates a Desk only when the
//! user opens the center in that workspace. A single dispatch queue keeps
//! different projects from competing for GPU memory in the local service.
mod context;
mod model;
mod sources;
mod view;

use crate::{assistant::ollama, config, shell::Shell, workspaces::Project};
use context::Overview;
use model::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

/// Job numbers are local to a project. A late reply cannot be matched by
/// position in a list or by whichever workspace happens to be active.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Key {
    project: u64,
    job: u64,
}

struct Request {
    key: Key,
    model: String,
    text: String,
}

pub struct Center {
    shell: Weak<Shell>,
    desks: RefCell<BTreeMap<u64, Rc<Desk>>>,
    waiting: RefCell<VecDeque<Request>>,
    active: RefCell<Option<(Key, gio::Subprocess)>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Screen {
    #[default]
    New,
    Overview,
    Files,
    Preview,
    Review,
    Task(u64),
}

/// Only the visible Desk has GTK children. Its drafts, pending work, and
/// bounded results stay usable when the user switches to another project.
struct Desk {
    owner: Weak<Center>,
    project: RefCell<Project>,
    view: glib::WeakRef<gtk::Box>,
    sidebar: glib::WeakRef<gtk::Box>,
    screen: Cell<Screen>,
    draft: RefCell<Draft>,
    reviewed: RefCell<Option<String>>,
    jobs: RefCell<VecDeque<Job>>,
    next: Cell<u64>,
    notice: RefCell<Option<String>>,
    models: RefCell<Vec<String>>,
    discovery: RefCell<Option<gio::Subprocess>>,
    discovery_id: Cell<u64>,
    model_error: RefCell<Option<String>>,
    overview: RefCell<Option<Overview>>,
    reader: RefCell<Option<Arc<AtomicBool>>>,
    preview: RefCell<Option<Attachment>>,
}

impl Center {
    pub fn new(shell: Weak<Shell>) -> Rc<Self> {
        Rc::new(Self {
            shell,
            desks: RefCell::new(BTreeMap::new()),
            waiting: RefCell::default(),
            active: RefCell::default(),
        })
    }

    pub fn panel(self: &Rc<Self>, project: &Project) -> gtk::Widget {
        let desk = self
            .desks
            .borrow_mut()
            .entry(project.id)
            .or_insert_with(|| Desk::new(self, project))
            .clone();
        desk.panel()
    }

    /// MCP may only *stage* plain text after a click in the desktop.
    /// A second, local review and Run action is always required. Never
    /// combine an external draft with existing context or a previous task.
    pub fn prepare(
        self: &Rc<Self>,
        project: &Project,
        role: &str,
        text: &str,
    ) -> Result<(), String> {
        if !project.access.local_ai {
            return Err("Local AI is off in the current workspace.".into());
        }
        let role = Role::ALL
            .into_iter()
            .find(|r| r.name() == role)
            .ok_or("Unknown agent role.")?;
        let desk = self
            .desks
            .borrow_mut()
            .entry(project.id)
            .or_insert_with(|| Desk::new(self, project))
            .clone();
        {
            let mut draft = desk.draft.borrow_mut();
            if !draft.prompt.is_empty() || !draft.context.is_empty() {
                return Err("Finish or clear the existing draft first.".into());
            }
            draft.role = role;
            draft.prompt = text.into();
        }
        desk.go(Screen::New);
        desk.notice.replace(Some(
            "Draft from a local MCP client. Check it before submitting.".into(),
        ));
        Ok(())
    }

    fn get(&self, id: u64) -> Option<Rc<Desk>> {
        self.desks.borrow().get(&id).cloned()
    }

    pub fn count(&self, project: Option<u64>) -> usize {
        let matches = |key: Key| project.is_none_or(|id| id == key.project);
        let running = self
            .active
            .borrow()
            .as_ref()
            .is_some_and(|(key, _)| matches(*key));
        self.waiting
            .borrow()
            .iter()
            .filter(|p| matches(p.key))
            .count()
            + usize::from(running)
    }

    pub fn forget(&self, id: u64) {
        if self.count(Some(id)) == 0 {
            self.desks.borrow_mut().remove(&id);
        }
    }

    pub fn configure(&self, project: &Project) {
        let Some(desk) = self.get(project.id) else {
            return;
        };
        let old = desk.project.replace(project.clone());
        if old.access != project.access {
            // Discard pending approvals on *any* policy change. In particular
            // never send a cached file snapshot after its grant was revoked.
            desk.reviewed.take();
            desk.stop_read();
            desk.preview.take();
            desk.overview.take();
            desk.draft.borrow_mut().context.clear();
            desk.screen.set(Screen::New);
            if !project.access.local_ai {
                if let Some(discovery) = desk.discovery.take() {
                    discovery.force_exit();
                }
                desk.models.borrow_mut().clear();
            }
            if !old.access.keep_results && project.access.keep_results {
                desk.save();
            }
        }
    }

    fn notify(&self) {
        if let Some(shell) = self.shell.upgrade() {
            shell.agent_progress();
        }
    }

    /// No timers or polling. Completion and Stop each release one slot,
    /// then dispatch the next already-approved, immutable request.
    fn dispatch(self: &Rc<Self>) {
        if self.active.borrow().is_some() {
            self.notify();
            return;
        }
        loop {
            let Some(request) = self.waiting.borrow_mut().pop_front() else {
                break;
            };
            let key = request.key;
            let Some(desk) = self.get(key.project) else {
                continue;
            };
            if !desk.project.borrow().access.local_ai {
                desk.finish(
                    key.job,
                    Status::Stopped,
                    "Local AI permission was turned off.".into(),
                );
                continue;
            }
            let nested = self.shell.upgrade().is_some_and(|s| s.nested);
            let guide = crate::guidance::Guide::new(&desk.project.borrow(), nested);
            let body = ollama::question(guide.system(), &request.model, &[], &request.text);
            let weak = Rc::downgrade(self);
            let handle = ollama::request(Some(body), move |value| {
                let Some(center) = weak.upgrade() else { return };
                // Cancellation may have already advanced to the next request.
                if center.active.borrow().as_ref().map(|(k, _)| *k) != Some(key) {
                    return;
                }
                center.active.take();
                if let Some(d) = center.get(key.project) {
                    let reply = value.and_then(|v| ollama::answer(&v));
                    let (status, result) = match reply {
                        Ok(text) if text.len() <= MAX_ANSWER => (Status::Completed, text),
                        Ok(_) => (
                            Status::Failed,
                            "Reply exceeds 64 KiB. Ask for a shorter answer.".into(),
                        ),
                        Err(error) => (Status::Failed, error),
                    };
                    d.finish(key.job, status, result);
                }
                center.dispatch();
            });
            match handle {
                Ok(process) => {
                    self.active.replace(Some((key, process)));
                    if let Some(row) = desk.jobs.borrow_mut().iter_mut().find(|j| j.id == key.job) {
                        row.status = Status::Running;
                    }
                    desk.changed(key.job);
                    break;
                }
                Err(error) => desk.finish(key.job, Status::Failed, error),
            }
        }
        self.notify();
    }

    fn stop(self: &Rc<Self>, key: Key) {
        if self
            .active
            .borrow()
            .as_ref()
            .is_some_and(|(k, _)| *k == key)
        {
            if let Some((_, process)) = self.active.take() {
                process.force_exit();
            }
        } else {
            let mut pending = self.waiting.borrow_mut();
            let Some(index) = pending.iter().position(|p| p.key == key) else {
                return;
            };
            pending.remove(index);
        }
        if let Some(d) = self.get(key.project) {
            d.finish(
                key.job,
                Status::Stopped,
                "Stopped. No reply was kept.".into(),
            );
        }
        self.dispatch();
    }
}

impl Drop for Center {
    fn drop(&mut self) {
        if let Some((_, child)) = self.active.take() {
            child.force_exit();
        }
    }
}

impl Desk {
    fn new(owner: &Rc<Center>, project: &Project) -> Rc<Self> {
        let id = project.id;
        let jobs = if project.access.keep_results {
            Job::restore(id)
        } else {
            VecDeque::new()
        };
        let next = jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        let model = config::load_for::<String>(id, "agent-model");
        let draft = Draft {
            model,
            ..Draft::default()
        };
        Rc::new(Self {
            owner: Rc::downgrade(owner),
            project: RefCell::new(project.clone()),
            jobs: RefCell::new(jobs),
            next: Cell::new(next),
            draft: RefCell::new(draft),
            view: Default::default(),
            sidebar: Default::default(),
            screen: Default::default(),
            reviewed: Default::default(),
            notice: Default::default(),
            models: Default::default(),
            discovery: Default::default(),
            discovery_id: Cell::new(0),
            model_error: Default::default(),
            overview: Default::default(),
            reader: Default::default(),
            preview: Default::default(),
        })
    }

    fn id(&self) -> u64 {
        self.project.borrow().id
    }

    fn shell(&self) -> Option<Rc<Shell>> {
        self.owner.upgrade()?.shell.upgrade()
    }

    fn save(&self) {
        if !self.project.borrow().access.keep_results {
            return;
        }
        let jobs = self.jobs.borrow();
        let finished: Vec<_> = jobs.iter().filter(|j| !j.status.pending()).collect();
        if config::save_for(self.id(), "agent-history", &finished).is_err() {
            self.notice.replace(Some(
                "Could not save results. This session still has a copy.".into(),
            ));
        }
    }

    fn finish(self: &Rc<Self>, job: u64, status: Status, answer: String) {
        {
            let mut jobs = self.jobs.borrow_mut();
            let Some(row) = jobs.iter_mut().find(|j| j.id == job && j.status.pending()) else {
                return;
            };
            row.status = status;
            row.answer = answer;
            trim_history(&mut jobs);
        }
        self.save();
        self.changed(job);
        if self.view.upgrade().is_none() && status != Status::Stopped {
            if let Some(shell) = self.shell() {
                let what = if status == Status::Completed {
                    "Task complete"
                } else {
                    "Task failed"
                };
                shell.message(&format!("{what} · {}", self.project.borrow().name));
            }
        }
    }

    /// A background completion should not destroy an editor's focus or
    /// scroll position. Only repaint the whole center when viewing that job.
    fn changed(self: &Rc<Self>, job: u64) {
        if self.screen.get() == Screen::Task(job) {
            self.render();
        } else {
            self.fill_jobs();
        }
    }

    fn discover(self: &Rc<Self>) {
        if !self.project.borrow().access.local_ai || self.discovery.borrow().is_some() {
            return;
        }
        self.model_error.take();
        self.models.borrow_mut().clear();
        // A cancelled discovery can finish after AI has been enabled again.
        // It must not consume the replacement process or overwrite its list.
        let id = self.discovery_id.get().wrapping_add(1);
        self.discovery_id.set(id);
        let weak = Rc::downgrade(self);
        let handle = ollama::request(None, move |response| {
            let Some(desk) = weak.upgrade() else { return };
            if desk.discovery_id.get() != id
                || desk.discovery.take().is_none()
                || !desk.project.borrow().access.local_ai
            {
                return;
            }
            match response.and_then(|v| ollama::models(&v)) {
                Ok(names) if !names.is_empty() => {
                    let mut draft = desk.draft.borrow_mut();
                    if !names.contains(&draft.model) {
                        draft.model = names[0].clone();
                    }
                    desk.models.replace(names);
                }
                Ok(_) => {
                    desk.model_error.replace(Some(
                        "No local models. Add one in Ollama and refresh.".into(),
                    ));
                }
                Err(error) => {
                    desk.model_error.replace(Some(error));
                }
            }
            if desk.screen.get() == Screen::New {
                desk.render();
            }
        });
        match handle {
            Ok(child) => {
                self.discovery.replace(Some(child));
            }
            Err(error) => {
                self.model_error.replace(Some(error));
            }
        }
        self.render();
    }

    fn review(self: &Rc<Self>) {
        let request = self.draft.borrow().review();
        match request {
            Ok(text) => {
                self.reviewed.replace(Some(text));
                self.go(Screen::Review);
            }
            Err(err) => self.warn(err),
        }
    }

    fn submit(self: &Rc<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.count(None) >= MAX_PENDING {
            self.warn("Six tasks are already active. Wait for a result or stop a task.".into());
            return;
        }
        let Some(text) = self.reviewed.take() else {
            return;
        };
        if !self.project.borrow().access.local_ai
            || !self.models.borrow().contains(&self.draft.borrow().model)
            || self.draft.borrow().review().as_deref() != Ok(text.as_str())
        {
            self.go(Screen::New);
            self.warn("The task changed. Check the model and review it again.".into());
            return;
        }
        let id = self.next.get();
        self.next.set(id.wrapping_add(1));
        let row = Job::new(id, &self.draft.borrow());
        let key = Key {
            project: self.id(),
            job: id,
        };
        let request = Request {
            key,
            model: row.model.clone(),
            text,
        };
        owner.waiting.borrow_mut().push_back(request);
        self.jobs.borrow_mut().push_front(row);
        {
            let mut draft = self.draft.borrow_mut();
            draft.prompt.clear();
            draft.context.clear();
        }
        self.go(Screen::Task(id));
        owner.dispatch();
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(child) = self.discovery.take() {
            child.force_exit();
        }
        if let Some(flag) = self.reader.take() {
            flag.store(true, Ordering::Release);
        }
    }
}
