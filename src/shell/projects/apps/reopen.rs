//! Reopening is a separate, revocable grant for the active project's
//! reviewed launch list. Aster never records which apps were running.
use super::{clear, launch, supports_folder, App, Apps, LaunchSet, Project, Shell, Shortcut};
use crate::{locale::tr, session, shell::settings::startup_apps, ui};
use glib::{clone, ControlFlow};
use gtk::prelude::*;
use std::{collections::BTreeSet, os::unix::fs::MetadataExt, rc::Rc, time::UNIX_EPOCH};

struct Plan {
    recipients: Vec<(Shortcut, App)>,
    fingerprint: String,
    folder: Option<Folder>,
}

/// Bind automatic folder sharing to the reviewed directory. Its name alone
/// can point at a new checkout after sign-out. Birth time, when supported,
/// helps detect inode reuse without expiring approval on ordinary edits.
#[derive(serde::Serialize, Clone, Copy, PartialEq, Eq)]
struct Folder(u64, u64, Option<(u64, u32)>);

impl Folder {
    fn identity(project: &Project) -> Option<Self> {
        let metadata = project.root.as_ref()?.symlink_metadata().ok()?;
        let created = metadata
            .created()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|time| (time.as_secs(), time.subsec_nanos()));
        metadata
            .is_dir()
            .then(|| Self(metadata.dev(), metadata.ino(), created))
    }
}

impl Plan {
    /// Keep launch details in memory for the duration of a review only.
    /// Changing a launcher override or the program it invokes expires it.
    fn identity(app: &App) -> Option<serde_json::Value> {
        let info = app.info.downcast_ref::<gio::DesktopAppInfo>()?;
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

    fn review(project: &Project, set: &LaunchSet) -> Option<Self> {
        if set.apps.is_empty() || project.archived || project.check_folder().is_err() {
            return None;
        }
        let mut recipients = Vec::with_capacity(set.apps.len());
        let mut details = Vec::with_capacity(set.apps.len());
        for shortcut in &set.apps {
            let id = &shortcut.desktop_id;
            let app = App::installed(id)?;
            if startup_apps::managed_helper(id)
                || (shortcut.folder && (!supports_folder(&app) || project.root.is_none()))
            {
                return None;
            }
            details.push(Self::identity(&app)?);
            recipients.push((shortcut.clone(), app));
        }
        let folder = if set.apps.iter().any(|shortcut| shortcut.folder) {
            Some(Folder::identity(project)?)
        } else {
            None
        };
        let data = if let Some(folder) = folder {
            serde_json::to_vec(&(project.id, &project.root, &set.apps, details, folder))
        } else {
            serde_json::to_vec(&(project.id, &project.root, &set.apps, details))
        }
        .ok()?;
        let fingerprint =
            glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &data)?.to_string();
        Some(Self {
            recipients,
            fingerprint,
            folder,
        })
    }
}

impl Apps {
    pub(super) fn reopen_status(self: &Rc<Self>) {
        clear(&self.review);
        let set = self.set.borrow();
        let enabled = set.reopen.is_some();
        let approved = enabled
            && Plan::review(&self.project, &set)
                .is_some_and(|plan| Some(plan.fingerprint) == set.reopen);
        let message = if approved {
            tr("On · Aster reopens this list only when you sign in to this workspace. Editing the list turns this off.")
        } else if enabled {
            tr("Paused · Check this folder and its apps. Turn off reopening to review the list again.")
        } else {
            tr("Off · Review the list to reopen these apps when you sign in to this workspace. Switching workspaces never launches apps.")
        };
        let status = ui::paragraph(message, "pref-help");
        status.set_widget_name("project-reopen-status");
        self.review.add(&status);
        let action = ui::button(
            if enabled {
                tr("Disable Reopening")
            } else {
                tr("Review Apps…")
            },
            "secondary",
        );
        action.set_widget_name("project-reopen-action");
        action.set_halign(gtk::Align::Start);
        action.set_sensitive(enabled || !set.apps.is_empty());
        if let Some(a) = action.accessible() {
            a.set_description(message);
        }
        action.connect_clicked(clone!(@weak self as view => move |button| {
            if !button.is_mapped() || view.current().is_none() { return; }
            if enabled {
                view.edit(|set| set.reopen = None);
                view.focus_review();
            } else {
                view.review_reopening();
            }
        }));
        self.review.add(&action);
        self.review.show_all();
    }

    pub(super) fn focus_review(&self) {
        if let Some(button) = self.review.children().last() {
            button.grab_focus();
        }
    }

    fn review_reopening(self: &Rc<Self>) {
        let set = self.set.borrow().clone();
        let Some(plan) = Plan::review(&self.project, &set) else {
            self.edit_review_failed(tr("Check the workspace folder and remove unavailable apps or session helpers before enabling reopening."));
            return;
        };
        clear(&self.review);
        self.review.add(&ui::paragraph(
            tr("Only at a normal Aster sign-in. Apps already open or enabled in Startup Manager are skipped."),
            "pref-help",
        ));
        if set.apps.iter().any(|s| s.folder) {
            let folder = ui::paragraph(&self.project.location(), "pref-title");
            folder.set_selectable(true);
            self.review.add(&folder);
        }
        let mut entries = vec![];
        for (shortcut, app) in &plan.recipients {
            let mut label = format!("{} · {}", app.name, app.id);
            if shortcut.folder {
                label.push_str(" · ");
                label.push_str(tr("Receives this folder"));
            }
            entries.push(label);
        }
        let recipients = entries.join("\n");
        let text = ui::paragraph(&recipients, "pref-help");
        text.set_widget_name("project-reopen-list");
        self.review.add(&text);
        let actions = ui::hbox(6);
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.set_widget_name("project-reopen-cancel");
        cancel.connect_clicked(clone!(@weak self as view => move |button| {
            if button.is_mapped() {
                view.reopen_status();
                view.focus_review();
            }
        }));
        actions.add(&cancel);
        let enable = ui::button(tr("Enable Reopening"), "primary");
        enable.set_widget_name("project-reopen-enable");
        if let Some(a) = enable.accessible() {
            a.set_description(&format!("{} · {recipients}", self.project.location()));
        }
        let approved = plan.fingerprint;
        enable.connect_clicked(clone!(@weak self as view => move |button| {
            if !button.is_mapped() || view.current().is_none() { return; }
            let current = LaunchSet::load(&view.project);
            if set == current && Plan::review(&view.project, &current)
                .is_some_and(|plan| plan.fingerprint == approved)
            {
                view.edit(|set| set.reopen = Some(approved.clone()));
                view.focus_review();
            } else {
                view.set.replace(current);
                view.edit_review_failed(tr("The app list changed. Review it again before enabling reopening."));
            }
        }));
        actions.add(&enable);
        self.review.add(&actions);
        self.review.show_all();
        cancel.grab_focus();
    }

    fn edit_review_failed(self: &Rc<Self>, message: &str) {
        self.populate();
        self.focus_review();
        self.review.add(&ui::paragraph(message, "warning"));
        self.review.show_all();
    }
}

impl Shell {
    /// Startup Manager holds the once-per-login claim, even if the shell
    /// restarts. An explicit workspace switch never calls this path.
    pub(in crate::shell) fn reopen_project_apps(self: &Rc<Self>, startup_ids: &BTreeSet<String>) {
        if session::standalone() && !session::recovery() {
            self.queue_project_apps(startup_ids);
        }
    }

    #[cfg(test)]
    pub(crate) fn test_project_login(self: &Rc<Self>, startup_ids: &BTreeSet<String>) {
        self.queue_project_apps(startup_ids);
    }

    fn queue_project_apps(self: &Rc<Self>, startup_ids: &BTreeSet<String>) {
        let project = self.project();
        let revision = self.workspace_revision.get();
        let set = LaunchSet::load(&project);
        let Some(approved) = set.reopen.clone() else {
            return;
        };
        let mut skip = startup_ids.clone();
        let mut queue = None;
        // Validate the whole grant before the first launch, then recheck
        // the saved list and the individual recipient before each request.
        // Avoid resolving all installed launchers once per idle callback.
        glib::idle_add_local(
            clone!(@weak self as shell => @default-return ControlFlow::Break, move || {
                if session::recovery() || shell.workspace_revision.get() != revision
                    || shell.project().id != project.id || LaunchSet::load(&project) != set
                {
                    return ControlFlow::Break;
                }
                if queue.is_none() {
                    let Some(plan) = Plan::review(&project, &set).filter(|p| p.fingerprint == approved) else {
                        shell.message(tr("Project apps were paused. Review reopening in Project Apps."));
                        return ControlFlow::Break;
                    };
                    queue = Some((plan.folder, plan.recipients.into_iter().peekable()));
                }
                let Some((folder, queue)) = queue.as_mut() else { return ControlFlow::Break };
                let tasks = shell.taskbar().tasks();
                if let Some(windows) = tasks.project_windows() {
                    let apps = shell.launcher.apps();
                    for window in windows {
                        if let Some(app) = apps.for_window(&window.app_id) {
                            skip.insert(app.id.clone());
                        }
                    }
                }
                let Some((shortcut, reviewed)) = queue.find(|(shortcut, _)| skip.insert(shortcut.desktop_id.clone()))
                    else { return ControlFlow::Break };
                let Some(app) = App::installed(&shortcut.desktop_id)
                    .filter(|app| Plan::identity(app) == Plan::identity(&reviewed)
                        && project.check_folder().is_ok()
                        && folder.is_none_or(|approved| Folder::identity(&project) == Some(approved)))
                    else {
                        shell.message(tr("Project apps were paused. Review reopening in Project Apps."));
                        return ControlFlow::Break;
                    };
                if launch(&shell, &app, &shortcut, &project, &shell.window.display(), true).is_err() {
                    shell.message(tr("A project app could not start. Check Project Apps in Settings."));
                }
                if queue.peek().is_some() { ControlFlow::Continue } else { ControlFlow::Break }
            }),
        );
    }
}
