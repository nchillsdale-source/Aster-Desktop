//! Draw tooltips on the popup stage so panel hints can appear above a menu
//! on Wayland's overlay layer. A hint must leave keyboard focus and pointer
//! events with the controls beneath it.
//!
//! Track which button owns the delay. A late leave event from the previous
//! button must not dismiss the next button's hint.

use super::*;

#[derive(Default)]
pub(super) struct Hints {
    owner: glib::WeakRef<gtk::Button>,
    pub(super) bubble: glib::WeakRef<gtk::Label>,
    delay: RefCell<Option<glib::SourceId>>,
}

impl Shell {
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
    }

    fn queue_hint(self: &Rc<Self>, button: &gtk::Button) {
        self.hide_hint();
        self.hints.owner.set(Some(button));
        let delay = glib::timeout_add_local_once(
            Duration::from_millis(320),
            glib::clone!(@weak self as shell => move || {
                shell.hints.delay.take();
                shell.draw_hint();
            }),
        );
        self.hints.delay.replace(Some(delay));
    }

    fn draw_hint(&self) {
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

        let bubble = ui::label(&text, "panel-hint");
        bubble.set_halign(gtk::Align::Start);
        bubble.set_max_width_chars(60);
        bubble.set_ellipsize(pango::EllipsizeMode::End);
        if bar.top() {
            bubble.set_valign(gtk::Align::Start);
            bubble.set_margin_top(bar.height() + 7);
        } else {
            bubble.set_valign(gtk::Align::End);
            bubble.set_margin_bottom(bar.height() + 7);
        }
        self.stage.add_overlay(&bubble);
        self.stage.set_overlay_pass_through(&bubble, true);
        self.hints.bubble.set(Some(&bubble));
        bubble.show();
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
