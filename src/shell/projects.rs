//! A workspace switch is a transaction at the shell boundary. Save pending
//! edits and the next registry first. Only then release UI controls and
//! redirect each feature, without changing the process's current directory.
mod apps;
mod transition;
use super::*;
use crate::{
    panel::Adjustment,
    workspaces::{Access, Project, Registry},
};
use std::path::Path;
pub(super) use transition::Transitions;

impl Shell {
    pub fn project(&self) -> Project {
        self.workspaces.borrow().active().clone()
    }

    /// Use the workspace that authorized the action. Switching projects
    /// can itself be the approved action, so the current ID can differ.
    pub(crate) fn record_approval(
        &self,
        workspace_id: u64,
        source: &'static str,
        summary: &'static str,
        succeeded: bool,
    ) {
        if self
            .workspaces
            .borrow()
            .find(workspace_id)
            .is_some_and(|p| !p.archived)
        {
            self.agents
                .record_approval(workspace_id, source, summary, succeeded);
        }
    }

    pub(crate) fn show_agent_activity(self: &Rc<Self>) {
        if self.block_project_access() {
            return;
        }
        self.agents.open_activity(&self.project());
        self.show(Page::Agents);
    }

    pub fn workspace_registry(&self) -> Registry {
        self.workspaces.borrow().clone()
    }

    pub fn job_count(&self, id: u64) -> usize {
        // queue() looks up this project directly. Scanning every open desk
        // for every row would make a visible workspace picker quadratic.
        let (running, queued) = self.agents.queue(id);
        running + queued
    }

    pub fn workspace_busy(&self, id: u64) -> bool {
        self.workspace_activity(id).1
    }

    pub(crate) fn workspace_activity(&self, id: u64) -> (usize, bool) {
        let jobs = self.job_count(id);
        let busy = jobs > 0 || self.terminal.workspace_busy(id) || self.assistant.busy(id);
        (jobs, busy)
    }

    pub fn agent_progress(&self) {
        let id = self.workspaces.borrow().active().id;
        let (running, queued) = self.agents.queue(id);
        self.board.agent_progress(id, running, queued);
        if let Some(panel) = self.panel.get() {
            panel.agent_progress(self.agents.count(None), self.bridge.waiting());
        }
    }

    pub(super) fn mount_project(&self) {
        if !self.workspaces.borrow_mut().finish_history_cleanup() {
            self.message(crate::locale::tr(
                "Saved AI history cleanup is pending. Retry in Workspace & AI.",
            ));
        }
        let project = self.project();
        self.taskbar().dismiss_tasks();
        settings::windows::mount_project(project.id);
        self.terminal
            .switch_workspace(project.id, project.root.as_deref());
        self.board.switch_workspace(project.id);
        self.launcher.switch_workspace(project.id);
        self.assistant.select(&project);
        self.identify(&project);
    }

    pub(crate) fn inspect_guide_prompt(&self, label: &gtk::Label) {
        self.guide_prompt.set(Some(label));
        label.set_text(&crate::guidance::Guide::new(&self.project(), self.nested).system());
    }

    // A visible Guide can stay open behind Settings. Refresh it after a
    // successful save even when GTK never unmaps or remaps the prompt.
    fn refresh_guide_prompt(&self, project: &Project) {
        if let Some(label) = self.guide_prompt.upgrade().filter(|l| l.is_mapped()) {
            label.set_text(&crate::guidance::Guide::new(project, self.nested).system());
        }
    }

    fn identify(&self, project: &Project) {
        self.refresh_guide_prompt(project);
        // Revocation must also clear an already visible Git snapshot. This
        // runs on permission edits even when the active ID did not change.
        self.board.configure_git(project);
        self.agent_progress();
        self.project_caption(project);
        self.taskbar()
            .tasks()
            .sync_projects(&self.workspaces.borrow());
    }

    pub(super) fn project_caption(&self, project: &Project) {
        let title = if self.presenting() || project.id == 0 {
            "Aster Desktop".into()
        } else {
            format!("Aster Desktop · {}", project.name)
        };
        self.window.set_title(&title);
        if self.presenting() {
            self.taskbar().workspace(0, crate::locale::tr("Projects"));
        } else {
            self.taskbar().workspace(project.id, &project.name);
        }
    }

    fn commit_workspace(&self, mut next: Registry, direction: Option<bool>) -> Result<(), String> {
        if self.presenting() {
            return Err(
                crate::locale::tr("End Presentation Mode to change workspaces.").to_owned(),
            );
        }
        let changed = next.active().id != self.project().id;
        if changed {
            self.board
                .flush_for_switch()
                .map_err(|e| format!("Could not save the current desktop. {e}"))?;
            self.launcher
                .flush_for_switch()
                .map_err(|e| format!("Could not save the current pins. {e}"))?;
        }
        next.save(&self.workspaces.borrow())?;
        self.workspace_revision
            .set(self.workspace_revision.get().wrapping_add(1));
        if changed {
            self.workspace_session
                .set(self.workspace_session.get().wrapping_add(1));
            self.end_cycle();
            self.dismiss_all_tools();
            // A shortcut knows its direction even when it wraps around.
            // For a direct selection use the order in the workspace picker.
            let forward = direction.unwrap_or_else(|| {
                let index = |id| next.list().iter().position(|p| p.id == id);
                index(next.active().id) > index(self.project().id)
            });
            self.transition_workspace(forward);
        } else {
            // Archiving an inactive workspace changes the registry but
            // keeps the current desktop, drafts and file access intact.
            self.invalidate_registry_views(false);
            self.close_page(Page::Workspaces);
        }
        self.workspaces.replace(next);
        if changed {
            self.bridge.invalidate("The active workspace changed.");
            self.mount_project();
            // Wait until the workspace picker has finished its own navigation.
            // A fast second switch must not resurrect the previous handoff.
            let revision = self.workspace_revision.get();
            self.pending_handoff.set(Some(revision));
            let weak = self.owner.clone();
            glib::idle_add_local_once(move || {
                let Some(shell) = weak.upgrade() else { return };
                if shell.pending_handoff.get() != Some(revision) {
                    return;
                }
                shell.pending_handoff.take();
                if shell.workspace_revision.get() == revision {
                    shell.show_handoff_if_enabled();
                }
            });
            self.message(&format!(
                "{} · {}",
                crate::locale::tr("Workspace"),
                self.project().name
            ));
        } else {
            self.taskbar()
                .tasks()
                .sync_projects(&self.workspaces.borrow());
        }
        Ok(())
    }

    pub fn switch_workspace(&self, id: u64) -> Result<(), String> {
        self.select_workspace(id, None)
    }

    fn select_workspace(&self, id: u64, direction: Option<bool>) -> Result<(), String> {
        let mut next = self.workspace_registry();
        next.select(id)?;
        if id == self.project().id {
            return Ok(());
        }
        self.commit_workspace(next, direction)
    }

    pub fn open_project(&self, path: &Path, name: &str) -> Result<(), String> {
        let mut next = self.workspace_registry();
        next.open(path, name)?;
        if next.active().id == self.project().id {
            self.close_page(Page::Workspaces);
            return Ok(());
        }
        self.commit_workspace(next, None)
    }

    pub fn archive_workspace(&self, id: u64) -> Result<(), String> {
        if self.workspace_busy(id) {
            return Err(
                "Close its terminal tabs and finish or stop active requests before archiving."
                    .into(),
            );
        }
        let mut next = self.workspace_registry();
        next.archive(id)?;
        self.commit_workspace(next, None)?;
        self.terminal.forget_workspace(id);
        self.assistant.forget(id);
        self.agents.forget(id);
        Ok(())
    }

    pub fn edit_workspace(&self, id: u64, name: &str, access: Access) -> Result<(), String> {
        let mut next = self.workspace_registry();
        let previous = next.find(id).ok_or("Workspace no longer exists.")?;
        let before = previous.access;
        let context_only = before.local_context != access.local_context
            && previous.name == name
            && before.same_permissions(access);
        if access != before && (self.job_count(id) > 0 || self.assistant.busy(id)) {
            return Err(
                "Stop or finish this project's AI requests before changing AI settings.".into(),
            );
        }
        next.update(id, name, access)?;
        let project = next.find(id).expect("updated workspace").clone();
        // First persist the opt-out and its pending cleanup ID together.
        // A failed validation or registry write leaves both histories intact.
        next.save(&self.workspaces.borrow())?;
        // The context limit does not change the targets of reviewed
        // desktop commands. Keep minimized tools and their drafts alive.
        // Recheck the normalized result so an implicit grant change always
        // follows the ordinary invalidation path below.
        if context_only && before.same_permissions(project.access) {
            self.workspaces.replace(next);
            self.agents.configure(&project);
            if self.project().id == id {
                self.refresh_guide_prompt(&project);
            }
            self.retry_history_cleanup(id);
            return Ok(());
        }
        self.workspace_revision
            .set(self.workspace_revision.get().wrapping_add(1));
        // Reports belong to the workspace ID and its effective permissions.
        // A rename must not discard reviewed text or the attached image.
        if self.project().id == id && !before.same_permissions(project.access) {
            self.revoke_support();
        }
        self.invalidate_registry_views(self.project().id == id);
        self.workspaces.replace(next);
        self.agents.configure(&project);
        self.assistant.configure(&project);
        // The in-memory writers have now stopped. A failed cleanup must
        // leave them off and present a retry, never roll back the opt-out.
        self.retry_history_cleanup(id);
        if self.project().id == id {
            self.bridge
                .invalidate("The active workspace settings changed.");
            self.assistant.select(&project);
            self.identify(&project);
            if let Some(heading) = self.handoff_heading.upgrade() {
                heading.set_text(&project.name);
                heading.set_tooltip_text(Some(&project.name));
            }
        } else {
            self.taskbar()
                .tasks()
                .sync_projects(&self.workspaces.borrow());
        }
        Ok(())
    }

    pub(crate) fn retry_history_cleanup(&self, id: u64) -> bool {
        let mut registry = self.workspaces.borrow_mut();
        if registry.history_pending(id) {
            registry.finish_history_cleanup();
        }
        !registry.history_pending(id)
    }

    pub(crate) fn cycle(&self, forward: bool) {
        if self.presenting() {
            self.feedback(crate::locale::tr(
                "End Presentation Mode to change workspaces.",
            ));
            return;
        }
        let id = self.workspaces.borrow().neighbor(forward);
        if id == self.project().id {
            self.message("Open a project with Ctrl+Alt+W to switch workspaces.");
        } else if let Err(e) = self.select_workspace(id, Some(forward)) {
            self.message(&e);
        }
    }

    pub fn panel_status(&self) -> serde_json::Value {
        self.taskbar().public_layout()
    }

    pub fn prepare_agent(self: &Rc<Self>, role: &str, text: &str) -> Result<(), String> {
        self.agents.prepare(&self.project(), role, text)?;
        self.show(Page::Agents);
        Ok(())
    }

    pub fn adjust_panel(self: &Rc<Self>, adjustment: Adjustment) {
        self.close();
        self.taskbar().adjust(adjustment);
        self.message("Panel updated · Ctrl+Alt+P opens Taskbar & Dock.");
    }
}
