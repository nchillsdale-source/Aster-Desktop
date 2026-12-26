//! The palette consumes local snapshots. Searching is a pure filter over
//! cached application names, registered actions, settings, projects and live
//! window titles. No shell command, file path expansion or model invocation
//! is inferred from a search. Only the explicitly selected target can run.
use super::*;
use crate::launcher::{self, App};

const PAGE: usize = 6;

#[derive(Copy, Clone, PartialEq, Eq)]
enum Scope {
    All,
    Actions,
    Apps,
    Settings,
    Projects,
    Windows,
}

impl Scope {
    const ALL: [(Self, &'static str); 6] = [
        (Self::All, "All"),
        (Self::Actions, "Actions"),
        (Self::Apps, "Apps"),
        (Self::Settings, "Settings"),
        (Self::Projects, "Projects"),
        (Self::Windows, "Windows"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Page(Page),
    Setting(&'static str),
    App(usize),
    Project(u64),
    Window(u32, Option<u64>),
    Files,
    Terminal,
    ProjectActions,
    AgentActivity,
}

struct Item {
    scope: Scope,
    title: String,
    hint: String,
    icon: &'static str,
    target: Target,
    name: String,
    terms: String,
}

impl Item {
    fn new(
        scope: Scope,
        title: &str,
        hint: &str,
        terms: &str,
        icon: &'static str,
        target: Target,
    ) -> Self {
        Self {
            scope,
            title: title.into(),
            hint: hint.into(),
            icon,
            target,
            name: launcher::fold(title),
            terms: launcher::fold(&format!("{terms} {hint}")),
        }
    }
}

fn catalog(shell: &Shell) -> Vec<Item> {
    let mut items = vec![];
    for (title, hint, terms, icon, action) in [
        (
            "Open Lumen",
            "Super+E",
            "files manager browse folder",
            "folder-open-symbolic",
            Target::Files,
        ),
        (
            "Drop-down terminal",
            "F12",
            "console prompt shell tabs",
            "utilities-terminal-symbolic",
            Target::Terminal,
        ),
        (
            "Agent Center",
            "Ctrl+Alt+A",
            "ai tasks models ollama codex claude gemini",
            "system-run-symbolic",
            Target::Page(Page::Agents),
        ),
        (
            "Review agent activity",
            "Check approvals, stop work or undo an edit",
            "history cancel restore approval record tasks",
            "aster-agent-activity",
            Target::AgentActivity,
        ),
        (
            "Project actions",
            "Review edits and checks",
            "agent command execute file edit test python rust",
            "document-edit-symbolic",
            Target::ProjectActions,
        ),
        (
            "Aster Settings",
            "Ctrl+Alt+S",
            "preferences configuration",
            "preferences-system-symbolic",
            Target::Page(Page::Settings),
        ),
        (
            "Project Workspaces",
            "Ctrl+Alt+W",
            "add open folder workspace switch",
            "folder-symbolic",
            Target::Page(Page::Workspaces),
        ),
        (
            "Assistant",
            "Ctrl+Shift+I",
            "ai chat model local",
            "system-users-symbolic",
            Target::Page(Page::Assistant),
        ),
        (
            "Add or edit widgets",
            "Ctrl+Shift+W",
            "live git file changes agent queue gallery create",
            "view-grid-symbolic",
            Target::Page(Page::Widgets(None)),
        ),
        (
            "Quick launcher",
            "Super+A",
            "find applications launch",
            "edit-find-symbolic",
            Target::Page(Page::Quick),
        ),
        (
            "Window overview",
            "Super+Tab",
            "switch windows search restore multitask",
            "aster-overview",
            Target::Page(Page::Overview),
        ),
        (
            "Clipboard history",
            "Ctrl+Shift+V",
            "paste copied items",
            "edit-paste-symbolic",
            Target::Page(Page::Clipboard),
        ),
        (
            "Recycle bin",
            "Browse and restore",
            "trash deleted items",
            "user-trash-symbolic",
            Target::Page(Page::Trash),
        ),
        (
            "Notifications",
            "Inbox",
            "messages do not disturb alerts",
            "preferences-system-notifications-symbolic",
            Target::Page(Page::Status(true)),
        ),
        (
            "System controls",
            "Ctrl+Alt+N",
            "devices performance memory audio volume network",
            "computer-symbolic",
            Target::Page(Page::Status(false)),
        ),
        (
            "Calendar",
            "Events, alarms and tasks",
            "clock date month today reminder alarm snooze agenda schedule",
            "x-office-calendar-symbolic",
            Target::Page(Page::Calendar),
        ),
        (
            "Aster guide",
            "F1",
            "manual help instructions",
            "help-browser-symbolic",
            Target::Page(Page::Guide(false)),
        ),
    ] {
        items.push(Item::new(Scope::Actions, title, hint, terms, icon, action));
    }
    for entry in settings::ENTRIES {
        items.push(Item::new(
            Scope::Settings,
            entry.label,
            "Settings",
            entry.terms,
            entry.icon,
            Target::Setting(entry.id),
        ));
    }
    for project in shell
        .workspaces
        .borrow()
        .list()
        .iter()
        .filter(|p| !p.archived)
    {
        let location = project.location();
        let hint = if project.id == shell.project().id {
            "Current workspace"
        } else {
            "Switch workspace"
        };
        items.push(Item::new(
            Scope::Projects,
            &project.name,
            &format!("{hint} · {location}"),
            "project",
            "folder-symbolic",
            Target::Project(project.id),
        ));
    }
    for window in shell
        .taskbar()
        .tasks()
        .project_windows()
        .unwrap_or_default()
    {
        items.push(Item::new(
            Scope::Windows,
            &window.title,
            &format!("Window · {}", window.label),
            "focus switch",
            "window-new-symbolic",
            Target::Window(window.id, window.project),
        ));
    }
    items
}

struct Palette {
    shell: Weak<Shell>,
    entry: glib::WeakRef<gtk::Entry>,
    apps: Rc<Vec<App>>,
    items: Vec<Item>,
    results: RefCell<Vec<Target>>,
    scope: Cell<Scope>,
    cursor: Cell<usize>,
    tabs: Vec<(Scope, gtk::Button)>,
    rows: gtk::Box,
    scroll: gtk::Adjustment,
    count: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    draft: gtk::Button,
}

impl Shell {
    pub(super) fn command_palette(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(10);
        root.set_widget_name("aster-palette");
        root.style_context().add_class("command-palette");
        let header = ui::hbox(8);
        let input = gtk::Entry::new();
        self.palette_search.set(Some(&input));
        input.set_widget_name("palette-input");
        input.set_placeholder_text(Some("Find a command, app, setting, project or window"));
        if let Some(a) = input.accessible() {
            a.set_name(crate::locale::tr("Command palette"));
        }
        input.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
        input.set_max_length(300);
        header.pack_start(&input, true, true, 0);
        let close = ui::icon_button("window-close-symbolic", "Close palette · Esc");
        close.connect_clicked(glib::clone!(@weak self as shell => move |_|shell.close()));
        header.add(&close);
        root.add(&header);
        let filters = ui::hbox(4);
        let mut tabs = Vec::new();
        for (kind, name) in Scope::ALL {
            if kind == Scope::Windows && !self.nested {
                continue;
            }
            let button = ui::button(name, "palette-filter");
            button.set_widget_name(&format!("palette-{}", name.to_lowercase()));
            filters.add(&button);
            tabs.push((kind, button));
        }
        root.add(&filters);
        let rows = ui::vbox(3);
        rows.set_widget_name("palette-results");
        let results = ui::scroll(&rows);
        root.pack_start(&results, true, true, 0);
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let foot = ui::hbox(7);
        let count = ui::short("", "caption", 30);
        count.set_widget_name("palette-count");
        foot.pack_start(&count, true, true, 0);
        let draft = ui::button("Draft task", "palette-filter");
        draft.set_tooltip_text(Some(
            "Copy these words into a new Agent Center draft · Ctrl+Enter",
        ));
        draft.set_widget_name("palette-draft");
        let previous = ui::icon_button("go-previous-symbolic", "Previous page · Page Up");
        let next = ui::icon_button("go-next-symbolic", "Next page · Page Down");
        foot.add(&draft);
        foot.add(&previous);
        foot.add(&next);
        root.add(&foot);
        let palette = Rc::new(Palette {
            shell: Rc::downgrade(self),
            entry: input.downgrade(),
            items: catalog(self),
            apps: self.launcher.apps(),
            scope: Cell::new(Scope::All),
            results: RefCell::default(),
            cursor: Cell::new(0),
            tabs,
            rows,
            scroll: results.vadjustment(),
            count,
            draft,
            previous,
            next,
        });
        palette.bind(&input);
        palette.filter();
        // The entry owns this single visit. Discard typed words, app snapshot
        // and private window titles as soon as the user dismisses the palette.
        input.connect_changed(move |_| palette.filter());
        root.upcast()
    }
}

impl Palette {
    fn bind(self: &Rc<Self>, input: &gtk::Entry) {
        // Keyboard focus stays in the entry. GTK consequently cannot
        // auto-scroll the highlighted button after a resize or page jump.
        self.rows
            .connect_size_allocate(glib::clone!(@weak self as menu => move |_, _| {
                menu.reveal_selection();
            }));
        for (scope, button) in &self.tabs {
            let selected = *scope;
            button.connect_clicked(glib::clone!(@weak self as menu, @weak input => move |_|{
                menu.scope.set(selected);
                menu.filter();
                input.grab_focus_without_selecting();
            }));
        }
        input.connect_activate(glib::clone!(@weak self as menu => move |_| menu.open_current()));
        input.connect_key_press_event(glib::clone!(@weak self as menu => @default-return glib::Propagation::Proceed, move |_,event| {
            let mods=event.state() & (gtk::accelerator_get_default_mod_mask() | Mod::MOD4_MASK);
            let ctrl=mods == Mod::CONTROL_MASK;
            match event.keyval() {
                key::Return | key::KP_Enter if ctrl => menu.draft(),
                key::Up if mods.is_empty() => menu.shift(-1),
                key::Down if mods.is_empty() => menu.shift(1),
                key::Page_Up if mods.is_empty() => menu.shift(-(PAGE as isize)),
                key::Page_Down if mods.is_empty() => menu.shift(PAGE as isize),
                key::Tab | key::ISO_Left_Tab if ctrl || mods == (Mod::CONTROL_MASK | Mod::SHIFT_MASK) => {
                    let Some(at)=menu.tabs.iter().position(|t|t.0==menu.scope.get()) else {return glib::Propagation::Proceed};
                    let step=if event.state().contains(Mod::SHIFT_MASK) {menu.tabs.len()-1}else{1};
                    menu.tabs[(at+step)%menu.tabs.len()].1.clicked();
                }
                _=>return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }));
        self.previous.connect_clicked(
            glib::clone!(@weak self as menu => move |_|menu.shift(-(PAGE as isize))),
        );
        self.next
            .connect_clicked(glib::clone!(@weak self as menu => move |_|menu.shift(PAGE as isize)));
        self.draft
            .connect_clicked(glib::clone!(@weak self as menu => move |_|menu.draft()));
    }

    fn filter(self: &Rc<Self>) {
        let Some(entry) = self.entry.upgrade() else {
            return;
        };
        let text = launcher::fold(entry.text().trim());
        let scope = self.scope.get();
        self.draft.set_sensitive(!text.is_empty());
        for (category, button) in &self.tabs {
            class(button, "selected", scope == *category);
        }
        // One rank bucket per match type replaces sorting on every key.
        // Ties retain catalog order and only six rows allocate GTK objects.
        let mut buckets: [Vec<Target>; 4] = Default::default();
        let mut offers_files = false;
        for item in &self.items {
            if scope != Scope::All && item.scope != scope {
                continue;
            }
            if let Some(rank) = launcher::score(&item.name, &item.terms, &text) {
                offers_files |= item.target == Target::Files;
                buckets[rank as usize].push(item.target);
            }
        }
        if matches!(scope, Scope::Apps | Scope::All) {
            for (index, app) in self.apps.iter().enumerate() {
                // Only deduplicate a matching action in All. The Apps filter
                // must still include the installed Lumen desktop entry.
                if offers_files && app.is_lumen() {
                    continue;
                }
                if let Some(rank) = app.rank(&text) {
                    buckets[rank as usize].push(Target::App(index));
                }
            }
        }
        self.results
            .replace(buckets.into_iter().flatten().collect());
        self.cursor.set(0);
        self.render();
    }

    fn shift(self: &Rc<Self>, delta: isize) {
        let count = self.results.borrow().len();
        let old = self.cursor.get();
        let next = old
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
        self.cursor.set(next);
        if old / PAGE != next / PAGE {
            self.render();
        } else if old != next {
            // Arrow-key navigation does not change the visible results.
            // Keep the same buttons and icons so we never reload the icon
            // theme, destroy accessibility objects or move a live tooltip.
            let rows = self.rows.children();
            for index in [old, next] {
                if let Some(button) = rows
                    .get(index % PAGE)
                    .and_then(|row| row.downcast_ref::<gtk::Button>())
                {
                    class(button, "selected", index == next);
                }
            }
            self.update_count(count);
            self.reveal_selection();
        }
        if let Some(entry) = self.entry.upgrade() {
            entry.grab_focus_without_selecting();
        }
    }

    fn reveal_selection(&self) {
        if self.scroll.upper() <= self.scroll.page_size() {
            return;
        }
        if let Some(row) = self.rows.children().get(self.cursor.get() % PAGE) {
            let top = f64::from(row.allocation().y());
            self.scroll
                .clamp_page(top, top + f64::from(row.allocated_height()));
        }
    }

    fn update_count(&self, count: usize) {
        self.count.set_text(&if count == 0 {
            "No results".into()
        } else {
            format!(
                "{} of {count}    ↑ ↓  Move    Enter  Open",
                self.cursor.get() + 1
            )
        });
        // The buttons keep their own accessible names for Tab navigation.
        // Arrow navigation needs the same context on the focused entry.
        if let Some(a) = self.entry.upgrade().and_then(|entry| entry.accessible()) {
            let title = self
                .rows
                .children()
                .get(self.cursor.get() % PAGE)
                .and_then(|row| row.accessible())
                .and_then(|row| row.name());
            if let Some(title) = title.filter(|_| count > 0) {
                a.set_description(&format!(
                    "{title}, {} {} {count}",
                    self.cursor.get() + 1,
                    crate::locale::tr("of")
                ));
            } else {
                a.set_description(crate::locale::tr("No results"));
            }
        }
    }

    fn render(self: &Rc<Self>) {
        for child in self.rows.children() {
            self.rows.remove(&child);
        }
        let start = self.cursor.get() / PAGE * PAGE;
        let results = self.results.borrow();
        let count = results.len();
        self.previous.set_sensitive(start > 0);
        self.next.set_sensitive(start + PAGE < count);
        if count == 0 {
            let hint = ui::paragraph(
                if self.scope.get() == Scope::Windows {
                    "No matching windows in the nested session."
                } else {
                    "No matches. Try another word or select All."
                },
                "muted",
            );
            hint.set_margin(14);
            self.rows.add(&hint);
        }
        for (offset, &target) in results.iter().skip(start).take(PAGE).enumerate() {
            let (title, detail, icon) = if let Target::App(index) = target {
                let app = &self.apps[index];
                let image = app
                    .info
                    .icon()
                    .map(|g| gtk::Image::from_gicon(&g, gtk::IconSize::Button))
                    .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 19));
                image.set_pixel_size(19);
                (app.name.as_str(), "Application", image)
            } else {
                let Some(item) = self.items.iter().find(|item| item.target == target) else {
                    continue;
                };
                (
                    item.title.as_str(),
                    item.hint.as_str(),
                    ui::icon(item.icon, 19),
                )
            };
            let row = ui::hbox(12);
            row.add(&icon);
            let name = ui::short(title, "palette-title", 36);
            name.set_single_line_mode(true);
            row.pack_start(&name, true, true, 0);
            let info = ui::short(detail, "palette-detail", 25);
            info.set_single_line_mode(true);
            row.add(&info);
            let button = gtk::Button::new();
            button.style_context().add_class("palette-row");
            button.set_widget_name(&format!("palette-result-{offset}"));
            class(&button, "selected", self.cursor.get() == start + offset);
            button.add(&row);
            if let Some(accessible) = button.accessible() {
                accessible.set_name(title);
            }
            button.set_tooltip_text(Some(&format!("{title} · {detail}")));
            button.connect_clicked(
                glib::clone!(@weak self as menu => move |b|if b.is_mapped(){menu.open(target);}),
            );
            self.rows.add(&button);
        }
        self.rows.show_all();
        self.update_count(count);
    }

    fn open_current(&self) {
        let target = self.results.borrow().get(self.cursor.get()).copied();
        if let Some(target) = target {
            self.open(target);
        }
    }

    fn draft(&self) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let Some(entry) = self.entry.upgrade().filter(WidgetExt::is_mapped) else {
            return;
        };
        let text = entry.text();
        if !text.trim().is_empty() {
            if let Err(error) = shell.stage_agent_task(text.trim()) {
                shell.message(&error);
            }
        }
    }

    fn open(&self, target: Target) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let Some(entry) = self.entry.upgrade().filter(WidgetExt::is_mapped) else {
            return;
        };
        match target {
            Target::Page(page) => shell.show(page),
            Target::Setting(id) => shell.show_setting(id),
            Target::Project(id) => {
                if let Err(error) = shell.switch_workspace(id) {
                    shell.message(&error);
                }
            }
            Target::Window(id, project) => {
                let bar = shell.taskbar();
                if !bar.tasks().matches_window(id, project) {
                    shell.message("This window changed. Reopen the palette to refresh the list.");
                    return;
                }
                if let Some(id) = project.filter(|id| *id != shell.project().id) {
                    if let Err(error) = shell.switch_workspace(id) {
                        shell.message(&error);
                        return;
                    }
                }
                shell.yield_to_application();
                // Always request focus, even if COSMIC has not acknowledged
                // the previous activation or the palette had keyboard focus.
                bar.windows().activate(id);
            }
            Target::Files => shell.files(),
            Target::Terminal => shell.terminal(),
            Target::AgentActivity => shell.show_agent_activity(),
            Target::ProjectActions => {
                shell.agents.project_actions(&shell.project());
                shell.show(Page::Agents);
            }
            Target::App(index) => match self.apps[index].launch(&entry.display()) {
                Ok(()) => shell.application_launched(),
                Err(error) => shell.message(&format!("Could not open application. {error}")),
            },
        }
    }
}

fn class(button: &gtk::Button, class: &str, active: bool) {
    if active {
        button.style_context().add_class(class);
    } else {
        button.style_context().remove_class(class);
    }
}
