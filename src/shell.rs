//! Window-level coordination. Feature modules build content while this
//! layer manages popup ownership, keyboard routing and focus restoration.
pub(crate) mod actions;
mod frame;
mod hints;
mod keyboard;
mod layout;
mod overview;
mod palette;
mod projects;
mod prompt;
mod session;
mod settings;
mod status;
use crate::{
    assistant::Assistant, launcher::Launcher, nested::Layers, panel::Panel, shortcuts::Capture,
    terminal::Terminal, tray::Tray, ui, widgets::Board,
};
use gdk::{keys::constants as key, ModifierType as Mod};
use gtk::prelude::*;
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Menu,
    MenuSettings,
    Settings,
    Taskbar,
    Quick,
    Palette,
    Overview,
    Clipboard,
    Status(bool),
    Trash,
    Calendar,
    Widgets(Option<usize>),
    Assistant,
    Workspaces,
    WorkspaceSettings(u64, bool),
    Agents,
    LocalMcp,
    Guide(bool),
    Keys,
    Quit,
}

struct Popup {
    page: Page,
    layer: gtk::Overlay,
    surface: gtk::Box,
    anchor_x: Cell<Option<i32>>,
    panel_inset: Cell<(bool, i32)>,
    previous: glib::WeakRef<gtk::Widget>,
}

pub struct Shell {
    pub window: gtk::Window,
    pub nested: bool,
    stage: gtk::Overlay,
    layers: Option<Layers>,
    device_prompt: RefCell<Option<prompt::Watch>>,
    pub panel: OnceCell<Rc<Panel>>,
    board: Rc<Board>,
    terminal: Terminal,
    launcher: Launcher,
    assistant: Assistant,
    agents: Rc<crate::agents::Center>,
    bridge: Rc<crate::mcp::Bridge>,
    workspaces: RefCell<crate::workspaces::Registry>,
    // Invalidate a confirmation even if the user switches away and back.
    workspace_revision: Cell<u64>,
    pub tray: Tray,
    notifications: Rc<crate::tray::notifications::Notifications>,
    calendar: Rc<crate::calendar::Calendar>,
    unread: Cell<usize>,
    banner: glib::WeakRef<gtk::Box>,
    banner_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    popup: RefCell<Option<Popup>>,
    minimized: RefCell<Vec<Popup>>,
    capture: RefCell<Option<Capture>>,
    settings_search: glib::WeakRef<gtk::SearchEntry>,
    shortcut_search: glib::WeakRef<gtk::SearchEntry>,
    shortcut_capture: glib::WeakRef<gtk::Button>,
    guide_search: glib::WeakRef<gtk::SearchEntry>,
    palette_search: glib::WeakRef<gtk::Entry>,
    overview: overview::Overview,
    settings_browser: RefCell<Weak<settings::Browser>>,
    pub capture_button: glib::WeakRef<gtk::Button>,
    toast: glib::WeakRef<gtk::Label>,
    hints: hints::Hints,
    quitting: Cell<bool>,
}

impl Shell {
    pub fn build(window: &gtk::Window, nested: bool) -> Rc<Self> {
        let layers = nested
            .then(|| {
                Layers::new(window).map_err(|err| {
                    eprintln!(
                        "Unable to configure Aster layers ({err}). Using a maximized window."
                    );
                    window.maximize();
                })
            })
            .and_then(Result::ok);
        let (registry, notice) = crate::workspaces::Registry::load();
        let shell = Rc::new_cyclic(|weak: &Weak<Self>| {
            let board = Board::new(
                glib::clone!(@strong weak => move |index| if let Some(shell)=weak.upgrade() { shell.toggle(Page::Widgets(index)); }),
                glib::clone!(@strong weak => move |message| if let Some(shell)=weak.upgrade() { shell.message(message); }),
            );
            Self {
                window: window.clone(),
                nested: layers.is_some(),
                layers,
                device_prompt: RefCell::default(),
                panel: OnceCell::new(),
                stage: gtk::Overlay::new(),
                board,
                terminal: Terminal::new(),
                launcher: Launcher::new(),
                assistant: Assistant::new(weak.clone()),
                agents: crate::agents::Center::new(weak.clone()),
                bridge: crate::mcp::Bridge::new(weak.clone()),
                workspaces: RefCell::new(registry),
                workspace_revision: Cell::new(0),
                tray: Tray::new(),
                notifications: crate::tray::notifications::Notifications::new(nested),
                calendar: crate::calendar::Calendar::new(),
                unread: Cell::new(0),
                banner: glib::WeakRef::new(),
                banner_timeout: Rc::default(),
                popup: RefCell::new(None),
                minimized: RefCell::default(),
                capture: RefCell::new(None),
                settings_search: glib::WeakRef::new(),
                shortcut_search: glib::WeakRef::new(),
                shortcut_capture: glib::WeakRef::new(),
                guide_search: glib::WeakRef::new(),
                palette_search: glib::WeakRef::new(),
                overview: overview::Overview::default(),
                settings_browser: RefCell::default(),
                capture_button: glib::WeakRef::new(),
                toast: glib::WeakRef::new(),
                hints: hints::Hints::default(),
                quitting: Cell::new(false),
            }
        });
        shell
            .launcher
            .set_open_settings(Rc::new(glib::clone!(@weak shell => move || {
                shell.show(Page::Settings);
            })));
        shell
            .launcher
            .set_open_files(Rc::new(glib::clone!(@weak shell => move || shell.files())));
        shell.launcher.set_open_overview(Rc::new(
            glib::clone!(@weak shell => move || shell.show(Page::Overview)),
        ));
        shell.launcher.set_open_palette(Rc::new(
            glib::clone!(@weak shell => move || shell.show(Page::Palette)),
        ));
        shell
            .board
            .on_agents(glib::clone!(@weak shell => move || shell.show(Page::Agents)));
        shell.launcher.set_open_menu_page(Rc::new(
            glib::clone!(@weak shell => move |preferences| {
                shell.show(if preferences { Page::MenuSettings } else { Page::Menu });
            }),
        ));
        settings::windows::configure();
        shell.layout();
        shell.board.track_fullscreen(shell.taskbar().windows());
        shell.bind_overview();
        shell.bind_device_prompts();
        shell.attach();
        shell.setup_status();
        if let Ok(now) = glib::DateTime::now_local() {
            shell.calendar_tick(&now);
        }
        shell.mount_project();
        if let Some(notice) = notice {
            shell.message(&notice);
        }
        shell
    }

    fn attach(self: &Rc<Self>) {
        let bind = |surface: &gtk::Window| {
            surface.connect_key_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |_,event| {
                if shell.key(event) {glib::Propagation::Stop} else {glib::Propagation::Proceed}
            }));
        };
        bind(&self.window);
        if let Some(layers) = &self.layers {
            bind(&layers.panel);
            bind(&layers.controls);
        }
        // A monitor change can replace the Wayland surface under a live
        // window. Drop the old surface's inhibitor before GTK tears it down.
        // A new surface requires a fresh, explicit capture request.
        self.window
            .connect_unrealize(glib::clone!(@weak self as shell => move |_| {
                if shell.capture.take().is_some() {
                    shell.refresh_capture();
                }
            }));
        // Only final destruction ends profile services.
        self.window
            .connect_destroy(glib::clone!(@weak self as shell => move |_| {
                crate::portals::stop();
                shell.bridge.disable();
                shell.taskbar().flush();
                if let Some(layers) = &shell.layers { layers.shutdown(); }
                shell.board.flush();
            }));
        self.window.connect_delete_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |_,_| {
            if !shell.quitting.get() && (crate::session::standalone() || shell.terminal.has_running_sessions() || shell.agents.count(None)>0) {
                shell.show(Page::Quit);
                glib::Propagation::Stop
            } else {
                shell.board.flush();
                glib::Propagation::Proceed
            }
        }));
    }

    pub fn present(self: &Rc<Self>, action: &str) {
        self.window.present();
        match action {
            "terminal" => self.terminal(),
            "launcher" => self.show(Page::Quick),
            "palette" => self.show(Page::Palette),
            "overview" => self.show(Page::Overview),
            "taskbar" => self.show(Page::Taskbar),
            "settings" => self.show(Page::Settings),
            "workspaces" => self.show(Page::Workspaces),
            "agents" => self.show(Page::Agents),
            "local-mcp" => self.show(Page::LocalMcp),
            "guide" => self.show(Page::Guide(false)),
            "widgets" => self.show(Page::Widgets(None)),
            "assistant" => self.show(Page::Assistant),
            "fullscreen" => self.window.fullscreen(),
            _ => {}
        }
    }

    /// KDE may intercept Meta+A and F12 before they reach the GTK event
    /// queue. Keep both normal shortcuts and local alternatives available.
    fn key(self: &Rc<Self>, event: &gdk::EventKey) -> bool {
        // A compositor can deliver a final key to a layer while focus is
        // moving to the device dialog. Never edit the search field with it.
        if self.layers.as_ref().is_some_and(Layers::is_behind_clients) {
            return true;
        }
        let state = event.state();
        let k = event.keyval().to_lower();
        let ctrl = state.contains(Mod::CONTROL_MASK);
        let shift = state.contains(Mod::SHIFT_MASK);
        let alt = state.contains(Mod::MOD1_MASK);
        let meta = state.intersects(Mod::SUPER_MASK | Mod::MOD4_MASK | Mod::META_MASK);
        if meta && !ctrl && !alt && !shift && k == key::Tab {
            self.toggle(Page::Overview);
            return true;
        }
        if shift && !alt && (ctrl != meta) && k == key::p {
            self.toggle(Page::Palette);
            return true;
        }
        if alt
            && !ctrl
            && !shift
            && !meta
            && self
                .settings_search
                .upgrade()
                .is_some_and(|s| s.is_mapped())
            && self
                .settings_browser
                .borrow()
                .upgrade()
                .is_some_and(|browser| browser.key(k))
        {
            return true;
        }
        if ctrl && !alt && !shift && !meta && k == key::f {
            if let Some(entry) = [
                self.settings_search.upgrade(),
                self.shortcut_search.upgrade(),
                self.guide_search.upgrade(),
            ]
            .into_iter()
            .flatten()
            .find(|entry| entry.is_mapped())
            {
                entry.grab_focus();
                entry.select_region(0, -1);
                return true;
            }
        }
        if ctrl && alt && !shift && !meta {
            match k {
                key::Delete if crate::session::standalone() => self.toggle(Page::Quit),
                key::w => self.toggle(Page::Workspaces),
                key::e => self.files(),
                key::a => self.toggle(Page::Agents),
                key::m => self.toggle(Page::LocalMcp),
                key::n => self.toggle_status(),
                key::Left => self.cycle(false),
                key::Right => self.cycle(true),
                key::p => self.toggle(Page::Taskbar),
                key::s => self.toggle(Page::Settings),
                key::k => self.toggle_capture(),
                _ => return false,
            }
            return true;
        }
        if meta && !ctrl && !alt && !shift && k == key::e {
            self.files();
            return true;
        }
        if !ctrl && !alt && !shift && !meta && k == key::F1 {
            let current = self.popup.borrow().as_ref().map(|popup| popup.page);
            match current {
                Some(Page::Guide(true)) => self.show(Page::Agents),
                Some(Page::Guide(false)) => self.close(),
                _ => self.show(Page::Guide(current == Some(Page::Agents))),
            }
            return true;
        }
        let frame = self
            .popup
            .borrow()
            .as_ref()
            .and_then(|p| p.surface.action_group("aster-frame"));
        if let Some(group) = frame {
            let action = match (alt, meta, ctrl, shift, k) {
                (true, false, false, false, key::F4) => Some("close"),
                (true, false, false, false, key::F9) => Some("minimize"),
                (true, false, false, false, key::F10) => Some("maximize"),
                (false, true, false, false, key::Left) => Some("snap-left"),
                (false, true, false, false, key::Right) => Some("snap-right"),
                (false, true, false, false, key::Down) => Some("restore"),
                _ => None,
            };
            if let Some(action) = action {
                group.activate_action(action, None);
                return true;
            }
        }
        if alt && !ctrl && !meta && k == key::F4 {
            self.window.close();
            return true;
        }
        if !alt && !meta && !ctrl && !shift && k == key::F11 {
            self.fullscreen();
            return true;
        }
        if !alt && !shift && ((k == key::a && meta && !ctrl) || (k == key::space && ctrl && !meta))
        {
            self.toggle(Page::Quick);
            return true;
        }
        if !shift && !alt && !meta && ((k == key::F12 && !ctrl) || (k == key::grave && ctrl)) {
            self.terminal();
            return true;
        }
        if self.popup.borrow().is_some() && k == key::Escape {
            if self
                .popup
                .borrow()
                .as_ref()
                .is_some_and(|p| p.page == Page::Calendar)
                && self.calendar.back()
            {
                return true;
            }
            if let Some(picker) = self.controls().action_group("aster-picker") {
                picker.activate_action("cancel", None);
            } else if let Some(entry) = [
                self.shortcut_search.upgrade(),
                self.guide_search.upgrade(),
                self.settings_search.upgrade(),
            ]
            .into_iter()
            .flatten()
            .find(|entry| entry.is_mapped() && !entry.text().is_empty())
            {
                entry.set_text("");
                entry.grab_focus();
            } else {
                self.close();
            }
            return true;
        }
        // Let the terminal claim Ctrl+Shift+V and Ctrl+Shift+W for paste and
        // closing a tab before considering desktop-wide actions.
        if self.popup.borrow().is_none() && self.terminal.handle_key(event) {
            return true;
        }
        if ctrl && shift && !alt && !meta {
            match k {
                key::i => self.toggle(Page::Assistant),
                key::w => self.toggle(Page::Widgets(None)),
                key::v => self.toggle(Page::Clipboard),
                _ => return false,
            }
            return true;
        }
        false
    }

    pub(crate) fn calendar_tick(&self, now: &glib::DateTime) -> i64 {
        // The panel schedules its first tick during construction, before
        // notifications have a view. The first scan runs after setup_status.
        if self.panel.get().is_some() {
            self.calendar.tick(now, &self.notifications);
        }
        self.calendar.next_wake(now)
    }

    pub fn fullscreen(&self) {
        if self.nested {
            self.message(if crate::session::standalone() {
                "Use Aster Settings → Displays to adjust desktop size."
            } else {
                "Maximize the outer Aster window to enlarge this desktop."
            });
            return;
        }
        if self
            .window
            .window()
            .is_some_and(|w| w.state().contains(gdk::WindowState::FULLSCREEN))
        {
            self.window.unfullscreen();
        } else {
            self.window.fullscreen();
        }
    }

    /// COSMIC can have no keyboard target left after unlocking an empty
    /// workspace. Changing an already mapped idle layer to Exclusive may
    /// then produce no enter event. Remap it only for a deliberate open.
    /// Never unmap a visible terminal, steal focus on hover or interrupt
    /// a running terminal session as a side effect of changing menus.
    fn prepare_interactive(&self) {
        if let Some(layers) = &self.layers {
            if !self.terminal.widget().get_visible()
                && layers.controls.is_mapped()
                && !layers.controls.is_active()
            {
                layers.controls.hide();
            }
        }
    }

    pub fn terminal(self: &Rc<Self>) {
        self.close();
        self.prepare_interactive();
        self.terminal.toggle();
    }

    /// Lumen lives on its own toplevel and reads only the requested folder.
    /// No GTK browser, thumbnailer or directory monitor is created here.
    pub fn files(self: &Rc<Self>) {
        let project = self.project();
        if let Err(error) = project.check_folder() {
            self.message(&error);
            return;
        }
        let folder = project.root.unwrap_or_else(glib::home_dir);
        match crate::launch_view("--files", &folder) {
            Ok(_) => self.application_launched(),
            Err(error) => self.message(&format!("Could not open Lumen. {error}")),
        }
    }

    /// A successful spawn does not guarantee a window. The app might
    /// finish in the background or open its first window much later.
    /// Restore the focused app when there is one. On an empty desktop,
    /// keep an idle, on-demand surface for local shortcuts until a client
    /// takes focus. Never reserve Ctrl+Space globally.
    pub(crate) fn application_launched(self: &Rc<Self>) {
        if !self.nested {
            self.close();
        } else if self.taskbar().windows().has_focus_target() {
            self.yield_to_application();
        } else {
            self.dismiss_for_application();
        }
    }

    pub fn toggle(self: &Rc<Self>, page: Page) {
        if self
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|popup| popup.page == page)
        {
            self.close();
        } else {
            self.show(page);
        }
    }

    pub fn close(&self) {
        self.hide_hint();
        let popup = self.popup.take();
        if let Some(popup) = popup {
            self.stage.remove(&popup.layer);
            if matches!(popup.page, Page::Taskbar | Page::Settings) {
                self.taskbar().flush();
            }
            self.update_overlays();
            self.taskbar().refresh();
            if let Some(previous) = popup.previous.upgrade() {
                if previous.is_mapped() {
                    previous.grab_focus();
                    return;
                }
            }
            self.controls().set_focus(gtk::Widget::NONE);
        }
    }

    pub fn show(self: &Rc<Self>, page: Page) {
        self.show_at(page, None);
    }

    // A direct Settings link must choose its page before the window maps.
    // Mapping another page first would start its observers just to stop them.
    fn show_at(self: &Rc<Self>, page: Page, setting: settings::Destination) {
        // Both switchers can return to a tool or take the user directly
        // to a settings page. Preserve drafts as on an explicit minimize.
        let save_tool = matches!(page, Page::Overview | Page::Palette)
            && self
                .popup
                .borrow()
                .as_ref()
                .is_some_and(|popup| popup.page.frame().is_some());
        if save_tool {
            self.minimize();
        } else {
            self.close();
        }
        self.prepare_interactive();
        self.banner("", "", 0);
        if page.frame().is_some() && self.restore_tool(page, setting) {
            return;
        }
        // Once the user has opened the approval page its reminder should
        // no longer overlap the controls, even on a small desktop.
        if page == Page::LocalMcp {
            if let Some(toast) = self.toast.upgrade() {
                toast.hide();
            }
        }
        // Desktop commands run without a model. The assistant checks its
        // project's AI permissions before discovery and again before sending.
        let previous = glib::WeakRef::new();
        previous.set(self.controls().focused_widget().as_ref());
        self.controls().set_focus(gtk::Widget::NONE);
        let close: Rc<dyn Fn()> =
            Rc::new(glib::clone!(@weak self as shell => move ||shell.close()));
        let launched = || -> Rc<dyn Fn()> {
            Rc::new(glib::clone!(@weak self as shell => move || shell.application_launched()))
        };
        let content: gtk::Widget = match page {
            Page::Menu => self.launcher.menu(launched()),
            Page::MenuSettings => self.launcher.settings(close.clone()),
            Page::Settings => self.settings_panel(setting),
            Page::Taskbar => self.taskbar().preferences_window(close.clone()),
            Page::Quick => self.launcher.quick(launched()),
            Page::Palette => self.command_palette(),
            Page::Overview => self.overview_panel(),
            Page::Widgets(index) => self.board.panel(index, close.clone()),
            Page::Clipboard => self.tray.clipboard(close.clone()),
            Page::Status(inbox) => self.status(inbox),
            Page::Trash => self.tray.trash(close.clone()),
            Page::Calendar => self.calendar.panel(self.taskbar().hours24()),
            Page::Assistant => self.assistant.panel(),
            Page::Workspaces => self.workspace_panel(None),
            Page::WorkspaceSettings(id, back) => self.workspace_panel(Some((id, back))),
            Page::Agents => self.agents.panel(&self.project()),
            Page::LocalMcp => self.bridge.panel(),
            Page::Guide(from_agents) => {
                let search = gtk::SearchEntry::new();
                self.guide_search.set(Some(&search));
                search.connect_map(glib::clone!(@weak self as shell => move |search| shell.guide_search.set(Some(search))));
                crate::guidance::page(self, from_agents, &search)
            }
            Page::Keys => self.keyboard_menu(true),
            Page::Quit => self.quit_menu(),
        };
        let frame = page.frame();
        let wide = frame.is_some() || matches!(page, Page::Overview | Page::Palette);
        let layer = gtk::Overlay::new();
        let outside = gtk::EventBox::new();
        if wide || matches!(page, Page::Quick | Page::Quit) {
            outside.style_context().add_class("dim");
        }
        outside.connect_button_press_event(move |_, _| {
            close();
            glib::Propagation::Stop
        });
        layer.add(&outside);
        let surface = ui::vbox(0);
        surface.style_context().add_class("surface");
        if page == Page::Menu {
            // The taskbar may be taller than usual, or the user may have
            // enlarged text. Permit scrolling instead of losing the footer.
            let fit = crate::ui::scroller();
            fit.set_propagate_natural_height(true);
            fit.set_propagate_natural_width(true);
            fit.set_can_focus(false);
            fit.add(&content);
            surface.pack_start(&fit, true, true, 0);
        } else {
            surface.pack_start(&content, wide, true, 0);
        }
        let anchor_x = if wide {
            None
        } else {
            self.taskbar().anchor_x(page)
        };
        if matches!(page, Page::Palette | Page::Overview) {
            self.fit_center(
                &layer,
                if page == Page::Overview {
                    (870, 550)
                } else {
                    (628, 454)
                },
            );
        } else if frame.is_some() {
            // Frame geometry is attached after the surface below so the
            // resize edges are on top of the visible controls.
        } else if anchor_x.is_some() {
            self.anchor_popup(&layer, page);
        } else {
            surface.set_margin(12);
            self.place_popup(&surface, page);
        }
        layer.add_overlay(&surface);
        if let Some(layers) = &self.layers {
            layers.track_shadow(&layer, &surface);
        }
        if let Some(spec) = frame {
            self.frame_window(&layer, &surface, spec);
        }
        self.stage.add_overlay(&layer);
        self.popup.replace(Some(Popup {
            page,
            layer: layer.clone(),
            surface: surface.clone(),
            anchor_x: Cell::new(anchor_x),
            panel_inset: Cell::new((self.taskbar().top(), self.taskbar().height())),
            previous,
        }));
        self.taskbar().refresh();
        layer.show_all();
        self.update_overlays();
        // A mapped layer can have an entry focused already. Advancing the
        // tab chain here would silently move the caret to the close button.
        match page {
            Page::Overview => self.focus_overview(),
            Page::Calendar => self.calendar.focus_selected(),
            Page::Guide(_) => {
                if let Some(entry) = self.guide_search.upgrade().filter(|s| s.is_mapped()) {
                    entry.grab_focus();
                }
            }
            Page::Keys => {
                if let Some(input) = self.shortcut_search.upgrade() {
                    input.grab_focus();
                }
            }
            Page::Palette => {
                if let Some(input) = self.palette_search.upgrade() {
                    input.grab_focus();
                }
            }
            Page::Settings => {
                if let Some(input) = self.settings_search.upgrade() {
                    input.grab_focus();
                }
            }
            _ => {
                surface.child_focus(gtk::DirectionType::TabForward);
            }
        }
    }

    pub(crate) fn stage_agent_task(self: &Rc<Self>, text: &str) -> Result<(), String> {
        self.agents.stage_draft(&self.project(), text)?;
        self.show(Page::Agents);
        Ok(())
    }

    /// Print comes from Aster's own compositor binding. A desktop portal
    /// presents the actual picker and handles the result. No image or URI
    /// is sent to a shell command, a chat or an MCP method.
    pub(crate) fn capture_screen(self: &Rc<Self>) {
        if !crate::session::standalone() {
            self.message("Use your host desktop’s screenshot shortcut in a preview.");
            return;
        }
        self.close();
        let done = glib::clone!(@weak self as shell => move |result: Result<(),String>| {
            match result {
                Ok(()) => shell.message("Screenshot request completed."),
                Err(message) if !message.is_empty() => shell.message(&message),
                Err(_) => {}
            }
        });
        if let Err(message) = crate::portals::screenshot(done) {
            self.message(&message);
        }
    }

    pub fn message(&self, message: &str) {
        if let Some(old) = self.toast.upgrade() {
            if let Some(parent) = old
                .parent()
                .and_then(|p| p.downcast::<gtk::Container>().ok())
            {
                parent.remove(&old);
            }
        }
        let toast = ui::label(message, "toast");
        toast.set_halign(gtk::Align::Center);
        toast.set_valign(gtk::Align::End);
        toast.set_margin_bottom(16 + self.taskbar().height());
        toast.set_line_wrap(true);
        toast.set_max_width_chars(62);
        let stage = if self.nested && !self.controls().is_mapped() {
            &self.board.canvas
        } else {
            &self.stage
        };
        stage.add_overlay(&toast);
        stage.set_overlay_pass_through(&toast, true);
        // A late save notification may appear during an ongoing hover.
        if let Some(hint) = self.hints.bubble.upgrade() {
            self.stage.reorder_overlay(&hint, -1);
        }
        self.toast.set(Some(&toast));
        toast.show();
        glib::timeout_add_local_once(
            Duration::from_secs(4),
            glib::clone!(@weak toast,@weak stage =>move ||stage.remove(&toast)),
        );
    }

    fn toggle_capture(&self) {
        self.close();
        let message = if self.capture.take().is_some() {
            "System shortcuts released"
        } else if let Some(mut capture) = Capture::new(&self.window) {
            let active = capture.active();
            self.capture.replace(Some(capture));
            if active {
                "Aster has shortcuts while focused. Ctrl+Alt+K releases them."
            } else {
                "Shortcut capture requested. The compositor controls availability."
            }
        } else {
            "Shortcut capture unavailable. Use Ctrl+Space and Ctrl+`."
        };
        self.refresh_capture();
        self.message(message);
    }

    fn quit_menu(self: &Rc<Self>) -> gtk::Widget {
        if crate::session::standalone() {
            return self.session_menu();
        }
        let body = ui::vbox(14);
        body.add(&ui::label("Close Aster?", "title"));
        body.add(&ui::paragraph(
            "Closing ends terminal sessions and agent tasks in all workspaces.",
            "muted",
        ));
        let row = ui::hbox(8);
        let cancel = ui::button("Keep open", "secondary");
        cancel.connect_clicked(glib::clone!(@weak self as shell =>move |_|shell.close()));
        let quit = ui::button("Close Aster", "danger");
        quit.connect_clicked(glib::clone!(@weak self as shell =>move |button| {
            if !button.is_mapped() {return;}
            shell.quitting.set(true);
            shell.window.close();
        }));
        row.pack_end(&quit, false, false, 0);
        row.pack_end(&cancel, false, false, 0);
        body.add(&row);
        glib::idle_add_local_once(glib::clone!(@weak cancel =>move ||cancel.grab_focus()));
        body.upcast()
    }
}

#[cfg(test)]
mod tests;
