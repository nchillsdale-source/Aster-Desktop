//! One live form for the panel's right-click window and Aster Settings.
//! Layout-specific controls edit the selected look. Shared visibility,
//! timing and tray choices continue to apply to both layouts.
use super::{
    model::{family_name, Align, Weight},
    Panel, Settings, Visibility,
};
use crate::locale::tr;
use crate::ui::{
    self,
    preferences::{self as pref, group, rounded},
};
use gtk::prelude::*;
mod animation;
mod family;
use std::{cell::Cell, rc::Rc};

type Switch = fn(&mut Settings) -> &mut bool;
type Flag = (&'static str, Switch);
type Number = fn(&mut Settings) -> &mut i32;
type Reflect = Box<dyn Fn(&Settings)>;

// The translated text belongs to the user and to assistive technology.
// Keep the original widget and page IDs independent of the display language.
fn choice_row(
    caption: &str,
    names: &[&str],
    current: usize,
    select: impl Fn(usize) + 'static,
) -> (gtk::Box, Vec<gtk::RadioButton>) {
    let labels: Vec<_> = names.iter().map(|name| tr(name)).collect();
    let (row, buttons) = pref::choice_buttons(tr(caption), &labels, current, select);
    for (button, name) in buttons.iter().zip(names) {
        button.set_widget_name(name);
    }
    (row, buttons)
}

/// Keep both editors' controls intact. Reconstructing a page on every
/// slider move loses its tab, scroll position and keyboard focus.
#[derive(Default)]
struct Form {
    scales: Vec<(gtk::Scale, Number)>,
    switches: Vec<(gtk::CheckButton, Switch)>,
    magnification: Vec<gtk::RadioButton>,
    changes: Vec<Reflect>,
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
            update(&settings);
        }
    }

    fn choices(
        &mut self,
        caption: &str,
        options: &'static [&'static str],
        current: &Settings,
        index: fn(&Settings) -> usize,
        select: impl Fn(usize) + 'static,
    ) -> gtk::Box {
        let (row, ordered) = choice_row(caption, options, index(current), select);
        self.reflect_choices(ordered, index);
        row
    }

    fn reflect_choices(&mut self, ordered: Vec<gtk::RadioButton>, index: fn(&Settings) -> usize) {
        self.changes.push(Box::new(move |settings| {
            let choice = &ordered[index(settings)];
            if !choice.is_active() {
                choice.set_active(true);
            }
        }));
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
                ..self.settings()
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
        let mut next = self.settings();
        next.dock = dock.unwrap_or(next.dock);
        next.top = top.unwrap_or(next.top);
        next.hours24 = hours24.unwrap_or(next.hours24);
        if *self.settings.borrow() != next {
            setup.stage(0, "taskbar", &next)?;
            setup.after_commit(move || {
                let hours24 = next.hours24;
                if self.settings.replace(next).hours24 != hours24 {
                    crate::locale::clock_changed(hours24);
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
        let form = self.mount(&slot, close.is_none().then_some(&root));
        let seen = Cell::new(self.settings());
        self.observe_preferences(
            &root,
            glib::clone!(@weak self as panel => move || {
                let settings = panel.settings();
                if seen.replace(settings.clone()) != settings {
                    form.reflect(settings);
                }
            }),
        );
        root.connect_unmap(glib::clone!(@weak self as panel => move |_| panel.flush()));
        let foot = ui::hbox(10);
        if close.is_some() {
            foot.pack_start(
                &ui::short(tr("Applies to all workspaces"), "pref-help", 30),
                true,
                true,
                0,
            );
        } else {
            foot.set_halign(gtk::Align::End);
        }
        let reset = ui::button(tr("Reset Defaults"), "secondary");
        reset.set_widget_name("Reset Defaults");
        reset.set_tooltip_text(Some(tr(
            "Reset both layouts and shared settings. Keep pins, order and individual app icon choices.",
        )));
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
            let done = ui::button(tr("Done"), "primary");
            done.set_widget_name("Done");
            done.connect_clicked(move |b| {
                if b.is_mapped() {
                    close()
                }
            });
            foot.add(&done);
            root.add(&foot);
            let head = ui::window::header(
                tr("Taskbar & Dock"),
                "preferences-desktop-display-symbolic",
                tr("Close Taskbar & Dock Settings"),
            );
            ui::window::wrap(&head, &root).upcast()
        } else {
            root.add(&slot);
            root.add(&foot);
            root.upcast()
        }
    }

    fn mount(self: &Rc<Self>, slot: &gtk::Box, search: Option<&gtk::Box>) -> Form {
        let mut form = Form::default();
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        pages.set_transition_type(gtk::StackTransitionType::None);
        let names = ["Appearance", "Behavior", "Items"];
        let (appearance, taskbar) = self.appearance(&mut form);
        pages.add_named(&appearance, names[0]);
        let (behavior, animation) = self.behavior(&mut form);
        pages.add_named(&behavior, names[1]);
        pages.add_named(&self.items(&mut form), names[2]);
        let (tabs, choices) = choice_row(
            "",
            &names,
            0,
            glib::clone!(@weak pages => move |index| pages.set_visible_child_name(names[index])),
        );
        if let Some(page) = search {
            animation::on_search(page, &choices, &animation, &taskbar, &form.magnification);
        }
        tabs.style_context().add_class("pref-tab");
        slot.add(&tabs);
        slot.add(&pages);
        slot.show_all();
        form
    }

    fn appearance(self: &Rc<Self>, form: &mut Form) -> (gtk::Box, gtk::RadioButton) {
        let body = ui::vbox(14);
        let prefs = self.settings();
        let placement = group("");
        let line = ui::hbox(14);
        let preview = pref::preview(
            "panel-preview",
            tr("Panel Position and Size"),
            glib::clone!(@weak self as panel => move |cr, w, h| draw_layout(cr, w, h, panel.settings())),
        );
        let fields = ui::vbox(8);
        let layout_index = |p: &Settings| usize::from(p.dock);
        let (layout, buttons) = choice_row(
            "Layout",
            &["Taskbar", "Dock"],
            layout_index(&prefs),
            glib::clone!(@weak self as panel => move |index| panel.edit(|p| p.dock = index == 1)),
        );
        let taskbar = buttons[0].clone();
        form.reflect_choices(buttons, layout_index);
        fields.add(&layout);
        fields.add(&form.choices(
            "Screen Edge",
            &["Bottom", "Top"],
            &prefs,
            |p| usize::from(p.top),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.top = i == 1)),
        ));
        const POSITIONS: [Align; 3] = [Align::Left, Align::Center, Align::Right];
        fields.add(&form.choices(
            "Alignment",
            &["Left", "Center", "Right"],
            &prefs,
            |p| POSITIONS.iter().position(|&a| a == p.style().align).unwrap_or(0),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.look().align = POSITIONS[i])),
        ));
        line.pack_start(&preview, true, true, 0);
        line.pack_start(&fields, true, true, 0);
        placement.add(&line);
        body.add(&placement);
        let size = group(tr("Size and Appearance"));
        size.set_spacing(4);
        let mut add = |name, bounds, unit, field: Number| {
            let n = *field(&mut self.settings());
            let scale = pref::slider(
                &size,
                tr(name),
                bounds,
                1,
                n,
                unit,
                glib::clone!(@weak self as panel => move |v| panel.edit(|p| *field(p) = v)),
            );
            scale.set_widget_name(name);
            form.scales.push((scale.clone(), field));
            scale
        };
        add("Bar Height", 40..=112, " px", |p| &mut p.look().height);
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
        let toggles = ui::hbox(12);
        toggles.set_homogeneous(true);
        toggles.add(&self.checks(form, &[("Show Labels", |p| &mut p.look().labels)]));
        let bar_zoom = self.checks(form, &[("Magnify on Hover", |p| &mut p.bar_style.zoom)]);
        toggles.add(&bar_zoom);
        size.add(&toggles);
        let size_help = ui::paragraph("", "pref-help");
        size.add(&size_help);
        body.add(&size);
        let magnification = group("");
        let index = |p: &Settings| {
            usize::from(p.dock_style.zoom) + usize::from(p.dock_style.zoom && p.dock_style.wave)
        };
        let (choices, modes) = choice_row(
            "Magnify on Hover",
            &["Off", "Single Icon", "Wave"],
            index(&prefs),
            glib::clone!(@weak self as panel => move |index| panel.edit(|p| {
                p.dock_style.zoom = index != 0;
                p.dock_style.wave = index == 2;
            })),
        );
        magnification.add(&choices);
        form.magnification = modes.clone();
        let scale = pref::slider(
            &magnification,
            tr("Wave Size"),
            140..=220,
            5,
            prefs.dock_style.wave_size,
            "%",
            glib::clone!(@weak self as panel => move |v| panel.edit(|p| p.dock_style.wave_size = v)),
        );
        scale.set_widget_name("Wave Size");
        let wave_size = scale.parent().expect("slider row");
        form.scales.push((scale, |p| &mut p.dock_style.wave_size));
        magnification.add(&ui::paragraph(
            tr("Wave lifts nearby icons out of the Dock as you move the pointer. Reduce Motion turns off magnification."),
            "pref-help",
        ));
        body.add(&magnification);
        bar_zoom.show_all();
        magnification.show_all();
        bar_zoom.set_no_show_all(true);
        magnification.set_no_show_all(true);
        wave_size.set_no_show_all(true);
        let update = move |settings: &Settings| {
            let choice = &modes[index(settings)];
            if !choice.is_active() {
                choice.set_active(true);
            }
            bar_zoom.set_visible(!settings.dock);
            size_help.set_text(tr(if settings.dock {
                "The bar grows to fit larger icons and text. Taskbar and Dock keep their own appearance."
            } else {
                "The bar grows to fit larger icons and text. Choose Dock for Wave magnification."
            }));
            magnification.set_visible(settings.dock);
            wave_size.set_visible(settings.wave());
        };
        update(&prefs);
        form.changes.push(Box::new(update));
        body.add(&self.fonts(form, &prefs));
        (body, taskbar)
    }

    fn fonts(self: &Rc<Self>, form: &mut Form, prefs: &Settings) -> gtk::Box {
        let fonts = group(tr("Labels and Clock"));
        fonts.add(&self.family_picker(form, prefs));
        let size = pref::slider(
            &fonts,
            tr("Font Size"),
            11..=22,
            1,
            prefs.style().font_size,
            " px",
            glib::clone!(@weak self as panel => move |v| panel.edit(|p| p.look().font_size = v)),
        );
        size.set_widget_name("Font Size");
        form.scales.push((size, |p| &mut p.look().font_size));
        const WEIGHTS: [Weight; 3] = [Weight::Default, Weight::Regular, Weight::Bold];
        fonts.add(&form.choices(
            "Weight",
            &["Default", "Regular", "Bold"],
            prefs,
            |p| WEIGHTS.iter().position(|&w| w == p.style().font_weight).unwrap_or(0),
            glib::clone!(@weak self as panel => move |i| panel.edit(|p| p.look().font_weight = WEIGHTS[i])),
        ));
        fonts
    }

    fn behavior(self: &Rc<Self>, form: &mut Form) -> (gtk::Box, gtk::ComboBoxText) {
        let body = ui::vbox(14);
        let hide = group("");
        let row = ui::hbox(8);
        row.pack_start(&ui::label(tr("Visibility"), "pref-title"), true, true, 0);
        let policy = gtk::ComboBoxText::new();
        policy.set_size_request(252, 44);
        let widths = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        widths.add_widget(&policy);
        pref::scroll_page_first(&policy);
        policy.set_widget_name("Taskbar visibility");
        if let Some(accessible) = policy.accessible() {
            accessible.set_name(tr("Taskbar Visibility"));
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
            policy.append_text(tr(name));
        }
        let prefs = self.settings();
        let index = options
            .iter()
            .position(|(mode, _, _)| *mode == prefs.visibility)
            .unwrap_or(0);
        policy.set_active(Some(index as u32));
        let help = ui::paragraph(tr(options[index].2), "pref-help");
        policy.connect_changed(
            glib::clone!(@weak self as panel, @weak help => move |combo| {
                if let Some(i) = combo.active() {
                    let (mode, _, message) = options[i as usize];
                    panel.edit(|p| p.visibility = mode);
                    help.set_text(tr(message));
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
        let timing = group(tr("Hide and Reveal"));
        timing.set_spacing(5);
        let animation = self.animation_controls(&timing, form, &prefs);
        widths.add_widget(&animation);
        let mut add = |name, bounds, step, unit, field: Number| {
            let n = *field(&mut self.settings());
            let scale = pref::slider(
                &timing,
                tr(name),
                bounds,
                step,
                n,
                unit,
                glib::clone!(@weak self as panel => move |v| panel.edit(|p| *field(p) = v)),
            );
            scale.set_widget_name(name);
            form.scales.push((scale, field));
        };
        add("Hide Delay", 0..=2000, 50, " ms", |p| &mut p.hide_ms);
        add("Reveal Delay", 0..=600, 10, " ms", |p| &mut p.reveal_ms);
        add("Reveal Edge", 2..=14, 1, " px", |p| &mut p.hit_area);
        timing.add(&self.checks(form, &[("Group App Windows", |p| &mut p.group)]));
        body.add(&timing);
        let previews = group(tr("Window Previews"));
        let live = gtk::CheckButton::with_label(tr("Live Window Previews"));
        live.set_widget_name("panel-live-previews");
        live.style_context().add_class("pref-check");
        live.set_halign(gtk::Align::Start);
        live.set_active(self.live_previews());
        let hint = tr("Hover over a task or focus it to see a local thumbnail in an Aster login. Aster discards it when you leave. Reduce Motion shows a still image.");
        if let Some(info) = live.accessible() {
            info.set_description(hint);
        }
        live.connect_toggled(glib::clone!(@weak self as panel => move |button| {
            if button.is_mapped() {
                panel.edit(|p| p.live_previews = button.is_active());
            }
        }));
        previews.add(&live);
        previews.add(&ui::paragraph(hint, "pref-help"));
        form.switches.push((live, |p| &mut p.live_previews));
        body.add(&previews);
        let detection = if self.windows.supported() {
            "Aster checks windows on this display. Menus keep the panel visible."
        } else {
            "Hide When Covered checks the terminal drawer in this preview. A nested Aster desktop or Aster login also checks app windows."
        };
        body.add(&ui::paragraph(tr(detection), "pref-help"));
        (body, animation)
    }

    fn items(self: &Rc<Self>, form: &mut Form) -> gtk::Box {
        let body = ui::vbox(14);
        let add = |form: &mut Form, title: &str, flags: &[Flag]| {
            let group = group(tr(title));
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
            let section = group(tr("Windowed Preview"));
            let show = gtk::CheckButton::with_label(tr("Show Launched Apps"));
            show.set_widget_name("panel-preview-apps");
            show.style_context().add_class("pref-check");
            show.set_halign(gtk::Align::Start);
            show.set_active(self.settings().preview_apps);
            show.connect_toggled(glib::clone!(@weak self as panel => move |button| {
                if button.is_mapped() {
                    panel.edit(|p| p.preview_apps = button.is_active());
                }
            }));
            section.add(&show);
            form.switches.push((show, |p| &mut p.preview_apps));
            section.add(&ui::paragraph(tr("Show apps opened from Aster and mark running processes with a dot. Your desktop manages their windows. Turning this off clears temporary shortcuts and keeps your pins."), "pref-help"));
            body.add(&section);
        }
        let mut tray: Vec<Flag> = vec![
            ("System Monitor", |p| &mut p.system),
            ("Notifications", |p| &mut p.status),
            ("Settings Icon", |p| &mut p.tray_settings),
            ("Keyboard Shortcuts", |p| &mut p.keyboard),
            ("Clipboard", |p| &mut p.clipboard),
            ("Recycle Bin", |p| &mut p.trash),
        ];
        // The nested preview's exit button remains reachable even when a
        // real login has chosen to hide its Session & Power shortcut.
        if crate::session::standalone() {
            tray.push(("Session & Power", |p| &mut p.session));
        }
        add(form, "System Tray", &tray);
        let apps = group(tr("App Tray Icons"));
        apps.add(&self.checks(form, &[("Show App Icons", |p| &mut p.indicators)]));
        let indicators = crate::indicators::preferences(&self.indicators);
        apps.add(&indicators);
        body.add(&apps);
        add(
            form,
            "Clock",
            &[
                ("Clock", |p| &mut p.clock),
                ("Show Date", |p| &mut p.date),
                ("24-Hour Clock", |p| &mut p.hours24),
            ],
        );
        body.add(&ui::paragraph(tr("Drag apps and tools on the panel to reorder them for this workspace. Tray order is shared."),"pref-help"));
        body
    }

    fn checks(self: &Rc<Self>, form: &mut Form, flags: &[Flag]) -> gtk::Grid {
        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(12);
        // Narrow checkboxes make an off state visible and keep the rest
        // of each row from acting like an unlabeled clickable background.
        for (i, &(name, field)) in flags.iter().enumerate() {
            let check = gtk::CheckButton::with_label(tr(name));
            check.style_context().add_class("pref-check");
            check.set_widget_name(name);
            check.set_halign(gtk::Align::Start);
            check.set_hexpand(true);
            check.set_active(*field(&mut self.settings()));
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

fn panel_dimensions(p: &Settings) -> (f64, f64) {
    let look = p.style();
    let height = (f64::from(look.height) * 0.26).max(f64::from(look.size) * 0.24 + 4.);
    let gap = if p.dock {
        f64::from(look.gap) * 0.36
    } else {
        0.
    };
    (height, gap)
}

fn draw_panel(cr: &cairo::Context, w: f64, h: f64, p: Settings) {
    let look = p.style();
    let align = match look.align {
        Align::Left => 0.,
        Align::Center => 0.5,
        Align::Right => 1.,
    };
    let (height, gap) = panel_dimensions(&p);
    let icon = f64::from(look.size) * 0.24;
    let step = icon + 2. + f64::from(look.spacing) * 0.48 + if look.labels { 6. } else { 0. };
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
    // The dedicated hide/reveal sample has no headroom. Keep its icons
    // at rest and show the crest in the larger appearance diagram.
    let wave = p.wave() && h - height - gap >= icon * 1.4;
    for i in 0..count {
        let left = start + i as f64 * step;
        let (s, dx, dy) = if wave {
            let crest = super::wave::shape(
                (i as f64 - (count / 2) as f64) * step,
                step,
                icon,
                height,
                f64::from(look.wave_size) / 100.,
                1.,
            );
            (
                crest.size,
                crest.dx + (icon - crest.size) * 0.5,
                if p.top { crest.lift } else { -crest.lift },
            )
        } else if !p.wave() && look.zoom && i == count / 2 {
            (icon + 3., 0., 0.)
        } else {
            (icon, 0., 0.)
        };
        rounded(cr, left + dx, y + dy + (height - s) * 0.5, s, s, s * 0.28);
        if i == 0 {
            cr.set_source_rgb(1., 0.70, 0.55);
        } else {
            cr.set_source_rgb(0.82, 0.87, 0.96);
        }
        let _ = cr.fill();
        if look.labels {
            rounded(cr, left + icon + 1., y + height * 0.5 - 1., 4., 2., 1.);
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
