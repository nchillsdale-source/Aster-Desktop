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
        self.revealer.connect_child_revealed_notify(
            glib::clone!(@weak self as panel => move |revealer| {
                flag(&panel.root, "hidden-edge", !revealer.reveals_child());
            }),
        );
        shell.window.connect_size_allocate(
            glib::clone!(@weak self as panel => move |_, allocation| {
                if panel.width.replace(allocation.width()) != allocation.width() {
                    glib::idle_add_local_once(glib::clone!(@weak panel => move || panel.style()));
                }
                panel.sync_geometry();
            }),
        );
        self.windows
            .connect_changed(glib::clone!(@weak self as panel => move || panel.refresh()));
        self.tasks
            .connect_menu_changed(glib::clone!(@weak self as panel => move || panel.refresh()));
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
        let settings = self.settings.get();
        let width = shell.window.allocated_width();
        let height = shell.window.allocated_height();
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
        let y = if settings.top {
            gap
        } else {
            height - self.height()
        };
        (x, y, bar_w, self.height() - gap)
    }

    fn covered(&self, shell: &Shell, mode: Visibility) -> bool {
        if matches!(mode, Visibility::Auto | Visibility::Always) {
            return false;
        }
        let bar = self.bounds(shell);
        // The VTE drawer is embedded, so it has no toplevel handle. Include
        // it in both modes, even if the compositor offers no window tracking.
        if let Some(rect) = shell.terminal_rect() {
            let drawer = Cover {
                rect: Some(rect),
                active: shell.terminal_focused(),
                maximized: rect.2 >= shell.window.allocated_width()
                    && rect.3 >= shell.window.allocated_height(),
                minimized: false,
            };
            if mode.hides_for(bar, drawer) {
                return true;
            }
        }
        self.windows.list().into_iter().any(|task| {
            mode.hides_for(
                bar,
                Cover {
                    rect: task.rect,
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
        let prefs = self.settings.get();
        let menu = shell.has_popup() || self.tasks.menu_open();
        let mode = prefs.visibility;
        let show = mode.show(self.covered(&shell, mode), self.hovering.get(), menu);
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
            prefs.hide_ms
        } else if self.hovering.get() {
            prefs.reveal_ms
        } else {
            0
        };
        if delay == 0 {
            self.reveal(show);
            return;
        }
        let timer = glib::timeout_add_local_once(
            Duration::from_millis(delay as u64),
            glib::clone!(@weak self as panel => move || {
                panel.pending.take();
                panel.reveal(show);
            }),
        );
        self.pending.replace(Some((show, timer)));
    }

    fn reveal(&self, show: bool) {
        if show {
            flag(&self.root, "hidden-edge", false);
        }
        self.revealer.set_reveal_child(show);
    }
}
