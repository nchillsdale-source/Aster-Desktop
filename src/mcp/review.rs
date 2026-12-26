//! Bind the local approval to the exact operation shown in Aster. This is
//! the only path from a desktop request to a side effect. No caller text,
//! chosen folder, model output or OS error goes into a wire response.
use super::tools::{Destination, Tool};
use crate::{
    guidance::intent::Intent,
    shell::{
        actions::{Directory, Plan},
        Shell,
    },
    widgets::Kind,
    workspaces::Project,
};
use std::rc::Rc;

/// Hold just one guard for the lifetime of the pending socket. Directory
/// handles are released on disconnect, decline, expiry or use.
pub(super) enum Guard {
    Plain,
    Plan(Box<Plan>),
    Folder(Directory),
    Switch(Box<Project>, Directory),
    Clock(bool),
    Silent(bool),
}

impl Guard {
    // The shared Plan checks its own generation, project permissions,
    // one-use state and folder identity inside Shell::apply_action.
    pub fn current(&self, shell: &Shell, names: bool) -> bool {
        match self {
            Self::Switch(target, directory) => {
                names
                    && shell.workspace_registry().find(target.id) == Some(target.as_ref())
                    && directory.recheck(target).is_ok()
            }
            Self::Folder(directory) => directory.recheck(&shell.project()).is_ok(),
            Self::Clock(before) => shell.panel.get().is_some_and(|p| p.hours24() == *before),
            Self::Silent(before) => shell.do_not_disturb() == *before,
            Self::Plain | Self::Plan(_) => true,
        }
    }
}

impl Tool {
    /// Called after checking the control grant and single pending slot.
    /// Localized labels are produced by the view from this immutable state.
    /// They never serve as a second copy of the executable instruction.
    pub fn review(&self, shell: &Shell, names: bool) -> Result<Guard, String> {
        let plan = |intent| shell.plan_action(intent).map(|p| Guard::Plan(Box::new(p)));
        match self {
            Self::Native(action) => plan(Intent::Action(action.tag)),
            Self::CenteredDock => plan(Intent::CenteredDock),
            Self::Terminal(tabs) => plan(Intent::TerminalTabs(*tabs, None)),
            Self::Wallpaper(name) => plan(Intent::Wallpaper(name)),
            Self::Widget(Kind::GitOverview) => plan(Intent::GitStatus),
            Self::Widget(kind) if !shell.can_add_widget(*kind) => {
                Err("This widget is unavailable.".into())
            }
            Self::Open(Destination::Lumen, _) | Self::Widget(Kind::FileChanges) => {
                Directory::open(&shell.project()).map(Guard::Folder)
            }
            Self::Switch(id) if names => {
                let registry = shell.workspace_registry();
                let target = registry
                    .find(*id)
                    .filter(|p| !p.archived)
                    .ok_or("Unknown workspace.")?;
                let directory = Directory::open(target)?;
                Ok(Guard::Switch(Box::new(target.clone()), directory))
            }
            Self::Clock(_) => {
                let before = shell.panel.get().ok_or("Panel unavailable.")?.hours24();
                Ok(Guard::Clock(before))
            }
            Self::Silent(_) => Ok(Guard::Silent(shell.do_not_disturb())),
            Self::Draft { .. }
            | Self::Calendar(_)
            | Self::Open(..)
            | Self::Setting { .. }
            | Self::Widget(_) => Ok(Guard::Plain),
            _ => Err("Unavailable desktop action.".into()),
        }
    }

    /// Static summaries only. Agent activity must never retain the draft,
    /// project name, current folder, schedule or other reviewed data.
    pub fn audit_title(&self) -> &'static str {
        match self {
            Self::Native(action) => action.label,
            Self::Open(_, label) => label,
            Self::Setting { .. } => "Open Aster Settings",
            Self::CenteredDock => "Center Dock",
            Self::Switch(_) => "Switch Workspace",
            Self::Draft { .. } => "Open Agent Center Draft",
            Self::Calendar(_) => "Open Calendar Draft",
            Self::Wallpaper(_) => "Set Wallpaper",
            Self::Terminal(_) => "Open Terminal Tabs",
            Self::Widget(_) => "Add Widget",
            Self::Clock(_) => "Set Clock Format",
            Self::Silent(_) => "Set Do Not Disturb",
            Self::Status | Self::Workspaces => "Read Desktop Status",
        }
    }

    pub fn apply(&self, shell: &Rc<Shell>, guard: &Guard) -> Result<String, String> {
        const FAILURE: &str =
            "Could not apply this action. Check the workspace and request a new review.";
        let message = match (self, guard) {
            (
                Self::Native(_)
                | Self::Wallpaper(_)
                | Self::Terminal(_)
                | Self::CenteredDock
                | Self::Widget(Kind::GitOverview),
                Guard::Plan(plan),
            ) => {
                shell.apply_action(plan).map_err(|_| FAILURE)?;
                return Ok(match self {
                    Self::Wallpaper(_) => {
                        "Wallpaper request accepted. Animated scenes finish loading locally.".into()
                    }
                    _ => format!("Approved and applied. {}", self.audit_title()),
                });
            }
            (Self::Open(Destination::Page(page), _), Guard::Plain) => {
                shell.show(*page);
                "Desktop view opened."
            }
            (Self::Open(Destination::Activity, _), Guard::Plain) => {
                shell.show_agent_activity();
                "Agent activity opened."
            }
            (Self::Open(Destination::Lumen, _), Guard::Folder(folder)) => {
                crate::launch_view("--files", folder.path())
                    .map_err(|_| "Could not start Lumen.")?;
                shell.close();
                "Lumen started."
            }
            (Self::Open(Destination::Bin, _), Guard::Plain) => {
                crate::lumen::open_bin().map_err(|_| "Could not start Lumen.")?;
                shell.close();
                "Lumen started in Recycle Bin."
            }
            (Self::Setting { id, .. }, Guard::Plain) => {
                shell.show_setting(id);
                "Settings page opened. No preference was changed."
            }
            (Self::Switch(id), Guard::Switch(_, _)) => {
                shell.switch_workspace(*id).map_err(|_| FAILURE)?;
                "Workspace switched."
            }
            (Self::Draft { role, text }, Guard::Plain) => {
                shell.prepare_agent(role, text).map_err(|_| {
                    "Check Local AI access and finish or clear the existing draft first."
                })?;
                "Draft opened for review. No model request was sent."
            }
            (Self::Calendar(draft), Guard::Plain) => {
                shell
                    .prepare_calendar(draft)
                    .map_err(|_| "Could not open the calendar draft.")?;
                "Calendar draft opened for review. Nothing was scheduled."
            }
            (Self::Widget(kind @ Kind::FileChanges), Guard::Folder(_))
            | (
                Self::Widget(kind @ (Kind::Clock | Kind::Monitor | Kind::Note | Kind::AgentQueue)),
                Guard::Plain,
            ) => {
                shell.add_widget(*kind).map_err(|_| FAILURE)?;
                "Widget added to the current workspace."
            }
            (Self::Clock(hours24), Guard::Clock(_)) => {
                shell.panel.get().ok_or(FAILURE)?.set_hours24(*hours24);
                "Clock format applied."
            }
            (Self::Silent(enabled), Guard::Silent(_)) => {
                shell.set_do_not_disturb(*enabled);
                "Do Not Disturb preference applied."
            }
            _ => return Err(FAILURE.into()),
        };
        Ok(message.into())
    }
}
