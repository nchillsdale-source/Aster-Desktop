//! The persistent launch list belongs to one Aster project. The temporary
//! mapping of live window IDs belongs to the task strip and is never saved.
//! A saved entry is an installed desktop ID plus an explicit folder option,
//! never a command, an argument string or a snapshot of running programs.
mod reopen;

use super::Shell;
use crate::{config, launcher::App, locale::tr, ui, workspaces::Project};
use glib::clone;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::{Rc, Weak},
};

const LIMIT: usize = 12;
const FILE: &str = "project-apps";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct LaunchSet {
    apps: Vec<Shortcut>,
    // Bound to the exact app, folder and desktop-entry details reviewed.
    #[serde(skip_serializing_if = "Option::is_none")]
    reopen: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Shortcut {
    desktop_id: String,
    #[serde(default)]
    folder: bool,
}

impl LaunchSet {
    fn load(project: &Project) -> Option<Self> {
        // Reopening is a persistent grant. Never arm a truncated list or
        // silently recover a malformed file into a writable empty list.
        let saved = config::private_profile::<Self>(project.id, FILE, 256 * 1024).ok()?;
        let mut checked = saved.clone();
        checked.clean(project.root.is_some());
        (checked == saved
            && saved.reopen.as_ref().is_none_or(|digest| {
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
            }))
        .then_some(saved)
    }

    fn clean(&mut self, has_folder: bool) {
        let mut seen = HashSet::new();
        self.apps.retain_mut(|entry| {
            if seen.len() == LIMIT {
                return false;
            }
            entry.folder &= has_folder;
            let id = &entry.desktop_id;
            App::valid_id(id) && seen.insert(id.clone())
        });
    }
}

impl Shell {
    pub(in crate::shell) fn project_apps(self: &Rc<Self>) -> gtk::Widget {
        let project = self.project();
        let page = ui::vbox(14);
        page.style_context().add_class("project-apps");
        let list = ui::preferences::group("");
        let line = ui::hbox(10);
        line.add(&ui::icon("application-x-executable-symbolic", 18));
        line.add(&ui::label(tr("Launch List"), "pref-title"));
        let count = ui::label("", "pref-value");
        count.set_widget_name("project-app-count");
        line.add(&count);
        let launch = ui::button(tr("Launch All"), "primary");
        launch.set_widget_name("project-app-launch-all");
        line.pack_end(&launch, false, false, 0);
        list.add(&line);
        let owner = ui::hbox(8);
        owner.add(&ui::icon("folder-symbolic", 15));
        let label = ui::short(&project.name, "pref-title", 32);
        label.set_tooltip_text(Some(&project.location()));
        owner.pack_start(&label, true, true, 0);
        owner.add(&ui::label(tr("Saved automatically"), "pref-help"));
        list.add(&owner);
        list.add(&ui::paragraph(
            tr("Add apps for this workspace. Use Launch all or the play button to open them. Removing an app leaves its windows open."),
            "pref-help",
        ));

        // Keep the disclosure next to Launch all even during a search.
        let folder_notice = ui::paragraph("", "pref-help");
        folder_notice.set_widget_name("project-app-folder-note");
        folder_notice.set_no_show_all(true);
        list.add(&folder_notice);

        // Keep search and matches together above the saved rows. Even
        // on a full list the user can see how to make space for a new app.
        let query = gtk::SearchEntry::new();
        query.set_widget_name("project-app-search");
        query.style_context().add_class("aster-search");
        query.set_placeholder_text(Some(tr("Find an installed app to add…")));
        if let Some(a) = query.accessible() {
            a.set_name(tr("Find an installed app"));
            a.set_description(tr(
                "Adding an app saves it to this list without opening it.",
            ));
        }
        list.add(&query);
        let matches = ui::vbox(3);
        list.add(&matches);
        let status = ui::paragraph("", "warning");
        status.set_widget_name("project-apps-status");
        status.set_no_show_all(true);
        list.add(&status);
        let saved = ui::vbox(5);
        list.add(&saved);
        page.add(&list);
        let reopen = ui::preferences::group(tr("Reopen at Sign-In"));
        let review = ui::vbox(7);
        reopen.add(&review);
        page.add(&reopen);
        let live = ui::preferences::group(tr("Open Windows"));
        let windows = ui::vbox(7);
        live.add(&windows);
        page.add(&live);

        let view = Rc::new(Apps {
            shell: Rc::downgrade(self),
            revision: self.workspace_revision.get(),
            set: RefCell::default(),
            shown: RefCell::default(),
            project,
            count,
            saved,
            query,
            matches,
            status,
            folder_notice,
            review,
            windows,
            window_rows: RefCell::default(),
            launch,
        });
        view.window_options(&live, &page);
        view.launch
            .connect_clicked(clone!(@weak view => move |button| {
                if button.is_mapped() { view.launch(None); }
            }));
        view.query
            .connect_changed(clone!(@weak view => move |_| view.find()));
        self.taskbar()
            .tasks()
            .watch_projects(clone!(@weak view => move || {
                if view.windows.is_mapped() { view.live(); }
            }));
        // The parent page is the sole strong owner. Buttons removed by a
        // catalog refresh or a project switch cannot restart an old session.
        page.connect_map(move |_| {
            view.reload();
            view.live();
        });
        page.upcast()
    }
}

struct Apps {
    shell: Weak<Shell>,
    revision: u64,
    project: Project,
    set: RefCell<LaunchSet>,
    // Available recipients at the time the Send Folder controls were drawn.
    shown: RefCell<HashMap<String, gio::AppInfo>>,
    count: gtk::Label,
    saved: gtk::Box,
    query: gtk::SearchEntry,
    matches: gtk::Box,
    status: gtk::Label,
    folder_notice: gtk::Label,
    review: gtk::Box,
    windows: gtk::Box,
    window_rows: RefCell<Vec<WindowRow>>,
    launch: gtk::Button,
}

/// Editors and terminals update titles frequently. Keep each GTK row
/// intact while its window ID and assignment still match. The title is
/// display text only and must never determine which window a button moves.
struct WindowRow {
    id: u32,
    project: Option<u64>,
    title: gtk::Label,
    assign: gtk::Button,
}

impl WindowRow {
    fn set_title(&self, title: &str, workspace: &Project) {
        if self.title.text().as_str() == title {
            return;
        }
        self.title.set_text(title);
        self.title.set_tooltip_text(Some(title));
        if let Some(a) = self.assign.accessible() {
            let target = if self.project == Some(workspace.id) {
                tr("All Workspaces")
            } else {
                &workspace.name
            };
            a.set_name(&format!("{} · {title} · {target}", tr("Show Window On")));
        }
    }
}

fn clear(container: &gtk::Box) {
    for widget in container.children() {
        container.remove(&widget);
    }
}

fn app_row(app: Option<&App>, id: &str) -> gtk::Box {
    let row = ui::hbox(8);
    row.style_context().add_class("project-app");
    let icon = app
        .and_then(|a| a.info.icon())
        .map(|icon| gtk::Image::from_gicon(&icon, gtk::IconSize::Button))
        .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 20));
    icon.set_pixel_size(20);
    row.add(&icon);
    let name = app.map_or(id, |a| &a.name);
    let title = ui::short(name, "project-name", 26);
    title.set_single_line_mode(true);
    title.set_tooltip_text(Some(&format!("{name} · {id}")));
    row.pack_start(&title, true, true, 0);
    row
}

/// Keep launch details in memory for the duration of a review only.
/// Changing a launcher override or the program it invokes expires it.
fn launcher_identity(info: &gio::AppInfo) -> Option<serde_json::Value> {
    let info = info.downcast_ref::<gio::DesktopAppInfo>()?;
    serde_json::to_value((
        info.filename(),
        info.display_name().to_string(),
        info.commandline(),
        info.boolean("DBusActivatable"),
        info.boolean("Terminal"),
        info.supports_files(),
        info.supports_uris(),
        info.string("Path").map(|s| s.to_string()),
    ))
    .ok()
}

fn matches_launcher(shown: &gio::AppInfo, current: &gio::AppInfo) -> bool {
    launcher_identity(shown).is_some_and(|before| launcher_identity(current) == Some(before))
}

fn supports_folder(app: &App) -> bool {
    app.info.supports_files() || app.info.supports_uris()
}

impl Apps {
    fn current(&self) -> Option<Rc<Shell>> {
        self.shell.upgrade().filter(|shell| {
            self.revision == shell.workspace_revision.get()
                && shell.workspaces.borrow().active().id == self.project.id
        })
    }

    fn notice(&self, text: &str) {
        self.status.set_text(text);
        self.status.set_visible(!text.is_empty());
    }

    fn reload(self: &Rc<Self>) {
        let saved = LaunchSet::load(&self.project);
        let readable = saved.is_some();
        self.set.replace(saved.unwrap_or_default());
        self.populate();
        if !readable {
            self.query.set_sensitive(false);
            clear(&self.matches);
            self.notice(tr("Project apps are paused. Check that project-apps.json is private and readable, then reopen Settings."));
        }
    }

    fn unchanged(self: &Rc<Self>) -> bool {
        let saved = LaunchSet::load(&self.project);
        if saved.as_ref() == Some(&*self.set.borrow()) {
            return true;
        }
        self.reload();
        if saved.is_some() {
            self.notice(tr(
                "The app list changed. Review the updated list before launching.",
            ));
        }
        false
    }

    fn edit(self: &Rc<Self>, update: impl FnOnce(&mut LaunchSet)) {
        if self.current().is_none() || !self.unchanged() {
            return;
        }
        let mut next = self.set.borrow().clone();
        update(&mut next);
        next.clean(self.project.root.is_some());
        if self.set.borrow().apps != next.apps {
            next.reopen = None;
        }
        if config::save_for(self.project.id, FILE, &next).is_ok() {
            self.set.replace(next);
            self.notice("");
        } else {
            self.notice(tr(
                "Could not save the launch list. Check the settings folder.",
            ));
        }
        self.populate();
    }

    // Saving rebuilds the rows, so transfer keyboard focus to the new
    // instance of the same checkbox instead of jumping back to search.
    fn restore_focus(list: &gtk::Box, name: &str) {
        for row in list.children() {
            if let Some(row) = row.downcast_ref::<gtk::Box>() {
                if let Some(child) = row
                    .children()
                    .iter()
                    .find(|item| item.widget_name() == name)
                {
                    child.grab_focus();
                    return;
                }
            }
        }
    }

    fn populate(self: &Rc<Self>) {
        if self.current().is_none() {
            return;
        }
        clear(&self.saved);
        let set = self.set.borrow();
        let mut available = HashMap::with_capacity(set.apps.len());
        self.count
            .set_text(&format!("{} / {LIMIT}", set.apps.len()));
        let mut folder_option = false;
        let mut sharing = 0;
        for item in &set.apps {
            let id = &item.desktop_id;
            let installed = App::installed(id);
            let app = installed.as_ref();
            let row = app_row(app, id);
            if let Some(app) = app {
                available.insert(id.clone(), app.info.clone());
                if self.project.root.is_some() && (supports_folder(app) || item.folder) {
                    folder_option = true;
                    let folder = gtk::CheckButton::with_label(tr("Send Folder"));
                    folder.set_widget_name(&format!("project-app-folder-{id}"));
                    sharing += usize::from(item.folder);
                    let hint = tr("Pass this workspace’s folder when launching this app here. The app uses its own file permissions.");
                    folder.set_tooltip_text(Some(hint));
                    if let Some(a) = folder.accessible() {
                        a.set_name(&format!("{} · {}", tr("Send Folder"), app.name));
                        a.set_description(hint);
                    }
                    folder.set_active(item.folder);
                    folder.connect_toggled(clone!(@weak self as view, @strong id => move |check| {
                        if !check.is_mapped() { return; }
                        let focused = check.is_focus();
                        view.edit(|set| {
                            if let Some(entry) = set.apps.iter_mut().find(|item| item.desktop_id == id) {
                                entry.folder = check.is_active();
                            }
                        });
                        if focused {
                            Self::restore_focus(&view.saved, &check.widget_name());
                        }
                    }));
                    row.add(&folder);
                }
                let open = ui::icon_button(
                    "media-playback-start-symbolic",
                    &format!("{} {}", tr("Launch"), app.name),
                );
                open.set_widget_name(&format!("project-app-launch-{id}"));
                open.connect_clicked(clone!(@weak self as view, @strong id => move |button| {
                    if button.is_mapped() { view.launch(Some(&id)); }
                }));
                row.add(&open);
            } else {
                row.add(&ui::label(tr("Unavailable"), "warning"));
            }
            let remove = ui::icon_button(
                "list-remove-symbolic",
                &format!(
                    "{} · {}",
                    tr("Remove from Launch List"),
                    app.map_or(id, |a| &a.name)
                ),
            );
            remove.set_widget_name(&format!("project-app-remove-{id}"));
            remove.connect_clicked(clone!(@weak self as view, @strong id => move |button| {
                if button.is_mapped() { view.edit(|set| set.apps.retain(|entry| entry.desktop_id != id)); }
            }));
            row.add(&remove);
            self.saved.add(&row);
        }
        let note = match sharing {
            0 => tr("Send Folder also applies when you approve reopening at sign-in.").to_owned(),
            1 => tr("1 app will receive this folder when launched here.").to_owned(),
            _ => format!(
                "{sharing} {}",
                tr("apps will receive this folder when launched here.")
            ),
        };
        self.folder_notice.set_text(&note);
        self.folder_notice.set_visible(folder_option);
        if let Some(a) = self.launch.accessible() {
            a.set_name(&format!("{} · {}", tr("Launch All"), self.project.name));
            a.set_description(if folder_option {
                &note
            } else {
                tr("Launch the available apps in this list.")
            });
        }
        self.launch.set_sensitive(!available.is_empty());
        self.shown.replace(available);
        self.saved.show_all();
        drop(set);
        self.reopen_status();
        self.find();
    }

    fn find(self: &Rc<Self>) {
        let Some(shell) = self.current() else { return };
        clear(&self.matches);
        let query = crate::launcher::fold(self.query.text().trim());
        let set = self.set.borrow();
        let full = set.apps.len() >= LIMIT;
        self.query.set_sensitive(!full);
        if full {
            self.matches.add(&ui::paragraph(
                tr("Remove an app to add another. The list holds 12."),
                "pref-help",
            ));
        } else if !query.is_empty() {
            let catalog = shell.launcher.apps();
            let candidates = catalog.iter().filter(|app| {
                // Reuse Start's pre-folded names and aliases. Full desktop
                // IDs remain searchable when two apps share a display name.
                !set.apps.iter().any(|entry| entry.desktop_id == app.id)
                    && (app.rank(&query).is_some() || app.id.to_lowercase().contains(&query))
            });
            for app in candidates.take(7) {
                let id = app.id.clone();
                let row = app_row(Some(app), &id);
                let add = ui::button(tr("Add"), "secondary");
                add.set_widget_name(&format!("project-app-add-{id}"));
                if let Some(a) = add.accessible() {
                    a.set_name(&format!("{} · {}", tr("Add"), app.name));
                    a.set_description(tr(
                        "Adding an app saves it to this list without opening it.",
                    ));
                }
                add.connect_clicked(clone!(@weak self as view => move |button| {
                    let Some(shell) = view.current() else { return };
                    if !button.is_mapped() || shell.launcher.apps().by_id(&id).is_none() {
                        return;
                    }
                    view.edit(|set| set.apps.push(Shortcut { desktop_id: id.clone(), folder: false }));
                    view.query.set_text("");
                    if view.query.is_sensitive(){view.query.grab_focus();}
                }));
                row.add(&add);
                self.matches.add(&row);
            }
            if self.matches.children().is_empty() {
                self.matches
                    .add(&ui::paragraph(tr("No other matching apps."), "pref-help"));
            }
        } else if set.apps.is_empty() {
            self.matches.add(&ui::paragraph(
                tr("Your launch list is empty."),
                "pref-help",
            ));
        }
        self.matches.show_all();
    }

    fn launch(self: &Rc<Self>, single: Option<&str>) {
        let Some(shell) = self.current() else { return };
        if shell.presenting() || !self.unchanged() {
            return;
        }
        // Check the whole batch before launching even the first app. An
        // unavailable app might have reappeared while this page was open.
        let pending: Vec<_> = self
            .set
            .borrow()
            .apps
            .iter()
            .filter(|item| single.is_none_or(|id| id == item.desktop_id))
            .map(|item| (item.clone(), App::installed(&item.desktop_id)))
            .collect();
        let changed = pending.iter().any(|(item, current)| {
            match (self.shown.borrow().get(&item.desktop_id), current) {
                (None, None) => false,
                (Some(shown), Some(app)) => !matches_launcher(shown, &app.info),
                _ => true,
            }
        });
        if changed {
            self.populate();
            self.notice(tr(
                "The app list changed. Review the updated list before launching.",
            ));
            return;
        }
        let mut opened = 0;
        let mut failed = Vec::new();
        for (shortcut, app) in pending {
            let Some(app) = app else {
                failed.push(shortcut.desktop_id);
                continue;
            };
            if launch(
                &shell,
                &app,
                &shortcut,
                &self.project,
                &self.launch.display(),
                false,
            )
            .is_ok()
            {
                opened += 1;
            } else {
                failed.push(app.name);
            }
        }
        if failed.is_empty() && opened > 0 {
            self.notice("");
            // The terminal drawer covers application windows in an
            // Aster session. Yield it without closing the user's tabs.
            shell.application_launched();
        } else {
            self.notice(&format!(
                "{} · {opened}. {} {}.",
                tr("Opened"),
                tr("Check the app or project folder for"),
                failed.join(", ")
            ));
        }
    }

    fn window_options(self: &Rc<Self>, group: &gtk::Box, page: &gtk::Box) {
        let Some(shell) = self.current() else { return };
        let (hide, focus) = shell.taskbar().tasks().project_options();
        let check = |key: &str, caption: &str, enabled: bool| {
            let control = gtk::CheckButton::new();
            control.set_widget_name(key);
            control.set_height_request(32);
            control.add(&ui::paragraph(caption, "pref-help"));
            ui::accessible_name(&control, caption);
            control.set_active(enabled);
            control
        };
        let options = ui::vbox(4);
        let hint = if shell.taskbar().windows().manages_projects() {
            tr("These settings apply to all projects. Shared windows stay visible. Manually minimized windows stay minimized.")
        } else {
            tr("These settings take effect in a normal Aster session with project window support.")
        };
        options.add(&ui::paragraph(hint, "pref-help"));
        let hiding = check(
            "project-hide-others",
            tr("Hide windows from other projects"),
            hide,
        );
        let focusing = check(
            "project-restore-focus",
            tr("Return to the last focused window"),
            focus,
        );
        for (control, first) in [(&hiding, true), (&focusing, false)] {
            if let Some(a) = control.accessible() {
                a.set_description(hint);
            }
            control.connect_toggled(clone!(@weak self as view => move |button| {
                if !button.is_mapped() { return; }
                let Some(shell) = view.current() else { return };
                let tasks = shell.taskbar().tasks();
                let (hide, focus) = tasks.project_options();
                let desired = button.is_active();
                if (if first { hide } else { focus }) == desired { return; }
                if !tasks.set_project_options(if first { desired } else { hide }, if first { focus } else { desired }) {
                    button.set_active(!desired);
                    shell.message(tr("Could not save the project window settings."));
                }
            }));
            options.add(control);
        }
        group.add(&options);
        group.reorder_child(&options, 1);
        ui::preferences::on_search(
            page,
            clone!(@weak self as view, @weak hiding, @weak focusing => move |query| {
                let query = crate::launcher::fold(query);
                if ["focus", "foco", "enfoque", "ventana activa"].iter().any(|word| query.contains(word)) {
                    focusing.grab_focus();
                } else if ["hide", "window", "assign", "shared", "ocultar", "ventana", "asignar", "compartir"]
                    .iter().any(|word| query.contains(word))
                {
                    hiding.grab_focus();
                } else if ["reopen", "sign", "startup", "reabrir", "iniciar"].iter().any(|word| query.contains(word)) {
                    if !view.set.borrow().apps.is_empty() {
                        view.focus_review();
                    } else {
                        view.query.grab_focus();
                    }
                }
            }),
        );
    }

    fn live(self: &Rc<Self>) {
        let Some(shell) = self.current() else { return };
        let tasks = shell.taskbar().tasks();
        let mut windows = tasks.project_windows();
        if let Some(list) = &mut windows {
            list.retain(|w| w.app_id != crate::SHELL_ID);
        }
        let mut rows = self.window_rows.borrow_mut();
        if let Some(live) = windows.as_ref().filter(|live| {
            !live.is_empty()
                && live.len() == rows.len()
                && live
                    .iter()
                    .zip(rows.iter())
                    .all(|(w, row)| w.id == row.id && w.project == row.project)
        }) {
            for (window, row) in live.iter().zip(rows.iter()) {
                row.set_title(&window.title, &self.project);
            }
            return;
        }
        // An assignment change rebuilds controls, including their action
        // targets. Restore focus by stable ID even if another client closed.
        let focused = self
            .windows
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
            .and_then(|w| w.focused_widget())
            .filter(|w| w.is_ancestor(&self.windows))
            .map(|w| w.widget_name());
        rows.clear();
        clear(&self.windows);
        if let Some(windows) = windows {
            self.windows.add(&ui::paragraph(
                tr("Choose a workspace in Overview or by right-clicking a task. Dialogs, tabs and linked windows move together for this session."), "pref-help"));
            if windows.iter().any(|window| window.project.is_some()) {
                let release = ui::button(tr("Share All Windows"), "secondary");
                release.set_widget_name("project-share-all");
                release.set_halign(gtk::Align::Start);
                let hint = tr(
                    "Clear all window assignments until you assign windows again. Apps stay open.",
                );
                release.set_tooltip_text(Some(hint));
                if let Some(a) = release.accessible() {
                    a.set_description(hint);
                }
                release.connect_clicked(clone!(@weak self as view => move |button| {
                    if !button.is_mapped() { return; }
                    let Some(shell) = view.current() else { return };
                    shell.taskbar().tasks().release_projects();
                    if let Some(row) = view.window_rows.borrow().first() {
                        row.assign.grab_focus();
                    };
                }));
                self.windows.add(&release);
            }
            if windows.is_empty() {
                self.windows
                    .add(&ui::label(tr("No app windows on this desktop."), "muted"));
            }
            for window in windows {
                let row = ui::hbox(6);
                row.style_context().add_class("project-app");
                let text = ui::vbox(1);
                let title = ui::short("", "project-name", 28);
                title.set_single_line_mode(true);
                text.add(&title);
                let scope = if window.project.is_some() {
                    window.label.as_str()
                } else {
                    tr("All Workspaces")
                };
                text.add(&ui::short(scope, "pref-help", 26));
                row.pack_start(&text, true, true, 0);
                let id = window.id;
                if let Some(target) = window.project.filter(|p| *p != self.project.id) {
                    let switch = ui::button(tr("Switch"), "task-switch");
                    switch.set_widget_name(&format!("project-window-switch-{id}"));
                    if let Some(a) = switch.accessible() {
                        a.set_name(&format!("{} · {scope}", tr("Switch")));
                    }
                    switch.connect_clicked(clone!(@weak self as view => move |button| {
                        let Some(shell) = view.current() else { return };
                        if !button.is_mapped() { return; }
                        if let Err(message) = shell.switch_workspace(target) {
                            view.notice(&message);
                        }
                    }));
                    row.add(&switch);
                }
                let assigned_here = window.project == Some(self.project.id);
                let assign = ui::button(
                    if assigned_here {
                        tr("Show on All")
                    } else {
                        tr("Assign Here")
                    },
                    "secondary",
                );
                assign.set_widget_name(&format!("project-window-assign-{id}"));
                if let Some(a) = assign.accessible() {
                    a.set_description(tr("Change this window’s workspace. The app stays open."));
                }
                assign.connect_clicked(clone!(@weak self as view => move |button| {
                    let Some(shell) = view.current() else { return };
                    if button.is_mapped() {
                        shell.taskbar().tasks().assign(id, (!assigned_here).then_some(view.project.id));
                    }
                }));
                row.add(&assign);
                self.windows.add(&row);
                let fields = WindowRow {
                    id,
                    project: window.project,
                    title,
                    assign,
                };
                fields.set_title(&window.title, &self.project);
                rows.push(fields);
            }
        } else {
            self.windows.add(&ui::paragraph(
                tr("Window assignments are available in an Aster login or a nested Aster session. Plasma keeps control of its own windows."), "pref-help"));
        }
        drop(rows);
        self.windows.show_all();
        if let Some(name) = focused {
            Self::restore_focus(&self.windows, &name);
        }
    }
}

/// Re-resolve desktop IDs from the installed catalog on every click.
/// Only a checked folder option can pass a path. GIO handles desktop file
/// argument expansion and desktop activation, without invoking a shell.
fn launch(
    shell: &Rc<Shell>,
    app: &App,
    shortcut: &Shortcut,
    project: &Project,
    display: &gdk::Display,
    automatic: bool,
) -> Result<(), ()> {
    let folder = if shortcut.folder {
        if !supports_folder(app) {
            return Err(());
        }
        let root = project.root.as_ref().ok_or(())?;
        project.check_folder().map_err(|_| ())?;
        Some(gio::File::for_path(root))
    } else {
        None
    };
    let project_id = project.id;
    shell.launcher
        .launch_observed(app, display, folder.as_slice(), clone!(@weak shell => move |pid, _, name| {
            if automatic {
                crate::shell::settings::startup_apps::project_started(pid, name);
            }
            if pid > 1 && shell.workspaces.borrow().find(project_id).is_some_and(|p| !p.archived) {
                shell.taskbar().windows().project_launched(pid, project_id);
            }
        }))
        .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_sets_are_bounded_and_folder_sharing_is_opt_in() {
        let mut set: LaunchSet = serde_json::from_value(serde_json::json!({
            "apps":[
                {"desktop_id":"editor.desktop"},
                {"desktop_id":"editor.desktop","folder":true},
                {"desktop_id":"../../fake.desktop"},
                {"desktop_id":"\u{7}.desktop"},
                {"desktop_id":"app\u{202e}.desktop"},
                {"desktop_id":".desktop"},
                {"desktop_id":"command"},
                {"desktop_id":"files.desktop","folder":true}
            ]
        }))
        .unwrap();
        set.clean(true);
        assert_eq!(set.apps.len(), 2);
        assert!(!set.apps[0].folder);
        assert!(set.apps[1].folder);
        for i in 0..30 {
            set.apps.push(Shortcut {
                desktop_id: format!("{i}.desktop"),
                folder: true,
            });
        }
        set.clean(false);
        assert_eq!(set.apps.len(), LIMIT);
        assert!(set.apps.iter().all(|entry| !entry.folder));
    }
}
