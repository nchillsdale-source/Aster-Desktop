//! Window-level coordination. Feature modules build content while this
//! layer manages popup ownership, keyboard routing and focus restoration.
mod hints;
mod layout;
mod projects;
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
    Taskbar,
    Quick,
    Clipboard,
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
    previous: glib::WeakRef<gtk::Widget>,
}

pub struct Shell {
    pub window: gtk::Window,
    pub nested: bool,
    stage: gtk::Overlay,
    layers: Option<Layers>,
    pub panel: OnceCell<Rc<Panel>>,
    board: Rc<Board>,
    terminal: Terminal,
    launcher: Launcher,
    assistant: Assistant,
    agents: Rc<crate::agents::Center>,
    bridge: Rc<crate::mcp::Bridge>,
    workspaces: RefCell<crate::workspaces::Registry>,
    pub tray: Tray,
    popup: RefCell<Option<Popup>>,
    capture: RefCell<Option<Capture>>,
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
                        "Unable to configure COSMIC layers ({err}). Using a maximized window."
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
                stage: gtk::Overlay::new(),
                board,
                terminal: Terminal::new(),
                launcher: Launcher::new(),
                assistant: Assistant::new(weak.clone()),
                agents: crate::agents::Center::new(weak.clone()),
                bridge: crate::mcp::Bridge::new(weak.clone()),
                workspaces: RefCell::new(registry),
                tray: Tray::new(),
                popup: RefCell::new(None),
                capture: RefCell::new(None),
                capture_button: glib::WeakRef::new(),
                toast: glib::WeakRef::new(),
                hints: hints::Hints::default(),
                quitting: Cell::new(false),
            }
        });
        shell.layout();
        shell.attach();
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
        self.window
            .connect_unrealize(glib::clone!(@weak self as shell => move |_| {
                shell.capture.take();
                shell.bridge.disable();
                shell.taskbar().flush();
                if let Some(layers) = &shell.layers { layers.shutdown(); }
                shell.board.flush();
            }));
        self.window.connect_delete_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |_,_| {
            if !shell.quitting.get() && (shell.terminal.has_running_sessions() || shell.agents.count(None)>0) {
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
            "taskbar" => self.show(Page::Taskbar),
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
        let state = event.state();
        let k = event.keyval().to_lower();
        let ctrl = state.contains(Mod::CONTROL_MASK);
        let shift = state.contains(Mod::SHIFT_MASK);
        let alt = state.contains(Mod::MOD1_MASK);
        let meta = state.intersects(Mod::SUPER_MASK | Mod::MOD4_MASK | Mod::META_MASK);
        if ctrl && alt && !shift && !meta {
            match k {
                key::w => self.toggle(Page::Workspaces),
                key::a => self.toggle(Page::Agents),
                key::m => self.toggle(Page::LocalMcp),
                key::Left => self.cycle(false),
                key::Right => self.cycle(true),
                key::p => self.toggle(Page::Taskbar),
                key::k => self.toggle_capture(),
                _ => return false,
            }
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
            if let Some(picker) = self.controls().action_group("aster-picker") {
                picker.activate_action("cancel", None);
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

    pub fn fullscreen(&self) {
        if self.nested {
            self.message("Maximize the outer COSMIC window to enlarge this desktop.");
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

    pub fn terminal(self: &Rc<Self>) {
        self.close();
        self.terminal.toggle();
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
            if popup.page == Page::Taskbar {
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
        self.close();
        // Once the user has opened the approval page its reminder should
        // no longer overlap the controls, even on a small desktop.
        if page == Page::LocalMcp {
            if let Some(toast) = self.toast.upgrade() {
                toast.hide();
            }
        }
        if page == Page::Assistant && !self.project().access.local_ai {
            self.show(Page::WorkspaceSettings(self.project().id, false));
            self.message("Local AI is off for this workspace.");
            return;
        }
        let previous = glib::WeakRef::new();
        previous.set(self.controls().focused_widget().as_ref());
        self.controls().set_focus(gtk::Widget::NONE);
        let close: Rc<dyn Fn()> =
            Rc::new(glib::clone!(@weak self as shell => move ||shell.close()));
        let content: gtk::Widget = match page {
            Page::Menu => self.launcher.menu(close.clone()),
            Page::MenuSettings => self.launcher.settings(close.clone()),
            Page::Taskbar => self.taskbar().preferences(close.clone()),
            Page::Quick => self.launcher.quick(close.clone()),
            Page::Widgets(index) => self.board.panel(index, close.clone()),
            Page::Clipboard => self.tray.clipboard(close.clone()),
            Page::Trash => self.tray.trash(close.clone()),
            Page::Calendar => gtk::Calendar::new().upcast(),
            Page::Assistant => self.assistant.panel(close.clone()),
            Page::Workspaces => self.workspace_panel(None),
            Page::WorkspaceSettings(id, back) => self.workspace_panel(Some((id, back))),
            Page::Agents => self.agents.panel(&self.project()),
            Page::LocalMcp => self.bridge.panel(),
            Page::Guide(from_agents) => crate::guidance::page(self, from_agents),
            Page::Keys => self.keyboard_menu(),
            Page::Quit => self.quit_menu(),
        };
        let wide = matches!(
            page,
            Page::Workspaces
                | Page::WorkspaceSettings(..)
                | Page::Agents
                | Page::LocalMcp
                | Page::Guide(_)
        );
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
        if matches!(
            page,
            Page::Taskbar | Page::Menu | Page::MenuSettings | Page::Keys | Page::Widgets(_)
        ) {
            // The taskbar may be taller than usual, or the user may have
            // enlarged text. Permit scrolling instead of losing the footer.
            let fit = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
            fit.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            fit.set_shadow_type(gtk::ShadowType::None);
            fit.set_propagate_natural_height(true);
            fit.set_propagate_natural_width(true);
            fit.set_can_focus(false);
            fit.add(&content);
            surface.pack_start(&fit, true, true, 0);
        } else {
            surface.pack_start(&content, wide || page == Page::Assistant, true, 0);
        }
        let anchor_x = self.taskbar().anchor_x(page);
        if wide {
            self.fit_workspace(&layer, page);
        } else if anchor_x.is_some() {
            self.anchor_popup(&layer, page);
        } else if page != Page::Assistant {
            surface.set_margin(12);
            self.place_popup(&surface, page);
        }
        layer.add_overlay(&surface);
        if let Some(layers) = &self.layers {
            layers.track_shadow(&layer, &surface);
        }
        if page == Page::Assistant {
            self.assistant.frame(&layer, &surface, self.taskbar());
        }
        self.stage.add_overlay(&layer);
        self.popup.replace(Some(Popup {
            page,
            layer: layer.clone(),
            surface: surface.clone(),
            anchor_x: Cell::new(anchor_x),
            previous,
        }));
        self.taskbar().refresh();
        layer.show_all();
        self.update_overlays();
        surface.child_focus(gtk::DirectionType::TabForward);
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

    fn keyboard_menu(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(10);
        root.set_width_request(375);
        root.add(&ui::label("Keyboard shortcuts", "title"));
        for (name, binding) in [
            ("Quick launcher", "Super+A  /  Ctrl+Space"),
            ("Terminal", "F12  /  Ctrl+`"),
            ("Widgets", "Ctrl+Shift+W"),
            ("Project workspaces", "Ctrl+Alt+W"),
            ("Switch workspace", "Ctrl+Alt+← / →"),
            ("Agent Center", "Ctrl+Alt+A"),
            ("Local MCP", "Ctrl+Alt+M"),
            ("Aster guide", "F1"),
            ("Assistant", "Ctrl+Shift+I"),
            ("Clipboard", "Ctrl+Shift+V"),
            ("Taskbar & Dock", "Ctrl+Alt+P"),
            ("Fullscreen", "F11"),
            ("Capture or release keys", "Ctrl+Alt+K"),
        ] {
            let row = ui::hbox(16);
            row.pack_start(&ui::label(name, "tool-text"), true, true, 0);
            row.add(&ui::label(binding, "keycap"));
            root.add(&row);
        }
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let detail=ui::label("Plasma may reserve Super+A and F12. Capture asks Wayland to send system shortcuts to Aster while this window has focus. Ctrl+Alt+K releases them.","caption");
        detail.set_line_wrap(true);
        detail.set_max_width_chars(50);
        root.add(&detail);
        let enabled = self.capture.borrow().is_some();
        let action = ui::button(
            if enabled {
                "Release shortcuts"
            } else {
                "Capture shortcuts"
            },
            "primary",
        );
        action.connect_clicked(glib::clone!(@weak self as shell =>move |_| shell.toggle_capture()));
        root.add(&action);
        root.upcast()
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
        if let Some(button) = self.capture_button.upgrade() {
            if self.capture.borrow().is_some() {
                button.style_context().add_class("capturing");
            } else {
                button.style_context().remove_class("capturing");
            }
        }
        self.message(message);
    }

    fn quit_menu(self: &Rc<Self>) -> gtk::Widget {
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
        quit.connect_clicked(glib::clone!(@weak self as shell =>move |_| {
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
