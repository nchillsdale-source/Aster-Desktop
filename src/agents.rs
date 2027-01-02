//! Agent Center has no daemon. The GTK owner creates a Desk only when the
//! user opens the center in that workspace. A single dispatch queue keeps
//! different projects from competing for GPU memory in the local service.
mod actions;
mod activity;
pub(crate) mod context;
mod delivery;
mod model;
mod sources;
mod view;

use crate::{assistant::ollama, config, shell::Shell, workspaces::Project};
use context::Overview;
use delivery::{Destination, Review, Running};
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
    review: Review,
}

pub struct Center {
    shell: Weak<Shell>,
    desks: RefCell<BTreeMap<u64, Rc<Desk>>>,
    journals: RefCell<BTreeMap<u64, Rc<RefCell<activity::Journal>>>>,
    waiting: RefCell<VecDeque<Request>>,
    active: RefCell<Option<(Key, Running)>>,
}

/// A handoff can describe work without borrowing or serializing private
/// prompts, answers, attached files, terminal text or pending approvals.
#[derive(Default)]
pub(crate) struct Handoff {
    pub draft: bool,
    pub action: Option<&'static str>,
    pub jobs: Vec<(u64, &'static str, &'static str)>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Screen {
    #[default]
    New,
    Overview,
    Actions,
    Activity,
    Files,
    Preview,
    Review,
    Copy,
    Task(u64),
}

/// Only the visible Desk has GTK children. Its drafts, pending work, and
/// bounded results stay usable when the user switches to another project.
struct Desk {
    owner: Weak<Center>,
    project: RefCell<Project>,
    view: glib::WeakRef<gtk::Box>,
    sidebar: glib::WeakRef<gtk::Box>,
    activity_rows: glib::WeakRef<gtk::Box>,
    activity_settings: glib::WeakRef<gtk::Button>,
    screen: Cell<Screen>,
    draft: RefCell<Draft>,
    report_buffers: RefCell<Vec<glib::WeakRef<gtk::TextBuffer>>>,
    reviewed: RefCell<Option<Review>>,
    actions: RefCell<actions::State>,
    journal: Rc<RefCell<activity::Journal>>,
    client_probe: RefCell<Option<crate::clients::Cancellation>>,
    installation: RefCell<Option<Result<crate::clients::Installation, String>>>,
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
            journals: RefCell::default(),
            waiting: RefCell::default(),
            active: RefCell::default(),
        })
    }

    fn desk(self: &Rc<Self>, project: &Project) -> Rc<Desk> {
        self.desks
            .borrow_mut()
            .entry(project.id)
            .or_insert_with(|| Desk::new(self, project))
            .clone()
    }

    pub fn panel(self: &Rc<Self>, project: &Project) -> gtk::Widget {
        self.desk(project).panel()
    }

    /// Iconifying a native Wayland window can leave GTK's widget tree
    /// mapped. As with a preview unmap, drop a pending Apply/Run review
    /// and stop any read preparing it. Keep the user's source draft and
    /// leave actions that were already approved and started alone.
    pub(crate) fn minimized(&self, project: u64) {
        if let Some(desk) = self.get(project) {
            if desk.reader.borrow().is_some() || desk.actions.borrow().review.is_some() {
                desk.release_review();
                desk.render();
            }
        }
    }

    /// Navigation only. Neither the palette nor a keyboard shortcut has
    /// authority to read a file, approve a proposal or start a command.
    pub fn project_actions(self: &Rc<Self>, project: &Project) {
        self.desk(project).go(Screen::Actions);
    }

    /// Copy only the current editor text. The sidebar's chat log, selected
    /// model and any previous task attachments are outside this handoff.
    pub fn stage_draft(self: &Rc<Self>, project: &Project, text: &str) -> Result<(), String> {
        if !text.is_empty() && !project.access.local_ai && !project.access.external_ai {
            // The task editor is hidden when both routes are disabled. Leave
            // the draft in the caller's editor, where it is still accessible.
            return Err("AI requests are off. Enable a destination in Workspace & AI before moving this draft.".into());
        }
        if text.len() > 8192 {
            return Err("Shorten the draft to 8 KiB before creating a task.".into());
        }
        let desk = self.desk(project);
        if !text.is_empty() {
            let mut draft = desk.draft.borrow_mut();
            if draft.occupied() {
                return Err(
                    "An agent draft is already open. Finish it in Agent Center first.".into(),
                );
            }
            draft.prompt = text.to_owned();
            draft.proposal = None;
        }
        desk.go(Screen::New);
        Ok(())
    }

    /// Only the local action card sees this summary. It is never appended
    /// to a conversation, exposed over MCP or sent to another client.
    pub(crate) fn activity(&self) -> String {
        let mut rows = Vec::new();
        for desk in self.desks.borrow().values() {
            if let Some(run) = &desk.actions.borrow().running {
                rows.push(format!(
                    "{} · {} · Running",
                    desk.project.borrow().name,
                    run.kind.title()
                ));
            }
            for job in desk.jobs.borrow().iter().filter(|job| job.status.pending()) {
                let provider = job.client.map_or("Ollama", |c| c.label());
                rows.push(format!(
                    "{} · {} · {} · {}",
                    desk.project.borrow().name,
                    job.role.name(),
                    provider,
                    job.status.label()
                ));
            }
        }
        if rows.is_empty() {
            "No running or queued tasks in any workspace.".into()
        } else {
            rows.join("\n")
        }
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
        let role = Role::ALL
            .into_iter()
            .find(|r| r.name() == role)
            .ok_or("Unknown agent role.")?;
        self.local_draft(
            project,
            role,
            text,
            "Draft from a local MCP client. Check it before submitting.",
        )
    }

    /// The terminal and a manual paste from any app both end at an editable
    /// local draft. No prior attachments, client choice or permission to
    /// execute commands can cross this boundary.
    pub(crate) fn troubleshoot(
        self: &Rc<Self>,
        project: &Project,
        excerpt: &str,
    ) -> Result<(), String> {
        let task = format!("{DIAGNOSTIC_TEMPLATE}{excerpt}");
        self.local_draft(
            project,
            Role::Debugger,
            &task,
            crate::locale::tr(
                "Remove passwords, keys and private paths before sending to local Ollama.",
            ),
        )
    }

    /// A reviewed report is a one-off draft. Never change the saved
    /// destination, import a screenshot, or inherit a tool proposal.
    pub(crate) fn codex_report(
        self: &Rc<Self>,
        project: &Project,
        text: &str,
    ) -> Result<(), &'static str> {
        use crate::locale::tr;
        if !project.access.external_ai {
            return Err(tr(
                "External AI is off. Enable it in Workspace & AI to prepare a Codex draft.",
            ));
        }
        if text.trim().is_empty() {
            return Err(tr("Add text before preparing a report."));
        }
        if text.len() > 8192 {
            return Err(tr("Shorten the draft to 8 KiB before creating a task."));
        }
        if !text.chars().all(crate::support::visible) {
            return Err(tr(
                "This text contains hidden control characters. Paste plain text instead.",
            ));
        }
        let desk = self.desk(project);
        if !desk.draft.borrow_mut().begin_report(text) {
            return Err(tr("Finish or clear the existing draft first."));
        }
        desk.reset_probe();
        desk.go_with_notice(Screen::New, Some(tr("Check this report for private information. Review the Codex request separately before sending.")));
        Ok(())
    }

    /// Lock, workspace changes and access revocation also reach reports
    /// transferred out of the support window. Leave approved jobs alone.
    pub(crate) fn revoke_reports(&self) {
        let desks: Vec<_> = self.desks.borrow().values().cloned().collect();
        for desk in desks {
            if !desk.retire_report() {
                continue;
            }
            match desk.screen.get() {
                Screen::New | Screen::Review | Screen::Copy => {
                    desk.notice.take();
                    desk.screen.set(Screen::New);
                    // No automatic model discovery while locking.
                    desk.render();
                }
                Screen::Task(_) => desk.render(),
                _ => {}
            }
        }
    }

    fn local_draft(
        self: &Rc<Self>,
        project: &Project,
        role: Role,
        text: &str,
        source: &'static str,
    ) -> Result<(), String> {
        use crate::locale::tr;

        if !project.access.local_ai {
            return Err(tr("Local AI is off in the current workspace.").into());
        }
        if text.len() > 8192 {
            return Err(tr("Shorten the draft to 8 KiB before creating a task.").into());
        }
        let desk = self.desk(project);
        {
            let mut draft = desk.draft.borrow_mut();
            if draft.occupied() {
                return Err(tr("Finish or clear the existing draft first.").into());
            }
            // An imported draft always starts local, even when another client
            // was the last interactive choice in this project.
            draft.client = None;
            draft.proposal = None;
            draft.role = role;
            draft.prompt = text.into();
        }
        desk.reset_probe();
        // A minimized panel can be restored without another render. Install
        // the source warning together with the draft, before building its UI.
        desk.go_with_notice(Screen::New, Some(source));
        Ok(())
    }

    fn get(&self, id: u64) -> Option<Rc<Desk>> {
        self.desks.borrow().get(&id).cloned()
    }

    /// Only summarize a desk already in memory. Constructing one here
    /// would read history during startup or an ordinary project switch.
    pub(crate) fn handoff(&self, id: u64) -> Handoff {
        let Some(desk) = self.get(id) else {
            return Handoff::default();
        };
        let draft = desk.draft.borrow();
        let action = desk
            .actions
            .borrow()
            .running
            .as_ref()
            .map(|a| a.kind.title());
        let jobs = desk
            .jobs
            .borrow()
            .iter()
            .filter(|j| j.status != Status::Completed)
            .map(|j| (j.id, j.role.name(), j.status.label()))
            .collect();
        Handoff {
            draft: !draft.prompt.trim().is_empty() || !draft.context.is_empty(),
            action,
            jobs,
        }
    }

    /// The taskbar and workspace cards use the same accounting as the
    /// permission and archive guards, including work in hidden projects.
    pub fn queue(&self, project: u64) -> (usize, usize) {
        let running = self
            .active
            .borrow()
            .as_ref()
            .is_some_and(|(key, _)| key.project == project);
        let waiting = self
            .waiting
            .borrow()
            .iter()
            .filter(|request| request.key.project == project)
            .count();
        let action = self
            .get(project)
            .is_some_and(|d| d.actions.borrow().running.is_some());
        (usize::from(running) + usize::from(action), waiting)
    }

    pub fn count(&self, project: Option<u64>) -> usize {
        if let Some(id) = project {
            let (running, queued) = self.queue(id);
            return running + queued;
        }
        let actions = self
            .desks
            .borrow()
            .values()
            .filter(|desk| desk.actions.borrow().running.is_some())
            .count();
        self.waiting.borrow().len() + usize::from(self.active.borrow().is_some()) + actions
    }

    pub fn forget(&self, id: u64) {
        if self.count(Some(id)) == 0 {
            self.desks.borrow_mut().remove(&id);
            self.journals.borrow_mut().remove(&id);
        }
    }

    pub fn configure(&self, project: &Project) {
        let Some(desk) = self.get(project.id) else {
            return;
        };
        let old = desk.project.replace(project.clone());
        // A context adjustment changes only the model's token budget. Keep
        // the user's draft and reviewed attachments intact for a retry.
        if !old.access.same_permissions(project.access) || old.root != project.root {
            // Discard pending approvals on *any* policy change. In particular
            // never send a cached file snapshot after its grant was revoked.
            desk.reviewed.take();
            desk.actions.replace(actions::State::default());
            desk.draft.borrow_mut().proposal = None;
            desk.reset_probe();
            desk.stop_read();
            desk.preview.take();
            desk.overview.take();
            desk.draft.borrow_mut().context.clear();
            if desk.screen.get() != Screen::Actions {
                desk.screen.set(Screen::New);
            }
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
            if !request
                .review
                .destination
                .permitted(desk.project.borrow().access)
            {
                desk.finish(
                    key.job,
                    Status::Stopped,
                    "This destination is no longer allowed.".into(),
                );
                continue;
            }
            match self.start(&desk, request) {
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
                process.stop();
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
            child.stop();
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
            client: config::load_for(id, "agent-client"),
            model,
            ..Draft::default()
        };
        Rc::new(Self {
            owner: Rc::downgrade(owner),
            project: RefCell::new(project.clone()),
            jobs: RefCell::new(jobs),
            next: Cell::new(next),
            draft: RefCell::new(draft),
            report_buffers: Default::default(),
            view: Default::default(),
            sidebar: Default::default(),
            activity_rows: Default::default(),
            activity_settings: Default::default(),
            screen: Default::default(),
            reviewed: Default::default(),
            actions: Default::default(),
            journal: owner.journal(id),
            client_probe: Default::default(),
            installation: Default::default(),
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
        if self.write_history(None).is_err() {
            self.notice.replace(Some(
                "Could not save results. This session still has a copy.".into(),
            ));
        }
    }

    /// Commit a removal before discarding the in-memory row. If storage
    /// is unavailable, a visible result still gives the user a retry path.
    fn write_history(&self, exclude: Option<u64>) -> std::io::Result<()> {
        if !self.project.borrow().access.keep_results {
            return Ok(());
        }
        let jobs = self.jobs.borrow();
        // A proposal may contain the complete replacement file. Keep it
        // in this session only, regardless of the ordinary chat preference.
        let finished: Vec<_> = jobs
            .iter()
            .filter(|j| Some(j.id) != exclude && !j.status.pending() && j.proposal.is_none())
            .collect();
        config::save_for(self.id(), "agent-history", &finished)
    }

    fn finish(self: &Rc<Self>, job: u64, status: Status, answer: String) {
        if !finish_job(&mut self.jobs.borrow_mut(), job, status, answer) {
            return;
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
        if let Some(row) = self.jobs.borrow().iter().find(|j| j.id == job) {
            self.journal
                .borrow_mut()
                .update(activity::Origin::Task(job), row.status);
        }
        if self.screen.get() == Screen::Task(job) {
            self.render();
        } else {
            self.fill_jobs();
            self.refresh_activity();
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
            if desk.screen.get() == Screen::New && desk.draft.borrow().client.is_none() {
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
        let request = self.destination().and_then(|destination| {
            let text = self.draft.borrow().review()?;
            if let Destination::External(app) = &destination {
                crate::clients::preflight(app.client, &text)?;
            }
            Ok(Review {
                destination,
                text,
                proposal: self.draft.borrow().proposal,
            })
        });
        match request {
            Ok(review) => {
                self.reviewed.replace(Some(review));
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
        let Some(review) = self.reviewed.take() else {
            return;
        };
        if !review.matches(&self.draft.borrow(), self.project.borrow().access)
            || self.destination().is_err()
        {
            self.go(Screen::New);
            self.warn("The task changed. Check the model and review it again.".into());
            return;
        }
        let id = Job::available_id(self.next.get(), &self.jobs.borrow());
        self.next.set(id + 1);
        let mut row = Job::new(id, &self.draft.borrow());
        if let Destination::External(app) = &review.destination {
            row.model = format!("{} · {}", app.client.label(), app.model);
        }
        let key = Key {
            project: self.id(),
            job: id,
        };
        let request = Request { key, review };
        owner.waiting.borrow_mut().push_back(request);
        self.journal.borrow_mut().record(
            activity::Origin::Task(id),
            row.client.map_or("Ollama", |client| client.label()),
            row.role.name(),
            Status::Queued,
        );
        self.jobs.borrow_mut().push_front(row);
        self.clear_draft();
        self.draft.borrow_mut().proposal = None;
        self.go(Screen::Task(id));
        owner.dispatch();
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.reset_probe();
        if let Some(action) = self.actions.get_mut().running.take() {
            action.cancel.store(true, Ordering::Release);
        }
        if let Some(child) = self.discovery.take() {
            child.force_exit();
        }
        if let Some(flag) = self.reader.take() {
            flag.store(true, Ordering::Release);
        }
    }
}
