//! The picker edits a draft until the shell accepts a change. Only the shell
//! commits the registry and switches the board, terminal and AI sessions.
//! A failed operation leaves the current form and its input intact.
use super::{Access, Project};
use crate::{
    shell::{Page, Shell},
    ui,
};
use glib::clone;
use gtk::prelude::*;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

impl Shell {
    pub(crate) fn workspace_panel(self: &Rc<Self>, edit: Option<(u64, bool)>) -> gtk::Widget {
        let root = ui::vbox(0);
        root.set_widget_name("workspace-picker");
        root.style_context().add_class("workspace-picker");
        root.set_vexpand(true);
        let book = self.workspace_registry();
        if let Some((project, agents)) =
            edit.and_then(|(id, back)| book.find(id).map(|p| (p, back)))
        {
            mount(&root, settings(self, project, agents));
        } else {
            mount(&root, list(self, &root, book.list(), book.active().id));
        }
        root.upcast()
    }
}

fn mount(root: &gtk::Box, page: gtk::Box) {
    for child in root.children() {
        root.remove(&child);
    }
    root.pack_start(&page, true, true, 0);
    root.show_all();
}

fn focus(widget: &impl IsA<gtk::Widget>) {
    let weak = widget.as_ref().downgrade();
    glib::idle_add_local_once(move || {
        if let Some(widget) = weak.upgrade().filter(WidgetExt::is_mapped) {
            widget.grab_focus();
        }
    });
}

fn header(shell: &Rc<Shell>, text: &str, back: Option<Page>) -> gtk::Box {
    let row = ui::hbox(10);
    if let Some(page) = back {
        let button = ui::icon_button("go-previous-symbolic", "Back");
        button.connect_clicked(clone!(@weak shell => move |_| shell.show(page)));
        row.add(&button);
    }
    row.pack_start(&ui::label(text, "title"), true, true, 0);
    let close = ui::icon_button("window-close-symbolic", "Close workspaces");
    close.connect_clicked(clone!(@weak shell => move |_| shell.close()));
    row.pack_end(&close, false, false, 0);
    row
}

fn error_label() -> gtk::Label {
    let label = ui::paragraph("", "warning");
    label.set_widget_name("workspace-error");
    label.set_max_width_chars(72);
    label.set_lines(2);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_no_show_all(true);
    label
}

fn show_error(label: &gtk::Label, message: &str) {
    label.set_text(message);
    label.set_tooltip_text(Some(message));
    label.show();
}

/// Keep the meaningful part of a project path readable in narrow rows.
/// Only shorten a complete home-directory component. The tooltip and
/// registry retain the full path for identifying similarly named folders.
fn location(project: &Project, width: i32) -> gtk::Label {
    let full = project.location();
    let path = Path::new(&full);
    let short = path
        .strip_prefix(glib::home_dir())
        .map(|rest| Path::new("~").join(rest))
        .unwrap_or_else(|_| path.to_owned());
    let label = ui::short(&short.to_string_lossy(), "caption", width);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    label.set_tooltip_text(Some(&full));
    label
}

struct Row {
    id: u64,
    text: String,
    archived: bool,
    current: bool,
    widget: gtk::Box,
    status: gtk::Label,
    select: gtk::Button,
    archive: Option<gtk::Button>,
}

impl Row {
    fn new(
        shell: &Rc<Shell>,
        root: &gtk::Box,
        project: &Project,
        current: bool,
        error: &gtk::Label,
    ) -> Self {
        let id = project.id;
        let archived = project.archived;
        let home = id == 0;
        let widget = ui::hbox(9);
        widget.style_context().add_class("workspace-row");
        if current {
            widget.style_context().add_class("workspace-current");
        }

        let icon = ui::icon(
            if home {
                "user-home-symbolic"
            } else {
                "folder-symbolic"
            },
            18,
        );
        icon.style_context().add_class("workspace-icon");
        widget.add(&icon);
        let labels = ui::vbox(3);
        labels.add(&ui::short(&project.name, "workspace-name", 27));
        let path = location(project, 32);
        labels.add(&path);
        widget.pack_start(&labels, true, true, 0);

        let status = ui::label("", "caption");
        status.set_tooltip_text(Some(
            "An open terminal or AI request keeps a workspace active.",
        ));
        widget.add(&status);
        let action = if current {
            "Current"
        } else if archived {
            "Restore"
        } else {
            "Switch"
        };
        let select = ui::button(action, "workspace-select");
        select.set_widget_name(&format!("workspace-switch-{id}"));
        select.set_tooltip_text(Some(&format!("{action} · {}", project.name)));
        select.connect_clicked(clone!(@weak shell, @weak error => move |_| {
            if current {
                shell.close();
            } else if let Err(message) = shell.switch_workspace(id) {
                show_error(&error, &message);
            }
        }));
        widget.add(&select);

        let gear = ui::icon_button(
            "preferences-system-symbolic",
            &format!("Settings for {}", project.name),
        );
        gear.set_widget_name(&format!("workspace-settings-{id}"));
        gear.connect_clicked(
            clone!(@weak shell => move |_| shell.show(Page::WorkspaceSettings(id, false))),
        );
        widget.add(&gear);

        let archive = if home || archived {
            let space = ui::hbox(0);
            space.set_width_request(32);
            widget.add(&space);
            None
        } else {
            let button = gtk::Button::new();
            button.style_context().add_class("icon-button");
            button.set_widget_name(&format!("workspace-archive-{id}"));
            // Breeze and Adwaita expose different symbolic archive icons.
            let names = gio::ThemedIcon::from_names(&[
                "mail-archive-symbolic",
                "project_archive-symbolic",
                "package-x-generic-symbolic",
            ]);
            button.add(&gtk::Image::from_gicon(&names, gtk::IconSize::Button));
            button.connect_clicked(clone!(@weak shell, @weak root => move |_| {
                if let Some(project) = shell.workspace_registry().find(id) {
                    mount(&root, confirm_archive(&shell, project));
                }
            }));
            widget.add(&button);
            Some(button)
        };
        // Filtering controls the visibility of whole rows. A later shell
        // show_all must leave archived and nonmatching rows hidden.
        widget.show_all();
        widget.set_no_show_all(true);
        Self {
            id,
            archived,
            current,
            widget,
            status,
            select,
            archive,
            text: format!("{} {} {}", project.name, project.location(), path.text()).to_lowercase(),
        }
    }

    fn refresh(&self, shell: &Rc<Shell>) {
        let busy = shell.workspace_busy(self.id);
        let state = match shell.job_count(self.id) {
            _ if self.archived => "Archived".into(),
            0 if busy => "Active".into(),
            // The highlighted Current button already identifies this row.
            // Showing “Inactive” beside it would suggest a failed switch.
            0 if self.current => String::new(),
            0 => "Inactive".into(),
            1 => "1 task".into(),
            count => format!("{count} tasks"),
        };
        self.status.set_visible(!state.is_empty());
        if self.status.text().as_str() != state {
            self.status.set_text(&state);
            if busy {
                self.status.style_context().add_class("workspace-busy");
            } else {
                self.status.style_context().remove_class("workspace-busy");
            }
        }
        if let Some(button) = &self.archive {
            if button.is_sensitive() == busy || button.tooltip_text().is_none() {
                button.set_sensitive(!busy);
                button.set_tooltip_text(Some(if busy {
                    "Close the workspace’s terminal tabs and finish its AI tasks before archiving."
                } else {
                    "Archive workspace"
                }));
            }
        }
    }
}

fn list(shell: &Rc<Shell>, root: &gtk::Box, projects: &[Project], current: u64) -> gtk::Box {
    let page = ui::vbox(12);
    let head = header(shell, "Project workspaces", None);
    let add = ui::button("Open folder", "primary");
    add.set_widget_name("workspace-open-folder");
    let icon = ui::icon("folder-open-symbolic", 16);
    icon.set_margin_end(5);
    add.set_image(Some(&icon));
    add.set_always_show_image(true);
    add.connect_clicked(
        clone!(@weak shell, @weak root => move |_| mount(&root, open_folder(&shell, &root))),
    );
    head.add(&add);
    page.add(&head);

    let controls = ui::hbox(14);
    let filter = gtk::Entry::new();
    filter.set_widget_name("workspace-filter");
    filter.set_placeholder_text(Some("Filter by name or folder"));
    filter.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
    controls.pack_start(&filter, true, true, 0);
    let archived = gtk::CheckButton::with_label("Show archived");
    archived.set_widget_name("workspace-archived");
    archived.set_no_show_all(!projects.iter().any(|p| p.archived));
    controls.add(&archived);
    page.add(&controls);

    let error = error_label();
    let body = ui::vbox(5);
    body.set_margin_end(5);
    let mut sorted: Vec<_> = projects.iter().collect();
    sorted.sort_by_key(|p| (p.archived, p.id != current, p.id != 0));
    let rows: Rc<Vec<_>> = Rc::new(
        sorted
            .into_iter()
            .map(|p| {
                let row = Row::new(shell, root, p, p.id == current, &error);
                row.refresh(shell);
                body.add(&row.widget);
                row
            })
            .collect(),
    );

    let empty = ui::vbox(8);
    empty.set_valign(gtk::Align::Center);
    empty.set_margin(16);
    let symbol = ui::icon("folder-new-symbolic", 28);
    symbol.style_context().add_class("muted");
    let title = ui::label("Open your first project", "workspace-name");
    title.set_xalign(0.5);
    let hint = ui::paragraph(
        "Each project gets its own widgets, notes, pins and terminal tabs.",
        "muted",
    );
    hint.set_xalign(0.5);
    hint.set_justify(gtk::Justification::Center);
    empty.add(&symbol);
    empty.add(&title);
    empty.add(&hint);
    empty.show_all();
    empty.set_no_show_all(true);
    body.pack_start(&empty, true, true, 0);
    let scroll = ui::scroll(&body);
    page.pack_start(&scroll, true, true, 0);
    page.add(&error);

    let update = Rc::new(
        clone!(@strong rows, @weak filter, @weak archived, @weak empty, @weak symbol, @weak title, @weak hint, @weak error, @weak scroll => move || {
            let text = filter.text().to_lowercase();
            let clear = (!text.is_empty()).then_some("edit-clear-symbolic");
            filter.set_icon_from_icon_name(gtk::EntryIconPosition::Secondary, clear);
            let mut count = 0;
            for row in rows.iter() {
                let visible = (!row.archived || archived.is_active())
                    && text.split_whitespace().all(|term| row.text.contains(term));
                row.widget.set_visible(visible);
                count += usize::from(visible);
            }
            if count == 0 || rows.len() == 1 {
                let none = count == 0;
                symbol.set_from_icon_name(Some(if none { "edit-find-symbolic" } else { "folder-new-symbolic" }), gtk::IconSize::Button);
                title.set_text(if none { "No matching workspaces" } else { "Open your first project" });
                hint.set_text(if none { "Try another name or folder." } else { "Each project gets its own widgets, notes, pins and terminal tabs." });
            }
            empty.set_visible(count == 0 || rows.len() == 1);
            scroll.vadjustment().set_value(0.);
            error.hide();
        }),
    );
    update();
    filter.connect_changed(clone!(@strong update => move |_| update()));
    filter.connect_icon_press(|entry, position, _| {
        if position == gtk::EntryIconPosition::Secondary {
            entry.set_text("");
        }
        entry.grab_focus();
    });
    archived.connect_toggled(move |_| update());
    filter.connect_activate(clone!(@strong rows => move |_| {
        if let Some(row) = rows.iter().find(|row| row.widget.is_visible()) {
            row.select.emit_clicked();
        }
    }));
    // Shells and requests can finish while the picker is visible. Keep
    // archive availability current, with no polling once the list closes.
    glib::timeout_add_seconds_local(
        1,
        clone!(@weak shell, @weak page, @weak rows => @default-return glib::ControlFlow::Break, move || {
            if !page.is_mapped() { return glib::ControlFlow::Break; }
            for row in rows.iter() { row.refresh(&shell); }
            glib::ControlFlow::Continue
        }),
    );

    let foot = ui::hbox(8);
    foot.pack_start(
        &ui::label("Ctrl+Alt+← / →   Cycle workspaces", "caption"),
        true,
        true,
        0,
    );
    let agents = ui::button("Agent Center", "secondary");
    agents.set_tooltip_text(Some("Open Agent Center · Ctrl+Alt+A"));
    agents.connect_clicked(clone!(@weak shell => move |_| shell.show(Page::Agents)));
    foot.add(&agents);
    page.add(&foot);
    focus(&filter);
    page
}

fn folder_path(raw: &str, home: &Path) -> PathBuf {
    // Expand only a leading ~ component. Preserve spaces and shell characters
    // literally. Validation and canonicalization happen in Registry::open.
    let path = Path::new(raw);
    match path.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_owned(),
    }
}

fn name_entry(name: &str) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_widget_name("workspace-name");
    entry.set_max_length(48);
    entry.set_text(name);
    entry
}

fn open_folder(shell: &Rc<Shell>, root: &gtk::Box) -> gtk::Box {
    let page = ui::vbox(12);
    page.add(&header(shell, "Open folder", Some(Page::Workspaces)));
    let form = ui::vbox(10);
    form.set_margin_end(6);
    form.add(&ui::label("Project folder", "workspace-name"));
    let line = ui::hbox(8);
    let path = gtk::Entry::new();
    path.set_widget_name("workspace-path");
    path.set_placeholder_text(Some("~/Projects/my-project"));
    line.pack_start(&path, true, true, 0);
    let browse = ui::button("Browse…", "secondary");
    browse.set_widget_name("workspace-browse");
    let error = error_label();
    browse.connect_clicked(clone!(@weak root, @weak page, @weak path, @weak error => move |browse| {
        if !browse.is_mapped() { return; }
        let home = glib::home_dir();
        let typed = folder_path(&path.text(), &home);
        let folder = typed.ancestors()
            .find(|dir| dir.is_absolute() && dir.is_dir())
            .map_or(home, Path::to_owned);
        // Keep the unmounted form alive only while this browser owns it.
        // Applying a selection fills the path. Only Open workspace commits
        // a change, so Cancel never loses an unfinished name or path.
        let picker = ui::picker::browser(ui::picker::Kind::Project, folder,
            clone!(@weak root, @strong page, @weak path, @weak error, @weak browse => move |choice| {
                mount(&root, page.clone());
                match choice {
                    Some(folder) => {
                        if let Some(folder) = folder.to_str() {
                            path.set_text(folder);
                            path.set_position(-1);
                            error.hide();
                        } else {
                            show_error(&error, "Choose a local folder with a readable UTF-8 path.");
                        }
                        focus(&path);
                    }
                    None => focus(&browse),
                }
            }));
        mount(&root, picker);
    }));
    line.add(&browse);
    form.add(&line);
    form.add(&ui::label("Display name (optional)", "workspace-name"));
    let name = name_entry("");
    name.set_placeholder_text(Some("Use the folder name"));
    form.add(&name);
    let note = ui::paragraph("Opening a known folder restores its workspace. New projects allow a folder overview and local AI. File previews and saved AI history start off.", "caption");
    note.set_max_width_chars(72);
    form.add(&note);
    page.pack_start(&ui::scroll(&form), true, true, 0);
    page.add(&error);
    let submit = ui::button("Open workspace", "primary");
    submit.set_widget_name("workspace-open");
    submit.set_halign(gtk::Align::End);
    submit.set_sensitive(false);
    path.connect_changed(clone!(@weak submit, @weak error => move |path| {
        submit.set_sensitive(!path.text().trim().is_empty());
        error.hide();
    }));
    submit.connect_clicked(
        clone!(@weak shell, @weak path, @weak error, @weak name => move |_| {
            let folder = folder_path(&path.text(), &glib::home_dir());
            if let Err(message) = shell.open_project(&folder, &name.text()) {
                show_error(&error, &message);
            }
        }),
    );
    for entry in [&path, &name] {
        entry.connect_activate(clone!(@weak submit => move |_| {
            if submit.is_sensitive() { submit.emit_clicked(); }
        }));
    }
    page.add(&submit);
    focus(&path);
    page
}

fn option(form: &gtk::Box, id: &str, label: &str, hint: &str, active: bool) -> gtk::CheckButton {
    let group = ui::vbox(1);
    let button = gtk::CheckButton::with_label(label);
    button.set_widget_name(id);
    button.set_active(active);
    button.style_context().add_class("workspace-option");
    group.add(&button);
    let description = ui::paragraph(hint, "caption");
    description.set_max_width_chars(72);
    description.set_margin_start(27);
    group.add(&description);
    form.add(&group);
    button
}

fn settings(shell: &Rc<Shell>, project: &Project, agents: bool) -> gtk::Box {
    let id = project.id;
    let home = id == 0;
    let back = if agents {
        Page::Agents
    } else {
        Page::Workspaces
    };
    let page = ui::vbox(10);
    page.add(&header(shell, "Workspace settings", Some(back)));
    let form = ui::vbox(10);
    form.set_margin_end(10);
    let name = name_entry(&project.name);
    name.set_sensitive(!home);
    let row = ui::hbox(10);
    row.add(&ui::label("Display name", "workspace-name"));
    row.pack_start(&name, true, true, 0);
    form.add(&row);
    form.add(&location(project, 66));
    form.add(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let access = project.access;
    let overview = option(
        &form,
        "workspace-overview",
        "Project overview",
        if home {
            "Home has no project folder. Open a project to enable folder access."
        } else {
            "Inspect names, sizes and file types when you request an overview."
        },
        access.overview,
    );
    let files = option(
        &form,
        "workspace-files",
        "File previews",
        "Preview selected text files for review. Requires Project overview.",
        access.files,
    );
    overview.set_sensitive(!home);
    files.set_sensitive(!home && access.overview);
    overview.connect_toggled(clone!(@weak files => move |check| {
        let enabled = !home && check.is_active();
        if !enabled { files.set_active(false); }
        files.set_sensitive(enabled);
    }));
    let local = option(
        &form,
        "workspace-local-ai",
        "Local AI",
        "Allow chat and agent requests to the local Ollama service.",
        access.local_ai,
    );
    let history = option(&form, "workspace-history", "Save AI history",
        "Keep the last 8 chat exchanges and 12 tasks in private, unencrypted JSON. Prompts and answers may include file content. Raw attachments are excluded. Turning this off clears saved copies.", access.keep_results);
    page.pack_start(&ui::scroll(&form), true, true, 0);
    let error = error_label();
    page.add(&error);

    let save = ui::button("Save changes", "primary");
    save.set_widget_name("workspace-save");
    save.set_halign(gtk::Align::End);
    save.connect_clicked(clone!(@weak shell, @weak name, @weak error => move |_| {
        let next = Access {
            overview: !home && overview.is_active(),
            files: !home && overview.is_active() && files.is_active(),
            local_ai: local.is_active(),
            keep_results: history.is_active(),
        };
        // The shell rechecks active requests at commit time, including jobs
        // that started after this form was built. Keep the draft on failure.
        match shell.edit_workspace(id, &name.text(), next) {
            Ok(()) => shell.show(back),
            Err(message) => show_error(&error, &message),
        }
    }));
    name.connect_activate(clone!(@weak save => move |_| save.emit_clicked()));
    page.add(&save);
    if home {
        focus(&save);
    } else {
        focus(&name);
    }
    page
}

fn confirm_archive(shell: &Rc<Shell>, project: &Project) -> gtk::Box {
    let id = project.id;
    let page = ui::vbox(12);
    page.add(&header(shell, "Archive workspace?", Some(Page::Workspaces)));
    let form = ui::vbox(12);
    form.add(&ui::short(&project.name, "workspace-name", 60));
    form.add(&location(project, 64));
    form.add(&ui::paragraph("Your project folder, saved notes, wallpaper and settings stay in place. Use Show archived to restore this workspace later.", "muted"));
    if shell.project().id == id {
        form.add(&ui::label("Aster will switch to Home.", "muted"));
    }
    form.add(&ui::paragraph(
        "Archiving closes this workspace’s session. Unsaved chats and agent results will be lost.",
        "warning",
    ));
    page.pack_start(&ui::scroll(&form), true, true, 0);
    let error = error_label();
    page.add(&error);
    let actions = ui::hbox(8);
    let confirm = ui::button("Archive workspace", "workspace-confirm");
    confirm.set_widget_name("workspace-confirm-archive");
    confirm.connect_clicked(clone!(@weak shell, @weak error => move |_| {
        if let Err(message) = shell.archive_workspace(id) {
            show_error(&error, &message);
        }
    }));
    let cancel = ui::button("Cancel", "secondary");
    cancel.connect_clicked(clone!(@weak shell => move |_| shell.show(Page::Workspaces)));
    actions.pack_end(&confirm, false, false, 0);
    actions.pack_end(&cancel, false, false, 0);
    page.add(&actions);
    focus(&cancel);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_input_expands_only_a_leading_tilde_component() {
        let home = Path::new("/home/fixture");
        assert_eq!(folder_path("~", home), home);
        assert_eq!(folder_path("~/Project one", home), home.join("Project one"));
        for text in [
            "/tmp/~/work",
            "~other/work",
            "a $PATH",
            "folder with spaces",
        ] {
            assert_eq!(folder_path(text, home), Path::new(text));
        }
    }
}
