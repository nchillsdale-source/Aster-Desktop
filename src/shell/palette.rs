//! Commands and apps filter immediately. File names arrive separately from a
//! cancellable local index. Typing never launches a command or a model.
mod files;
use super::*;
use crate::launcher::{self, Apps};
use crate::locale::tr;

const PAGE: usize = 6;

#[derive(Copy, Clone, PartialEq, Eq)]
enum Scope {
    All,
    Actions,
    Apps,
    Files,
    Settings,
    Projects,
    Windows,
}

impl Scope {
    const ALL: [(Self, &'static str); 7] = [
        (Self::All, "All"),
        (Self::Actions, "Actions"),
        (Self::Apps, "Apps"),
        (Self::Files, "Files"),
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
    File(usize),
    Project(u64),
    Window(u32, Option<u64>),
    Files,
    Transfers(bool),
    Terminal,
    ProjectActions,
    AgentActivity,
    Troubleshoot,
}

struct Item {
    scope: Scope,
    title: String,
    hint: String,
    icon: &'static str,
    target: Target,
    name: String,
    terms: String,
    // Byte offset into the folded search terms. Keep a single string per
    // item, even when the Settings summary is available in two languages.
    summary_start: usize,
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
        // Index the English guide wording alongside translated commands.
        // Project names and client window titles are always user data.
        let (label, detail) = if matches!(scope, Scope::Actions | Scope::Settings) {
            (tr(title), tr(hint))
        } else {
            (title, hint)
        };
        let aliases = if (label, detail) == (title, hint) {
            format!("{terms} {hint}")
        } else {
            format!("{terms} {title} {hint} {detail}")
        };
        let terms = launcher::fold(&aliases);
        Self {
            scope,
            title: label.into(),
            hint: detail.into(),
            icon,
            target,
            name: launcher::fold(label),
            summary_start: terms.len(),
            terms,
        }
    }
}

/// Keep the launcher's name ranks, then favor summaries within Settings.
/// Actions come first in the catalog. Keep their aliases in that same bucket
/// so "files" still opens Lumen even though a Settings summary mentions files.
fn search_bucket(scope: Scope, rank: u8, query: &str, summary: &str) -> usize {
    if rank < 3 || scope == Scope::Actions {
        rank as usize
    } else if !summary.is_empty() && query.split_whitespace().all(|word| summary.contains(word)) {
        3
    } else {
        4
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
            "Drop-Down Terminal",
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
            "Review Agent Activity",
            "Check approvals, stop work or undo an edit",
            "history cancel restore approval record tasks",
            "aster-agent-activity",
            Target::AgentActivity,
        ),
        (
            "Project Actions",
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
            "Add or Edit Widgets",
            "Ctrl+Shift+W",
            "live git file changes agent queue gallery create",
            crate::widgets::ICON,
            Target::Page(Page::Widgets(None)),
        ),
        (
            "Quick Launcher",
            "Ctrl+Space",
            "find applications launch",
            "edit-find-symbolic",
            Target::Page(Page::Quick),
        ),
        (
            "Window Overview",
            "Super+Tab",
            "switch windows search restore multitask",
            "aster-overview",
            Target::Page(Page::Overview),
        ),
        (
            "Open Canvas",
            "Super+Shift+Space",
            "aster canvas zoom project desktops move windows mover ventanas escritorios proyectos",
            "aster-canvas",
            Target::Page(Page::Canvas),
        ),
        (
            "Open Transfer Manager",
            "Super+Shift+J",
            "lumen queue progress files pause resume transferencias archivos cola",
            "aster-transfers",
            Target::Transfers(false),
        ),
        (
            "Browser Downloads",
            "Transfer Manager",
            "lumen downloads firefox brave origin chrome chromium descargas navegador",
            "folder-download-symbolic",
            Target::Transfers(true),
        ),
        (
            "Clipboard History",
            "Ctrl+Shift+V",
            "paste copied items",
            "edit-paste-symbolic",
            Target::Page(Page::Clipboard),
        ),
        (
            "Recycle Bin",
            "Browse and restore",
            "trash deleted items",
            "user-trash-symbolic",
            Target::Page(Page::Trash),
        ),
        (
            "Notifications",
            "Ctrl+Alt+N",
            "messages do not disturb alerts",
            "preferences-system-notifications-symbolic",
            Target::Page(Page::Status(true)),
        ),
        (
            "System Monitor",
            "Device overview and tasks",
            "system information controls devices performance memory use usage audio volume network cpu gpu temperature vram end tasks manager processes procesos finalizar tareas memoria gráfica temperatura",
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
            "Report a Bug",
            "Ctrl+Alt+B",
            "instant bug reporting github report issue error logs redact codex errores registros informar fallo",
            "aster-checklist",
            Target::Page(Page::Support(crate::support::Mode::Bug)),
        ),
        (
            "Troubleshoot with Assistant",
            "Review errors and ask Assistant",
            "intelligent troubleshooting diagnose logs gpu hardware performance check ollama local evidence diagnóstico registros rendimiento",
            "aster-troubleshoot",
            Target::Page(Page::Support(crate::support::Mode::Explain)),
        ),
        (
            "Troubleshoot Terminal",
            "Ctrl+Alt+J",
            "debug diagnose error fix log output paste system",
            "aster-troubleshoot",
            Target::Troubleshoot,
        ),
        (
            "Model Monitor",
            "Local models and memory",
            "ollama speed tokens ram vram",
            "aster-model-monitor",
            Target::Page(Page::ModelMonitor),
        ),
        (
            "Session Handoff",
            "Resume a project",
            "notes tasks return unfinished handover",
            "aster-handoff",
            Target::Page(Page::Handoff),
        ),
        (
            "Quick Setup",
            "First-launch choices",
            "welcome wizard onboarding getting started",
            "aster-settings",
            Target::Page(Page::Welcome),
        ),
        (
            "Aster User Guide",
            "F1",
            "manual help instructions guide documentation how to getting started",
            "aster-user-guide",
            Target::Page(Page::Guide(crate::shell::GuideOrigin::Desktop)),
        ),
    ] {
        items.push(Item::new(Scope::Actions, title, hint, terms, icon, action));
    }
    for entry in settings::ENTRIES {
        let mut item = Item::new(
            Scope::Settings,
            entry.label,
            "Settings",
            entry.terms,
            entry.icon,
            Target::Setting(entry.id),
        );
        let local = tr(entry.summary);
        let summary = if local == entry.summary {
            launcher::fold(local)
        } else {
            launcher::fold(&format!("{local} {}", entry.summary))
        };
        item.terms.push(' ');
        item.summary_start = item.terms.len();
        item.terms.push_str(&summary);
        items.push(item);
    }
    // Never build a snapshot of private names for the presentation
    // palette. New visits keep app launching and Settings search.
    if shell.presenting() {
        items.retain(|item| match item.target {
            Target::Setting(_) => true,
            Target::Page(page) => !page.private_when_presenting(),
            _ => false,
        });
        return items;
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
            "Current Workspace"
        } else {
            "Switch Workspace"
        };
        items.push(Item::new(
            Scope::Projects,
            &project.name,
            &format!("{} · {location}", tr(hint)),
            &format!("project {hint}"),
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
            &format!("{} · {}", tr("Window"), window.label),
            "window focus switch",
            "window-new-symbolic",
            Target::Window(window.id, window.project),
        ));
    }
    items
}

struct Palette {
    shell: Weak<Shell>,
    presenting: bool,
    entry: glib::WeakRef<gtk::Entry>,
    apps: Rc<Apps>,
    items: Vec<Item>,
    results: RefCell<Vec<Target>>,
    files: files::Results,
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
        input.style_context().add_class("aster-search");
        let presenting = self.presenting();
        input.set_placeholder_text(Some(tr(if presenting {
            "Find commands, apps and settings"
        } else {
            "Find commands, apps, files, settings and more"
        })));
        if let Some(a) = input.accessible() {
            a.set_name(tr("Command Palette"));
        }
        input.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
        input.set_max_length(300);
        header.pack_start(&input, true, true, 0);
        let close = ui::icon_button("window-close-symbolic", tr("Close Palette · Esc"));
        close.connect_clicked(glib::clone!(@weak self as shell => move |_|shell.close()));
        header.add(&close);
        root.add(&header);
        let mut tabs = Vec::new();
        for (kind, name) in Scope::ALL {
            if (kind == Scope::Windows && !self.nested)
                || (presenting && matches!(kind, Scope::Projects | Scope::Files | Scope::Windows))
            {
                continue;
            }
            let button = ui::button(tr(name), "palette-filter");
            button.set_widget_name(&format!("palette-{}", name.to_lowercase()));
            if kind == Scope::Files {
                button.set_tooltip_text(Some(tr("Search Files · Ctrl+F")));
            }
            tabs.push((kind, button));
        }
        // Let long translations and larger text wrap at whole buttons.
        let wrap = gtk::FlowBox::new();
        wrap.set_selection_mode(gtk::SelectionMode::None);
        wrap.set_min_children_per_line(3);
        wrap.set_max_children_per_line(Scope::ALL.len() as u32);
        wrap.set_column_spacing(4);
        wrap.set_row_spacing(4);
        wrap.set_halign(gtk::Align::Fill);
        for (_, button) in &tabs {
            wrap.add(button);
            if let Some(child) = button.parent() {
                child.set_can_focus(false);
            }
        }
        root.add(&wrap);
        let rows = ui::vbox(3);
        rows.set_widget_name("palette-results");
        let results = ui::scroll(&rows);
        root.pack_start(&results, true, true, 0);
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        pages.add_named(&root, "search");
        let files = files::Results::new(&root, &pages);
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let foot = ui::hbox(7);
        let count = ui::short("", "caption", 30);
        count.set_widget_name("palette-count");
        foot.pack_start(&count, true, true, 0);
        let draft = ui::button(tr("Draft Task"), "palette-filter");
        draft.set_tooltip_text(Some(tr(
            "Copy these words into a new Agent Center draft · Ctrl+Enter",
        )));
        draft.set_widget_name("palette-draft");
        draft.set_no_show_all(presenting);
        draft.set_visible(!presenting);
        let previous = ui::icon_button("go-previous-symbolic", tr("Previous Page · Page Up"));
        let next = ui::icon_button("go-next-symbolic", tr("Next Page · Page Down"));
        foot.add(&draft);
        foot.add(&previous);
        foot.add(&next);
        root.add(&foot);
        let palette = Rc::new(Palette {
            shell: Rc::downgrade(self),
            presenting,
            entry: input.downgrade(),
            items: catalog(self),
            apps: self.launcher.apps(),
            scope: Cell::new(Scope::All),
            results: RefCell::default(),
            files,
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
        pages.upcast()
    }
}

impl Palette {
    fn bind(self: &Rc<Self>, input: &gtk::Entry) {
        self.bind_files(input);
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
                key::Return | key::KP_Enter if ctrl => {
                    // Swallow the draft shortcut rather than activating
                    // the currently selected app while the draft is hidden.
                    if !menu.presenting { menu.draft(); }
                }
                key::Return | key::KP_Enter if mods==Mod::SHIFT_MASK => menu.reveal_file(),
                key::f if ctrl => menu.select_files(),
                key::g if ctrl && !menu.presenting => menu.edit_filters(),
                key::F5 if !menu.presenting && mods.is_empty() && matches!(menu.scope.get(),Scope::All|Scope::Files) => menu.refresh_files(),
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
        // Exact, prefix, title, actions and Settings summaries, other keywords.
        // Never promote a summary above a matching app or action title.
        let mut buckets: [Vec<Target>; 5] = Default::default();
        let mut offers_files = false;
        for item in &self.items {
            if scope != Scope::All && item.scope != scope {
                continue;
            }
            // Typing the app name in All should still launch Lumen. Its
            // settings remain reachable by purpose ("Lumen thumbnails")
            // or by name alone when browsing the Settings category.
            if scope == Scope::All
                && !text.is_empty()
                && "lumen".starts_with(&text)
                && matches!(
                    item.target,
                    Target::Setting("lumen" | "transfers") | Target::Transfers(_)
                )
            {
                continue;
            }
            if let Some(rank) = launcher::score(&item.name, &item.terms, &text) {
                // A substring inside a word in a Settings title is weaker
                // than a command keyword. "files" must still open Lumen
                // when a page called "Display Profiles" exists.
                let rank = if item.scope == Scope::Settings
                    && rank == 2
                    && text
                        .split_whitespace()
                        .any(|word| !settings::keyword(&item.name, word, &text))
                {
                    3
                } else {
                    rank
                };
                if item.scope == Scope::Settings
                    && rank == 3
                    && text.split_whitespace().any(|word| {
                        !item.name.contains(word)
                            && !item.terms[item.summary_start..].contains(word)
                            && !settings::keyword(&item.terms[..item.summary_start], word, &text)
                    })
                {
                    continue;
                }
                offers_files |= item.target == Target::Files;
                // The monitor and diagnostics cover many topics. An alias
                // such as GPU should follow the dedicated Settings page.
                // Requests matching a tool's own title still rank first.
                let bucket = if rank == 3
                    && matches!(
                        item.target,
                        Target::Page(Page::Status(false) | Page::Support(_))
                    ) {
                    4
                } else {
                    search_bucket(item.scope, rank, &text, &item.terms[item.summary_start..])
                };
                buckets[bucket].push(item.target);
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
                    buckets[search_bucket(Scope::Apps, rank, &text, "")].push(Target::App(index));
                }
            }
        }
        self.results
            .replace(buckets.into_iter().flatten().collect());
        self.cursor.set(0);
        if !self.presenting {
            self.search_files(&text);
        }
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
            tr("No results").into()
        } else {
            format!(
                "{} {} {count}    {}",
                self.cursor.get() + 1,
                tr("of"),
                tr("↑ ↓  Move    Enter  Open")
            )
        });
        self.file_selection();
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
                    tr("of")
                ));
            } else {
                a.set_description(tr("No results"));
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
                if self.scope.get() == Scope::Files {
                    self.files.empty_hint()
                } else if self.scope.get() == Scope::Windows {
                    tr("No matching windows in the nested session.")
                } else {
                    tr("No matches. Try another word or select All.")
                },
                "muted",
            );
            hint.set_margin(14);
            self.rows.add(&hint);
        }
        for (offset, &target) in results.iter().skip(start).take(PAGE).enumerate() {
            let file;
            let (title, detail, icon) = if let Target::File(index) = target {
                file = self.files.row(index);
                (file.0.as_str(), file.1.as_str(), file.2)
            } else if let Target::App(index) = target {
                let app = &self.apps[index];
                let image = app
                    .info
                    .icon()
                    .map(|g| gtk::Image::from_gicon(&g, gtk::IconSize::Button))
                    .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 19));
                image.set_pixel_size(19);
                (app.name.as_str(), tr("Application"), image)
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

            let info = ui::short(detail, "palette-detail", 25);
            info.set_single_line_mode(true);
            if matches!(target, Target::File(_)) {
                let labels = ui::vbox(1);
                name.set_ellipsize(pango::EllipsizeMode::Middle);
                info.set_ellipsize(pango::EllipsizeMode::Middle);
                info.set_max_width_chars(68);
                labels.add(&name);
                labels.add(&info);
                row.pack_start(&labels, true, true, 0);
            } else {
                row.pack_start(&name, true, true, 0);
                row.add(&info);
            }
            let button = gtk::Button::new();
            button.style_context().add_class("palette-row");
            button.set_widget_name(&format!("palette-result-{offset}"));
            class(&button, "selected", self.cursor.get() == start + offset);
            button.add(&row);
            if let Some(accessible) = button.accessible() {
                if matches!(target, Target::File(_)) {
                    accessible.set_name(&format!("{title} · {detail}"));
                } else {
                    accessible.set_name(title);
                }
            }
            if matches!(target, Target::File(_)) {
                button.style_context().add_class("palette-file");
                button.set_tooltip_text(Some(&format!(
                    "{title} · {detail}\n{}",
                    tr("Show in Folder · Shift+Enter")
                )));
            } else {
                button.set_tooltip_text(Some(&format!("{title} · {detail}")));
            }
            button.connect_clicked(
                glib::clone!(@weak self as menu => move |b|if b.is_mapped(){menu.open(target);}),
            );
            self.rows.add(&button);
        }
        self.rows.show_all();
        self.update_count(count);
    }

    fn open_current(self: &Rc<Self>) {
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

    fn open(self: &Rc<Self>, target: Target) {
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
                if id == shell.project().id {
                    // Re-selecting this project closes only the palette.
                    shell.close_page(Page::Palette);
                } else if let Err(error) = shell.switch_workspace(id) {
                    shell.message(&error);
                }
            }
            Target::Window(id, project) => {
                let bar = shell.taskbar();
                if !bar.tasks().matches_window(id, project) {
                    shell.message(tr(
                        "This window changed. Reopen the palette to refresh the list.",
                    ));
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
            Target::Troubleshoot => shell.troubleshoot(""),
            Target::Files => shell.files(),
            Target::Transfers(browser) => shell.show_transfers(browser),
            Target::File(index) => self.open_file(index, false),
            Target::Terminal => shell.terminal(),
            Target::AgentActivity => shell.show_agent_activity(),
            Target::ProjectActions => {
                shell.agents.project_actions(&shell.project());
                shell.show(Page::Agents);
            }
            Target::App(index) => {
                match shell
                    .launcher
                    .launch_id(&self.apps[index].id, &entry.display())
                {
                    Ok(()) => shell.application_launched(),
                    Err(error) => {
                        shell.message(&format!("{} {error}", tr("Could not open application.")))
                    }
                }
            }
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
