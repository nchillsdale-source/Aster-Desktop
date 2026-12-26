//! A Yakuake-style terminal drawer hosted by the desktop's GtkOverlay.
//!
//! The notebook is idle until the first invocation. Each tab then owns a
//! native VTE terminal with its own PTY. Hiding the drawer and switching
//! workspaces keep the same shells, jobs and terminal state alive.

mod appearance;
mod drag;
mod geometry;
mod settings;
mod troubleshoot;
mod vte;
mod workspaces;

use crate::{config, locale::tr, ui};
use appearance::Appearance;
use gdk::{keys::constants as key, ModifierType};
use geometry::Geometry;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use vte::Shell;
use workspaces::Parked;

const OPEN_MICROS: i64 = 135_000;
type Troubleshoot = Rc<dyn Fn(String)>;

#[derive(Clone)]
pub struct Terminal(Rc<Inner>);

struct Inner {
    notebook: gtk::Notebook,
    settings_button: gtk::Button,
    workspace: Cell<u64>,
    root: RefCell<Option<PathBuf>>,
    // Only this workspace's tabs are attached to the one visible notebook.
    tabs: RefCell<Vec<Tab>>,
    parked: RefCell<BTreeMap<u64, Parked>>,
    next_number: Cell<u64>,
    geometry: Cell<Geometry>,
    // The last free position is only a convenience for the toggle. The
    // actual attachment, size and position live in the saved geometry.
    last_floating: Cell<u8>,
    drag: Cell<Option<drag::Drag>>,
    troubleshoot: RefCell<Option<Troubleshoot>>,
    appearance: RefCell<Appearance>,
    // Both settings surfaces use this one checkpoint. Unmapping a cached
    // page after a popover edit must not restore an older set of values.
    saved: RefCell<(Geometry, Appearance)>,
    form: RefCell<Option<std::rc::Weak<settings::Form>>>,
    background: gtk::CssProvider,
    insets: Cell<(i32, i32)>,
    opening_since: Cell<Option<i64>>,
    previous_focus: glib::WeakRef<gtk::Widget>,
    popup: glib::WeakRef<gtk::Popover>,
    closing_page: glib::WeakRef<gtk::Widget>,
}

// GTK owns the tab order, including any drag-and-drop reordering by the user.
// Always identify a session by its page widget rather than its mutable index.
#[derive(Clone)]
struct Tab {
    page: gtk::Widget,
    label: gtk::Box,
    shell: Shell,
}

impl Terminal {
    pub fn new() -> Self {
        let notebook = gtk::Notebook::new();
        notebook.style_context().add_class("terminal-drawer");
        notebook.set_scrollable(true);
        notebook.set_can_focus(false); // After a tab click, type immediately in its shell.
        notebook.set_show_border(false);
        notebook.set_no_show_all(true); // Host window.show_all() must not spawn a shell.
        let geometry = config::load::<Geometry>("terminal").normalized();
        let appearance = config::load::<Appearance>("terminal-appearance").normalized();
        let background = gtk::CssProvider::new();
        appearance.paint_background(&background);
        notebook
            .style_context()
            .add_provider(&background, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        let inner = Rc::new(Inner {
            notebook,
            settings_button: ui::icon_button(
                "preferences-system-symbolic",
                tr("Terminal Settings  ·  Ctrl+Shift+,"),
            ),
            workspace: Cell::new(0),
            root: RefCell::new(None),
            tabs: RefCell::new(Vec::new()),
            parked: RefCell::new(BTreeMap::new()),
            next_number: Cell::new(1),
            insets: Cell::new((0, 0)),
            saved: RefCell::new((geometry, appearance.clone())),
            form: RefCell::default(),
            geometry: Cell::new(geometry),
            last_floating: Cell::new(50),
            drag: Cell::new(None),
            troubleshoot: RefCell::default(),
            appearance: RefCell::new(appearance),
            background,
            opening_since: Cell::new(None),
            previous_focus: glib::WeakRef::new(),
            popup: glib::WeakRef::new(),
            closing_page: glib::WeakRef::new(),
        });
        inner.set_geometry(geometry);
        inner.install_controls();
        inner.install_positioning();
        Self(inner)
    }

    pub fn widget(&self) -> gtk::Widget {
        self.0.notebook.clone().upcast()
    }

    /// Build the Aster Settings section independently of the drawer. An
    /// unopened terminal stays idle, with no VTE widget or shell process.
    pub fn preferences(&self) -> gtk::Widget {
        settings::controls(&self.0, None).upcast()
    }

    /// Only a pinned taskbar reserves space. A sliding one must let the
    /// drawer reach the screen edge so overlap detection remains meaningful.
    pub fn set_insets(&self, top: i32, bottom: i32) {
        if self.0.insets.replace((top, bottom)) != (top, bottom) {
            self.0.notebook.queue_resize();
        }
    }

    pub fn focused(&self) -> bool {
        self.0.owns_focus()
    }

    fn reveal(&self) {
        let inner = &self.0;
        if !self.is_visible() {
            inner.previous_focus.set(inner.focused_widget().as_ref());
            inner.notebook.show();
            inner.slide_in();
        }
    }

    pub fn show(&self) {
        let inner = &self.0;
        self.reveal();
        if inner.notebook.n_pages() == 0 {
            inner.new_tab();
        }
        inner.focus_current();
    }

    /// An approved request always adds exactly this many new tabs, even
    /// when revealing an empty drawer. Existing shells keep their own CWD,
    /// prompt and foreground jobs. No command or keystroke input is accepted.
    pub(crate) fn fresh_tabs(&self, count: u8, expected: &std::path::Path) -> Result<(), String> {
        if !(1..=6).contains(&count) {
            return Err("Choose between one and six new terminal tabs.".into());
        }
        if self.0.starting_directory().as_deref() != Some(expected) || !Self::can_start(expected) {
            return Err(
                "The terminal folder changed or is inaccessible. Check the workspace.".into(),
            );
        }
        self.reveal();
        for _ in 0..count {
            self.0.new_tab();
        }
        Ok(())
    }

    pub(crate) fn can_start(path: &std::path::Path) -> bool {
        vte::working_directory(path).is_some()
    }

    pub fn hide(&self) {
        self.0.hide();
    }

    pub fn toggle(&self) {
        if self.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    pub fn is_visible(&self) -> bool {
        self.0.notebook.is_visible()
    }

    /// Called from the host window before GTK dispatches the key to VTE.
    /// Escape, Ctrl+C, Ctrl+D and other normal input are deliberately left
    /// alone so interactive programs receive the same keys as in a terminal.
    pub fn handle_key(&self, event: &gdk::EventKey) -> bool {
        // GTK's default accelerator mask can omit physical Mod4. A Super
        // chord must never turn into a paste or close on this keymap.
        // Skip widget lookups entirely for ordinary terminal typing.
        let ctrl = ModifierType::CONTROL_MASK;
        let shifted = ctrl | ModifierType::SHIFT_MASK;
        let state = event.state();
        if !state.intersects(ctrl | ModifierType::MOD1_MASK) {
            return false;
        }
        let modifiers = state & (gtk::accelerator_get_default_mod_mask() | ModifierType::MOD4_MASK);
        if modifiers != ctrl && modifiers != shifted && modifiers != ModifierType::MOD1_MASK {
            return false;
        }
        let inner = &self.0;
        if !self.is_visible() || inner.popup.upgrade().is_some() {
            return false;
        }
        if !inner.owns_focus() {
            return false;
        }
        let keyval = event.keyval().to_lower();
        match (modifiers, keyval) {
            // On some keyboard layouts GDK reports the shifted symbol.
            // Leave Tab and Shift+Tab available to interactive programs.
            (m, key::comma | key::less) if m == shifted => inner.settings_button.clicked(),
            (m, key::t) if m == shifted => inner.new_tab(),
            (m, key::j) if m == shifted => inner.troubleshoot_current(),
            (m, key::d) if m == shifted => inner.toggle_attachment(),
            (m, key::w | key::c | key::v) if m == shifted => {
                let Some(tab) = inner.current_tab() else {
                    return false;
                };
                match keyval {
                    key::w => inner.request_close(&tab),
                    key::c => tab.shell.copy_selection(),
                    key::v => tab.shell.paste(),
                    _ => return false,
                }
            }
            (m, key::Page_Down | key::Tab) if m == ctrl => inner.step_tab(1),
            (m, key::Page_Up) if m == ctrl => inner.step_tab(-1),
            (m, key::Tab | key::ISO_Left_Tab) if m == shifted => inner.step_tab(-1),
            (ModifierType::MOD1_MASK, k) if (key::_1..=key::_9).contains(&k) => {
                let index = *k - *key::_1;
                if index >= inner.notebook.n_pages() {
                    return false;
                }
                inner.notebook.set_current_page(Some(index));
            }
            _ => return false,
        }
        true
    }
}

impl Inner {
    fn install_controls(self: &Rc<Self>) {
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        controls.style_context().add_class("terminal-controls");
        self.install_drag();
        let troubleshoot = ui::icon_button(
            "aster-troubleshoot",
            tr("Troubleshoot Terminal  ·  Ctrl+Shift+J"),
        );
        troubleshoot.set_widget_name("terminal-troubleshoot");
        for (button, action) in [
            (
                ui::icon_button("list-add-symbolic", tr("New Tab  ·  Ctrl+Shift+T")),
                (|inner, _| Self::new_tab(inner)) as fn(&Rc<Self>, &gtk::Button),
            ),
            (troubleshoot, |inner, _| inner.troubleshoot_current()),
            (self.settings_button.clone(), settings::edit),
            (
                ui::icon_button("window-minimize-symbolic", tr("Hide Terminal  ·  F12")),
                |inner, _| inner.hide(),
            ),
        ] {
            button.set_focus_on_click(false);
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |button| {
                if let Some(inner) = weak
                    .upgrade()
                    .filter(|i| button.is_mapped() && i.popup.upgrade().is_none())
                {
                    action(&inner, button);
                }
            });
            controls.add(&button);
        }
        controls.show_all();
        self.notebook
            .set_action_widget(&controls, gtk::PackType::End);

        let weak = Rc::downgrade(self);
        self.notebook.connect_page_notify(move |_| {
            if let Some(inner) = weak.upgrade() {
                // A shell can exit while typing in a dashboard widget. A
                // background tab change must leave that widget focused.
                if inner.owns_focus() || inner.focused_widget().is_none() {
                    inner.focus_current();
                }
            }
        });
    }

    fn install_positioning(self: &Rc<Self>) {
        // GtkOverlay asks for the child rectangle at every size allocation.
        // No monitor coordinates, native window moves or background timer.
        let weak = Rc::downgrade(self);
        self.notebook.connect_parent_set(move |notebook, _| {
            let Some(host) = notebook
                .parent()
                .and_then(|p| p.downcast::<gtk::Overlay>().ok())
            else {
                return;
            };
            let weak = weak.clone();
            host.connect_get_child_position(move |host, child| {
                let inner = weak.upgrade()?;
                if child != inner.notebook.upcast_ref::<gtk::Widget>() {
                    return None; // Keep all other shell overlays independent.
                }
                let (top, bottom) = inner.insets.get();
                // Native overlay surfaces start at 1×1 until the compositor
                // grants their first size. Leave room for both 1px borders
                // during that transient allocation to avoid negative space.
                let space = (host.allocated_height() - top - bottom).max(2);
                let rect = inner.drawer_rect(host.allocated_width().max(2), space);
                let rect =
                    gdk::Rectangle::new(rect.x(), rect.y() + top, rect.width(), rect.height());
                let Some(start) = inner.opening_since.get() else {
                    return Some(rect);
                };

                // Move the whole rectangle, keeping the PTY's row count
                // stable throughout the animation. A bottom-docked terminal
                // approaches from below, a free-floating one moves less.
                let progress =
                    ((glib::monotonic_time() - start) as f64 / OPEN_MICROS as f64).clamp(0.0, 1.0);
                let offset = if rect.y() == top && top == 0 {
                    -rect.height()
                } else if rect.y() + rect.height() == host.allocated_height() && bottom == 0 {
                    rect.height()
                } else {
                    // Never slide across a pinned panel.
                    -(rect.y() - top).min(24)
                };
                let y = rect.y() + (f64::from(offset) * (1.0 - progress).powi(3)) as i32;
                Some(gdk::Rectangle::new(
                    rect.x(),
                    y,
                    rect.width(),
                    rect.height(),
                ))
            });
        });
    }

    fn slide_in(self: &Rc<Self>) {
        if crate::accessibility::reduce_motion()
            || !crate::effects::current().enabled
            || !self
                .notebook
                .settings()
                .is_some_and(|s| s.is_gtk_enable_animations())
        {
            return;
        }
        if self
            .opening_since
            .replace(Some(glib::monotonic_time()))
            .is_some()
        {
            return; // Rapid F12 presses reuse the existing frame callback.
        }
        let weak = Rc::downgrade(self);
        self.notebook.add_tick_callback(move |widget, _| {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            widget.queue_resize();
            if widget.is_visible()
                && !crate::accessibility::reduce_motion()
                && inner
                    .opening_since
                    .get()
                    .is_some_and(|start| glib::monotonic_time() - start < OPEN_MICROS)
            {
                glib::ControlFlow::Continue
            } else {
                inner.opening_since.set(None);
                glib::ControlFlow::Break
            }
        });
    }

    fn focused_widget(&self) -> Option<gtk::Widget> {
        self.notebook
            .toplevel()?
            .downcast::<gtk::Window>()
            .ok()?
            .focused_widget()
    }

    fn owns_focus(&self) -> bool {
        self.focused_widget()
            .is_some_and(|focus| focus.is_ancestor(&self.notebook))
    }

    fn hide(&self) {
        if !self.notebook.get_visible() {
            return;
        }
        self.end_drag(None);
        if let Some(popup) = self.popup.upgrade() {
            popup.popdown();
        }
        let restore = self.owns_focus() || self.focused_widget().is_none();
        self.notebook.hide();
        if restore {
            if let Some(previous) = self.previous_focus.upgrade().filter(|w| w.is_mapped()) {
                previous.grab_focus();
            }
        }
    }

    fn current_tab(&self) -> Option<Tab> {
        let current = self
            .notebook
            .nth_page(Some(self.notebook.current_page()?))?;
        self.tab_for(&current)
    }

    fn tab_for(&self, page: &gtk::Widget) -> Option<Tab> {
        self.tabs
            .borrow()
            .iter()
            .find(|tab| tab.page == *page)
            .cloned()
    }

    fn focus_current(&self) {
        if self.notebook.is_visible() && self.popup.upgrade().is_none() {
            if let Some(tab) = self.current_tab() {
                tab.shell.widget().grab_focus();
            }
        }
    }

    fn step_tab(&self, delta: i32) {
        if let Some(current) = self.notebook.current_page() {
            let count = self.notebook.n_pages() as i32;
            let next = (current as i32 + delta).rem_euclid(count);
            self.notebook.set_current_page(Some(next as u32));
        }
    }

    fn new_tab(self: &Rc<Self>) {
        let workspace = self.workspace.get();
        let shell = Shell::new(&self.appearance.borrow().font());
        let screen = crate::ui::scroller();
        // A parked PTY may stream output while its page has no GDK window.
        // A normal scrollbar keeps tracking that adjustment without asking
        // GTK to animate a transient overlay on an unrealized widget.
        screen.style_context().add_class("terminal-screen");
        screen.add(shell.widget());
        screen.show_all();
        let page = screen.upcast::<gtk::Widget>();

        let number = self.next_number.get();
        self.next_number.set(number + 1);
        let tab = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        tab.add(&ui::icon("utilities-terminal-symbolic", 15));
        tab.add(&gtk::Label::new(Some(&format!("Shell {number}"))));
        let close = ui::icon_button("window-close-symbolic", tr("Close Tab  ·  Ctrl+Shift+W"));
        if let Some(accessible) = close.accessible() {
            // A tab can move while a screen reader's list of controls is
            // open. Use the stable shell label rather than its position.
            accessible.set_name(&format!("Close Shell {number}"));
        }
        close.set_focus_on_click(false);
        close.style_context().add_class("terminal-tab-close");
        tab.add(&close);
        tab.show_all();

        let session = Tab {
            page: page.clone(),
            label: tab,
            shell: shell.clone(),
        };
        self.attach_troubleshooting(&session);
        // A cached button (for example in accessibility tooling) must never
        // extend the PTY lifetime after its tab has closed.
        let weak = Rc::downgrade(self);
        let weak_page = page.downgrade();
        close.connect_clicked(move |button| {
            if !button.is_mapped() {
                return;
            }
            if let (Some(inner), Some(page)) = (weak.upgrade(), weak_page.upgrade()) {
                if let Some(tab) = inner.tab_for(&page) {
                    inner.request_close(&tab);
                }
            }
        });

        // Neither the callback nor this idle task may retain a closed tab.
        // Deferring removal also lets VTE finish its child-exit handler.
        let weak = Rc::downgrade(self);
        let weak_page = page.downgrade();
        shell
            .widget()
            .connect_local("child-exited", false, move |_| {
                let weak = weak.clone();
                let page = weak_page.clone();
                glib::idle_add_local_once(move || {
                    if let (Some(inner), Some(page)) = (weak.upgrade(), page.upgrade()) {
                        inner.remove_tab(workspace, &page);
                    }
                });
                None
            });

        // Page-added observers may already need to count this pending spawn.
        self.tabs.borrow_mut().push(session.clone());
        let index = self.attach(&session);
        self.notebook.set_current_page(Some(index));
        shell.spawn(self.starting_directory().as_deref());
        self.focus_current();
    }

    fn attach(&self, tab: &Tab) -> u32 {
        let index = self.notebook.append_page(&tab.page, Some(&tab.label));
        self.notebook.set_tab_reorderable(&tab.page, true);
        index
    }

    fn remove_tab(&self, workspace: u64, page: &gtk::Widget) {
        if workspace != self.workspace.get() {
            self.remove_parked(workspace, page);
            return;
        }
        // A child can finish while a confirmation is on screen. Its obsolete
        // button cannot affect a different tab, even if the index was reused.
        if let Some(index) = self.notebook.page_num(page) {
            // A confirmation is anchored to the workspace, so GTK will
            // leave it open if its shell exits while other tabs survive.
            // Release that modal grab without dismissing a different tab's
            // confirmation or the terminal settings panel.
            if self.closing_page.upgrade().as_ref() == Some(page) {
                if let Some(popup) = self.popup.upgrade() {
                    popup.popdown();
                }
            }
            self.tabs.borrow_mut().retain(|tab| tab.page != *page);
            self.notebook.remove_page(Some(index));
            if self.notebook.n_pages() == 0 {
                self.hide();
            } else if self.owns_focus() || self.focused_widget().is_none() {
                self.focus_current();
            }
        }
    }

    fn request_close(self: &Rc<Self>, tab: &Tab) {
        if self.popup.upgrade().is_some() {
            return;
        }
        if !tab.shell.confirm_close() {
            self.remove_tab(self.workspace.get(), &tab.page);
            return;
        }
        let popup = self.popover(&tab.label);
        self.closing_page.set(Some(&tab.page));
        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body.set_margin(14);
        body.add(&gtk::Label::new(Some(tr(
            "Close this tab and interrupt its running job?",
        ))));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let cancel = gtk::Button::with_label(tr("Keep Running"));
        let close = gtk::Button::with_label(tr("Close Tab"));
        close.style_context().add_class("destructive-action");
        buttons.add(&cancel);
        buttons.add(&close);
        body.add(&buttons);
        cancel.connect_clicked(glib::clone!(@weak popup => move |_| popup.popdown()));
        let weak = Rc::downgrade(self);
        let page = tab.page.downgrade();
        close.connect_clicked(glib::clone!(@weak popup => move |_| {
            if let (Some(inner), Some(page)) = (weak.upgrade(), page.upgrade()) {
                // A dismissal animation can outlive a workspace switch. A
                // stale button must be inert even if the tab has returned.
                if inner.popup.upgrade().as_ref() == Some(&popup) && inner.tab_for(&page).is_some() {
                    popup.popdown();
                    inner.remove_tab(inner.workspace.get(), &page);
                }
            }
        }));
        self.open_popup(&popup, &body);
    }

    /// Freeze the click position in the stable overlay, in logical pixels.
    /// Attaching the popover directly to the moving notebook would pull a
    /// slider away from the pointer as the user adjusts width or position.
    fn popover(&self, source: &impl IsA<gtk::Widget>) -> gtk::Popover {
        let host = self
            .notebook
            .parent()
            .unwrap_or_else(|| self.notebook.clone().upcast());
        let popup = gtk::Popover::new(Some(&host));
        popup.style_context().add_class("terminal-layout");
        popup.set_position(gtk::PositionType::Bottom);
        let source = source.as_ref();
        let (left, top) = source
            .translate_coordinates(&host, 0, 0)
            .unwrap_or_default();
        let width = source.allocated_width().max(1);
        let height = source.allocated_height().max(1);
        // Use the pointing device on this Wayland surface only. A keyboard
        // activation has no pointer position, so use the middle of the button.
        let click = gtk::current_event()
            .filter(|event| event.event_type() == gdk::EventType::ButtonRelease)
            .and_then(|event| event.device())
            .and_then(|device| {
                let surface = host.toplevel()?;
                let (_, x, y, _) = surface.window()?.device_position(&device);
                surface.translate_coordinates(&host, x, y)
            })
            .filter(|(x, y)| (left..left + width).contains(x) && (top..top + height).contains(y));
        let x = click.map_or(left + width / 2, |(x, _)| x);
        // A one-pixel-wide anchor keeps the tip under the click. Using the
        // button's full height lets GTK flip above it at the bottom edge.
        let x = x.clamp(0, (host.allocated_width() - 1).max(0));
        let y = top.clamp(0, (host.allocated_height() - 1).max(0));
        popup.set_pointing_to(&gdk::Rectangle::new(x, y, 1, height));
        popup
    }

    fn open_popup(self: &Rc<Self>, popup: &gtk::Popover, body: &gtk::Box) {
        self.popup.set(Some(popup));
        popup.add(body);
        let weak = Rc::downgrade(self);
        // Closed is emitted at the start of the dismissal animation. GDK may
        // still be routing pointer events to the widget at that point. Wait
        // for hide and then detach it on the next turn of the GTK main loop.
        popup.connect_hide(|popup| {
            glib::idle_add_local_once(glib::clone!(@weak popup => move || {
                popup.set_relative_to(None::<&gtk::Widget>);
            }));
        });
        popup.connect_closed(move |closed| {
            if let Some(inner) = weak.upgrade() {
                if inner.popup.upgrade().as_ref() == Some(closed) {
                    inner.popup.set(None);
                    inner.closing_page.set(None);
                    inner.focus_current();
                }
            }
        });
        body.show_all();
        popup.popup();
    }
}

#[cfg(test)]
mod tests;
