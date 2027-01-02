//! The panel and the Settings sample share GTK's frame clock and easing.
//! Only a visibility change starts a transition. Style, allocation and
//! coverage notifications must never restart one that's already running.
use super::{model::HideAnimation, Panel};
use gtk::{prelude::*, Revealer, RevealerTransitionType as Transition};
use std::rc::Rc;

impl HideAnimation {
    fn duration(self) -> u32 {
        match self {
            Self::Slide => 135,
            Self::Fade => 180,
            Self::SlideFade => 215,
            Self::Instant => 0,
        }
    }

    fn transition(self, top: bool) -> Transition {
        // A zero-duration vertical slide still preserves the width of
        // the Dock's hidden input target. GTK's None collapses both axes.
        match self {
            Self::Fade => Transition::Crossfade,
            _ if top => Transition::SlideDown,
            _ => Transition::SlideUp,
        }
    }
}

pub(super) fn enabled(widget: &impl IsA<gtk::Widget>) -> bool {
    !crate::accessibility::reduce_motion()
        && widget
            .settings()
            .is_some_and(|s| s.is_gtk_enable_animations())
}

fn moving(view: &Revealer) -> bool {
    view.reveals_child() != view.is_child_revealed()
}

/// GTK stops its pending frame callback and completes the current target
/// on unmap. A duration change alone only affects the next transition.
pub(super) fn finish(view: &Revealer) {
    if moving(view) && view.is_mapped() {
        view.hide();
        view.show();
    }
}

impl Panel {
    pub(super) fn bind_motion(self: &Rc<Self>, view: &Revealer) {
        view.connect_child_revealed_notify(|view| {
            if !view.reveals_child() && view.transition_type() == Transition::Crossfade {
                // A crossfade keeps requesting full height at zero opacity.
                // Release that space so only the transparent edge gets input.
                view.set_transition_type(Transition::SlideUp);
            }
            view.set_opacity(1.);
        });
        view.connect_size_allocate(
            glib::clone!(@weak self as panel => move |view, allocation| {
                if !moving(view) || view.transition_type() == Transition::Crossfade
                    || panel.settings.borrow().style().hide_animation != HideAnimation::SlideFade
                {
                    return;
                }
                // Use the actual visible fraction, including the Dock gap.
                // Reversing partway through keeps opacity and travel in sync.
                if let Some(child) = view.child() {
                    let full = child.preferred_height().1.max(1);
                    let fraction = f64::from(allocation.height()) / f64::from(full);
                    view.set_opacity(fraction.clamp(0., 1.).powi(2));
                }
            }),
        );
    }

    pub(super) fn reveal(&self, view: &Revealer, show: bool) {
        if view.reveals_child() == show {
            return;
        }
        let (effect, top) = {
            let prefs = self.settings.borrow();
            (prefs.style().hide_animation, prefs.top)
        };
        let effect = if enabled(view) {
            effect
        } else {
            HideAnimation::Instant
        };
        if effect == HideAnimation::Instant {
            finish(view);
        }
        if !moving(view) {
            let fade = matches!(effect, HideAnimation::Fade | HideAnimation::SlideFade);
            view.set_opacity(if show && fade { 0. } else { 1. });
            view.set_transition_type(effect.transition(top));
            view.set_transition_duration(effect.duration());
        }
        view.set_reveal_child(show);
    }
}
