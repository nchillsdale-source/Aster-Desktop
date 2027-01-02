//! Draw tooltips on the popup stage so panel hints can appear above a menu
//! on Wayland's overlay layer. A hint must leave keyboard focus and pointer
//! events with the controls beneath it.
//!
//! Track which button owns the delay. A late leave event from the previous
//! button must not dismiss the next button's hint.

use super::*;
use crate::portals::previews;

#[derive(Default)]
pub(super) struct Hints {
    owner: glib::WeakRef<gtk::Button>,
    pub(super) bubble: glib::WeakRef<gtk::Label>,
    previews: RefCell<Option<Rc<previews::Strip>>>,
    delay: RefCell<Option<glib::SourceId>>,
}

impl Shell {
    pub(super) fn raise_hint(&self) {
        if let Some(bubble) = self.hints.bubble.upgrade() {
            self.stage.reorder_overlay(&bubble, -1);
        }
        if let Some(strip) = self.hints.previews.borrow().as_ref() {
            self.stage.reorder_overlay(&strip.root, -1);
        }
    }

    pub(super) fn watch_preview_windows(self: &Rc<Self>) {
        self.taskbar().windows().connect_tasks_changed(
            glib::clone!(@weak self as shell => move || {
                let expired = shell.hints.previews.borrow().as_ref()
                    .is_some_and(|strip| !strip.current(shell.taskbar().windows()));
                if expired { shell.hide_hint(); }
            }),
        );
    }

    /// Watch the existing buttons and newly added task tiles alike. The
    /// strip replaces its children when an app opens or the user repins it.
    pub(super) fn watch_hints(self: &Rc<Self>, widget: &impl IsA<gtk::Widget>) {
        let widget = widget.as_ref();
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            // Keep tooltip-text as the source of truth, including live window
            // titles. Setting that property turns GTK's own tooltip back on.
            button.set_has_tooltip(false);
            button.connect_has_tooltip_notify(|button| {
                if button.has_tooltip() {
                    button.set_has_tooltip(false);
                }
            });
            button.connect_enter_notify_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button, event| {
                if event.detail() != gdk::NotifyType::Inferior && !event.state().intersects(gdk::ModifierType::BUTTON1_MASK) {
                    shell.queue_hint(button);
                }
                glib::Propagation::Proceed
            }));
            button.connect_leave_notify_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button,event| {
                if event.detail() != gdk::NotifyType::Inferior {
                    shell.dismiss_hint(button);
                }
                glib::Propagation::Proceed
            }));
            button.connect_button_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button,_| {
                shell.dismiss_hint(button);
                glib::Propagation::Proceed
            }));
            button.connect_unmap(
                glib::clone!(@weak self as shell => move |button| shell.dismiss_hint(button)),
            );
            if button.style_context().has_class("task-item") {
                button.connect_focus_in_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button,_| {
                    if shell.taskbar().live_previews() { shell.queue_hint(button); }
                    glib::Propagation::Proceed
                }));
                button.connect_focus_out_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button,_| {
                    shell.dismiss_hint(button);
                    glib::Propagation::Proceed
                }));
                button.connect_key_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |button,_| {
                    shell.dismiss_hint(button);
                    glib::Propagation::Proceed
                }));
            }
        } else if let Some(container) = widget.downcast_ref::<gtk::Container>() {
            for child in container.children() {
                self.watch_hints(&child);
            }
            container.connect_add(
                glib::clone!(@weak self as shell => move |_,child| shell.watch_hints(child)),
            );
        }
    }

    fn dismiss_hint(&self, button: &gtk::Button) {
        if self.hints.owner.upgrade().as_ref() == Some(button) {
            self.hide_hint();
        }
    }

    pub(super) fn hide_hint(&self) {
        self.hints.owner.set(None);
        if let Some(delay) = self.hints.delay.take() {
            delay.remove();
        }
        if let Some(bubble) = self.hints.bubble.upgrade() {
            self.hints.bubble.set(None);
            self.stage.remove(&bubble);
        }
        if let Some(strip) = self.hints.previews.take() {
            self.stage.remove(&strip.root);
        }
    }

    fn queue_hint(self: &Rc<Self>, button: &gtk::Button) {
        self.hide_hint();
        self.hints.owner.set(Some(button));
        let ticket =
            if self.taskbar().live_previews() && button.style_context().has_class("task-item") {
                previews::ticket()
            } else {
                None
            };
        let delay = glib::timeout_add_local_once(
            Duration::from_millis(320),
            glib::clone!(@weak self as shell => move || {
                shell.hints.delay.take();
                shell.draw_hint(ticket);
            }),
        );
        self.hints.delay.replace(Some(delay));
    }

    fn draw_hint(&self, ticket: Option<u64>) {
        let Some(button) = self.hints.owner.upgrade().filter(|b| b.is_mapped()) else {
            return;
        };
        let Some(text) = button.tooltip_text().filter(|s| !s.is_empty()) else {
            return;
        };
        let bar = self.taskbar();
        let Some(holder) = bar.root.parent() else {
            return;
        };
        let Some((center, _)) =
            button.translate_coordinates(&holder, button.allocated_width() / 2, 0)
        else {
            return;
        };

        let preview = ticket
            .filter(|_| bar.live_previews() && !bar.tasks().menu_open())
            .and_then(|token| {
                previews::build(
                    token,
                    bar.windows(),
                    &bar.tasks().preview_members(&button),
                    self.window.allocated_width(),
                )
            });
        let bubble: gtk::Widget = if let Some(strip) = preview {
            let root = strip.root.clone();
            self.hints.previews.replace(Some(strip));
            root.upcast()
        } else {
            let label = ui::label(&text, "panel-hint");
            label.set_max_width_chars(60);
            label.set_ellipsize(pango::EllipsizeMode::End);
            self.hints.bubble.set(Some(&label));
            label.upcast()
        };
        bubble.set_halign(gtk::Align::Start);
        if bar.top() {
            bubble.set_valign(gtk::Align::Start);
            bubble.set_margin_top(bar.hint_inset() + 7);
        } else {
            bubble.set_valign(gtk::Align::End);
            bubble.set_margin_bottom(bar.hint_inset() + 7);
        }
        self.stage.add_overlay(&bubble);
        self.stage.set_overlay_pass_through(&bubble, true);
        bubble.show_all();
        let width = bubble.preferred_width().1;
        let limit = self.window.allocated_width() - width - 8;
        bubble.set_margin_start((center - width / 2).clamp(8, limit.max(8)));
        // The first hover can precede the very first menu. Map the overlay
        // passively in that case only. Never disturb a keyboard-active menu.
        if let Some(layers) = &self.layers {
            layers.show_hint();
        }
    }
}
