//! A tool keeps its widgets for its whole lifetime. Opening another tool,
//! a menu or a client changes focus and stacking only. The compositor owns
//! the order of native windows. The preview mirrors that order inside its
//! GtkOverlay, which has no window manager of its own.
use super::*;

// GtkEntry::grab_focus selects the entire entry. Switching windows
// must preserve a user's caret or selection, including a partial query.
pub(super) fn focus_control(widget: &gtk::Widget) {
    if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
        entry.grab_focus_without_selecting();
    } else {
        widget.grab_focus();
    }
}

impl Popup {
    pub(super) fn remember_focus(&self, window: &gtk::Window) {
        if let Some(focused) = window
            .focused_widget()
            .filter(|w| w.is_ancestor(&self.layer))
        {
            self.focus.set(Some(&focused));
        }
    }

    fn retire(self, shell: &Shell) {
        if matches!(self.page, Page::Settings | Page::Taskbar) {
            shell.taskbar().flush();
        }
        if let Some(host) = self.host {
            // Hide first so our delete handler recognizes an intentional
            // teardown. Never close the *next* tool from a late WM event.
            host.hide();
            host.close();
        } else if self.layer.parent().is_some() {
            shell.stage.remove(&self.layer);
        }
    }
}

impl Shell {
    /// Closing or minimizing uncovers the next tool in the preview. Move
    /// focus with it. Never hold a RefCell borrow across GTK focus signals.
    pub(super) fn uncover_preview(&self) -> bool {
        if self.nested || self.terminal.focused() || self.active_page().is_some() {
            return false;
        }
        let Some(tool) = self.background.borrow_mut().pop() else {
            return false;
        };
        let focus = tool.focus.upgrade();
        let surface = tool.surface.clone();
        self.popup.replace(Some(tool));
        if let Some(item) = focus.filter(|w| w.is_mapped() && w.is_sensitive()) {
            focus_control(&item);
        } else {
            surface.child_focus(gtk::DirectionType::TabForward);
        }
        true
    }

    pub(super) fn active_page(&self) -> Option<Page> {
        self.popup.borrow().as_ref().map(|p| p.page)
    }

    pub(super) fn picker_actions(&self) -> Option<gio::ActionGroup> {
        self.popup
            .borrow()
            .as_ref()
            .and_then(|p| ui::picker::actions(&p.layer))
    }

    #[cfg(test)]
    pub(super) fn focus_host(&self) -> gtk::Window {
        self.popup
            .borrow()
            .as_ref()
            .and_then(|p| p.host.clone())
            .unwrap_or_else(|| self.controls().clone())
    }

    pub(crate) fn in_front(&self, item: &impl IsA<gtk::Widget>) -> bool {
        item.is_mapped()
            && self
                .popup
                .borrow()
                .as_ref()
                .is_some_and(|p| item.is_ancestor(&p.layer))
    }

    /// Keep the bar visible as a live preview only while its editor
    /// is in front. Covering it with an app restores normal auto-hide.
    pub(crate) fn editing_taskbar(&self) -> bool {
        self.active_page() == Some(Page::Taskbar) && self.has_popup()
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.active_page()
            .is_some_and(|page| page.frame().is_none())
    }

    /// An explicit close is never implied by moving to another application.
    /// In particular, showing a menu must not invalidate somebody's editor.
    pub(super) fn park_active(&self) {
        self.cancel_flight();
        self.hide_hint();
        let Some(popup) = self.popup.take() else {
            return;
        };
        if popup.page.frame().is_some() {
            popup.remember_focus(popup.host.as_ref().unwrap_or_else(|| self.controls()));
            self.background.borrow_mut().push(popup);
        } else {
            popup.retire(self);
        }
        self.update_overlays();
        self.taskbar().refresh();
    }

    fn take_background(&self, filter: impl Fn(&Popup) -> bool) -> Option<Popup> {
        let mut tools = self.background.borrow_mut();
        let index = tools.iter().rposition(filter)?;
        Some(tools.remove(index))
    }

    pub(super) fn close_native(&self, layer: &gtk::Overlay) {
        // GTK's delete-event will destroy the toplevel as soon as this
        // returns. Detach its bookkeeping exactly once, even if another
        // app received focus while the close request was in flight.
        let active = self
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|p| p.layer == *layer);
        let removed = if active {
            self.popup.take()
        } else {
            self.take_background(|p| p.layer == *layer)
        };
        if removed.as_ref().is_some_and(|p| p.page == Page::Welcome)
            && crate::config::save("welcome", &true).is_err()
        {
            self.message(crate::locale::tr(
                "Aster could not remember that you skipped setup.",
            ));
        }
        if removed.is_some_and(|p| matches!(p.page, Page::Settings | Page::Taskbar)) {
            self.taskbar().flush();
        }
        self.taskbar().refresh();
    }

    /// Only return to the existing caller. A guide opened from Start or
    /// the desktop must never create an Assistant session as a side effect.
    pub(crate) fn leave_guide(self: &Rc<Self>, origin: GuideOrigin) {
        if self.active_page() != Some(Page::Guide(origin)) {
            return;
        }
        let back = origin
            .parent()
            .filter(|parent| self.background.borrow().iter().any(|p| p.page == *parent));
        self.close();
        if let Some(page) = back.filter(|_| self.nested) {
            self.show(page);
        }
    }

    /// Back, Cancel and Save finish the current editor. Ordinary
    /// application launches use show() directly and preserve all tools.
    pub(crate) fn finish_editor(self: &Rc<Self>, destination: Page) {
        self.close();
        self.show(destination);
    }

    pub(super) fn close_page(&self, page: Page) {
        if self.active_page() == Some(page) {
            self.close();
        } else if let Some(tool) = self.take_background(|p| p.page == page) {
            tool.retire(self);
        }
    }

    pub fn close(&self) {
        self.cancel_flight();
        self.hide_hint();
        let Some(popup) = self.popup.take() else {
            return;
        };
        // Toggling a launcher off or pressing Escape must release its layer
        // to the app underneath. Keep the drawer and empty desktop usable.
        let return_to_app = self.nested
            && matches!(popup.page, Page::Palette | Page::Quick)
            && !self.terminal.widget().get_visible()
            && self.taskbar().windows().has_focus_target();
        let previous = popup.previous.upgrade();
        popup.retire(self);
        self.update_overlays();
        self.taskbar().refresh();
        if return_to_app {
            self.release_for_tool();
            return;
        }
        // With native windows, Wayland will notify us which window actually
        // received focus (it could belong to another application).
        if self.uncover_preview() {
            return;
        }
        if let Some(w) = previous.filter(|w| w.is_mapped() && w.is_sensitive()) {
            focus_control(&w);
        } else {
            self.controls().set_focus(gtk::Widget::NONE);
        }
    }

    pub(super) fn dismiss_background(&self) {
        for popup in self.background.take() {
            popup.retire(self);
        }
    }

    /// Drop only editors that snapshot the registry or the old grants.
    /// The active editor handles its own navigation after saving. Handoff,
    /// Guide and other unrelated windows must keep their live controls.
    pub(super) fn invalidate_registry_views(&self, policy_changed: bool) {
        self.cancel_flight();
        let stale = |tool: &Popup| {
            matches!(
                tool.page,
                Page::Settings | Page::Workspaces | Page::WorkspaceSettings(..)
            ) || (policy_changed
                && matches!(
                    tool.page,
                    Page::Assistant | Page::Agents | Page::LocalMcp | Page::ModelMonitor
                ))
        };
        while let Some(tool) = self.take_background(stale) {
            tool.retire(self);
        }
        self.minimized.borrow_mut().retain(|tool| !stale(tool));
        self.taskbar().restore_count(self.minimized.borrow().len());
    }

    /// Workspace changes and sign-out are the exceptions: private windows
    /// from the old project must never remain behind the new desktop.
    pub(super) fn dismiss_all_tools(&self) {
        self.revoke_support();
        self.dismiss_background();
        self.close();
        self.clear_minimized();
    }

    pub(super) fn raise_existing(&self, page: Page, setting: settings::Destination) -> bool {
        let Some(tool) =
            self.take_background(|p| p.page.frame().map(|f| f.key) == page.frame().map(|f| f.key))
        else {
            return false;
        };
        // The same frame is reused for different widget/permission editors.
        // A request for a different editor is an explicit navigation.
        if tool.page != page {
            tool.retire(self);
            return false;
        }
        let layer = tool.layer.clone();
        let host = tool.host.clone();
        let focus = tool.focus.upgrade();
        let surface = tool.surface.clone();
        self.popup.replace(Some(tool));
        if let Some(host) = host {
            host.deiconify();
            host.present();
        } else {
            self.stage.reorder_overlay(&layer, -1);
        }
        if let (Page::Settings, Some(target)) = (page, setting) {
            if let Some(browser) = self.settings_browser.borrow().upgrade() {
                browser.go(Some(target));
            }
        } else if let Some(w) = focus.filter(|w| w.is_mapped() && w.is_sensitive()) {
            focus_control(&w);
        } else {
            surface.child_focus(gtk::DirectionType::TabForward);
        }
        self.update_overlays();
        self.taskbar().refresh();
        true
    }

    /// A click or keyboard focus change may originate in an uncovered part
    /// of a background window. Do not claim the event or refocus the old
    /// text field here. The actual clicked control must receive it normally.
    pub(super) fn activate_layer(&self, layer: &gtk::Overlay) {
        if self.menu_open() {
            return;
        }
        let Some(tool) = self.take_background(|p| p.layer == *layer) else {
            return;
        };
        self.park_active();
        let overlay = tool.host.is_none();
        self.popup.replace(Some(tool));
        if overlay {
            self.stage.reorder_overlay(layer, -1);
            crate::assistant::monitor::tool_changed();
        }
        self.taskbar().refresh();
    }

    pub(super) fn track_tool_clicks(self: &Rc<Self>, layer: &gtk::Overlay) {
        let clicks = gtk::GestureMultiPress::new(layer);
        clicks.set_button(0);
        clicks.set_propagation_phase(gtk::PropagationPhase::Capture);
        clicks.connect_pressed(
            glib::clone!(@weak self as shell, @weak layer => move |_,_,_,_| {
                shell.activate_layer(&layer);
            }),
        );
        let observer = Cell::new(Some(clicks));
        layer.connect_destroy(move |_| drop(observer.take()));
    }

    pub(super) fn release_for_tool(&self) {
        let Some(layers) = &self.layers else { return };
        // A drawer is a layer surface, so it would otherwise float across
        // every application. Keep the PTY alive while yielding the keyboard.
        if self.terminal.is_visible() {
            self.terminal.hide();
        }
        if layers.controls.is_active() && layers.controls.is_mapped() {
            layers.controls.hide();
            layers.controls.display().flush();
        }
    }
}
