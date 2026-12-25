//! A workspace switch is a transaction at the shell boundary. Save pending
//! edits and the next registry first. Only then release UI controls and
//! redirect each feature, without changing the process's current directory.
use super::*;
use crate::{
    panel::Adjustment,
    workspaces::{Access, Project, Registry},
};
use std::path::Path;

impl Shell {
    pub fn project(&self) -> Project {
        self.workspaces.borrow().active().clone()
    }
    pub fn workspace_registry(&self) -> Registry {
        self.workspaces.borrow().clone()
    }

    pub fn job_count(&self, id: u64) -> usize {
        self.agents.count(Some(id))
    }

    pub fn workspace_busy(&self, id: u64) -> bool {
        self.terminal.workspace_busy(id) || self.assistant.busy(id) || self.job_count(id) > 0
    }

    pub fn agent_progress(&self) {
        if let Some(panel) = self.panel.get() {
            panel.agent_progress(self.agents.count(None), self.bridge.waiting());
        }
    }

    pub(super) fn mount_project(&self) {
        let project = self.project();
        self.taskbar().dismiss_tasks();
        self.terminal
            .switch_workspace(project.id, project.root.as_deref());
        self.board.switch_workspace(project.id);
        self.launcher.switch_workspace(project.id);
        self.assistant.select(&project);
        self.identify(&project);
    }

    fn identify(&self, project: &Project) {
        let title = if project.id == 0 {
            "Aster Desktop".into()
        } else {
            format!("Aster Desktop · {}", project.name)
        };
        self.window.set_title(&title);
        self.taskbar().workspace(project.id, &project.name);
    }

    fn commit_workspace(&self, next: Registry) -> Result<(), String> {
        let changed = next.active().id != self.project().id;
        if changed {
            self.board
                .flush_for_switch()
                .map_err(|e| format!("Could not save the current desktop. {e}"))?;
            self.launcher
                .flush_for_switch()
                .map_err(|e| format!("Could not save the current pins. {e}"))?;
        }
        next.save()?;
        self.close();
        self.workspaces.replace(next);
        if changed {
            self.bridge.cancel_pending("The active workspace changed.");
            self.mount_project();
            self.message(&format!("Workspace · {}", self.project().name));
        }
        Ok(())
    }

    pub fn switch_workspace(&self, id: u64) -> Result<(), String> {
        let mut next = self.workspace_registry();
        next.select(id)?;
        self.commit_workspace(next)
    }

    pub fn open_project(&self, path: &Path, name: &str) -> Result<(), String> {
        let mut next = self.workspace_registry();
        next.open(path, name)?;
        self.commit_workspace(next)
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
        self.commit_workspace(next)?;
        self.terminal.forget_workspace(id);
        self.assistant.forget(id);
        self.agents.forget(id);
        Ok(())
    }

    pub fn edit_workspace(&self, id: u64, name: &str, access: Access) -> Result<(), String> {
        let mut next = self.workspace_registry();
        let before = next.find(id).ok_or("Workspace no longer exists.")?.access;
        if access != before && (self.job_count(id) > 0 || self.assistant.busy(id)) {
            return Err(
                "Stop or finish this project's AI requests before changing permissions.".into(),
            );
        }
        next.update(id, name, access)?;
        let project = next.find(id).expect("updated workspace").clone();
        if before.keep_results && !project.access.keep_results {
            // The settings screen spells out this consequence. Do not tell
            // the user stored history is off if a saved copy cannot be cleared.
            for file in ["agent-history", "assistant-history"] {
                let path = crate::config::directory_for(id).join(format!("{file}.json"));
                if path.try_exists().map_err(|e| e.to_string())? {
                    crate::config::write_bytes(&path, b"[]\n")
                        .map_err(|e| format!("Could not clear saved history. {e}"))?;
                }
            }
        }
        next.save()?;
        self.workspaces.replace(next);
        self.agents.configure(&project);
        self.assistant.configure(&project);
        if self.project().id == id {
            self.assistant.select(&project);
            self.identify(&project);
        }
        Ok(())
    }

    pub(crate) fn cycle(&self, forward: bool) {
        let id = self.workspaces.borrow().neighbor(forward);
        if id == self.project().id {
            self.message("Open a project with Ctrl+Alt+W to switch workspaces.");
        } else if let Err(e) = self.switch_workspace(id) {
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
