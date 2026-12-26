//! Desktop effects edit this profile only. Every slider updates its readout
//! immediately. A short coalescing interval keeps GTK pointer events from
//! becoming a stream of file writes and compositor requests.
use crate::{
    accessibility,
    effects::{self, Effects, Maximize, Minimize},
    locale::tr,
    shell::Shell,
    ui::{self, preferences as pref},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

struct Controls {
    enabled: gtk::CheckButton,
    wobble: gtk::CheckButton,
    strength: gtk::Scale,
    damping: gtk::Scale,
    opacity: gtk::Scale,
    animations: gtk::Box,
    minimize: Vec<(Minimize, gtk::RadioButton)>,
    maximize: Vec<(Maximize, gtk::RadioButton)>,
    duration: gtk::Scale,
    reset: gtk::Button,
    warning: gtk::Label,
    draft: Cell<Effects>,
    pending: RefCell<Option<glib::SourceId>>,
}

impl Controls {
    /// The saved choices and the effective settings differ during Reduce
    /// Motion. Show what will resume when that preference is turned off.
    fn reflect(&self, value: Effects) {
        // Set the model first. Signals emitted while updating the controls
        // then see an unchanged value and cannot trigger another save.
        self.draft.set(value);
        self.enabled.set_active(value.enabled);
        self.wobble.set_active(value.wobble);
        self.strength.set_value(value.strength.into());
        self.damping.set_value(value.damping.into());
        self.opacity.set_value(value.opacity.into());
        self.duration.set_value(value.duration_ms.into());
        for (style, button) in &self.minimize {
            if *style == value.minimize {
                button.set_active(true);
            }
        }
        for (style, button) in &self.maximize {
            if *style == value.maximize {
                button.set_active(true);
            }
        }

        let motion = value.enabled && !accessibility::reduce_motion();
        self.opacity.set_sensitive(value.enabled);
        self.wobble.set_sensitive(motion);
        self.strength.set_sensitive(motion && value.wobble);
        self.damping.set_sensitive(motion && value.wobble);
        self.animations.set_sensitive(motion);
        self.duration
            .set_sensitive(value.minimize != Minimize::Off || value.maximize != Maximize::Off);
        self.reset.set_sensitive(value != Effects::default());
    }

    fn status(&self, saved: bool) {
        let message = if !saved {
            "Could not save this choice. Check that your profile is writable."
        } else if !effects::synced() {
            "Saved. Restart Aster to apply these effects to app windows."
        } else {
            ""
        };
        self.warning.set_text(tr(message));
        self.warning.set_visible(!message.is_empty());
    }

    fn commit(&self) {
        if let Some(id) = self.pending.take() {
            id.remove();
        }
        let next = self.draft.get();
        let saved = next == effects::preferences() || effects::save(next);
        self.reflect(effects::preferences());
        self.status(saved);
    }

    fn edit(self: &Rc<Self>, slider: bool, change: impl FnOnce(&mut Effects)) {
        let mut next = self.draft.get();
        change(&mut next);
        if next == self.draft.get() || !self.enabled.is_mapped() {
            return;
        }
        self.draft.set(next);
        if !slider {
            // Selecting a style or pressing Reset commits any edits together.
            self.commit();
        } else if self.pending.borrow().is_none() {
            let id = glib::timeout_add_local_once(
                Duration::from_millis(100),
                glib::clone!(@weak self as form => move || {
                    form.pending.take();
                    form.commit();
                }),
            );
            self.pending.replace(Some(id));
        }
    }
}

fn toggle(id: &str, label: &str, description: &str) -> (gtk::CheckButton, gtk::Label) {
    let button = gtk::CheckButton::new();
    button.set_widget_name(id);
    button.style_context().add_class("pref-check");
    button.set_height_request(44);
    // Put the explanation inside the hit target. It wraps with the text
    // size and stays next to its control even in a short Settings window.
    let text = ui::vbox(3);
    text.set_valign(gtk::Align::Center);
    text.add(&ui::label(tr(label), "pref-caption"));
    let hint = ui::paragraph(tr(description), "pref-help");
    text.add(&hint);
    button.add(&text);
    if let Some(a) = button.accessible() {
        a.set_name(tr(label));
        a.set_description(tr(description));
    }
    (button, hint)
}

fn group(title: &str, hint: &str) -> gtk::Box {
    let body = pref::group("");
    body.set_spacing(5);
    let heading = ui::hbox(12);
    heading.add(&ui::label(tr(title), "pref-title"));
    heading.pack_start(&ui::paragraph(tr(hint), "pref-help"), true, true, 0);
    body.add(&heading);
    body
}

/// Use the same segmented appearance as the rest of Settings. In GTK's
/// button mode, moving focus doesn't select a style until Space is pressed.
fn styles<T: Copy>(
    body: &gtk::Box,
    label: &str,
    id: &str,
    options: [(T, &str); 4],
) -> Vec<(T, gtk::RadioButton)> {
    let row = ui::hbox(8);
    let caption = ui::label(tr(label), "pref-caption");
    caption.set_width_request(100);
    row.add(&caption);
    let group = ui::hbox(2);
    group.style_context().add_class("pref-segments");
    group.set_homogeneous(true);
    let mut buttons: Vec<(T, gtk::RadioButton)> = Vec::new();
    for (style, title) in options {
        let button = gtk::RadioButton::with_label(tr(title));
        if let Some((_, first)) = buttons.first() {
            button.join_group(Some(first));
        }
        button.set_mode(false);
        button.set_height_request(44);
        button.set_widget_name(&format!("effects-{id}-{}", title.to_ascii_lowercase()));
        ui::accessible_name(&button, &format!("{}, {}", tr(label), tr(title)));
        group.add(&button);
        buttons.push((style, button));
    }
    row.pack_start(&group, true, true, 0);
    body.add(&row);
    buttons
}

pub(super) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(12);
    page.style_context().add_class("effects-page");
    let top = ui::hbox(12);
    let tip = if shell.nested {
        "Try dragging, minimizing or maximizing this window."
    } else {
        "Try dragging this window. In the windowed preview, effects apply only to Aster tools."
    };
    let (enabled, help) = toggle("effects-enabled", "Enable Desktop Effects", tip);
    top.pack_start(&enabled, true, true, 0);
    let access = ui::button(tr("Accessibility"), "secondary");
    access.set_height_request(44);
    access.set_valign(gtk::Align::Center);
    access.set_widget_name("effects-accessibility");
    access.set_no_show_all(true);
    access.connect_clicked(glib::clone!(@weak shell => move |b| {
        if shell.in_front(b) {
            shell.show_setting("accessibility");
        }
    }));
    top.add(&access);
    let reset = ui::button(tr("Use Defaults"), "secondary");
    reset.set_height_request(44);
    reset.set_valign(gtk::Align::Center);
    reset.set_widget_name("effects-reset");
    ui::accessible_name(&reset, tr("Reset Desktop Effects"));
    top.add(&reset);
    page.add(&top);
    let warning = ui::paragraph("", "warning");
    warning.set_no_show_all(true);
    warning.set_widget_name("effects-warning");
    if let Some(a) = warning.accessible() {
        a.set_role(gtk::atk::Role::Alert);
    }
    page.add(&warning);

    // Keep status near the main switch. With Reduce Motion on, the last
    // focusable control may be well above the bottom of a small screen.
    // Use a wrapping label for long Mesa names and larger text settings.
    // A reply never keeps a closed page alive or moves keyboard focus.
    let renderer = ui::paragraph(tr("Loading…"), "pref-help");
    renderer.set_widget_name("effects-renderer");
    let description = tr("Window Renderer");
    if shell.nested {
        super::windows::window_renderer(glib::clone!(@weak renderer => move |name| {
            renderer.set_text(&format!("{description} · {name}"));
        }));
    } else {
        renderer.set_text(&format!(
            "{description} · Cairo · {}",
            tr("Software Rendering")
        ));
    }
    page.add(&renderer);

    let opaque = "Set opacity to 100% to keep windows solid.";
    let drag = group("While Dragging", opaque);
    let animations = group(
        "Window Animations",
        "Each style also applies when you restore the window.",
    );
    let value = effects::preferences();
    let form = Rc::new_cyclic(|weak: &Weak<Controls>| {
        let slider = |group: &gtk::Box,
                      id: &str,
                      title: &str,
                      field: fn(&mut Effects, i32),
                      initial: i32| {
            let (range, step, units) = match id {
                "opacity" => (35..=100, 1, "%"),
                "duration" => (80..=500, 10, " ms"),
                _ => (1..=100, 1, "%"),
            };
            let weak = weak.clone();
            let scale = pref::slider(group, tr(title), range, step, initial, units, move |n| {
                if let Some(form) = weak.upgrade() {
                    form.edit(true, |next| field(next, n));
                }
            });
            scale.set_height_request(44);
            scale.set_widget_name(&format!("effects-{id}"));
            scale
        };

        let opacity = slider(
            &drag,
            "opacity",
            "Drag Opacity",
            |p, n| p.opacity = n as u8,
            value.opacity.into(),
        );
        if let Some(a) = opacity.accessible() {
            a.set_description(tr(opaque));
        }
        let hint =
            "Strength controls how far windows bend. Higher damping makes them settle faster.";
        let (wobble, _) = toggle("effects-wobble", "Wobbly Windows", hint);
        drag.add(&wobble);
        let strength = slider(
            &drag,
            "strength",
            "Strength",
            |p, n| p.strength = n as u8,
            value.strength.into(),
        );
        let damping = slider(
            &drag,
            "damping",
            "Damping",
            |p, n| p.damping = n as u8,
            value.damping.into(),
        );

        let minimize = styles(
            &animations,
            "Minimize",
            "minimize",
            [
                (Minimize::Off, "Off"),
                (Minimize::Zoom, "Zoom"),
                (Minimize::Fade, "Fade"),
                (Minimize::Slide, "Slide"),
            ],
        );
        let maximize = styles(
            &animations,
            "Maximize",
            "maximize",
            [
                (Maximize::Off, "Off"),
                (Maximize::Zoom, "Zoom"),
                (Maximize::Fade, "Fade"),
                (Maximize::Spring, "Spring"),
            ],
        );
        let duration = slider(
            &animations,
            "duration",
            "Duration",
            |p, n| p.duration_ms = n as u16,
            value.duration_ms.into(),
        );
        page.add(&drag);
        page.add(&animations);
        Controls {
            enabled,
            wobble,
            strength,
            damping,
            opacity,
            animations,
            minimize,
            maximize,
            duration,
            reset,
            warning,
            draft: Cell::new(value),
            pending: RefCell::default(),
        }
    });
    form.enabled
        .connect_toggled(glib::clone!(@weak form => move |b| {
            form.edit(false, |p| p.enabled = b.is_active());
        }));
    form.wobble
        .connect_toggled(glib::clone!(@weak form => move |b| {
            form.edit(false, |p| p.wobble = b.is_active());
        }));
    for &(style, ref button) in &form.minimize {
        button.connect_toggled(glib::clone!(@weak form => move |b| {
            if b.is_active() { form.edit(false, |p| p.minimize = style); }
        }));
    }
    for &(style, ref button) in &form.maximize {
        button.connect_toggled(glib::clone!(@weak form => move |b| {
            if b.is_active() { form.edit(false, |p| p.maximize = style); }
        }));
    }
    form.reset
        .connect_clicked(glib::clone!(@weak form => move |_| {
            form.edit(false, |p| *p = Effects::default());
        }));
    // The page owns this controller. Every control and deferred callback
    // points back weakly, including while Settings is minimized or closed.
    page.connect_map(glib::clone!(@weak form => move |_| {
        form.reflect(effects::preferences());
        form.status(true);
    }));
    accessibility::observe_motion(
        shell.taskbar(),
        &page,
        glib::clone!(@weak form => move |reduced| {
            let description = tr(if reduced {
                "Reduce Motion pauses wobble and animations. Drag opacity stays available."
            } else {
                tip
            });
            top.set_widget_name(if reduced { "effects-reduced" } else { "effects-top" });
            access.set_visible(reduced);
            help.set_text(description);
            if let Some(info) = form.enabled.accessible() {
                info.set_description(description);
            }
            // A slider write may be pending. Keep the draft, and only change
            // which controls are available under the current policy.
            form.reflect(form.draft.get());
        }),
    );
    page.connect_unmap(move |_| {
        if form.pending.borrow().is_some() {
            form.commit();
        }
    });
    page.upcast()
}
