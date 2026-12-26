//! A review is a one-use capability for a typed action. Never interpret
//! display text, model responses or a restored transcript as an instruction.
//! No path, executable or command comes from the conversational parser.
use super::{Page, Shell};
use crate::{
    guidance::{intent::Intent, Target, ACTIONS},
    panel::Adjustment,
    terminal::Terminal,
    widgets::wallpaper::{preset_name, PRESET_HELP},
    workspaces::{Project, Registry},
};
use std::{
    cell::Cell,
    fs::{File, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    rc::Rc,
};

pub(crate) struct Plan {
    // These four fields are for plain GTK labels only. Execution always
    // uses the private, validated fields below.
    pub title: String,
    pub detail: String,
    pub warning: Option<String>,
    pub accept: &'static str,
    intent: Intent,
    origin: Project,
    target: Project,
    directory: Option<Directory>,
    revision: u64,
    used: Cell<bool>,
}

impl Plan {
    /// The approval button can say just “Open” or “Apply once”. Give the
    /// journal the actual action instead. Never copy a dynamic review title
    /// containing a project name, folder or other user-supplied argument.
    pub(crate) fn audit_title(&self) -> &'static str {
        match &self.intent {
            Intent::Action(tag) => native(tag).map_or(self.accept, |action| action.label),
            Intent::CenteredDock => "Center Dock",
            Intent::SwitchProject(_) => "Switch workspace",
            Intent::TerminalTabs(..) => "Open terminal tabs",
            Intent::Wallpaper(_) => "Set wallpaper",
            Intent::GitStatus => "Add Git overview",
            Intent::AgentActivity => "Open Agent activity",
        }
    }
}

const STALE: &str = "The workspace or its permissions changed. Request a new review.";

// Plain labels still honor invisible Unicode line breaks and bidirectional
// overrides. Never present a review whose suffix or surrounding text can
// be reordered by the selected folder's name. Ordinary RTL text is fine.
fn readable(text: &str) -> bool {
    !text.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

/// Keep the actual folder alive across review. An identical path can name
/// another directory after a checkout is moved, deleted or replaced.
pub(crate) struct Directory {
    path: PathBuf,
    handle: File,
}

impl Directory {
    pub(crate) fn open(project: &Project) -> Result<Self, String> {
        project.check_folder()?;
        let path = project.root.clone().unwrap_or_else(glib::home_dir);
        if !path.is_absolute() || !path.to_str().is_some_and(readable) {
            return Err("The starting folder cannot be displayed safely.".into());
        }
        // O_PATH pins the directory without enumerating its contents.
        let handle = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_CLOEXEC | libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&path)
            .map_err(|_| "The workspace folder is unavailable.")?;
        Ok(Self { path, handle })
    }

    pub(crate) fn recheck(&self, project: &Project) -> Result<(), String> {
        let current = Self::open(project)?;
        let identity = |dir: &Self| dir.handle.metadata().ok().map(|m| (m.dev(), m.ino()));
        if current.path != self.path
            || identity(self).is_none_or(|id| Some(id) != identity(&current))
        {
            return Err(
                "The selected folder was replaced. Check the workspace and try again.".into(),
            );
        }
        Ok(())
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }
}

/// A display name is not a primary key. Only a unique, complete name can
/// select a project. Never choose the first hit or revive an archived entry.
fn resolve<'a>(registry: &'a Registry, intent: &Intent) -> Result<&'a Project, String> {
    let name = match intent {
        Intent::SwitchProject(name) | Intent::TerminalTabs(_, Some(name)) => name,
        _ => return Ok(registry.active()),
    };
    if name.trim().is_empty() || !readable(name) || name.chars().count() > 48 {
        return Err("Use the full workspace name shown in Projects.".into());
    }
    let key = glib::casefold(name);
    let mut matches = registry
        .list()
        .iter()
        .filter(|p| glib::casefold(&p.name) == key);
    let selected = matches
        .next()
        .ok_or("No workspace has that name. Check Projects with Ctrl+Alt+W.")?;
    if matches.next().is_some() {
        return Err("Several workspaces share that name. Rename one in Projects first.".into());
    }
    if selected.archived {
        return Err("That workspace is archived. Restore it in Projects first.".into());
    }
    Ok(selected)
}

fn native(tag: &str) -> Result<&'static crate::guidance::Action, String> {
    ACTIONS
        .iter()
        .find(|action| action.tag == tag)
        .ok_or_else(|| "Unknown desktop control.".into())
}

const GLOBAL: &str = "This changes the panel in all workspaces. Use Ctrl+Alt+P to adjust it later.";

impl Shell {
    /// These small endpoints keep IPC away from the live inbox, calendar
    /// contents and widget recipes. Their callers must obtain local consent.
    pub(crate) fn do_not_disturb(&self) -> bool {
        self.notifications.silent()
    }

    pub(crate) fn set_do_not_disturb(&self, enabled: bool) {
        self.notifications.set_silent(enabled);
    }

    pub(crate) fn can_add_widget(&self, kind: crate::widgets::Kind) -> bool {
        self.board.can_add_builtin(self.project().id, kind)
    }

    pub(crate) fn add_widget(&self, kind: crate::widgets::Kind) -> Result<(), String> {
        self.board.add_builtin(self.project().id, kind)?;
        self.close();
        Ok(())
    }

    pub(crate) fn prepare_calendar(
        self: &Rc<Self>,
        draft: &crate::calendar::Draft,
    ) -> Result<(), &'static str> {
        self.show(Page::Calendar);
        self.calendar.prepare(draft)
    }

    /// Resolve the complete request before presenting a label. Planning
    /// never starts a shell, changes projects or reads repository metadata.
    pub(crate) fn plan_action(&self, intent: Intent) -> Result<Plan, String> {
        let origin = self.project();
        let target = resolve(&self.workspaces.borrow(), &intent)?.clone();
        if !readable(&target.name) {
            return Err("Rename this workspace in Projects so it can be displayed safely.".into());
        }
        let mut directory = None;
        let mut warning = None;
        let mut accept = "Apply once";
        let mut detail = format!("Workspace · {}", target.name);
        let title = match &intent {
            Intent::Action(tag) => {
                let action = native(tag)?;
                match action.target {
                    Target::Open(page) => {
                        accept = "Open";
                        if matches!(page, Page::Clipboard | Page::Trash) {
                            warning = Some("Recent items will be visible on this screen.".into());
                        }
                    }
                    Target::Setting(_) => {
                        accept = "Open";
                        detail = "Open this page in Aster Settings. You choose any changes there."
                            .into();
                    }
                    Target::Panel(_) => detail = GLOBAL.into(),
                }
                action.label.to_owned()
            }
            Intent::CenteredDock => {
                detail = GLOBAL.into();
                "Switch to a centered Dock".into()
            }
            Intent::SwitchProject(_) => {
                if target.id == origin.id {
                    return Err("That workspace is already open.".into());
                }
                if target.root.is_some() {
                    directory = Some(Directory::open(&target)?);
                }
                accept = "Switch";
                detail = format!(
                    "{}\nYour open shells and local tasks will keep running.",
                    target.location()
                );
                format!("Switch to “{}”", target.name)
            }
            Intent::TerminalTabs(count, _) => {
                if !(1..=6).contains(count) {
                    return Err("Choose between one and six new terminal tabs.".into());
                }
                let folder = Directory::open(&target)?;
                if !Terminal::can_start(&folder.path) {
                    return Err("Cannot enter that folder. Check its permissions.".into());
                }
                let scope = if target.id == origin.id {
                    "Workspace"
                } else {
                    "Switch to workspace"
                };
                detail = format!(
                    "{scope} · {}\nStart in {}",
                    target.name,
                    folder.path.display()
                );
                warning = Some("Each new tab starts your interactive shell with its usual startup files. Aster sends no commands.".into());
                directory = Some(folder);
                accept = if *count == 1 { "Open tab" } else { "Open tabs" };
                format!(
                    "Open {count} new terminal {}",
                    if *count == 1 { "tab" } else { "tabs" }
                )
            }
            Intent::Wallpaper(name) => {
                if preset_name(name) != Some(*name) {
                    return Err(PRESET_HELP.into());
                }
                detail = format!(
                    "Only “{}” will change. Your imported SVG stays saved.",
                    target.name
                );
                format!("Set wallpaper to {name}")
            }
            Intent::GitStatus => {
                self.board.can_add_git(&target)?;
                directory = Some(Directory::open(&target)?);
                detail = format!(
                    "{}\nShow the branch, commit and operations in progress. Working tree changes are not checked.",
                    target.location()
                );
                warning = Some("Reads local Git metadata once, then only on Refresh. No project files are sent to a model.".into());
                accept = "Add widget";
                "Add Git overview".into()
            }
            Intent::AgentActivity => {
                detail = self.agents.activity();
                accept = "Open Agent Center";
                "Agent activity".into()
            }
        };
        Ok(Plan {
            title,
            detail,
            warning,
            accept,
            intent,
            origin,
            target,
            directory,
            revision: self.workspace_revision.get(),
            used: Cell::new(false),
        })
    }

    /// Consume before calling GTK. A synchronous signal or double-click
    /// cannot replay a request, including one which failed validation.
    pub(crate) fn apply_action(self: &Rc<Self>, plan: &Plan) -> Result<(), String> {
        if plan.used.replace(true) {
            return Err("This review has already been used.".into());
        }
        if plan.revision != self.workspace_revision.get()
            || self.project() != plan.origin
            || resolve(&self.workspaces.borrow(), &plan.intent)? != &plan.target
        {
            return Err(STALE.into());
        }
        if let Some(dir) = &plan.directory {
            dir.recheck(&plan.target)?;
        }
        match &plan.intent {
            Intent::Action(tag) => native(tag)?.invoke(self),
            Intent::CenteredDock => self.adjust_panel(Adjustment::CenteredDock),
            Intent::SwitchProject(_) => self.switch_workspace(plan.target.id)?,
            Intent::TerminalTabs(count, _) => {
                let dir = plan.directory.as_ref().ok_or(STALE)?;
                if !Terminal::can_start(&dir.path) {
                    return Err("Cannot enter that folder. Check its permissions.".into());
                }
                if plan.origin.id != plan.target.id {
                    self.switch_workspace(plan.target.id)?;
                    // Parking the old tabs and saving workspaces can take
                    // time. Verify the newly mounted project before using
                    // the reviewed directory to launch any fresh shells.
                    if self.project() != plan.target {
                        return Err(STALE.into());
                    }
                    dir.recheck(&plan.target)?;
                }
                self.close();
                self.terminal.fresh_tabs(*count, &dir.path)?;
            }
            Intent::Wallpaper(name) => {
                self.board.use_preset(name)?;
                self.close();
            }
            Intent::GitStatus => {
                self.board.add_git(&plan.target)?;
                self.close();
            }
            Intent::AgentActivity => self.show_agent_activity(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn require_a_unique_full_name_across_all_projects() {
        // Use the public JSON schema, without writing any desktop settings.
        let mut book: Registry = serde_json::from_value(serde_json::json!({
            "active": 0,
            "entries": [
                {"id":0, "name":"Home", "root":null},
                {"id":1, "name":"Straße", "root":"/one"},
                {"id":2, "name":"Training", "root":"/two"}
            ]
        }))
        .unwrap();
        let switch = Intent::SwitchProject("STRASSE".into());
        let tabs = Intent::TerminalTabs(2, Some("straße".into()));
        assert_eq!(resolve(&book, &switch).unwrap().id, 1);
        assert_eq!(resolve(&book, &tabs).unwrap().id, 1);
        assert_eq!(
            resolve(&book, &Intent::TerminalTabs(1, None)).unwrap().id,
            0
        );
        for invalid in ["", " ", "Stra", "train", "Training ", "/one", "a\0b"] {
            assert!(resolve(&book, &Intent::SwitchProject(invalid.into())).is_err());
        }
        book.update(2, "strasse", Default::default()).unwrap();
        for request in [&switch, &tabs] {
            assert!(resolve(&book, request).is_err());
        }
        book.archive(2).unwrap();
        assert!(resolve(&book, &tabs).is_err(), "archived duplicate");
        book.update(2, "Training", Default::default()).unwrap();
        assert!(resolve(&book, &Intent::SwitchProject("training".into())).is_err());
    }

    #[test]
    fn review_binds_both_path_and_directory_identity() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Registry::default().active().clone();
        let original = dir.path().join("Project $(literal)");
        let moved = dir.path().join("Moved");
        fs::create_dir(&original).unwrap();
        project.root = Some(original.clone());
        let review = Directory::open(&project).unwrap();
        review.recheck(&project).unwrap();
        fs::rename(&original, &moved).unwrap();
        assert!(review.recheck(&project).is_err());
        fs::create_dir(&original).unwrap();
        assert!(review.recheck(&project).is_err());
        project.root = Some(moved);
        assert!(review.recheck(&project).is_err());
        assert!(readable("مشروع"));
        assert!(!readable("src\u{202e}name"));
        assert!(!readable("src\u{2028}line"));
    }
}
