//! Window overview and direct switching share the panel's Wayland connection.
//! Keep just focus IDs while the view is closed. Window names, application
//! icons and project labels are needed only while the user is choosing.
//! Never capture a surface, inspect a client process or persist focus history.

mod carousel;
mod projects;
mod transitions;
use super::*;
use crate::{launcher::fold, locale::tr, windows::caption};
use std::collections::{HashMap, HashSet};
use transitions::Indicator;

#[derive(Default)]
pub(super) struct Overview {
    history: RefCell<History>,
    panel: RefCell<Weak<Grid>>,
    hint: RefCell<Option<Rc<Indicator>>>,
    carousel: carousel::Carousel,
    timeout: RefCell<Option<glib::SourceId>>,
}

/// COSMIC's Spawn shortcuts report each Tab press, without a corresponding
/// Alt release. Activate immediately and freeze the order for a short burst.
/// Otherwise A → B would move B to the front and the next step back to A,
/// making a third window unreachable. Only compositor events update recency.
#[derive(Default)]
struct History {
    recent: Vec<u32>,
    ring: Vec<u32>,
    selected: Option<u32>,
}

impl History {
    fn focus(&mut self, active: Option<u32>) {
        let Some(id) = active else { return };
        if self.recent.first() != Some(&id) {
            self.recent.retain(|item| *item != id);
            // A bounded tail also caps stale IDs from short-lived clients.
            // Windows outside the history remain reachable in creation order.
            self.recent.truncate(511);
            self.recent.insert(0, id);
        }
    }

    fn order(&self, ids: &[u32]) -> Vec<u32> {
        let mut live: HashSet<_> = ids.iter().copied().collect();
        self.recent
            .iter()
            .chain(ids)
            .copied()
            .filter(|id| live.remove(id))
            .collect()
    }

    fn step(&mut self, ids: &[u32], active: Option<u32>, reverse: bool) -> Option<(u32, usize)> {
        let len = ids.len();
        // Reconcile a close or newly mapped client before every activation.
        // The compositor may still be acknowledging a previous shortcut.
        let live: HashSet<_> = ids.iter().copied().collect();
        if self.ring.len() != len || !self.ring.iter().all(|id| live.contains(id)) {
            self.ring = self.order(ids);
            self.selected = None;
        }
        if len == 0 {
            return None;
        }
        let from = self
            .selected
            .or(active)
            .and_then(|id| self.ring.iter().position(|item| *item == id));
        let index = if reverse {
            (from.unwrap_or(0) + len - 1) % len
        } else {
            from.map_or(0, |n| (n + 1) % len)
        };
        let id = self.ring[index];
        self.selected = Some(id);
        Some((id, index))
    }

    fn reset(&mut self) {
        self.ring.clear();
        self.selected = None;
    }
}

impl Shell {
    pub(super) fn bind_overview(self: &Rc<Self>) {
        self.bind_carousel();
        let windows = self.taskbar().windows();
        self.overview
            .history
            .borrow_mut()
            .focus(windows.active_id());
        windows.connect_tasks_changed(glib::clone!(@weak self as shell => move || {
            let windows = shell.taskbar().windows();
            // Covers minimizing from the taskbar or compositor instead
            // of the title button. Read the task list only on changes.
            if windows.minimized_tool(tr("Agent Center")) {
                shell.agents.minimized(shell.project().id);
            }
            let selected = {
                let mut history = shell.overview.history.borrow_mut();
                history.focus(windows.active_id());
                history.selected
            };
            if selected.is_some_and(|id| !windows.tracks(id)) || !shell.reconcile_carousel() {
                shell.end_cycle();
            }
            if let Some(panel) = shell.overview.panel.borrow().upgrade() {
                panel.queue_refresh();
            };
        }));
    }

    pub(super) fn end_cycle(&self) {
        self.overview.history.borrow_mut().reset();
        self.overview.carousel.hide();
        if let Some(timeout) = self.overview.timeout.take() {
            timeout.remove();
        }
        if let Some(hint) = self.overview.hint.take() {
            self.stage.remove(&hint.canvas);
        }
    }

    pub(crate) fn application_obscured(&self) -> bool {
        self.menu_open() || self.terminal.widget().get_visible()
    }

    /// Release switchers and layer-shell keyboard focus. Native tools keep
    /// their original Wayland surfaces and compositor stacking positions.
    pub(super) fn dismiss_for_application(self: &Rc<Self>) {
        // A launch can succeed without mapping a window. Cycling can also
        // select the tool that already has the keyboard. In either case
        // Wayland sends no new activation event, so parking a native host
        // now would silently disable its keyboard. Keep it as the current
        // tool until another layer takes over. has_popup() checks real GTK
        // focus when an external client is above it.
        let focused_tool = self
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|popup| popup.host.as_ref().is_some_and(|host| host.is_active()));
        if focused_tool {
            self.hide_hint();
        } else {
            self.park_active();
        }
        self.release_for_tool();
    }

    /// Only an explicit switch to an existing window has a confirmed
    /// keyboard destination. Unmap before requesting activation over the
    /// separate toplevel connection so the next key reaches that window.
    pub(crate) fn yield_to_application(self: &Rc<Self>) {
        // An explicit client choice wins over an automatic return page,
        // including cross-project choices from Overview or the palette.
        self.pending_handoff.take();
        let obscured = self.application_obscured();
        self.dismiss_for_application();
        if let Some(layers) = self
            .layers
            .as_ref()
            .filter(|layers| obscured || layers.controls.is_active())
        {
            layers.controls.hide();
            layers.controls.display().flush();
        }
    }

    pub(crate) fn cycle_window(self: &Rc<Self>, reverse: bool) {
        let windows = self.taskbar().windows();
        if !windows.supported() {
            return;
        }
        let ids = self.taskbar().tasks().cycle_ids();
        let active = windows.active_id();
        let next = self
            .overview
            .history
            .borrow_mut()
            .step(&ids, active, reverse);
        let Some((id, index)) = next else {
            self.end_cycle();
            self.message(tr("No application windows in this workspace."));
            return;
        };
        let Some(title) = windows.title(id) else {
            self.end_cycle();
            return;
        };
        self.yield_to_application();
        // Focus must never wait for a frame or an animation to complete.
        windows.activate(id);
        if !windows.tracks(id) {
            self.end_cycle();
            return;
        }
        let title = self.switcher_caption(&title);
        // Keep Classic throughout a burst if the GPU is still warming up
        // or the effect became unavailable. Activation never waits for it.
        if self.overview.hint.borrow().is_some()
            || !self.present_carousel(active, id, index, ids.len(), reverse, &title)
        {
            self.classic_hint(id, index, ids.len(), reverse, &title);
        }
        if let Some(timeout) = self.overview.timeout.take() {
            timeout.remove();
        }
        self.overview
            .timeout
            .replace(Some(glib::timeout_add_local_once(
                Duration::from_millis(750),
                glib::clone!(@weak self as shell => move || {
                    shell.overview.timeout.take();
                    shell.end_cycle();
                }),
            )));
    }

    fn switcher_caption(&self, title: &str) -> String {
        if self.presenting() || title.is_empty() {
            tr("Window").into()
        } else {
            caption(title)
        }
    }

    fn classic_hint(
        self: &Rc<Self>,
        id: u32,
        index: usize,
        count: usize,
        reverse: bool,
        title: &str,
    ) {
        let hint = self
            .overview
            .hint
            .borrow_mut()
            .get_or_insert_with(|| Indicator::new(self))
            .clone();
        hint.present(self, id, index, count, reverse, title);
        if let Some(layers) = &self.layers {
            layers.show_hint();
        }
    }

    pub(super) fn focus_overview(&self) {
        if let Some(entry) = self
            .overview
            .panel
            .borrow()
            .upgrade()
            .and_then(|p| p.entry.upgrade())
        {
            entry.grab_focus();
        }
    }

    pub(super) fn overview_panel(self: &Rc<Self>) -> gtk::Widget {
        self.end_cycle();
        Grid::build(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Window(u32, Option<u64>),
    Tool(Page),
}

#[derive(Clone, Copy)]
enum Action {
    Open,
    Minimize,
    Close,
}

#[derive(PartialEq)]
struct Card {
    target: Target,
    title: String,
    application: String,
    workspace: String,
    active: bool,
    minimized: bool,
    hidden: bool,
    assignable: bool,
    icon: Option<gio::Icon>,
    fallback: &'static str,
    terms: String,
}

fn tool_icon(page: Page) -> &'static str {
    match page {
        Page::Agents => "system-run-symbolic",
        Page::Assistant => "mail-message-new-symbolic",
        Page::Guide(_) => "help-browser-symbolic",
        Page::Workspaces | Page::WorkspaceSettings(..) => "folder-symbolic",
        Page::Widgets(_) => crate::widgets::ICON,
        Page::LocalMcp => "network-transmit-receive-symbolic",
        _ => "preferences-system-symbolic",
    }
}

fn cards(shell: &Shell) -> Vec<Card> {
    let presenting = shell.presenting();
    let clients = shell
        .taskbar()
        .tasks()
        .project_windows()
        .unwrap_or_default();
    let mut cards = Vec::with_capacity(clients.len() + shell.minimized.borrow().len());
    if !clients.is_empty() {
        let apps = shell.launcher.apps();
        let ids = clients.iter().map(|w| w.id).collect::<Vec<_>>();
        let order = shell.overview.history.borrow().order(&ids);
        let mut snapshots: HashMap<_, _> = clients.into_iter().map(|w| (w.id, w)).collect();
        for id in order {
            let Some(window) = snapshots.remove(&id) else {
                continue;
            };
            if presenting
                && window
                    .project
                    .is_some_and(|id| id != shell.workspaces.borrow().active().id)
            {
                continue;
            }
            let app = apps.for_window(&window.app_id);
            let fallback = if window.app_id == crate::SHELL_ID {
                "Aster Desktop"
            } else if window.app_id == crate::lumen::APP_ID {
                "Lumen"
            } else if presenting || window.app_id.is_empty() {
                tr("Application")
            } else {
                &window.app_id
            };
            let application = caption(app.map_or(fallback, |app| app.name.as_str()));
            let (title, workspace) = if presenting {
                (
                    format!("{} {}", tr("Window"), cards.len() + 1),
                    tr("Presentation Mode").into(),
                )
            } else {
                (window.title, caption(&window.label))
            };
            let state = if window.minimized {
                "Minimized"
            } else if window.active {
                "Active"
            } else {
                ""
            };
            let terms = fold(&format!(
                "{title} {application} {workspace} {state} {} {}",
                tr(state),
                if presenting {
                    String::new()
                } else {
                    caption(&window.app_id)
                }
            ));
            cards.push(Card {
                target: Target::Window(id, window.project),
                title,
                application,
                workspace,
                active: window.active,
                minimized: window.minimized,
                hidden: window.hidden,
                assignable: !presenting && window.app_id != crate::SHELL_ID,
                icon: app
                    .and_then(|app| app.info.icon())
                    .or_else(|| crate::ui::system_icons::application_icon(&window.app_id)),
                fallback: "application-x-executable-symbolic",
                terms,
            });
        }
    }
    let mapped = shell.background.borrow();
    let stowed = shell.minimized.borrow();
    for (popup, minimized) in mapped
        .iter()
        .rev()
        .filter(|p| p.host.is_none())
        .map(|p| (p, false))
        .chain(stowed.iter().rev().map(|p| (p, true)))
    {
        let Some(frame) = popup.page.frame() else {
            continue;
        };
        if presenting && popup.page.private_when_presenting() {
            continue;
        }
        let workspace = if presenting {
            tr("Presentation Mode").into()
        } else {
            caption(&shell.workspaces.borrow().active().name)
        };
        let state = if minimized { "Minimized" } else { "Open" };
        cards.push(Card {
            target: Target::Tool(popup.page),
            title: tr(frame.title).to_owned(),
            application: "Aster Desktop".into(),
            active: false,
            minimized,
            hidden: false,
            assignable: false,
            terms: fold(&format!(
                "{} {} Aster Desktop {workspace} {state} {}",
                frame.title,
                tr(frame.title),
                tr(state)
            )),
            workspace,
            icon: None,
            fallback: tool_icon(popup.page),
        });
    }
    cards
}

/// The entry owns the panel. Every signal that can outlive it holds only
/// a weak reference. Build widgets for one page rather than every client.
struct Grid {
    shell: Weak<Shell>,
    entry: glib::WeakRef<gtk::Entry>,
    content: gtk::Box,
    summary: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    items: RefCell<Vec<Card>>,
    results: RefCell<Vec<usize>>,
    cursor: Cell<usize>,
    shape: Cell<(usize, usize)>,
    tiles: RefCell<Vec<gtk::Box>>,
    pending: Cell<bool>,
    moves: OnceCell<projects::Moves>,
}

impl Grid {
    fn build(shell: &Rc<Shell>) -> gtk::Widget {
        let root = ui::vbox(14);
        root.set_widget_name("aster-overview");
        root.style_context().add_class("window-overview");
        let header = ui::hbox(12);
        header.add(&ui::label(tr("Overview"), "overview-title"));
        let entry = gtk::Entry::new();
        entry.set_widget_name("overview-search");
        let prompt = tr(if shell.presenting() {
            "Search applications"
        } else {
            "Search windows, apps or workspaces"
        });
        entry.style_context().add_class("aster-search");
        entry.set_placeholder_text(Some(prompt));
        if let Some(accessible) = entry.accessible() {
            accessible.set_name(prompt);
        }
        entry.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
        entry.set_max_length(250);
        header.pack_start(&entry, true, true, 0);
        if !shell.presenting() {
            let hint = format!("{} · Super+Shift+Space", tr("Open Canvas"));
            let canvas = ui::button(tr("Aster Canvas"), "secondary");
            canvas.set_widget_name("overview-canvas");
            canvas.set_height_request(44);
            canvas.set_tooltip_text(Some(&hint));
            ui::accessible_name(&canvas, &hint);
            canvas.connect_clicked(glib::clone!(@weak shell => move |button| {
                if button.is_mapped() && !shell.presenting() { shell.show_canvas(); }
            }));
            header.add(&canvas);
        }
        let close = ui::icon_button("window-close-symbolic", tr("Close Overview · Esc"));
        close.connect_clicked(glib::clone!(@weak shell => move |_| shell.close()));
        header.add(&close);
        root.add(&header);
        let content = ui::vbox(0);
        root.pack_start(&ui::scroll(&content), true, true, 0);

        let footer = ui::hbox(8);
        let help = ui::short(
            if shell.taskbar().windows().supported() && !shell.presenting() {
                tr("Drag a window to a workspace    ·    Ctrl+M to move    ·    Enter to open")
            } else {
                tr("Arrow keys to select    ·    Enter to open    ·    Esc to return")
            },
            "caption",
            58,
        );
        footer.pack_start(&help, true, true, 0);
        let previous = ui::icon_button("go-previous-symbolic", tr("Previous Page · Page Up"));
        let next = ui::icon_button("go-next-symbolic", tr("Next Page · Page Down"));
        let summary = ui::label("", "muted");
        summary.set_widget_name("overview-count");
        footer.add(&previous);
        footer.add(&summary);
        footer.add(&next);
        root.add(&footer);
        let panel = Rc::new(Self {
            shell: Rc::downgrade(shell),
            entry: entry.downgrade(),
            content,
            summary,
            previous,
            next,
            items: RefCell::new(cards(shell)),
            results: RefCell::default(),
            cursor: Cell::new(0),
            shape: Cell::new((3, 3)),
            tiles: RefCell::default(),
            pending: Cell::new(false),
            moves: OnceCell::new(),
        });
        if !shell.presenting() {
            panel.add_move_bar(&root, shell);
        }
        shell.overview.panel.replace(Rc::downgrade(&panel));
        entry.connect_changed(glib::clone!(@strong panel => move |_|panel.filter(None)));
        entry.connect_activate(
            glib::clone!(@weak panel => move |_|panel.act_selected(Action::Open)),
        );
        entry.connect_key_press_event(glib::clone!(@weak panel => @default-return glib::Propagation::Proceed,move |entry,event| {
            if panel.key(event,entry.text().is_empty()) {glib::Propagation::Stop} else {glib::Propagation::Proceed}
        }));
        panel
            .previous
            .connect_clicked(glib::clone!(@weak panel =>move |_| panel.page(false)));
        panel
            .next
            .connect_clicked(glib::clone!(@weak panel =>move |_| panel.page(true)));
        // The shell can move to a smaller output at runtime. Reflow after
        // GTK finishes the allocation instead of invalidating it in place.
        root.connect_size_allocate(glib::clone!(@weak panel =>move|_,allocation| {
            let shape = (match allocation.width(){0..=480=>1,481..=720=>2,_=>3},
                         match allocation.height(){0..=350=>1,351..=470=>2,_=>3});
            if shape != panel.shape.replace(shape) {
                glib::idle_add_local_once(glib::clone!(@weak panel => move ||panel.render()));
            }
        }));
        panel.filter(None);
        root.upcast()
    }

    fn queue_refresh(self: &Rc<Self>) {
        if self.pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(@weak self as panel => move || panel.refresh()));
    }

    fn refresh(self: &Rc<Self>) {
        // Rebuilding the grid unmaps the drag source. Coalesce live changes
        // until button-up, including a closed window or a cancelled drop.
        if self.dragging() {
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(120),
                glib::clone!(@weak self as panel => move || panel.refresh()),
            );
            return;
        }
        self.pending.set(false);
        let Some(shell) = self.shell.upgrade().filter(|_| self.content.is_mapped()) else {
            return;
        };
        let items = cards(&shell);
        if items != *self.items.borrow() {
            let target = self.selection();
            self.items.replace(items);
            self.filter(target);
        }
    }

    fn selection(&self) -> Option<Target> {
        let row = *self.results.borrow().get(self.cursor.get())?;
        Some(self.items.borrow()[row].target)
    }

    fn filter(self: &Rc<Self>, selected: Option<Target>) {
        let Some(entry) = self.entry.upgrade() else {
            return;
        };
        let query = fold(entry.text().trim());
        let items = self.items.borrow();
        let results: Vec<_> = items
            .iter()
            .enumerate()
            .filter(|(_, c)| query.split_whitespace().all(|word| c.terms.contains(word)))
            .map(|(index, _)| index)
            .collect();
        let cursor = selected.map_or(0, |target| {
            results
                .iter()
                .position(|&row| items[row].target == target ||
                    matches!((items[row].target, target), (Target::Window(a,_), Target::Window(b,_)) if a == b))
                .unwrap_or_else(|| self.cursor.get().min(results.len().saturating_sub(1)))
        });
        self.cursor.set(cursor);
        self.results.replace(results);
        self.render();
    }

    fn capacity(&self) -> usize {
        let (cols, rows) = self.shape.get();
        cols * rows
    }

    fn key(self: &Rc<Self>, event: &gdk::EventKey, empty: bool) -> bool {
        if event.keyval() == key::m
            && event.state().contains(Mod::CONTROL_MASK)
            && !event
                .state()
                .intersects(Mod::MOD1_MASK | Mod::MOD4_MASK | Mod::SHIFT_MASK)
        {
            return self.focus_moves();
        }
        if event
            .state()
            .intersects(Mod::CONTROL_MASK | Mod::MOD1_MASK | Mod::MOD4_MASK | Mod::SHIFT_MASK)
        {
            return false;
        }
        let n = self.cursor.get();
        // Once a search is in progress, reserve Left/Right and Home/End
        // for normal text editing. Up/Down must then reach every result.
        let cols = if empty { self.shape.get().0 } else { 1 };
        let next = match event.keyval() {
            key::Up => n.saturating_sub(cols),
            key::Down => n + cols,
            key::Left if empty => n.saturating_sub(1),
            key::Right if empty => n + 1,
            key::Home if empty => 0,
            key::End if empty => usize::MAX,
            key::Page_Up => n.saturating_sub(self.capacity()),
            key::Page_Down => n + self.capacity(),
            _ => return false,
        };
        self.select(next);
        true
    }

    fn page(self: &Rc<Self>, forward: bool) {
        let n = self.cursor.get();
        self.select(if forward {
            n + self.capacity()
        } else {
            n.saturating_sub(self.capacity())
        });
        if let Some(entry) = self.entry.upgrade() {
            entry.grab_focus_without_selecting();
        }
    }

    fn select(self: &Rc<Self>, index: usize) {
        let index = index.min(self.results.borrow().len().saturating_sub(1));
        let last = self.cursor.replace(index);
        let size = self.capacity();
        if last / size != index / size {
            self.render();
            return;
        }
        let tiles = self.tiles.borrow();
        if let Some(old) = tiles.get(last % size) {
            old.style_context().remove_class("selected");
        }
        if let Some(new) = tiles.get(index % size) {
            new.style_context().add_class("selected");
        }
        self.describe_selection();
    }

    // Moving around the grid leaves the keyboard in the search field.
    // Expose the selected window there, including after an app closes.
    fn describe_selection(&self) {
        self.describe_moves();
        let Some(a) = self.entry.upgrade().and_then(|entry| entry.accessible()) else {
            return;
        };
        let results = self.results.borrow();
        let at = self.cursor.get();
        if let Some(&row) = results.get(at) {
            let items = self.items.borrow();
            let item = &items[row];
            a.set_description(&format!(
                "{} · {}, {} {} {}",
                item.title,
                item.workspace,
                at + 1,
                tr("of"),
                results.len()
            ));
        } else {
            a.set_description(tr("No results"));
        }
    }

    fn render(self: &Rc<Self>) {
        self.invalidate_drag();
        self.tiles.borrow_mut().clear();
        for child in self.content.children() {
            self.content.remove(&child);
        }
        let results = self.results.borrow();
        let total = results.len();
        let items = self.items.borrow();
        let size = self.capacity();
        let page = self.cursor.get() / size;
        let pages = total.div_ceil(size);
        self.previous.set_sensitive(page > 0);
        self.next.set_sensitive(page + 1 < pages);
        self.summary.set_text(&if pages > 1 {
            format!("{total} {}    ·    {} / {pages}", tr("windows"), page + 1)
        } else if total == 1 {
            tr("1 window").into()
        } else {
            format!("{total} {}", tr("windows"))
        });
        if total == 0 {
            let empty = ui::vbox(12);
            empty.set_valign(gtk::Align::Center);
            empty.add(&ui::icon("view-grid-symbolic", 36));
            let message = if !items.is_empty() {
                "No windows match this search."
            } else if self
                .shell
                .upgrade()
                .is_some_and(|s| s.taskbar().windows().supported())
            {
                "Open an application or minimize an Aster tool to see it here."
            } else {
                "Minimized Aster tools appear here.\nUse a nested Aster session or log in to Aster for app windows."
            };
            let label = ui::paragraph(tr(message), "muted");
            label.set_justify(gtk::Justification::Center);
            label.set_halign(gtk::Align::Center);
            empty.add(&label);
            self.content.pack_start(&empty, true, true, 0);
        } else {
            let grid = gtk::Grid::new();
            grid.set_column_spacing(10);
            grid.set_row_spacing(10);
            grid.set_column_homogeneous(true);
            grid.set_row_homogeneous(true);
            let cols = self.shape.get().0;
            let start = page * size;
            for (i, &row) in results.iter().skip(start).take(size).enumerate() {
                let tile = self.tile(&items[row], start + i);
                if start + i == self.cursor.get() {
                    tile.style_context().add_class("selected");
                }
                grid.attach(&tile, (i % cols) as i32, (i / cols) as i32, 1, 1);
                self.tiles.borrow_mut().push(tile);
            }
            // A final page with one card uses the same column width as
            // the previous page. Empty cells have no interactive children.
            for col in total - start..cols {
                grid.attach(&ui::vbox(0), col as i32, 0, 1, 1);
            }
            self.content.add(&grid);
        }
        self.content.show_all();
        self.describe_selection();
    }

    fn tile(self: &Rc<Self>, item: &Card, index: usize) -> gtk::Box {
        let tile = ui::vbox(1);
        tile.style_context().add_class("overview-card");
        let open = gtk::Button::new();
        open.set_widget_name(&format!("overview-open-{index}"));
        open.style_context().add_class("overview-open");
        let body = ui::vbox(6);
        let caption = ui::hbox(9);
        let icon = item.icon.as_ref().map_or_else(
            || ui::icon(item.fallback, 30),
            |icon| gtk::Image::from_gicon(icon, gtk::IconSize::Button),
        );
        icon.set_pixel_size(30);
        caption.add(&icon);
        caption.pack_start(
            &ui::short(&item.application, "overview-app", 26),
            true,
            true,
            0,
        );
        let state = if item.minimized {
            tr("Minimized")
        } else if item.active {
            tr("Active")
        } else {
            ""
        };
        if !state.is_empty() {
            caption.add(&ui::label(
                state,
                if item.active {
                    "overview-active"
                } else {
                    "caption"
                },
            ));
        }
        body.add(&caption);
        body.add(&ui::short(&item.title, "overview-name", 32));
        open.add(&body);
        let description = format!(
            "{} · {} · {} {state}",
            item.title, item.application, item.workspace
        );
        if let Some(a) = open.accessible() {
            a.set_name(&description);
        }
        let target = item.target;
        if item.assignable {
            self.enable_drag(&open, item, index);
        }
        open.connect_clicked(glib::clone!(@weak self as panel => move |button| {
            if button.is_mapped() && !panel.dragging() { panel.act(target, Action::Open); }
        }));
        tile.add(&open);
        let footer = ui::hbox(3);
        footer.style_context().add_class("overview-commands");
        if item.assignable {
            footer.pack_start(&self.move_button(item, index), true, true, 0);
        } else {
            footer.pack_start(&ui::short(&item.workspace, "caption", 23), true, true, 0);
        }
        if matches!(target, Target::Window(..)) {
            for (action, icon, name) in [
                (Action::Minimize, "window-minimize-symbolic", "Minimize"),
                (Action::Close, "window-close-symbolic", "Close"),
            ] {
                let hint = format!("{} · {}", tr(name), item.title);
                let button = ui::icon_button(icon, &hint);
                if let Some(accessible) = button.accessible() {
                    accessible.set_name(&hint);
                }
                button.set_widget_name(&format!("overview-{}-{index}", name.to_lowercase()));
                button.set_sensitive(
                    !matches!(action, Action::Minimize) || !(item.minimized || item.hidden),
                );
                button.connect_clicked(glib::clone!(@weak self as panel => move |button| {
                    if button.is_mapped() { panel.act(target, action); }
                }));
                footer.add(&button);
            }
        }
        tile.pack_end(&footer, false, true, 0);
        tile
    }

    fn act_selected(self: &Rc<Self>, action: Action) {
        if let Some(target) = self.selection() {
            self.act(target, action);
        }
    }

    fn act(self: &Rc<Self>, target: Target, action: Action) {
        let Some(shell) = self.shell.upgrade().filter(|_| self.content.is_mapped()) else {
            return;
        };
        match target {
            Target::Tool(page) => {
                // Preview tools stay mapped when covered. A live card
                // can point to either a covered tool or a minimized one.
                let covered = shell
                    .background
                    .borrow()
                    .iter()
                    .any(|p| p.host.is_none() && p.page == page);
                if covered || shell.minimized.borrow().iter().any(|p| p.page == page) {
                    shell.show(page);
                    return;
                }
            }
            Target::Window(id, project) => {
                let bar = shell.taskbar();
                let windows = bar.windows();
                // A closed window, archived project or stale search result
                // must never dispatch to the new occupant of the same slot.
                if bar.tasks().matches_window(id, project) {
                    // A hidden client's close request can produce a modal
                    // save prompt. Make its workspace reachable first.
                    if !matches!(action, Action::Minimize) {
                        if let Some(project) = project.filter(|p| *p != shell.project().id) {
                            if let Err(error) = shell.switch_workspace(project) {
                                shell.message(&error);
                                return;
                            }
                        }
                    }
                    match action {
                        Action::Minimize => windows.minimize(id),
                        Action::Close => {
                            // Leave the client free to show a save prompt.
                            shell.close();
                            windows.close(id);
                        }
                        Action::Open => {
                            shell.yield_to_application();
                            windows.activate(id);
                        }
                    }
                    return;
                }
            }
        }
        shell.message(tr("This window changed. Select it again."));
        self.queue_refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mru_freezes_a_burst_and_reconciles_late_replies_and_closes() {
        let mut history = History::default();
        let ids = [1, 2, 3, 4];
        for id in [1, 2, 3, 1] {
            history.focus(Some(id));
        }
        assert_eq!(history.order(&ids), [1, 3, 2, 4]);
        assert_eq!(history.step(&ids, Some(1), false), Some((3, 1)));
        // The compositor can acknowledge focus before or after the next key.
        assert_eq!(history.step(&ids, Some(1), false), Some((2, 2)));
        history.focus(Some(3));
        history.focus(Some(2));
        assert_eq!(history.step(&ids, Some(2), true), Some((3, 1)));
        history.reset();
        assert_eq!(history.step(&ids, Some(2), true), Some((4, 3)));
        assert_eq!(history.step(&[1, 3], Some(3), false), Some((1, 1)));
        assert_eq!(history.step(&[], None, false), None);
        assert_eq!(history.step(&[3, 1], None, false), Some((3, 0)));
    }

    #[test]
    fn long_lived_sessions_bound_history_but_keep_all_windows_available() {
        let mut history = History::default();
        let ids: Vec<_> = (1..=1000).collect();
        for id in &ids {
            history.focus(Some(*id));
        }
        assert_eq!(history.recent.len(), 512);
        let order = history.order(&ids);
        assert_eq!(order[0], 1000);
        assert_eq!(order.iter().collect::<HashSet<_>>().len(), 1000);
    }
}
