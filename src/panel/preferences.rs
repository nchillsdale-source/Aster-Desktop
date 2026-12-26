//! One live form for the panel's right-click window and Aster Settings.
//! Layout-specific controls edit the selected look. Shared visibility,
//! timing and tray choices continue to apply to both layouts.
use super::{model::Align, Panel, Settings, Visibility};
use crate::ui::{
    self,
    preferences::{self as pref, choices, group, rounded},
};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

type Switch = fn(&mut Settings) -> &mut bool;
type Flag = (&'static str, Switch);
type Number = fn(&mut Settings) -> &mut i32;

/// Keep both editors' controls intact. Reconstructing a page on every
/// slider move loses its tab, scroll position and keyboard focus.
#[derive(Default)]
struct Form {
    scales: Vec<(gtk::Scale, Number)>,
    switches: Vec<(gtk::CheckButton, Switch)>,
    changes: Vec<Box<dyn Fn(Settings)>>,
}

impl Form {
    fn reflect(&self, mut settings: Settings) {
        // Only touch a changed value. If GTK emits a synchronous signal,
        // Panel::edit sees the same normalized value and returns immediately.
        for (scale, value) in &self.scales {
            let number = f64::from(*value(&mut settings));
            if scale.value() != number {
                scale.set_value(number);
            }
        }
        for (button, value) in &self.switches {
            let active = *value(&mut settings);
            if button.is_active() != active {
                button.set_active(active);
            }
        }
        for update in &self.changes {
            update(settings);
        }
    }

    fn choices(
        &mut self,
        caption: &str,
        options: &'static [&'static str],
        current: Settings,
        index: fn(Settings) -> usize,
        select: impl Fn(usize) + 'static,
    ) -> gtk::Box {
        let (row, ordered) = pref::choice_buttons(caption, options, index(current), select);
        self.changes.push(Box::new(move |settings| {
            let choice = &ordered[index(settings)];
            if !choice.is_active() {
                choice.set_active(true);
            }
        }));
        row
    }
}

impl Panel {
    pub(crate) fn observe_preferences(
        &self,
        owner: &impl IsA<gtk::Widget>,
        update: impl Fn() + 'static,
    ) {
        self.preference_observers.observe(owner, update);
    }

    /// Quick Setup uses the same geometry and saved appearance as this
    /// editor. Render onto its sample wallpaper without changing the panel.
    pub(crate) fn draw_setup_panel(
        &self,
        cr: &cairo::Context,
        w: f64,
        h: f64,
        dock: bool,
        top: bool,
    ) {
        draw_panel(
            cr,
            w,
            h,
            Settings {
                dock,
                top,
                ..self.settings.get()
            },
        );
    }

    /// A single confirmed edit has no slider delay. Merge only fields that
    /// were changed while setup was open, and keep both custom styles intact.
    pub(crate) fn stage_setup_panel<'a>(
        &'a self,
        setup: &mut crate::config::setup::Setup<'a>,
        dock: Option<bool>,
        top: Option<bool>,
        hours24: Option<bool>,
    ) -> std::io::Result<()> {
        let old = self.settings.get();
        let next = Settings {
            dock: dock.unwrap_or(old.dock),
            top: top.unwrap_or(old.top),
            hours24: hours24.unwrap_or(old.hours24),
            ..old
        };
        if old != next {
            setup.stage(0, "taskbar", &next)?;
            setup.after_commit(move || {
                self.settings.set(next);
                if old.hours24 != next.hours24 {
                    crate::locale::clock_changed(next.hours24);
                }
                self.dirty.set(false);
                if let Some(timer) = self.write.take() {
                    timer.remove();
                }
                self.style();
                self.preference_observers.notify();
            });
        }
        Ok(())
    }

    pub fn preferences_window(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        self.preferences(Some(close))
    }

    pub fn preferences(self: &Rc<Self>, close: Option<Rc<dyn Fn()>>) -> gtk::Widget {
        let root = ui::vbox(14);
        root.style_context().add_class("panel-preferences");
        let slot = ui::vbox(12);
        let form = self.mount(&slot);
        let seen = Cell::new(self.settings.get());
        self.observe_preferences(
            &root,
            glib::clone!(@weak self as panel => move || {
                let settings = panel.settings.get();
                if seen.replace(settings) != settings {
                    form.reflect(settings);
                }
            }),
        );
        root.connect_unmap(glib::clone!(@weak self as panel => move |_| panel.flush()));
        let foot = ui::hbox(10);
        if close.is_some() {
            foot.pack_start(
                &ui::short("Applies to all workspaces", "pref-help", 30),
                true,
                true,
                0,
            );
        } else {
            foot.set_halign(gtk::Align::End);
        }
        let reset = ui::button("Reset Defaults", "secondary");
        reset.set_tooltip_text(Some(
            "Reset both layouts and shared settings. Keep pins and ordering.",
        ));
        reset.connect_clicked(glib::clone!(@weak self as panel => move |button| {
            if button.is_mapped() {
                panel.edit(|settings| *settings = Settings::default());
            }
        }));
        foot.add(&reset);
        if let Some(close) = close {
            // A minimum-height standalone editor scrolls only the content.
            // Keeping the footer outside preserves a clear way to finish.
            root.pack_start(&ui::scroll(&slot), true, true, 0);
            let done = ui::button("Done", "primary");
            done.connect_clicked(move |b| {
                if b.is_mapped() {
                    close()
                }
            });
            foot.add(&done);
            root.add(&foot);
            let head = ui::window::header(
                "Taskbar & Dock",
                "preferences-desktop-display-symbolic",
                "Close Taskbar & Dock Settings",
            );
            ui::window::wrap(&head, &root).upcast()
        } else {
            root.add(&slot);
            root.add(&foot);
            root.upcast()
        }
    }

    fn mount(self: &Rc<Self>, slot: &gtk::Box) -> Form {
        let mut form = Form::default();
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        pages.set_transition_type(gtk::StackTransitionType::None);
        let names = ["Appearance", "Behavior", "Items"];
        pages.add_named(&self.appearance(&mut form), names[0]);
        pages.add_named(&self.behavior(&mut form), names[1]);
        pages.add_named(&self.items(&mut form), names[2]);
        let tabs = choices(
            "",
            &names,
            0,
            glib::clone!(@weak pages => move |index| pages.set_visible_child_name(names[index])),
        );
        tabs.style_context().add_class("pref-tab");
        slot.add(&tabs);
        slot.add(&pages);
        slot.show_all();
        form
    }

    fn appearance(self: &Rc<Self>, form: &mut Form) -> gtk::Box {
        let body = ui::vbox(14);
        let prefs = self.settings.get();
        let placement = group("");
        let line = ui::hbox(14);
        let preview = pref::preview(
            "panel-preview",
            "Panel Position and Size",
            glib::clone!(@weak self as panel => move |cr, w, h| draw_layout(cr, w, h, panel.settings.get())),
        );
        let fields = ui::vbox(8);
        fields.add(&form.choices(
            "Layout",
            &["Taskbar", "Dock"],
            prefs,
            |p| usize::from(p.dock),
            glib::clone!(@weak self as panel => move |index| panel.edit(|p| p.dock = index == 1)),
        ));
        fields.add(&form.choices(
            "Screen Edge",
            &["Bottom", "Top"],
            prefs,
            |p| usize::from(p.top),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.top = i == 1)),
        ));
        const POSITIONS: [Align; 3] = [Align::Left, Align::Center, Align::Right];
        fields.add(&form.choices(
            "Alignment",
            &["Left", "Center", "Right"],
            prefs,
            |p| POSITIONS.iter().position(|&a| a == p.style().align).unwrap_or(0),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.look().align = POSITIONS[i])),
        ));
        line.pack_start(&preview, true, true, 0);
        line.pack_start(&fields, true, true, 0);
        placement.add(&line);
        body.add(&placement);
        let size = group("Size and Appearance");
        size.set_spacing(4);
        let mut add = |name, bounds, unit, field: Number| {
            let n = *field(&mut self.settings.get());
            let scale = pref::slider(
                &size,
                name,
                bounds,
                1,
                n,
                unit,
                glib::clone!(@weak self as panel => move |v| panel.edit(|p| *field(p) = v)),
            );
            form.scales.push((scale.clone(), field));
            scale
        };
        add("Icon Size", 16..=40, " px", |p| &mut p.look().size);
        add("Icon Spacing", 0..=12, " px", |p| &mut p.look().spacing);
        add("Opacity", 35..=100, "%", |p| &mut p.look().opacity);
        let gap = add("Screen Gap", 0..=30, " px", |p| &mut p.look().gap);
        let gap_row = gap.parent().expect("slider row");
        gap_row.show_all();
        gap_row.set_no_show_all(true);
        gap_row.set_visible(prefs.dock);
        form.changes.push(Box::new(move |settings| {
            gap_row.set_visible(settings.dock);
            preview.queue_draw();
        }));
        size.add(&self.checks(
            form,
            &[
                ("Show Labels", |p| &mut p.look().labels),
                ("Magnify on Hover", |p| &mut p.look().zoom),
            ],
        ));
        body.add(&size);
        body
    }

    fn behavior(self: &Rc<Self>, form: &mut Form) -> gtk::Box {
        let body = ui::vbox(14);
        let hide = group("");
        let row = ui::hbox(8);
        row.pack_start(&ui::label("Visibility", "pref-title"), true, true, 0);
        let policy = gtk::ComboBoxText::new();
        policy.set_width_request(252);
        policy.set_widget_name("Taskbar visibility");
        if let Some(accessible) = policy.accessible() {
            accessible.set_name("Taskbar Visibility");
        }
        let options = [
            (
                Visibility::Always,
                "Always Visible",
                "Reserve room along the edge for the panel.",
            ),
            (
                Visibility::Auto,
                "Auto-Hide",
                "Hide when the pointer leaves. Touch the screen edge to reveal.",
            ),
            (
                Visibility::Dodge,
                "Hide When Covered",
                "Hide when any window overlaps the panel.",
            ),
            (
                Visibility::DodgeActive,
                "Hide for the Active Window",
                "Hide only when the focused window overlaps the panel.",
            ),
            (
                Visibility::Maximized,
                "Hide When Maximized",
                "Hide for a maximized or fullscreen app on this workspace.",
            ),
        ];
        for (_, name, _) in options {
            policy.append_text(name);
        }
        let prefs = self.settings.get();
        let index = options
            .iter()
            .position(|(mode, _, _)| *mode == prefs.visibility)
            .unwrap_or(0);
        policy.set_active(Some(index as u32));
        let help = ui::paragraph(options[index].2, "pref-help");
        policy.connect_changed(
            glib::clone!(@weak self as panel, @weak help => move |combo| {
                if let Some(i) = combo.active() {
                    let (mode, _, message) = options[i as usize];
                    panel.edit(|p| p.visibility = mode);
                    help.set_text(message);
                }
            }),
        );
        row.add(&policy);
        form.changes.push(Box::new(move |settings| {
            let selected = options.iter().position(|row| row.0 == settings.visibility);
            let selected = selected.map(|i| i as u32);
            if policy.active() != selected {
                policy.set_active(selected);
            }
        }));
        hide.add(&row);
        hide.add(&help);
        body.add(&hide);
        let timing = group("Hide and Reveal");
        timing.set_spacing(5);
        let mut add = |name, bounds, step, unit, field: Number| {
            let n = *field(&mut self.settings.get());
            let scale = pref::slider(
                &timing,
                name,
                bounds,
                step,
                n,
                unit,
                glib::clone!(@weak self as panel => move |v| panel.edit(|p| *field(p) = v)),
            );
            form.scales.push((scale, field));
        };
        add("Hide Delay", 0..=2000, 50, " ms", |p| &mut p.hide_ms);
        add("Reveal Delay", 0..=600, 10, " ms", |p| &mut p.reveal_ms);
        add("Reveal Edge", 2..=14, 1, " px", |p| &mut p.hit_area);
        timing.add(&self.checks(
            form,
            &[
                ("Slide Animation", |p| &mut p.animate),
                ("Group App Windows", |p| &mut p.group),
            ],
        ));
        body.add(&timing);
        let detection = if self.windows.supported() {
            "Aster checks windows on this display. Menus keep the panel visible."
        } else {
            "Hide When Covered checks the terminal drawer in this preview. A nested Aster desktop or Aster login also checks app windows."
        };
        body.add(&ui::paragraph(detection, "pref-help"));
        body
    }

    fn items(self: &Rc<Self>, form: &mut Form) -> gtk::Box {
        let body = ui::vbox(14);
        let add = |form: &mut Form, title: &str, flags: &[Flag]| {
            let group = group(title);
            group.add(&self.checks(form, flags));
            body.add(&group);
        };
        add(
            form,
            "Apps & Tools",
            &[
                ("Search Apps", |p| &mut p.search),
                ("Projects", |p| &mut p.projects),
                ("Agents", |p| &mut p.agents),
                ("Terminal", |p| &mut p.terminal),
                ("Assistant", |p| &mut p.assistant),
                ("Widgets", |p| &mut p.widgets),
                ("Lumen Files", |p| &mut p.files),
            ],
        );
        if self.shell.upgrade().is_some_and(|shell| !shell.nested) {
            // A single full-width row leaves room for translated and
            // enlarged text even on the compact Settings page.
            let section = group(crate::locale::tr("Windowed Preview"));
            let show = gtk::CheckButton::with_label(crate::locale::tr("Show Launched Apps"));
            show.set_widget_name("panel-preview-apps");
            show.style_context().add_class("pref-check");
            show.set_halign(gtk::Align::Start);
            show.set_active(self.settings.get().preview_apps);
            show.connect_toggled(glib::clone!(@weak self as panel => move |button| {
                if button.is_mapped() {
                    panel.edit(|p| p.preview_apps = button.is_active());
                }
            }));
            section.add(&show);
            form.switches.push((show, |p| &mut p.preview_apps));
            section.add(&ui::paragraph(crate::locale::tr("Show apps opened from Aster and mark running processes with a dot. Your desktop manages their windows. Turning this off clears temporary shortcuts and keeps your pins."), "pref-help"));
            body.add(&section);
        }
        add(
            form,
            "System Tray",
            &[
                ("Clipboard", |p| &mut p.clipboard),
                ("Recycle Bin", |p| &mut p.trash),
                ("System & Notifications", |p| &mut p.status),
                ("Keyboard Shortcuts", |p| &mut p.keyboard),
            ],
        );
        add(
            form,
            "Clock",
            &[
                ("Clock", |p| &mut p.clock),
                ("Show Date", |p| &mut p.date),
                ("24-Hour Clock", |p| &mut p.hours24),
            ],
        );
        body.add(&ui::paragraph("Drag apps and tools on the panel to reorder them for this workspace. Tray order is shared.","pref-help"));
        body
    }

    fn checks(self: &Rc<Self>, form: &mut Form, flags: &[Flag]) -> gtk::Grid {
        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(12);
        // Narrow checkboxes make an off state visible and keep the rest
        // of each row from acting like an unlabeled clickable background.
        for (i, &(name, field)) in flags.iter().enumerate() {
            let check = gtk::CheckButton::with_label(name);
            check.style_context().add_class("pref-check");
            check.set_widget_name(name);
            check.set_halign(gtk::Align::Start);
            check.set_hexpand(true);
            check.set_active(*field(&mut self.settings.get()));
            check.connect_toggled(glib::clone!(@weak self as panel => move |button| {
                if !button.is_mapped() { return; }
                panel.edit(|p| *field(p) = button.is_active());
            }));
            grid.attach(&check, (i % 2) as i32, (i / 2) as i32, 1, 1);
            form.switches.push((check, field));
        }
        grid
    }
}

/// A diagram shows the requested layout even when the current desktop
/// must temporarily collapse its labels or spacing to fit a small screen.
fn draw_layout(cr: &cairo::Context, w: f64, h: f64, p: Settings) {
    pref::backdrop(cr, w, h);
    draw_panel(cr, w, h, p);
}

fn draw_panel(cr: &cairo::Context, w: f64, h: f64, p: Settings) {
    let look = p.style();
    let align = match look.align {
        Align::Left => 0.,
        Align::Center => 0.5,
        Align::Right => 1.,
    };
    let gap = if p.dock {
        f64::from(look.gap) * 0.36
    } else {
        0.
    };
    let icon = f64::from(look.size) * 0.24;
    let step = icon + 2. + f64::from(look.spacing) * 0.48 + if look.labels { 6. } else { 0. };
    let height = icon + 10.;
    let width = if p.dock {
        (6. * step + 32.).min(w - 2. * gap)
    } else {
        w
    };
    let x = gap + (w - width - 2. * gap) * align;
    let y = if p.top { gap } else { h - height - gap };
    rounded(
        cr,
        x,
        y,
        width,
        height,
        if p.dock { height * 0.43 } else { 0. },
    );
    cr.set_source_rgba(0.08, 0.09, 0.13, f64::from(look.opacity) / 100.);
    let _ = cr.fill();
    let count = ((width - 30.) / step).floor().clamp(1., 6.) as usize;
    let spare = (width - 30. - count as f64 * step).max(0.);
    let start = x + 6. + if p.dock { spare * 0.5 } else { spare * align };
    for i in 0..count {
        let left = start + i as f64 * step;
        let s = if look.zoom && i == count / 2 {
            icon + 3.
        } else {
            icon
        };
        rounded(cr, left, y + (height - s) * 0.5, s, s, s * 0.28);
        if i == 0 {
            cr.set_source_rgb(1., 0.70, 0.55);
        } else {
            cr.set_source_rgb(0.82, 0.87, 0.96);
        }
        let _ = cr.fill();
        if look.labels {
            rounded(cr, left + s + 1., y + height * 0.5 - 1., 4., 2., 1.);
            let _ = cr.fill();
        }
    }
    cr.set_source_rgb(0.90, 0.93, 0.98);
    for offset in [-2., 2.] {
        rounded(
            cr,
            x + width - 18.,
            y + height * 0.5 + offset - 1.,
            11.,
            2.,
            1.,
        );
        let _ = cr.fill();
    }
}
