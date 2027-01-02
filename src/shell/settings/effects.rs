//! Desktop effects edit this profile only. Every slider updates its readout
//! immediately. A short coalescing interval keeps GTK pointer events from
//! becoming a stream of file writes and compositor requests.
use crate::{
    accessibility,
    effects::{self, Effects, Maximize, Minimize, SwitchStyle, Switcher, Switching},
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

const RESTORE_HINT: &str = "Restoring from the taskbar or Dock uses the Maximize effect.";
const SWITCH_HINT: &str =
    "Animate project wallpapers and the Alt+Tab indicator. Gaming Mode pauses both.";
const PREVIEW_HINT: &str = "3D Carousel shows previews if Screen Sharing allows capture. They stay hidden while locked or presenting. Turn off for app icons.";
const STYLES: [(SwitchStyle, &str); 4] = [
    (SwitchStyle::Off, "Off"),
    (SwitchStyle::Zoom, "Zoom"),
    (SwitchStyle::Fade, "Fade"),
    (SwitchStyle::Slide, "Slide"),
];

struct Controls {
    shell: Weak<Shell>,
    classic: gtk::RadioButton,
    carousel: gtk::RadioButton,
    carousel_status: gtk::Label,
    live_previews: gtk::CheckButton,
    reflecting: Cell<bool>,
    enabled: gtk::CheckButton,
    wobble: gtk::CheckButton,
    strength: gtk::Scale,
    damping: gtk::Scale,
    opacity: gtk::Scale,
    animations: gtk::Box,
    minimize: Vec<(Minimize, gtk::RadioButton)>,
    maximize: Vec<(Maximize, gtk::RadioButton)>,
    duration: gtk::Scale,
    switches: gtk::Box,
    workspace: Vec<(SwitchStyle, gtk::RadioButton)>,
    alt_tab: Vec<(SwitchStyle, gtk::RadioButton)>,
    switch_duration: gtk::Scale,
    reset: gtk::Button,
    warning: gtk::Label,
    draft: Cell<Effects>,
    switching: Cell<Switching>,
    pending: RefCell<Option<glib::SourceId>>,
}

impl Controls {
    fn refresh_switcher(&self) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let reason = shell.carousel_blocker();
        let choice = effects::switcher();
        let preferred = choice.carousel;
        let use_3d = preferred && reason.is_none();
        // Show the effective choice without rewriting a temporarily paused
        // preference. Clicking the already-active Classic radio can pin it.
        self.reflecting.set(true);
        // Let users opt out even while Classic is active. This shows a
        // preference, never the current permission to capture a window.
        self.live_previews.set_active(choice.live_previews);
        self.carousel.set_sensitive(reason.is_none());
        if use_3d {
            self.carousel.set_active(true);
        } else {
            self.classic.set_active(true);
        }
        self.reflecting.set(false);
        let mut status = tr(reason.unwrap_or(if use_3d {
            "3D Carousel is active. Switching duration controls the turn speed."
        } else {
            "Classic is active. Choose its animation under Switching."
        }))
        .to_owned();
        if preferred && reason.is_some() {
            status.push(' ');
            status.push_str(tr("3D starts when available unless you select Classic."));
        }
        self.carousel_status.set_text(&status);
        for button in [&self.classic, &self.carousel] {
            if let Some(info) = button.accessible() {
                info.set_description(&status);
            }
        }
    }

    /// The saved choices and the effective settings differ during Reduce
    /// Motion. Show what will resume when that preference is turned off.
    fn reflect(&self, value: Effects, switching: Switching) {
        // Set the model first. Signals emitted while updating the controls
        // then see an unchanged value and cannot trigger another save.
        self.draft.set(value);
        self.switching.set(switching);
        self.enabled.set_active(value.enabled);
        self.wobble.set_active(value.wobble);
        self.strength.set_value(value.strength.into());
        self.damping.set_value(value.damping.into());
        self.opacity.set_value(value.opacity.into());
        self.duration.set_value(value.duration_ms.into());
        self.switch_duration.set_value(switching.duration_ms.into());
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
        for (options, selected) in [
            (&self.workspace, switching.workspace),
            (&self.alt_tab, switching.alt_tab),
        ] {
            for (style, button) in options {
                if *style == selected {
                    button.set_active(true);
                }
            }
        }

        let motion = value.enabled && !accessibility::reduce_motion();
        self.opacity.set_sensitive(value.enabled);
        self.wobble.set_sensitive(motion);
        self.strength.set_sensitive(motion && value.wobble);
        self.damping.set_sensitive(motion && value.wobble);
        self.animations.set_sensitive(motion);
        self.switches.set_sensitive(motion);
        self.switch_duration.set_sensitive(switching.animated());
        self.duration
            .set_sensitive(value.minimize != Minimize::Off || value.maximize != Maximize::Off);
        self.reset.set_sensitive(
            value != Effects::default()
                || switching != Switching::default()
                || effects::switcher() != Switcher::default(),
        );
        self.refresh_switcher();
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
        self.commit_switcher(effects::switcher());
    }

    fn commit_switcher(&self, look: Switcher) {
        if let Some(id) = self.pending.take() {
            id.remove();
        }
        let next = self.draft.get();
        let saved = if look == effects::switcher() {
            effects::save_choices(next, self.switching.get())
        } else {
            effects::save_all(next, self.switching.get(), look)
        };
        if let Some(shell) = self.shell.upgrade() {
            shell.refresh_carousel();
        }
        self.reflect(effects::preferences(), effects::switching());
        self.status(saved);
    }

    fn edit(self: &Rc<Self>, slider: bool, change: impl FnOnce(&mut Effects)) {
        let mut next = self.draft.get();
        change(&mut next);
        self.update(slider, next, self.switching.get());
    }

    fn edit_switching(self: &Rc<Self>, slider: bool, change: impl FnOnce(&mut Switching)) {
        let mut next = self.switching.get();
        change(&mut next);
        self.update(slider, self.draft.get(), next);
    }

    fn update(self: &Rc<Self>, slider: bool, next: Effects, switching: Switching) {
        if (next == self.draft.get() && switching == self.switching.get())
            || !self.enabled.is_mapped()
        {
            return;
        }
        self.draft.set(next);
        self.switching.set(switching);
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
        "This preview animates Aster tools and project wallpapers. Your desktop handles Alt+Tab."
    };
    let (enabled, help) = super::toggle("effects-enabled", "Enable Desktop Effects", tip);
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

    let choice = pref::group(tr("Alt+Tab switcher"));
    let options = ui::hbox(2);
    options.style_context().add_class("pref-segments");
    options.set_homogeneous(true);
    let classic = gtk::RadioButton::with_label(tr("Classic"));
    let carousel = gtk::RadioButton::with_label(tr("3D Carousel"));
    carousel.join_group(Some(&classic));
    for (button, id, name) in [
        (&classic, "effects-classic", "Classic"),
        (&carousel, "effects-carousel", "3D Carousel"),
    ] {
        button.set_mode(false);
        button.set_height_request(44);
        button.set_widget_name(id);
        ui::accessible_name(button, &format!("Alt+Tab, {}", tr(name)));
        options.pack_start(button, true, true, 0);
    }
    choice.add(&options);
    let carousel_status = ui::paragraph("", "pref-help");
    carousel_status.set_widget_name("effects-carousel-status");
    if let Some(a) = carousel_status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    choice.add(&carousel_status);
    let label = "Live window previews";
    let (live_previews, _) = super::toggle("effects-live-previews", label, PREVIEW_HINT);
    ui::accessible_name(&live_previews, &format!("Alt+Tab, {}", tr(label)));
    choice.add(&live_previews);
    page.add(&choice);
    pref::on_search(
        &page,
        glib::clone!(@weak classic, @weak carousel, @weak live_previews => move |query| {
            let query = crate::launcher::fold(query);
            let matches = |terms: &[&str]| terms.iter().any(|term| query.contains(term));
            let three_d = matches(&["carousel", "carrusel", "3d"]);
            if matches(&[
                "preview", "thumbnail", "live", "window content", "icons only", "icon only",
                "icon-only", "vista previa", "vistas previas", "miniatura", "en directo",
                "en vivo", "contenido", "iconos",
            ]) {
                live_previews.grab_focus();
            } else if three_d && carousel.is_sensitive() {
                carousel.grab_focus();
            } else if three_d || matches(&["classic", "clásico", "clasico", "alt+tab", "alt-tab", "alt tab"]) {
                classic.grab_focus();
            }
        }),
    );

    let opaque = "Set opacity to 100% to keep windows solid.";
    let drag = group("While Dragging", opaque);
    let animations = group("Window Animations", RESTORE_HINT);
    let value = effects::preferences();
    let switches = group("Switching", SWITCH_HINT);
    let switching = effects::switching();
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
        let (wobble, _) = super::toggle("effects-wobble", "Wobbly Windows", hint);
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
        for (_, button) in &maximize {
            if let Some(a) = button.accessible() {
                a.set_description(tr(RESTORE_HINT));
            }
        }
        let duration = slider(
            &animations,
            "duration",
            "Duration",
            |p, n| p.duration_ms = n as u16,
            value.duration_ms.into(),
        );
        page.add(&drag);
        page.add(&animations);
        let workspace = styles(&switches, "Workspace", "workspace", STYLES);
        let alt_tab = styles(&switches, "Alt+Tab", "alt-tab", STYLES);
        let weak = weak.clone();
        let switch_duration = pref::slider(
            &switches,
            tr("Duration"),
            80..=500,
            10,
            switching.duration_ms.into(),
            " ms",
            move |ms| {
                if let Some(form) = weak.upgrade() {
                    form.edit_switching(true, |prefs| prefs.duration_ms = ms as u16);
                }
            },
        );
        switch_duration.set_widget_name("effects-switch-duration");
        switch_duration.set_height_request(44);
        ui::accessible_name(&switch_duration, tr("Switching duration"));
        page.add(&switches);
        Controls {
            shell: Rc::downgrade(shell),
            classic,
            carousel,
            carousel_status,
            live_previews,
            reflecting: Cell::new(false),
            enabled,
            wobble,
            strength,
            damping,
            opacity,
            animations,
            minimize,
            maximize,
            duration,
            switches,
            workspace,
            alt_tab,
            switch_duration,
            reset,
            warning,
            draft: Cell::new(value),
            switching: Cell::new(switching),
            pending: RefCell::default(),
        }
    });
    shell.observe_carousel(
        &page,
        glib::clone!(@weak form => move || form.refresh_switcher()),
    );
    for (button, carousel) in [(&form.classic, false), (&form.carousel, true)] {
        button.connect_clicked(glib::clone!(@weak form, @weak shell => move |button| {
            if !button.is_active() || !button.is_mapped() || form.reflecting.get() {
                return;
            }
            if carousel && !shell.carousel_available() {
                form.refresh_switcher();
                return;
            }
            form.commit_switcher(Switcher { carousel, ..effects::switcher() });
        }));
    }
    form.live_previews
        .connect_toggled(glib::clone!(@weak form => move |button| {
            if !button.is_mapped() || form.reflecting.get() {
                return;
            }
            form.commit_switcher(Switcher {
                live_previews: button.is_active(),
                ..effects::switcher()
            });
        }));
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
    for &(style, ref button) in &form.workspace {
        button.connect_toggled(glib::clone!(@weak form => move |b| {
            if b.is_active() { form.edit_switching(false, |prefs| prefs.workspace = style); }
        }));
    }
    for &(style, ref button) in &form.alt_tab {
        button.connect_toggled(glib::clone!(@weak form => move |b| {
            if b.is_active() { form.edit_switching(false, |prefs| prefs.alt_tab = style); }
        }));
    }
    form.reset
        .connect_clicked(glib::clone!(@weak form => move |_| {
            if form.enabled.is_mapped() {
                form.draft.set(Effects::default());
                form.switching.set(Switching::default());
                form.commit_switcher(Switcher::default());
            }
        }));
    // The page owns this controller. Every control and deferred callback
    // points back weakly, including while Settings is minimized or closed.
    page.connect_map(glib::clone!(@weak form => move |_| {
        form.reflect(effects::preferences(), effects::switching());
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
            form.reflect(form.draft.get(), form.switching.get());
        }),
    );
    page.connect_unmap(move |_| {
        if form.pending.borrow().is_some() {
            form.commit();
        }
    });
    page.upcast()
}
