//! Window-level coordination. Feature modules build content while this
//! layer manages popup ownership, keyboard routing and focus restoration.
pub(crate) mod actions;
mod canvas;
mod desktop;
mod frame;
mod gaming;
mod handoff;
mod hints;
mod keyboard;
mod layout;
mod overview;
mod palette;
mod presentation;
mod projects;
mod reports;
mod session;
mod settings;
pub(crate) use settings::windows::{
    frame_probe, remember_app_windows, send_appearance, send_effects, valid_layout, FrameStats,
    Slot,
};
mod stack;
mod status;
mod time_machine;
mod transfers;
mod welcome;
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
pub enum GuideOrigin {
    Desktop,
    Assistant,
    Agents,
}

impl GuideOrigin {
    pub(crate) fn parent(self) -> Option<Page> {
        match self {
            Self::Desktop => None,
            Self::Assistant => Some(Page::Assistant),
            Self::Agents => Some(Page::Agents),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Menu,
    Desktop(i32, i32),
    MenuSettings,
    Settings,
    Taskbar,
    Quick,
    Palette,
    Overview,
    Canvas,
    Clipboard,
    Status(bool),
    Trash,
    Calendar,
    Widgets(Option<usize>),
    Assistant,
    Workspaces,
    WorkspaceSettings(u64, bool),
    Agents,
    ModelMonitor,
    Support(crate::support::Mode),
    Explanation,
    Handoff,
    Welcome,
    LocalMcp,
    Guide(GuideOrigin),
    Keys,
    Power,
    Quit,
}

struct Popup {
    page: Page,
    layer: gtk::Overlay,
    // Only Aster's own Wayland session can give tools real, independent
    // xdg-toplevels. A Plasma preview stays inside its single host window.
    host: Option<gtk::Window>,
    focus: glib::WeakRef<gtk::Widget>,
    surface: gtk::Box,
    anchor_x: Cell<Option<i32>>,
    panel_inset: Cell<(bool, i32)>,
    previous: glib::WeakRef<gtk::Widget>,
}

pub struct Shell {
    pub window: gtk::Window,
    pub nested: bool,
    owner: Weak<Shell>,
    stage: gtk::Overlay,
    layers: Option<Layers>,
    pub panel: OnceCell<Rc<Panel>>,
    board: Rc<Board>,
    terminal: Terminal,
    launcher: Launcher,
    assistant: Assistant,
    explanation: crate::assistant::explain::Slot,
    agents: Rc<crate::agents::Center>,
    bridge: Rc<crate::mcp::Bridge>,
    workspaces: RefCell<crate::workspaces::Registry>,
    // Invalidate a confirmation even if the user switches away and back.
    workspace_revision: Cell<u64>,
    pending_handoff: Cell<Option<u64>>,
    transitions: projects::Transitions,
    // Notes belong to the open session. A permission change invalidates
    // approvals but should never erase an unsaved Next Steps draft.
    workspace_session: Cell<u64>,
    handoff_heading: glib::WeakRef<gtk::Label>,
    pub tray: Tray,
    notifications: Rc<crate::tray::notifications::Notifications>,
    audio_profiles: Rc<crate::devices::AudioProfiles>,
    timeline: time_machine::Watch,
    presentation: presentation::State,
    gaming: gaming::State,
    calendar: Rc<crate::calendar::Calendar>,
    unread: Cell<usize>,
    banner: glib::WeakRef<gtk::Box>,
    banner_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    popup: RefCell<Option<Popup>>,
    flight: RefCell<Option<Rc<frame::animation::Flight>>>,
    // Mapped windows behind the current tool. Never use this as a list of
    // minimized windows. Their controls, drafts and focus are still live.
    background: RefCell<Vec<Popup>>,
    minimized: RefCell<Vec<Popup>>,
    capture: RefCell<Option<Capture>>,
    settings_search: glib::WeakRef<gtk::SearchEntry>,
    // Settings and the tray can each have a mapped shortcuts browser.
    shortcut_search: [glib::WeakRef<gtk::SearchEntry>; 2],
    shortcut_capture: [glib::WeakRef<gtk::Button>; 2],
    super_a: Cell<keyboard::SuperA>,
    file_search: std::sync::Arc<crate::file_search::Search>,
    guide_search: glib::WeakRef<gtk::SearchEntry>,
    guide_prompt: glib::WeakRef<gtk::Label>,
    palette_search: glib::WeakRef<gtk::Entry>,
    canvas: canvas::Canvas,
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
                panel: OnceCell::new(),
                owner: weak.clone(),
                stage: gtk::Overlay::new(),
                board,
                terminal: Terminal::new(),
                launcher: Launcher::new(),
                assistant: Assistant::new(weak.clone()),
                explanation: Default::default(),
                agents: crate::agents::Center::new(weak.clone()),
                bridge: crate::mcp::Bridge::new(weak.clone()),
                workspaces: RefCell::new(registry),
                workspace_revision: Cell::new(0),
                pending_handoff: Cell::new(None),
                transitions: projects::Transitions::default(),
                workspace_session: Cell::new(0),
                handoff_heading: glib::WeakRef::new(),
                tray: Tray::new(),
                notifications: crate::tray::notifications::Notifications::new(nested),
                audio_profiles: crate::devices::AudioProfiles::new(),
                timeline: Default::default(),
                presentation: Default::default(),
                gaming: gaming::State::default(),
                calendar: crate::calendar::Calendar::new(),
                unread: Cell::new(0),
                banner: glib::WeakRef::new(),
                banner_timeout: Rc::default(),
                popup: RefCell::new(None),
                flight: RefCell::default(),
                background: RefCell::default(),
                minimized: RefCell::default(),
                capture: RefCell::new(None),
                settings_search: glib::WeakRef::new(),
                shortcut_search: Default::default(),
                shortcut_capture: Default::default(),
                super_a: Cell::new(crate::config::load("super-a")),
                file_search: crate::file_search::Search::new(),
                guide_search: glib::WeakRef::new(),
                guide_prompt: glib::WeakRef::new(),
                palette_search: glib::WeakRef::new(),
                canvas: canvas::Canvas::default(),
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
        shell.launcher.set_open_help(Rc::new(
            glib::clone!(@weak shell => move |setup| shell.show(if setup {Page::Welcome} else {Page::Guide(GuideOrigin::Desktop)})),
        ));
        shell.launcher.set_open_palette(Rc::new(
            glib::clone!(@weak shell => move || shell.show(Page::Palette)),
        ));
        shell.launcher.set_open_power(Rc::new(
            glib::clone!(@weak shell => move || shell.show(Page::Power)),
        ));
        shell
            .board
            .on_agents(glib::clone!(@weak shell => move || shell.show(Page::Agents)));
        shell
            .board
            .on_wallpaper(glib::clone!(@weak shell => move |x, y| {
                shell.show(Page::Desktop(x, y));
            }));
        shell.terminal.on_troubleshoot(Rc::new(
            glib::clone!(@weak shell => move |text| shell.troubleshoot(&text)),
        ));
        shell.launcher.set_open_menu_page(Rc::new(
            glib::clone!(@weak shell => move |preferences| {
                if preferences {
                    shell.show(Page::MenuSettings);
                } else {
                    shell.finish_editor(Page::Menu);
                }
            }),
        ));
        settings::windows::configure();
        crate::effects::install();
        crate::appearance::sync_compositor();
        shell.layout();
        shell.board.track_fullscreen(shell.taskbar().windows());
        shell.bind_overview();
        shell.bind_canvas();
        shell.attach();
        shell.bind_timeline();
        shell.bind_presentation();
        shell.setup_status();
        shell.bind_gaming();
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
            surface.connect_key_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |host,event| {
                if shell.key(host, event) {glib::Propagation::Stop} else {glib::Propagation::Proceed}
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
                shell.end_transitions();
                shell.hide_performance_overlay();
                crate::portals::stop();
                shell.bridge.disable();
                shell.dismiss_all_tools();
                shell.taskbar().flush();
                if let Some(layers) = &shell.layers { layers.shutdown(); }
                shell.board.flush();
            }));
        self.window.connect_delete_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |_,_| {
            let login = crate::session::standalone();
            if !shell.quitting.get() && (login || shell.terminal.has_running_sessions() || shell.agents.count(None)>0) {
                shell.show(if login { Page::Power } else { Page::Quit });
                glib::Propagation::Stop
            } else {
                shell.board.flush();
                glib::Propagation::Proceed
            }
        }));
    }

    pub(crate) fn startup_page(self: &Rc<Self>, welcome: bool) {
        if self.presenting() {
            return;
        }
        if welcome {
            self.show(Page::Welcome);
        } else {
            self.show_handoff_if_enabled();
        }
    }

    pub fn present(self: &Rc<Self>, action: &str) {
        self.window.present();
        match action {
            "terminal" => self.terminal(),
            "launcher" => self.show(Page::Quick),
            "palette" => self.show(Page::Palette),
            "overview" => self.show(Page::Overview),
            "canvas" => self.show_canvas(),
            "transfers" => self.show_transfers(false),
            "downloads" => self.show_transfers(true),
            "transfer-settings" => self.show_setting("transfers"),
            "taskbar" => self.show(Page::Taskbar),
            "settings" => self.show(Page::Settings),
            "workspaces" => self.show(Page::Workspaces),
            "agents" => self.show(Page::Agents),
            "local-mcp" => self.show(Page::LocalMcp),
            "guide" => self.show(Page::Guide(GuideOrigin::Desktop)),
            "setup" => self.show(Page::Welcome),
            "handoff" => self.show(Page::Handoff),
            "model-monitor" => self.show(Page::ModelMonitor),
            "troubleshoot" => self.troubleshoot(""),
            "widgets" => self.show(Page::Widgets(None)),
            "assistant" => self.show(Page::Assistant),
            "fullscreen" => self.window.fullscreen(),
            _ => {}
        }
    }

    /// KDE may intercept Meta+A and F12 before they reach the GTK event
    /// queue. Keep both normal shortcuts and local alternatives available.
    fn key(self: &Rc<Self>, host: &gtk::Window, event: &gdk::EventKey) -> bool {
        if event.keyval() == key::Escape && self.dismiss_carousel() {
            return true;
        }
        let state = event.state();
        let k = event.keyval().to_lower();
        let ctrl = state.contains(Mod::CONTROL_MASK);
        let shift = state.contains(Mod::SHIFT_MASK);
        let alt = state.contains(Mod::MOD1_MASK);
        let meta = state.intersects(Mod::SUPER_MASK | Mod::MOD4_MASK | Mod::META_MASK);
        if !meta
            && !alt
            && !ctrl
            && (k == key::Menu || (shift && k == key::F10))
            && !self.has_popup()
            && !self.terminal.focused()
        {
            // This toplevel handler runs before GTK dispatches to focus.
            // Give a focused task, tray button or text editor first chance
            // to open its own menu. The desktop handles any remaining key.
            if event.window().is_some() && host.propagate_key_event(event) {
                return true;
            }
            let desktop = self.desktop_area();
            self.show(Page::Desktop(
                desktop.allocated_width() / 2,
                desktop.allocated_height() / 2,
            ));
            return true;
        }
        if self.active_page() == Some(Page::Canvas) && self.canvas_key(event) {
            return true;
        }
        if meta && shift && !ctrl && !alt && matches!(k, key::space | key::j) {
            if k == key::space {
                self.toggle(Page::Canvas);
            } else {
                self.show_transfers(false);
            }
            return true;
        }
        if meta && !ctrl && !alt && !shift && k == key::Tab {
            self.toggle(Page::Overview);
            return true;
        }
        if shift && !alt && (ctrl != meta) && k == key::p {
            self.toggle(Page::Palette);
            return true;
        }
        if meta && shift && !alt && !ctrl && k == key::t {
            self.show_setting("time-machine");
            return true;
        }
        if meta && shift && !alt && !ctrl && (k == key::g || k == key::o) {
            if k == key::g {
                self.toggle_gaming_mode();
            } else {
                self.toggle_performance_overlay();
            }
            return true;
        }
        if alt
            && !ctrl
            && !shift
            && !meta
            && self.active_page() == Some(Page::Settings)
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
                self.active_shortcut_search(),
                self.guide_search.upgrade(),
            ]
            .into_iter()
            .flatten()
            .find(|entry| self.in_front(entry))
            {
                entry.grab_focus();
                entry.select_region(0, -1);
                return true;
            }
        }
        if ctrl && alt && !shift && !meta {
            match k {
                key::Delete if crate::session::standalone() => self.toggle(Page::Power),
                key::w => self.toggle(Page::Workspaces),
                key::e => self.files(),
                key::a => self.toggle(Page::Agents),
                key::u => self.show_setting("audio-profiles"),
                key::d => self.show_setting("display-profiles"),
                key::h => self.toggle_presentation_mode(),
                key::b => self.report_bug(),
                key::j => self.troubleshoot(""),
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
                Some(Page::Guide(origin)) => self.leave_guide(origin),
                Some(Page::Agents) => self.show(Page::Guide(GuideOrigin::Agents)),
                Some(Page::Assistant) => self.show(Page::Guide(GuideOrigin::Assistant)),
                _ => self.show(Page::Guide(GuideOrigin::Desktop)),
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
            if let Some(action) = action.filter(|name| group.has_action(name)) {
                group.activate_action(action, None);
                return true;
            }
        }
        if alt && !shift && !ctrl && !meta && k == key::F4 {
            if self.menu_open() {
                self.close();
            } else {
                self.window.close();
            }
            return true;
        }
        if !alt && !meta && !ctrl && !shift && k == key::F11 {
            self.fullscreen();
            return true;
        }
        if !alt && !shift && !ctrl && meta && k == key::a {
            self.toggle_super_a();
            return true;
        }
        if !alt && !shift && !meta && ctrl && k == key::space {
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
            if self.active_page() == Some(Page::Welcome) {
                self.skip_welcome();
            } else if let Some(picker) = self.picker_actions() {
                picker.activate_action("cancel", None);
            } else if let Some(entry) = [
                self.active_shortcut_search(),
                self.guide_search.upgrade(),
                self.settings_search.upgrade(),
            ]
            .into_iter()
            .flatten()
            .find(|entry| self.in_front(entry) && !entry.text().is_empty())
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
            self.board.tick_clock();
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
        if self.block_project_access() {
            return;
        }
        self.end_cycle();
        self.park_active();
        if !self.terminal.is_visible() {
            self.stage.reorder_overlay(&self.terminal.widget(), -1);
        }
        self.prepare_interactive();
        self.terminal.toggle();
        if !self.terminal.is_visible() {
            self.uncover_preview();
        }
    }

    /// Lumen lives on its own toplevel and reads only the requested folder.
    /// No GTK browser, thumbnailer or directory monitor is created here.
    pub fn files(self: &Rc<Self>) {
        if self.block_project_access() {
            return;
        }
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
            // Plasma owns the app's window, which can appear much later
            // or never appear. Close only the launcher. Returning to the
            // preview must restore the editor and its keyboard focus.
            if self.menu_open() {
                self.close();
            }
        } else if self.taskbar().windows().has_focus_target() {
            self.yield_to_application();
        } else {
            // A launcher may start a background service or fail before a
            // toplevel appears. Leave the empty overlay on demand so that
            // local shortcuts still work until a client claims the seat.
            if self.menu_open() {
                self.park_active();
            }
            if self.terminal.is_visible() {
                self.terminal.hide();
            }
        }
    }

    pub fn toggle(self: &Rc<Self>, page: Page) {
        if self.popup.borrow().as_ref().is_some_and(|popup| {
            popup.page == page && popup.host.as_ref().is_none_or(|win| win.is_active())
        }) {
            self.close();
        } else {
            self.show(page);
        }
    }

    pub(crate) fn show_canvas(self: &Rc<Self>) {
        self.show(Page::Canvas);
    }

    pub(crate) fn show_transfers(self: &Rc<Self>, browser: bool) {
        if self.block_project_access() {
            return;
        }
        let tool = if browser { "downloads" } else { "transfers" };
        match crate::launch_view("--lumen-tool", std::path::Path::new(tool)) {
            Ok(_) => self.application_launched(),
            Err(_) => self.message(crate::locale::tr("Could not open Transfer Manager.")),
        }
    }

    pub fn show(self: &Rc<Self>, page: Page) {
        self.show_at(page, None);
    }

    // A direct Settings link must choose its page before the window maps.
    // Mapping another page first would start its observers just to stop them.
    fn show_at(self: &Rc<Self>, page: Page, setting: settings::Destination) {
        if self.block_private_tool(page) {
            return;
        }
        self.end_cycle();
        self.park_active();
        if self.nested && page.frame().is_some() {
            self.release_for_tool();
        } else {
            self.prepare_interactive();
        }
        self.banner("", "", 0);
        // Existing, minimized and newly created review windows all
        // replace the approval reminder on entry.
        if page == Page::LocalMcp {
            if let Some(toast) = self.toast.upgrade() {
                toast.hide();
            }
        }
        if page.frame().is_some()
            && (self.raise_existing(page, setting) || self.restore_tool(page, setting))
        {
            return;
        }
        // Desktop commands run without a model. The assistant checks its
        // project's AI permissions before discovery and again before sending.
        let previous = glib::WeakRef::new();
        previous.set(self.controls().focused_widget().as_ref());
        self.controls().set_focus(gtk::Widget::NONE);
        let close: Rc<dyn Fn()> =
            Rc::new(glib::clone!(@weak self as shell => move ||shell.close_page(page)));
        let launched = || -> Rc<dyn Fn()> {
            Rc::new(glib::clone!(@weak self as shell => move || shell.application_launched()))
        };
        let content: gtk::Widget = match page {
            Page::Menu => self.launcher.menu(launched()),
            Page::Desktop(..) => self.desktop_menu(),
            Page::MenuSettings => self.launcher.settings(close.clone()),
            Page::Settings => self.settings_panel(setting),
            Page::Taskbar => self.taskbar().preferences_window(close.clone()),
            Page::Quick => self.launcher.quick(launched()),
            Page::Palette => self.command_palette(),
            Page::Canvas => self.canvas_panel(),
            Page::Overview => self.overview_panel(),
            Page::Widgets(index) => self.board.panel(index, close.clone()),
            Page::Clipboard => self.tray.clipboard(close.clone()),
            Page::Status(inbox) => self.status(inbox),
            Page::Trash => self.tray.trash(close.clone()),
            Page::Calendar => self.calendar.panel(self.taskbar().hours24()),
            Page::Assistant => self.assistant.panel(),
            Page::Support(mode) => self.support_panel(mode),
            Page::Explanation => self.explanation.panel(self),
            Page::Workspaces => self.workspace_panel(None),
            Page::WorkspaceSettings(id, back) => self.workspace_panel(Some((id, back))),
            Page::Agents => self.agents.panel(&self.project()),
            Page::ModelMonitor => crate::assistant::monitor::panel(self),
            Page::Handoff => self.handoff_panel(),
            Page::Welcome => self.welcome_panel(),
            Page::LocalMcp => self.bridge.panel(),
            Page::Guide(origin) => {
                let search = gtk::SearchEntry::new();
                self.guide_search.set(Some(&search));
                search.connect_map(glib::clone!(@weak self as shell => move |search| shell.guide_search.set(Some(search))));
                crate::guidance::page(self, origin, &search)
            }
            Page::Keys => self.keyboard_menu(true),
            Page::Power => self.session_menu(),
            Page::Quit => self.quit_menu(),
        };
        let frame = page.frame();
        let wide = frame.is_some() || matches!(page, Page::Overview | Page::Canvas | Page::Palette);
        let layer = gtk::Overlay::new();
        layer.set_widget_name("aster-tool-layer");
        // Only menus and switchers capture the whole workspace. Frame
        // backgrounds have no GDK window, so uncovered areas pass clicks to
        // the tool or desktop underneath.
        if frame.is_none() {
            let outside = gtk::EventBox::new();
            if wide || matches!(page, Page::Quick | Page::Power | Page::Quit) {
                outside.style_context().add_class("dim");
            }
            outside.connect_button_press_event(move |_, _| {
                close();
                glib::Propagation::Stop
            });
            layer.add(&outside);
        }
        let surface = ui::vbox(0);
        surface.style_context().add_class("surface");
        crate::appearance::blur::watch(&surface, Some(layer.upcast_ref()));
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
        if let Page::Desktop(x, y) = page {
            surface.style_context().add_class("desktop-menu");
            self.anchor_desktop_menu(&layer, x, y);
        } else if matches!(page, Page::Palette | Page::Overview | Page::Canvas) {
            self.fit_center(
                &layer,
                if page == Page::Canvas {
                    (1152, 732)
                } else if page == Page::Overview {
                    (870, 550)
                } else {
                    (670, 536)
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
        let host = match frame {
            Some(spec) if self.nested => {
                layer.add(&surface);
                Some(self.native_tool(&layer, &surface, spec))
            }
            spec => {
                if let Some(spec) = spec {
                    layer.add(&ui::vbox(0));
                    layer.add_overlay(&surface);
                    self.frame_window(&layer, &surface, spec);
                    self.track_tool_clicks(&layer);
                } else {
                    layer.add_overlay(&surface);
                    if let Some(layers) = &self.layers {
                        layers.track_shadow(&layer, &surface);
                    }
                }
                self.stage.add_overlay(&layer);

                None
            }
        };
        self.popup.replace(Some(Popup {
            page,
            layer: layer.clone(),
            host: host.clone(),
            focus: glib::WeakRef::new(),
            surface: surface.clone(),
            anchor_x: Cell::new(anchor_x),
            panel_inset: Cell::new((self.taskbar().top(), self.taskbar().height())),
            previous,
        }));
        self.taskbar().refresh();
        layer.show_all();
        if let Some(host) = &host {
            host.show();
            host.present();
        }
        self.update_overlays();
        // A mapped layer can have an entry focused already. Advancing the
        // tab chain here would silently move the caret to the close button.
        match page {
            Page::Status(true) => self.notifications.focus_close(),
            // Report forms focus the description on map. Advancing the tab
            // chain would move the caret to the next evidence checkbox.
            Page::Support(_) => {}
            Page::Explanation => self.explanation.focus(),
            Page::Canvas => self.focus_canvas(),
            Page::Overview => self.focus_overview(),
            Page::Calendar => self.calendar.focus_selected(),
            Page::Guide(_) => {
                if let Some(entry) = self.guide_search.upgrade().filter(|s| s.is_mapped()) {
                    entry.grab_focus();
                }
            }
            Page::Keys => {
                if let Some(input) = self.active_shortcut_search() {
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

    pub(crate) fn troubleshoot(self: &Rc<Self>, text: &str) {
        if self.block_project_access() {
            return;
        }
        match self.agents.troubleshoot(&self.project(), text) {
            Ok(()) => self.show(Page::Agents),
            Err(error) => self.message(&error),
        }
    }

    pub(crate) fn stage_agent_task(self: &Rc<Self>, text: &str) -> Result<(), String> {
        if self.presenting() {
            return Err(
                crate::locale::tr("End Presentation Mode before preparing an agent task.").into(),
            );
        }
        self.agents.stage_draft(&self.project(), text)?;
        self.show(Page::Agents);
        Ok(())
    }

    /// The compositor's Print binding opens capture controls or stops an
    /// active recording. Images stay inside the local review window.
    pub(crate) fn capture_screen(self: &Rc<Self>) {
        self.open_capture(crate::portals::Mode::Photo);
    }

    fn open_capture(self: &Rc<Self>, mode: crate::portals::Mode) {
        if !crate::session::standalone() {
            self.message("Use your host desktop’s screenshot shortcut in a preview.");
            return;
        }
        self.close();
        let done = glib::clone!(@weak self as shell => move |message: String| {
            if !message.is_empty() { shell.message(&message); }
        });
        if let Err(message) = crate::portals::open_capture(mode, done) {
            self.message(crate::locale::tr(message));
        }
    }

    pub fn message(&self, message: &str) {
        if !self.presenting() {
            self.feedback(message);
        }
    }

    fn feedback(&self, message: &str) {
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
        self.raise_hint();
        self.toast.set(Some(&toast));
        toast.show();
        glib::timeout_add_local_once(
            Duration::from_secs(4),
            glib::clone!(@weak toast,@weak stage =>move ||stage.remove(&toast)),
        );
    }

    fn toggle_capture(&self) {
        if self.active_page() == Some(Page::Keys) {
            self.close();
        }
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
        let cancel = ui::button("Keep Open", "secondary");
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
