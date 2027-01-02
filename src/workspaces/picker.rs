//! The picker edits a draft until the shell accepts a change. Only the shell
//! commits the registry and switches the board, terminal and AI sessions.
//! A failed operation leaves the current form and its input intact.
use super::{Access, Project};
use crate::{
    assistant::ollama::ContextWindow,
    locale::tr,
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
            let back = if agents {
                Page::Agents
            } else {
                Page::Workspaces
            };
            mount(&root, settings(self, project, Some(back)));
        } else {
            mount(&root, list(self, &root, book.list(), book.active().id));
        }
        root.upcast()
    }

    /// The settings window supplies its own navigation. Reuse this form so
    /// a direct edit and an edit from Settings share all permission checks.
    pub(crate) fn workspace_preferences(self: &Rc<Self>) -> gtk::Widget {
        let page = settings(self, &self.project(), None);
        page.style_context().add_class("workspace-picker");
        page.upcast()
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
    let row = ui::window::header(text, "folder-symbolic", "Close Workspaces");
    if let Some(page) = back {
        let button = ui::icon_button("go-previous-symbolic", "Back");
        button.connect_clicked(clone!(@weak shell => move |button| {
            if button.is_mapped() { shell.finish_editor(page); }
        }));
        row.add(&button);
    }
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
    activity: std::cell::Cell<Option<(usize, bool)>>,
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
        select.connect_clicked(clone!(@weak shell, @weak error => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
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
            activity: Default::default(),
            select,
            archive,
            text: format!("{} {} {}", project.name, project.location(), path.text()).to_lowercase(),
        }
    }

    fn refresh(&self, shell: &Rc<Shell>) {
        // Avoid rebuilding labels, styles and tooltips each second while
        // nothing changes. Archived rows have no live controls to update.
        let (jobs, busy) = if self.archived {
            (0, false)
        } else {
            shell.workspace_activity(self.id)
        };
        if self.activity.replace(Some((jobs, busy))) == Some((jobs, busy)) {
            return;
        }
        let state = match jobs {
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
        self.status.set_text(&state);
        if busy {
            self.status.style_context().add_class("workspace-busy");
        } else {
            self.status.style_context().remove_class("workspace-busy");
        }
        if let Some(button) = &self.archive {
            button.set_sensitive(!busy);
            button.set_tooltip_text(Some(if busy {
                "Close the workspace’s terminal tabs and finish its AI tasks before archiving."
            } else {
                "Archive Workspace"
            }));
        }
    }
}

fn list(shell: &Rc<Shell>, root: &gtk::Box, projects: &[Project], current: u64) -> gtk::Box {
    let page = ui::vbox(12);
    let head = header(shell, "Project Workspaces", None);
    let add = ui::button("Open Folder", "primary");
    add.set_widget_name("workspace-open-folder");
    let icon = ui::icon("folder-open-symbolic", 16);
    icon.set_margin_end(5);
    add.set_image(Some(&icon));
    add.set_always_show_image(true);
    add.connect_clicked(
        clone!(@weak shell, @weak root => move |_| mount(&root, open_folder(&shell, &root))),
    );
    head.add(&add);

    let controls = ui::hbox(14);
    let filter = gtk::Entry::new();
    filter.set_widget_name("workspace-filter");
    filter.style_context().add_class("aster-search");
    filter.set_placeholder_text(Some("Filter by name or folder"));
    filter.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
    controls.pack_start(&filter, true, true, 0);
    let archived = gtk::CheckButton::with_label("Show Archived");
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
            .map(|p| Row::new(shell, root, p, p.id == current, &error))
            .inspect(|row| body.add(&row.widget))
            .collect(),
    );

    let empty = ui::vbox(8);
    empty.set_valign(gtk::Align::Center);
    empty.set_margin(16);
    let symbol = ui::icon("folder-new-symbolic", 28);
    symbol.style_context().add_class("muted");
    let title = ui::label("Open Your First Project", "workspace-name");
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
                title.set_text(if none { "No matching workspaces" } else { "Open Your First Project" });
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
    // Restoring a minimized picker must refresh archive eligibility even
    // if a terminal or AI job ended while the picker wasn't polling.
    let timer = Rc::new(std::cell::Cell::new(None));
    page.connect_map(clone!(@weak shell, @strong timer, @strong rows => move |_| {
        let refresh = clone!(@weak shell, @weak rows => @default-return glib::ControlFlow::Break, move || {
            for row in rows.iter() { row.refresh(&shell); }
            glib::ControlFlow::Continue
        });
        refresh();
        timer.set(Some(glib::timeout_add_seconds_local(1, refresh)));
    }));
    page.connect_unmap(move |_| {
        if let Some(source) = timer.take() {
            source.remove();
        }
    });

    let foot = ui::hbox(8);
    foot.pack_start(
        &ui::label("Ctrl+Alt+← / →   Cycle Workspaces", "caption"),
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
    ui::window::wrap(&head, &page)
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
    let body = ui::vbox(12);
    let head = header(shell, "Open Folder", Some(Page::Workspaces));
    // The picker temporarily replaces the whole page. Retain the wrapper
    // along with its body, so the form and title controls survive unmount
    // and remount together on either Accept or Cancel.
    let page = ui::window::wrap(&head, &body);
    let form = ui::vbox(10);
    form.set_margin_end(6);
    form.add(&ui::label("Project Folder", "workspace-name"));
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
    form.add(&ui::label("Display Name (optional)", "workspace-name"));
    let name = name_entry("");
    name.set_placeholder_text(Some("Use the folder name"));
    form.add(&name);
    let note = ui::paragraph("Opening a known folder restores its workspace. New projects allow a folder overview and local AI. File previews and saved AI history start off.", "caption");
    note.set_max_width_chars(72);
    form.add(&note);
    body.pack_start(&ui::scroll(&form), true, true, 0);
    body.add(&error);
    let submit = ui::button("Open Workspace", "primary");
    submit.set_widget_name("workspace-open");
    submit.set_halign(gtk::Align::End);
    submit.set_sensitive(false);
    path.connect_changed(clone!(@weak submit, @weak error => move |path| {
        submit.set_sensitive(!path.text().trim().is_empty());
        error.hide();
    }));
    submit.connect_clicked(
        clone!(@weak shell, @weak path, @weak error, @weak name => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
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
    body.add(&submit);
    focus(&path);
    page
}

/// The separate pending label tells keyboard and high-contrast users which
/// values differ from the saved project, independently of the accent color.
struct Permission {
    check: gtk::CheckButton,
    pending: gtk::Label,
    title: String,
}

fn option(form: &gtk::Box, id: &str, label: &str, hint: &str, active: bool) -> Permission {
    let (label, hint) = (tr(label), tr(hint));
    // The explanation is part of the hit target. Retain an explicit
    // accessible name because the check button now has a custom child.
    let button = gtk::CheckButton::new();
    button.set_widget_name(id);
    button.set_active(active);
    button.style_context().add_class("workspace-option");
    if let Some(a) = button.accessible() {
        a.set_name(label);
        a.set_description(if hint.is_empty() {
            tr("Requires a project folder.")
        } else {
            hint
        });
    }
    let labels = ui::vbox(3);
    let line = ui::hbox(9);
    line.pack_start(
        &ui::paragraph(label, "workspace-option-name"),
        true,
        true,
        0,
    );
    let pending = ui::label("", "pref-value");
    pending.set_widget_name(&format!("{id}-pending"));
    pending.set_no_show_all(true);
    line.add(&pending);
    labels.add(&line);
    if !hint.is_empty() {
        labels.add(&ui::paragraph(hint, "pref-help"));
    }
    button.add(&labels);
    form.add(&button);
    Permission {
        check: button,
        pending,
        title: label.into(),
    }
}

// The order belongs to the model. Neither a translated label nor the
// position of the server default should determine the saved preference.
fn context_index(value: ContextWindow) -> Option<u32> {
    ContextWindow::ALL
        .iter()
        .position(|&option| option == value)
        .map(|index| index as u32)
}

fn context_row(form: &gtk::Box, value: ContextWindow) -> (gtk::ComboBoxText, gtk::Label) {
    // Stack the selector below its heading so the longest translation can
    // use the whole row in the compact editor and with enlarged text.
    let row = ui::vbox(4);
    row.set_margin_start(6);
    row.set_margin_end(6);
    let heading = ui::hbox(9);
    let title = ui::paragraph(tr("Ollama Context"), "workspace-option-name");
    heading.pack_start(&title, true, true, 0);
    let pending = ui::label(tr("Unsaved Changes"), "pref-value");
    pending.set_widget_name("workspace-local-context-pending");
    pending.set_no_show_all(true);
    heading.add(&pending);
    row.add(&heading);

    let choice = gtk::ComboBoxText::new();
    choice.set_widget_name("workspace-local-context");
    for option in ContextWindow::ALL {
        if let Some(tokens) = option.tokens() {
            choice.append_text(&format!("{}K tokens", tokens / 1024));
        } else {
            choice.append_text(tr("Server Default"));
        }
    }
    choice.set_active(context_index(value));
    title.set_mnemonic_widget(Some(&choice));
    let help = tr(
        "8K uses a quick reference. Other sizes include the full guide. Your chat, files and reply share this space. Higher limits use more memory.",
    );
    if let Some(a) = choice.accessible() {
        a.set_description(help);
    }
    // GTK scrolls just far enough to expose the focused control when
    // tabbing down. Keep the memory tradeoff in view on that first visit.
    let caption = ui::paragraph(help, "pref-help");
    caption.set_widget_name("workspace-local-context-help");
    row.add(&caption);
    row.add(&choice);
    form.add(&row);
    (choice, pending)
}

/// Access stays a draft until the shell commits it. The same controls may
/// be detached and shown again when returning from another Settings page.
/// Keep one baseline and never reconstruct it from a partially edited form.
struct Permissions {
    saved: std::cell::RefCell<Project>,
    name: gtk::Entry,
    overview: Permission,
    files: Permission,
    search: Permission,
    edits: Permission,
    commands: Permission,
    local: Permission,
    context: gtk::ComboBoxText,
    context_pending: gtk::Label,
    external: Permission,
    history: Permission,
    save: gtk::Button,
    clear: gtk::Button,
    owner: gtk::Label,
    cleanup: gtk::Box,
    cancel: gtk::Button,
    manage: Option<gtk::Button>,
    state: gtk::Label,
    error: gtk::Label,
}

impl Permissions {
    fn options(&self, access: Access) -> [(&Permission, bool); 8] {
        [
            (&self.overview, access.overview),
            (&self.files, access.files),
            (&self.search, access.search),
            (&self.edits, access.edits),
            (&self.commands, access.commands),
            (&self.local, access.local_ai),
            (&self.external, access.external_ai),
            (&self.history, access.keep_results),
        ]
    }

    fn access(&self) -> Access {
        let overview = self.saved.borrow().id != 0 && self.overview.check.is_active();
        let files = overview && self.files.check.is_active();
        Access {
            overview,
            files,
            search: files && self.search.check.is_active(),
            edits: files && self.edits.check.is_active(),
            commands: files && self.commands.check.is_active(),
            local_ai: self.local.check.is_active(),
            local_context: self
                .context
                .active()
                .and_then(|i| ContextWindow::ALL.get(i as usize).copied())
                .unwrap_or(self.saved.borrow().access.local_context),
            external_ai: self.external.check.is_active(),
            keep_results: self.history.check.is_active(),
        }
    }

    fn set_pending(&self, pending: bool) {
        self.cleanup.set_visible(pending);
        self.history.check.set_sensitive(!pending);
    }

    fn clears_history(&self) -> bool {
        self.saved.borrow().access.keep_results && !self.history.check.is_active()
    }

    fn changed(&self) {
        // An explicit deletion belongs to this exact draft. Navigating
        // away or editing anything requires a fresh confirmation.
        self.clear.hide();
        self.save.show();
        self.error.hide();
        let saved = self.saved.borrow();
        let access = self.access();
        // Turning Local AI off disables the selector without losing the
        // user's preference for future local requests.
        self.context.set_sensitive(access.local_ai);
        let context_changed = access.local_context != saved.access.local_context;
        self.context_pending.set_visible(context_changed);
        if let Some(a) = self.context.accessible() {
            let title = tr("Ollama Context");
            if context_changed {
                a.set_name(&format!("{title} · {}", self.context_pending.text()));
            } else {
                a.set_name(title);
            }
        }
        // Disabling a prerequisite also withdraws the dependent permissions.
        // Turning it on again must never silently grant them again.
        for (permission, enabled) in [
            (&self.files, access.overview),
            (&self.search, access.files),
            (&self.edits, access.files),
            (&self.commands, access.files),
        ] {
            permission.check.set_sensitive(enabled);
            if !enabled && permission.check.is_active() {
                permission.check.set_active(false);
            }
        }
        for (option, previous) in self.options(saved.access) {
            let active = option.check.is_active();
            let changed = active != previous;
            let note = if active {
                tr("On after saving")
            } else {
                tr("Off after saving")
            };
            option.pending.set_text(note);
            option.pending.set_visible(changed);
            if changed {
                option.check.style_context().add_class("changed");
            } else {
                option.check.style_context().remove_class("changed");
            }
            if let Some(a) = option.check.accessible() {
                let name = if changed {
                    format!("{} · {note}", option.title)
                } else {
                    option.title.clone()
                };
                a.set_name(&name);
            }
        }
        let dirty = self.name.text().as_str() != saved.name || saved.access != access;
        self.owner.set_text(&saved.name);
        self.owner.set_tooltip_text(Some(&saved.name));
        self.state.set_text(tr(if !dirty {
            "Saved"
        } else if saved.access.keep_results && !access.keep_results {
            "Saving clears stored AI history"
        } else {
            "Unsaved Changes"
        }));
        if dirty {
            self.state.style_context().add_class("changed");
        } else {
            self.state.style_context().remove_class("changed");
        }
        self.save.set_sensitive(dirty);
        if let Some(manage) = &self.manage {
            self.cancel.set_sensitive(dirty);
            manage.set_sensitive(!dirty);
        }
    }

    fn reset(&self) {
        let saved = self.saved.borrow();
        self.name.set_text(&saved.name);
        // Restore prerequisites first so callbacks never discard a saved
        // permission while resetting the dependent controls.
        for (button, enabled) in self.options(saved.access) {
            button.check.set_active(enabled);
        }
        self.context
            .set_active(context_index(saved.access.local_context));
        self.changed();
    }
}

fn settings(shell: &Rc<Shell>, project: &Project, back: Option<Page>) -> gtk::Box {
    let id = project.id;
    let home = id == 0;
    let page = ui::vbox(12);
    let form = ui::vbox(14);
    form.set_margin_end(10);
    let name = name_entry(&project.name);
    name.set_sensitive(!home);
    let identity = ui::vbox(7);
    let row = ui::hbox(10);
    let caption = ui::label(tr("Display Name"), "pref-title");
    caption.set_mnemonic_widget(Some(&name));
    if let Some(a) = name.accessible() {
        a.set_name(tr("Display Name"));
    }
    row.add(&caption);
    row.pack_start(&name, true, true, 0);
    identity.add(&row);
    let details = ui::hbox(10);
    details.add(&ui::icon("folder-symbolic", 16));
    let path = if home {
        ui::short(tr("Original Desktop"), "caption", 42)
    } else {
        location(project, 60)
    };
    path.style_context().add_class("pref-help");
    details.pack_start(&path, true, true, 0);
    let manage = back.is_none().then(|| {
        let manage = ui::button(tr("Manage Workspaces"), "secondary");
        manage.set_widget_name("workspace-manage");
        manage.connect_clicked(clone!(@weak shell => move |b| {
            if b.is_mapped() && b.is_sensitive() { shell.show(Page::Workspaces); }
        }));
        details.add(&manage);
        manage
    });
    identity.add(&details);
    form.add(&identity);

    let group = |title: &str, symbol: &str| {
        let group = ui::vbox(8);
        group.style_context().add_class("pref-group");
        let heading = ui::hbox(8);
        heading.add(&ui::icon(symbol, 17));
        heading.add(&ui::label(tr(title), "pref-title"));
        group.add(&heading);
        form.add(&group);
        group
    };
    let access = project.access;
    let folder = group("Folder Access", "folder-symbolic");
    if home {
        folder.add(&ui::paragraph(
            tr("Home has no project folder. Open a project to enable these permissions."),
            "pref-help",
        ));
    } else {
        folder.add(&ui::paragraph(tr("These permissions apply to Aster’s project tools. Other apps and terminals keep their own access."), "pref-help"));
    }
    let hint = |text| if home { "" } else { text };
    let overview = option(
        &folder,
        "workspace-overview",
        "Project Overview",
        hint("Inspect names, sizes and file types on request."),
        access.overview,
    );
    overview.check.set_sensitive(!home);
    let files = option(
        &folder,
        "workspace-files",
        "File Previews",
        hint("Read selected text files for review. Requires Project Overview."),
        access.files,
    );
    let search = option(
        &folder,
        "workspace-search",
        "Search Project Files",
        hint("Search eligible text files locally on request. Requires File Previews. Choose what to attach before sending."),
        access.search,
    );
    let edits = option(
        &folder,
        "workspace-edits",
        "Reviewed File Edits",
        hint(
            "Review a diff and approve each file creation or replacement. Requires File previews.",
        ),
        access.edits,
    );
    let commands = option(&folder, "workspace-commands", "Sandboxed Commands",
        hint("Approve each check on read-only copies, without network access. Requires File previews."), access.commands);
    let ai = group("AI Access", "aster-share");
    ai.add(&ui::paragraph(tr("Changing permissions clears unsent reports, attachments and pending edits. Finish active AI requests first."),"pref-help"));
    let local = option(
        &ai,
        "workspace-local-ai",
        "Local AI",
        "Send chat and agent requests to the local Ollama service.",
        access.local_ai,
    );
    let (context, context_pending) = context_row(&ai, access.local_context);
    let external = option(
        &ai,
        "workspace-external-ai",
        "External AI Clients",
        "Approve each text-only handoff. Providers may receive your text and charge for requests.",
        access.external_ai,
    );
    let history = option(&ai, "workspace-history", "Save AI History",
        "Store 8 chat exchanges and 12 tasks in private, unencrypted JSON. Answers may quote files. Raw attachments stay out. Turning this off clears saved copies.", access.keep_results);
    page.pack_start(&ui::scroll(&form), true, true, 0);
    let error = error_label();
    page.add(&error);

    // A committed opt-out stays off even if storage prevented erasure.
    // Offer a retry without forcing a rename or a new permission grant.
    let cleanup = ui::hbox(10);
    cleanup.set_widget_name("workspace-history-pending");
    let warning =
        tr("Saving is off. Some history may remain on disk. Check profile storage, then retry.");
    let notice = ui::paragraph(warning, "warning");
    notice.set_width_chars(20);
    cleanup.pack_start(&notice, true, true, 0);
    let retry = ui::button(tr("Retry Cleanup"), "secondary");
    retry.set_widget_name("workspace-history-retry");
    retry.set_valign(gtk::Align::Center);
    if let Some(a) = retry.accessible() {
        a.set_description(warning);
    }
    cleanup.add(&retry);
    cleanup.show_all();
    cleanup.set_no_show_all(true);
    page.add(&cleanup);
    let actions = ui::hbox(10);
    let info = ui::vbox(2);
    let owner = ui::short(&project.name, "pref-title", 28);
    owner.set_widget_name("workspace-owner");
    info.add(&owner);
    let state = ui::paragraph(tr("Saved"), "pref-help");
    // Preserve a readable minimum for the wrapping warning next to the
    // actions at larger font sizes. Otherwise GTK may request a separate
    // line for nearly every word during the frame's size negotiation.
    state.set_width_chars(16);
    state.set_widget_name("workspace-dirty");
    info.add(&state);
    actions.pack_start(&info, true, true, 0);
    // Replace Save with a distinct, separately positioned destructive
    // action. Double-clicking Save and pressing Enter can never confirm.
    let clear = ui::button(tr("Save and Clear"), "danger");
    clear.set_widget_name("workspace-clear-history");
    clear.set_no_show_all(true);
    actions.add(&clear);
    let cancel = ui::button(tr("Cancel"), "secondary");
    cancel.set_widget_name("workspace-cancel");
    actions.add(&cancel);
    let save = ui::button(tr("Save Changes"), "primary");
    save.set_widget_name("workspace-save");
    actions.add(&save);
    // On confirmation Cancel moves to the right edge. Reserve the full
    // width of Save there even with long translations or enlarged text,
    // so a second click anywhere in its old position can only cancel.
    let safe_target = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    safe_target.add_widget(&cancel);
    safe_target.add_widget(&save);
    for control in [&clear, &cancel, &save] {
        control.set_valign(gtk::Align::Center);
    }
    page.add(&actions);
    let draft = Rc::new(Permissions {
        saved: std::cell::RefCell::new(project.clone()),
        name,
        overview,
        files,
        search,
        edits,
        commands,
        local,
        context,
        context_pending,
        external,
        history,
        save,
        owner,
        cleanup,
        clear,
        cancel,
        manage,
        state,
        error,
    });
    draft
        .name
        .connect_changed(clone!(@weak draft => move |_| draft.changed()));
    draft
        .context
        .connect_changed(clone!(@weak draft => move |_| draft.changed()));
    for (button, _) in draft.options(access) {
        button
            .check
            .connect_toggled(clone!(@weak draft => move |_| draft.changed()));
    }
    draft
        .cancel
        .connect_clicked(clone!(@weak draft, @weak shell => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            if draft.clear.is_visible() {
                draft.changed();
                draft.save.grab_focus();
            } else if let Some(page) = back {
                shell.finish_editor(page);
            } else {
                draft.reset();
            }
        }));
    retry.connect_clicked(clone!(@weak shell,@weak draft=>move|button|{
        if !button.is_mapped(){return;}
        let cleared = shell.retry_history_cleanup(id);
        draft.set_pending(!cleared);
        if cleared {
            shell.message(tr("Saved AI history cleared."));
            draft.history.check.grab_focus();
        } else {
            shell.message(tr("Could not finish clearing history. Saving is still off."));
        }
    }));
    for (button, confirmed) in [(&draft.save, false), (&draft.clear, true)] {
        button.connect_clicked(clone!(@weak shell, @weak draft => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            if (back.is_none() && shell.project().id!=id) || shell.workspace_registry().find(id) != Some(&*draft.saved.borrow()) {
                show_error(&draft.error, tr("Workspace settings changed elsewhere. Reopen this form."));
                return;
            }
            if draft.clears_history() != confirmed {
                if !confirmed {
                    draft.error.hide();
                    draft.state.set_text(tr("Delete saved chat and task history? This cannot be undone."));
                    draft.save.hide();
                    draft.clear.show();
                    draft.cancel.grab_focus();
                }
                return;
            }
            draft.changed();
            // The shell rechecks active requests at commit time. Failed saves
            // preserve the entire draft so the user can retry or cancel.
            match shell.edit_workspace(id, &draft.name.text(), draft.access()) {
                Ok(()) => {
                    let registry=shell.workspace_registry();
                    let pending=registry.history_pending(id);
                    if let Some(previous)=back.filter(|_| !pending) {
                        shell.finish_editor(previous);
                    } else if let Some(saved)=registry.find(id) {
                        // A standalone editor may belong to a different
                        // workspace than the one currently on screen.
                        draft.saved.replace(saved.clone());
                        // The persistent footer now says Saved. A transient toast
                        // would cover a subsequent warning in a tall frame.
                        draft.reset();
                        draft.set_pending(pending);
                    }
                },
                Err(message) => show_error(&draft.error, tr(&message)),
            }
        }));
    }
    draft.name.connect_activate(clone!(@weak draft => move |_| {
        if draft.save.is_mapped() && draft.save.is_sensitive() { draft.save.emit_clicked(); }
    }));
    draft.changed();
    if back.is_some() {
        if home {
            focus(&draft.cancel);
        } else {
            focus(&draft.name);
        }
    }
    // Only the complete page owns the editor. Retaining an old child
    // button cannot keep an editor alive or commit a stale permission.
    page.connect_map(clone!(@weak shell,@strong draft=>move |_| {
        draft.set_pending(shell.workspace_registry().history_pending(id));
        draft.changed();
    }));
    if back.is_some() {
        ui::window::wrap(&header(shell, tr("Workspace Settings"), back), &page)
    } else {
        page
    }
}

fn confirm_archive(shell: &Rc<Shell>, project: &Project) -> gtk::Box {
    let id = project.id;
    let page = ui::vbox(12);
    let head = header(shell, "Archive Workspace?", Some(Page::Workspaces));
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
    let confirm = ui::button("Archive Workspace", "workspace-confirm");
    confirm.set_widget_name("workspace-confirm-archive");
    confirm.connect_clicked(clone!(@weak shell, @weak error => move |button| {
        if !shell.in_front(button) || !button.is_sensitive() { return; }
        if let Err(message) = shell.archive_workspace(id) {
            show_error(&error, &message);
        }
    }));
    let cancel = ui::button("Cancel", "secondary");
    cancel.set_widget_name("workspace-cancel-archive");
    cancel.connect_clicked(clone!(@weak shell => move |button| {
        // The confirmation occupies the picker itself. Raising the
        // existing Workspaces window would just raise this same form.
        if shell.in_front(button) { shell.finish_editor(Page::Workspaces); }
    }));
    actions.pack_end(&confirm, false, false, 0);
    actions.pack_end(&cancel, false, false, 0);
    page.add(&actions);
    focus(&cancel);
    ui::window::wrap(&head, &page)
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
