//! Reevaluate panel visibility when the pointer crosses an edge, window
//! coverage changes or the user edits preferences. Open menus need the bar
//! immediately so their anchors stay in place.
//!
//! Keep a single pending transition. Repeated window events during a drag
//! must leave the original deadline intact if the target hasn't changed.

use super::{
    icons::flag,
    model::{Align, Cover, Rect, Visibility},
    Page, Panel, Shell,
};
use gtk::prelude::*;
use std::{rc::Rc, time::Duration};

impl Panel {
    pub(super) fn connect(self: &Rc<Self>, shell: &Rc<Shell>) {
        self.root.add_events(
            gdk::EventMask::ENTER_NOTIFY_MASK
                | gdk::EventMask::LEAVE_NOTIFY_MASK
                | gdk::EventMask::BUTTON_PRESS_MASK,
        );
        self.tasks.bind_panel_context(&self.root);
        self.root.connect_button_press_event(glib::clone!(@weak shell => @default-return glib::Propagation::Proceed, move |_, event| {
            if event.button() == 3 {
                shell.toggle(Page::Taskbar);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));
        self.root.connect_enter_notify_event(glib::clone!(@weak self as panel => @default-return glib::Propagation::Proceed, move |_,event| {
            if event.detail() != gdk::NotifyType::Inferior {
                panel.hover(true);
            }
            glib::Propagation::Proceed
        }));
        self.root.connect_leave_notify_event(glib::clone!(@weak self as panel => @default-return glib::Propagation::Proceed, move |_,event| {
            // Moving into a child button is not a departure from the bar.
            if event.detail() != gdk::NotifyType::Inferior {
                panel.hover(false);
            }
            glib::Propagation::Proceed
        }));
        self.root
            .connect_size_allocate(glib::clone!(@weak self as panel => move |_,_| {
                panel.sync_geometry();
            }));
        // The panel's toplevel exists only after insertion. In a nested
        // session this is the panel layer. A monitor handoff can remap it
        // without resizing it. Refresh without duplicating listeners.
        let watching = std::cell::Cell::new(false);
        self.root.connect_map(glib::clone!(@weak self as panel => move |root| {
            if !watching.replace(true) {
                if let Some(window) = root.toplevel().and_then(|w| w.downcast::<gtk::Window>().ok()) {
                    panel.track_keyboard(&window);
                }
            }
            panel.refresh();
        }));
        shell.desktop_area().connect_size_allocate(
            glib::clone!(@weak self as panel => move |_, allocation| {
                if panel.width.replace(allocation.width()) != allocation.width() {
                    glib::idle_add_local_once(glib::clone!(@weak panel => move || panel.style()));
                }
                panel.sync_geometry();
            }),
        );
        self.windows
            .connect_changed(glib::clone!(@weak self as panel => move || {
                // Fixed and auto-hide layouts don't depend on client geometry.
                let mode = panel.settings.borrow().visibility;
                if !matches!(mode, Visibility::Always | Visibility::Auto) {
                    panel.refresh();
                }
            }));
        self.tasks
            .connect_menu_changed(glib::clone!(@weak self as panel => move || panel.refresh()));
    }

    /// Keyboard navigation should hold a revealed panel open. Checking
    /// focus alone would leave the panel stuck after a pointer click.
    /// A click on blank wallpaper or a non-focusing control can leave GTK
    /// in keyboard mode even though the pointer has taken over.
    fn track_keyboard(self: &Rc<Self>, window: &gtk::Window) {
        // Observe the press before a child consumes it. Never claim the
        // sequence or move focus, so drag, context menus and the next Tab
        // continue to work. Leave keyboard focus in other forms alone.
        let presses = gtk::GestureMultiPress::new(window);
        presses.set_button(0);
        presses.set_propagation_phase(gtk::PropagationPhase::Capture);
        presses.connect_pressed(
            glib::clone!(@weak self as panel, @weak window => move |_, _, _, _| {
                // A panel action wins over transient switching feedback.
                // Let the press reach its real button without a second click.
                if let Some(shell) = panel.shell.upgrade() {
                    shell.dismiss_carousel();
                }
                if panel.navigating.get() {
                    window.set_focus_visible(false);
                }
            }),
        );
        let observer = std::cell::Cell::new(Some(presses));
        window.connect_destroy(move |_| drop(observer.take()));

        let update = glib::clone!(@weak self as panel => move |window: &gtk::Window, focus: Option<&gtk::Widget>| {
            let active = window.is_active() && window.gets_focus_visible()
                && focus.is_some_and(|widget| widget.is_ancestor(&panel.root));
            if panel.navigating.replace(active) != active {
                if active {
                    panel.wave.stop();
                }
                // GTK 3's :focus also matches the button restored after a
                // mouse-opened popup closes. Only show a persistent ring
                // while the keyboard is actually navigating this panel.
                flag(&panel.row, "keyboard-focus", active);
                panel.refresh();
            }
        });
        window.connect_set_focus(update.clone());
        let refresh = move |window: &gtk::Window| update(window, window.focused_widget().as_ref());
        window.connect_is_active_notify(refresh.clone());
        window.connect_focus_visible_notify(refresh.clone());
        refresh(window);
    }

    pub(super) fn sync_geometry(&self) {
        if let Some(shell) = self.shell.upgrade() {
            shell.panel_geometry(self);
            if let Some(panel) = shell.panel.get() {
                panel.refresh();
            }
        }
    }

    fn bounds(&self, shell: &Shell) -> Rect {
        let settings = self.settings.borrow();
        let width = shell.desktop_area().allocated_width();
        let height = shell.desktop_area().allocated_height();
        let gap = if settings.dock {
            settings.style().gap
        } else {
            0
        };
        let bar_w = if settings.dock {
            self.root.allocated_width().max(1)
        } else {
            width
        };
        let x = if settings.dock {
            match settings.style().align {
                Align::Left => gap,
                Align::Center => (width - bar_w) / 2,
                Align::Right => width - gap - bar_w,
            }
        } else {
            0
        };
        let bar_h = self.height();
        let y = if settings.top { gap } else { height - bar_h };
        (x, y, bar_w, bar_h - gap)
    }

    fn covered(&self, shell: &Shell, mode: Visibility) -> bool {
        let bar = self.bounds(shell);
        // The VTE drawer is embedded, so it has no toplevel handle. Include
        // it in both modes, even if the compositor offers no window tracking.
        if let Some(rect) = shell.terminal_rect() {
            let drawer = Cover {
                rect: Some(rect),
                active: shell.terminal_focused(),
                maximized: rect.2 >= shell.desktop_area().allocated_width()
                    && rect.3 >= shell.desktop_area().allocated_height(),
                minimized: false,
            };
            if mode.hides_for(bar, drawer) {
                return true;
            }
        }
        let connector = crate::nested::current_connector();
        if connector.is_none() && crate::session::standalone() {
            // Hotplug can leave us briefly without a known primary. Do
            // not hide a usable panel because of a window on another head.
            return false;
        }
        self.windows.covers(connector.as_deref(), |task, rect| {
            mode.hides_for(
                bar,
                Cover {
                    rect,
                    active: task.active,
                    maximized: task.maximized || task.fullscreen,
                    minimized: task.minimized,
                },
            )
        })
    }

    pub(super) fn hover(self: &Rc<Self>, inside: bool) {
        self.hovering.set(inside);
        self.refresh();
    }

    pub fn refresh(self: &Rc<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let (mode, hide_ms, reveal_ms) = {
            let prefs = self.settings.borrow();
            (prefs.visibility, prefs.hide_ms, prefs.reveal_ms)
        };
        let menu = shell.menu_open()
            || shell.editing_taskbar()
            || shell.carousel_on_panel()
            || self.tasks.menu_open()
            || self.navigating.get()
            || crate::indicators::menu_open(&self.indicators);
        let show = mode.show(self.hovering.get(), menu, || self.covered(&shell, mode));
        let immediate = menu || mode == Visibility::Always;
        // Window geometry can change on every drag frame. Do not keep
        // restarting the same timer or a moving app could never hide the bar.
        if !immediate
            && self
                .pending
                .borrow()
                .as_ref()
                .is_some_and(|(target, _)| *target == show)
        {
            return;
        }
        if let Some((_, timer)) = self.pending.take() {
            timer.remove();
        }
        if self.revealer.reveals_child() == show {
            return;
        }
        let delay = if immediate {
            0
        } else if !show {
            hide_ms
        } else if self.hovering.get() {
            reveal_ms
        } else {
            0
        };
        if delay == 0 {
            self.reveal(&self.revealer, show);
            return;
        }
        let timer = glib::timeout_add_local_once(
            Duration::from_millis(delay as u64),
            glib::clone!(@weak self as panel => move || {
                panel.pending.take();
                panel.reveal(&panel.revealer, show);
            }),
        );
        self.pending.replace(Some((show, timer)));
    }
}
