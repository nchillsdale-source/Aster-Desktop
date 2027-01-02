//! Projects filter Aster's task strip and manage the matching native windows
//! when the compositor offers its private project interface. Store window
//! IDs, assignments and focus history only for the current connection.
//! Two windows of the same application can belong to different projects.

use super::{model::Window, Tasks};
use crate::{config, launcher::actions, locale::tr, shell::Shell, ui, workspaces::Registry};
use glib::clone;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    rc::{Rc, Weak},
};

const FILE: &str = "project-windows";

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
struct Options {
    hide: bool,
    focus: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            hide: true,
            focus: true,
        }
    }
}

#[derive(Default)]
pub(super) struct Projects {
    active: u64,
    names: Vec<(u64, String)>,
    assigned: HashMap<u32, u64>,
    focus: HashMap<u64, u32>,
    options: Options,
    all: bool,
}

impl Projects {
    fn sync(&mut self, registry: &Registry) {
        let active = registry.active().id;
        if self.active != active {
            // "All" is a temporary look at other projects. A switch always
            // lands on the new project's own windows and shared windows.
            self.all = false;
        }
        self.active = active;
        let available = || registry.list().iter().filter(|p| !p.archived);
        let mut counts = HashMap::new();
        for p in available() {
            *counts.entry(p.name.as_str()).or_insert(0) += 1;
        }
        self.names = available()
            .map(|p| {
                // Names need not be unique. Keep a visible distinction even
                // when two same-named folders were opened as projects.
                let label = if counts[p.name.as_str()] > 1 {
                    format!("#{}  ·  {}", p.id, p.name)
                } else {
                    p.name.clone()
                };
                (p.id, label)
            })
            .collect();
        // Archiving only makes these windows shared. Their processes
        // continue running and are immediately reachable from Home.
        self.assigned
            .retain(|_, project| self.names.iter().any(|(id, _)| id == project));
        self.focus
            .retain(|project, _| self.names.iter().any(|(id, _)| id == project));
    }

    fn belongs_elsewhere(&self, window: u32) -> bool {
        self.assigned
            .get(&window)
            .is_some_and(|id| *id != self.active)
    }

    fn visible(&self, window: u32) -> bool {
        self.all || !self.belongs_elsewhere(window)
    }

    fn label(&self, id: u64) -> Option<&str> {
        self.names
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, name)| name.as_str())
    }
}

pub(crate) struct ProjectWindow {
    pub id: u32,
    pub app_id: String,
    pub active: bool,
    pub minimized: bool,
    pub hidden: bool,
    pub title: String,
    pub project: Option<u64>,
    pub label: String,
}

impl Tasks {
    pub(crate) fn set_shell(&self, shell: Weak<Shell>) {
        let _ = self.shell.set(shell);
    }

    pub(crate) fn sync_projects(&self, registry: &Registry) {
        let mut state = self.projects.borrow_mut();
        if state.names.is_empty() {
            state.options = config::load(FILE);
        }
        let changed = state.active != registry.active().id;
        let archived: Vec<_> = state
            .names
            .iter()
            .filter(|(id, _)| registry.find(*id).is_none_or(|p| p.archived))
            .map(|(id, _)| *id)
            .collect();
        state.sync(registry);
        let active = state.active;
        let options = state.options;
        let focus = state.focus.get(&active).copied().filter(|id| {
            changed
                && options.focus
                && !state.belongs_elsewhere(*id)
                && self
                    .live
                    .borrow()
                    .iter()
                    .any(|w| w.id == *id && !w.minimized)
        });
        drop(state);
        self.windows
            .select_project(active, options.hide, &archived, focus);
        self.render();
        self.notify_projects();
    }

    pub(crate) fn project_options(&self) -> (bool, bool) {
        let options = self.projects.borrow().options;
        (options.hide, options.focus)
    }

    pub(crate) fn project_choices(&self) -> Vec<(u64, String)> {
        self.projects.borrow().names.clone()
    }

    pub(crate) fn set_project_options(&self, hide: bool, focus: bool) -> bool {
        let options = Options { hide, focus };
        if config::save(FILE, &options).is_err() {
            return false;
        }
        let mut state = self.projects.borrow_mut();
        state.options = options;
        let active = state.active;
        drop(state);
        self.windows.select_project(active, hide, &[], None);
        true
    }

    pub(crate) fn release_projects(&self) {
        self.projects.borrow_mut().assigned.clear();
        self.windows.release_projects();
        self.render();
        self.notify_projects();
    }

    pub(super) fn sync_assignments(&self, tasks: &[crate::windows::Task]) -> bool {
        if !self.windows.manages_projects() {
            return false;
        }
        let mut state = self.projects.borrow_mut();
        let active = state.active;
        let mut changed = false;
        for task in tasks {
            let project = task.project.filter(|p| state.label(*p).is_some());
            if state.assigned.get(&task.id).copied() != project {
                if let Some(id) = project {
                    state.assigned.insert(task.id, id);
                } else {
                    state.assigned.remove(&task.id);
                }
                changed = true;
            }
            if task.active
                && !task.minimized
                && !task.project_hidden
                && task.app_id != crate::SHELL_ID
                && !state.belongs_elsewhere(task.id)
                && !self
                    .live
                    .borrow()
                    .iter()
                    .any(|w| w.id == task.id && w.active)
            {
                state.focus.insert(active, task.id);
            }
        }
        changed
    }

    pub(crate) fn assign(&self, window: u32, project: Option<u64>) -> bool {
        // A menu can outlive a closed window or an archived project. Check
        // both IDs before changing the mapping. Never consult app titles.
        if !self
            .live
            .borrow()
            .iter()
            .any(|w| w.id == window && w.app_id != crate::SHELL_ID)
        {
            return false;
        }
        let mut state = self.projects.borrow_mut();
        if project.is_some_and(|id| state.label(id).is_none()) {
            return false;
        }
        if self.windows.manages_projects() {
            drop(state);
            self.windows.assign_project(window, project);
            return self.matches_window(window, project);
        }
        if let Some(project) = project {
            state.assigned.insert(window, project);
        } else {
            state.assigned.remove(&window);
        }
        drop(state);
        self.render();
        self.notify_projects();
        true
    }

    fn switch_to(&self, window: u32, project: u64) -> bool {
        if self.projects.borrow().assigned.get(&window).copied() != Some(project)
            || !self.live.borrow().iter().any(|w| w.id == window)
        {
            return false;
        }
        if let Some(shell) = self.shell.get().and_then(Weak::upgrade) {
            if let Err(message) = shell.switch_workspace(project) {
                shell.message(&message);
                return false;
            }
            return true;
        }
        false
    }

    pub(super) fn other_project(&self, window: u32) -> Option<u64> {
        let state = self.projects.borrow();
        state
            .assigned
            .get(&window)
            .copied()
            .filter(|id| *id != state.active)
    }

    pub(super) fn reveal_window(&self, window: u32) -> bool {
        self.other_project(window)
            .is_none_or(|project| self.switch_to(window, project))
    }

    /// Alt+Tab never changes projects. Even when the panel is temporarily
    /// showing all windows, include only current and shared IDs. Avoid
    /// allocating every window's title and project label per key press.
    pub(crate) fn cycle_ids(&self) -> Vec<u32> {
        let state = self.projects.borrow();
        self.live
            .borrow()
            .iter()
            .map(|w| w.id)
            .filter(|id| !state.belongs_elsewhere(*id))
            .collect()
    }

    /// Revalidate a selection from an open palette or overview without
    /// rebuilding every title, app ID and project label on every click.
    pub(crate) fn matches_window(&self, id: u32, project: Option<u64>) -> bool {
        self.windows.supported()
            && self.live.borrow().iter().any(|window| window.id == id)
            && self.projects.borrow().assigned.get(&id).copied() == project
    }

    pub(crate) fn project_windows(&self) -> Option<Vec<ProjectWindow>> {
        if !self.windows.supported() {
            return None;
        }
        let state = self.projects.borrow();
        let hide = state.options.hide && self.windows.manages_projects();
        Some(
            self.live
                .borrow()
                .iter()
                .map(|window| {
                    let project = state.assigned.get(&window.id).copied();
                    let title = if !window.title.is_empty() {
                        window.title.clone()
                    } else if !window.app_id.is_empty() {
                        crate::windows::caption(&window.app_id)
                    } else {
                        tr("Window").into()
                    };
                    ProjectWindow {
                        id: window.id,
                        app_id: window.app_id.clone(),
                        active: window.active,
                        minimized: window.minimized,
                        hidden: hide && state.belongs_elsewhere(window.id),
                        title,
                        project,
                        label: project
                            .and_then(|id| state.label(id))
                            .unwrap_or(tr("All Workspaces"))
                            .to_owned(),
                    }
                })
                .collect(),
        )
    }

    /// Only the active Settings page needs to redraw on changes. Its
    /// callback holds a Weak view, so closing Settings releases the page.
    pub(crate) fn watch_projects(&self, changed: impl Fn() + 'static) {
        self.project_changed.replace(Some(Box::new(changed)));
    }

    pub(super) fn notify_projects(&self) {
        if let Some(changed) = self.project_changed.borrow().as_ref() {
            changed();
        }
        // A rename or archive can change the map without a window event.
        if let Some(shell) = self.shell.get().and_then(Weak::upgrade) {
            shell.refresh_canvas();
        }
    }

    pub(super) fn retain_assignments(&self) {
        let mut state = self.projects.borrow_mut();
        state.assigned.retain(|id, _| self.windows.tracks(*id));
        state.focus.retain(|_, id| self.windows.tracks(*id));
    }

    /// Feed the grouping pass directly so filtering never copies every
    /// visible client's title and app ID into an intermediate list.
    pub(super) fn visible_windows<'a>(
        &'a self,
        live: &'a [Window],
    ) -> impl Iterator<Item = &'a Window> {
        let state = self.projects.borrow();
        let private = self.presenting.get();
        live.iter().filter(move |w| {
            if private {
                !state.belongs_elsewhere(w.id)
            } else {
                state.visible(w.id)
            }
        })
    }

    pub(super) fn project_hint(&self, members: &[u32]) -> Option<String> {
        let state = self.projects.borrow();
        let first = state.assigned.get(members.first()?);
        if members.iter().any(|id| state.assigned.get(id) != first) {
            return Some(tr("Multiple Workspaces").into());
        }
        state.label(*first?).map(str::to_owned)
    }

    /// This remains available when every live window belongs elsewhere
    /// and the active project has no pinned applications.
    pub(super) fn other_windows(&self, live: &[Window]) {
        let mut state = self.projects.borrow_mut();
        let other = live
            .iter()
            .filter(|w| state.belongs_elsewhere(w.id))
            .count();
        if other == 0 {
            state.all = false;
            return;
        }
        let show_all = !state.all;
        let text = if show_all {
            format!("{} · {other}", tr("Show windows from all workspaces"))
        } else {
            tr("Show current and shared windows").into()
        };
        let button = gtk::Button::new();
        button.set_widget_name("task-show-all");
        button.style_context().add_class("task-item");
        button.style_context().add_class("task-project-toggle");
        if state.all {
            button.style_context().add_class("active");
        }
        button.set_tooltip_text(Some(&text));
        if let Some(a) = button.accessible() {
            a.set_name(&text);
        }
        let line = ui::hbox(4);
        line.add(&ui::icon(
            if show_all {
                "view-grid-symbolic"
            } else {
                "view-restore-symbolic"
            },
            self.style.get().icon_size,
        ));
        let count = if show_all {
            format!("+{other}")
        } else {
            tr("All").to_owned()
        };
        line.add(&ui::label(&count, "task-title"));
        button.add(&line);
        button.connect_clicked(clone!(@strong self.owner as weak => move |button| {
            if !button.is_mapped() { return; }
            if let Some(tasks) = weak.upgrade() {
                tasks.projects.borrow_mut().all = show_all;
                tasks.render();
            }
        }));
        self.content.add(&button);
    }

    /// A second pane in the same popover avoids a nested Wayland popup
    /// grab on the narrow taskbar surface. The title above this control
    /// identifies the particular window within a grouped app.
    pub(super) fn assignment_row(
        self: &Rc<Self>,
        menu: &gtk::Popover,
        stack: &gtk::Stack,
        id: u32,
        title: &str,
    ) -> Option<gtk::Box> {
        let state = self.projects.borrow();
        if state.names.is_empty()
            || self
                .live
                .borrow()
                .iter()
                .any(|w| w.id == id && w.app_id == crate::SHELL_ID)
        {
            return None;
        }
        let assigned = state.assigned.get(&id).copied();
        let label = assigned
            .and_then(|project| state.label(project))
            .unwrap_or(tr("All Workspaces"));
        let row = ui::hbox(2);
        let choose = gtk::Button::new();
        choose.set_widget_name(&format!("task-assign-{id}"));
        choose.set_tooltip_text(Some(&format!("{} · {title}", tr("Assign Window"))));
        choose.style_context().add_class("task-project-pick");
        let inner = ui::hbox(7);
        inner.add(&ui::icon("folder-symbolic", 14));
        inner.pack_start(&ui::short(label, "caption", 24), true, true, 0);
        inner.add(&ui::icon("go-next-symbolic", 13));
        choose.add(&inner);
        let title = title.to_owned();
        choose.connect_clicked(
            clone!(@weak self as tasks, @weak menu, @weak stack, @strong title => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    tasks.pick_project(&menu, &stack, id, &title);
                }
            }),
        );
        row.pack_start(&choose, true, true, 0);
        if let Some(project) = assigned.filter(|p| *p != state.active) {
            let switch = ui::button(tr("Switch"), "task-switch");
            switch.set_widget_name(&format!("task-switch-{id}"));
            switch.set_tooltip_text(Some(&format!("{} · {label}", tr("Switch"))));
            switch.connect_clicked(clone!(@weak self as tasks, @weak menu => move |button| {
                if actions::dismiss(&menu, button) {
                    tasks.switch_to(id, project);
                }
            }));
            row.add(&switch);
        }
        Some(row)
    }

    fn pick_project(
        self: &Rc<Self>,
        menu: &gtk::Popover,
        stack: &gtk::Stack,
        window: u32,
        title: &str,
    ) {
        if let Some(old) = stack.child_by_name("assign") {
            stack.remove(&old);
        }
        let page = ui::vbox(4);
        let back = ui::button(&format!("‹  {}", tr("Assign Window")), "task-project-back");
        back.connect_clicked(clone!(@weak stack => move |_| stack.set_visible_child_name("tasks")));
        page.add(&back);
        page.add(&ui::short(title, "task-name", 28));
        let rows = ui::vbox(2);
        let state = self.projects.borrow();
        let assigned = state.assigned.get(&window).copied();
        let projects = std::iter::once((None, tr("All Workspaces").to_owned())).chain(
            state.names.iter().map(|(id, name)| {
                let name = if *id == state.active {
                    format!("{name} · {}", tr("Current"))
                } else {
                    name.clone()
                };
                (Some(*id), name)
            }),
        );
        for (id, name) in projects {
            let glyph = if assigned == id {
                "object-select-symbolic"
            } else {
                "folder-symbolic"
            };
            let button = actions::action(
                menu,
                glyph,
                &name,
                clone!(@weak self as tasks => move || {
                    tasks.assign(window, id);
                }),
            );
            button.set_widget_name(&format!(
                "task-project-{}",
                id.map_or_else(|| "all".into(), |i| i.to_string())
            ));
            button.set_tooltip_text(Some(&name));
            rows.add(&button);
        }
        page.add(&rows);
        stack.add_named(&page, "assign");
        page.show_all();
        stack.set_visible_child_name("assign");
        back.grab_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry(active: u64, archived: bool) -> Registry {
        serde_json::from_value(serde_json::json!({
            "active": active,
            "entries": [
                {"name":"Home", "root":null, "id":0},
                {"name":"UI", "root":"/project-1", "id":1},
                {"name":"UI", "root":"/project-2", "id":2, "archived":archived}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn assignments_are_individual_shared_by_default_and_release_on_archive() {
        let mut state = Projects::default();
        state.sync(&registry(1, false));
        assert!(state.visible(5));
        assert_ne!(state.label(1), state.label(2));
        state.assigned.extend([(5, 1), (6, 2), (7, 0)]);
        assert!(state.visible(5));
        assert!(!state.visible(6));
        assert!(!state.visible(7));
        assert!(state.visible(8));
        state.all = true;
        assert!(state.visible(6));
        state.sync(&registry(2, false));
        assert!(!state.visible(5));
        assert!(state.visible(6));
        assert!(state.visible(8));
        state.sync(&registry(0, true));
        assert_eq!(state.label(1), Some("UI"));
        assert!(!state.assigned.contains_key(&6));
        assert!(state.visible(6) && state.visible(7));
        assert!(!state.visible(5));
    }
}
