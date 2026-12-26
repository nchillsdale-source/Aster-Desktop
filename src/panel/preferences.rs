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

type Flag = (&'static str, fn(&mut Settings) -> &mut bool);
type Number = fn(&mut Settings) -> &mut i32;

impl Panel {
    pub fn preferences_window(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        self.preferences(Some(close))
    }

    pub fn preferences(self: &Rc<Self>, close: Option<Rc<dyn Fn()>>) -> gtk::Widget {
        let root = ui::vbox(14);
        root.style_context().add_class("panel-preferences");
        let slot = ui::vbox(12);
        self.mount(&slot);
        // A minimized editor can outlive a visit to the other settings
        // surface. Rebind only when that other surface changed something.
        let seen = Rc::new(Cell::new(self.settings.get()));
        root.connect_unmap(glib::clone!(@weak self as panel, @strong seen => move |_| {
            seen.set(panel.settings.get());
            panel.flush();
        }));
        root.connect_map(glib::clone!(@weak self as panel, @weak slot => move |_| {
            if seen.get() != panel.settings.get() {
                panel.mount(&slot);
            }
        }));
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
        let reset = ui::button("Reset defaults", "secondary");
        reset.set_tooltip_text(Some(
            "Reset both layouts and shared settings. Keep pins and ordering.",
        ));
        reset.connect_clicked(
            glib::clone!(@weak self as panel, @weak slot => move |button| {
                if button.is_mapped() {
                    panel.edit(|settings| *settings = Settings::default());
                    panel.mount(&slot);
                }
            }),
        );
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
                "Close Taskbar & Dock settings",
            );
            ui::window::wrap(&head, &root).upcast()
        } else {
            root.add(&slot);
            root.add(&foot);
            root.upcast()
        }
    }

    fn mount(self: &Rc<Self>, slot: &gtk::Box) {
        let restore = slot.focus_child().is_some();
        for child in slot.children() {
            slot.remove(&child);
        }
        let pages = gtk::Stack::new();
        pages.set_homogeneous(false);
        pages.set_transition_type(gtk::StackTransitionType::None);
        let names = ["Appearance", "Behavior", "Items"];
        let (appearance, layout) = self.appearance(slot);
        pages.add_named(&appearance, names[0]);
        pages.add_named(&self.behavior(), names[1]);
        pages.add_named(&self.items(), names[2]);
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
        // Changing between layouts replaces controls with their independent
        // values. A keyboard user should stay on the layout selector.
        if restore {
            layout.grab_focus();
        }
    }

    fn appearance(self: &Rc<Self>, slot: &gtk::Box) -> (gtk::Box, gtk::RadioButton) {
        let body = ui::vbox(14);
        let prefs = self.settings.get();
        let look = prefs.style();
        let placement = group("");
        let line = ui::hbox(14);
        let preview = pref::preview(
            "panel-preview",
            "Panel position and size",
            glib::clone!(@weak self as panel => move |cr, w, h| draw_layout(cr, w, h, panel.settings.get())),
        );
        let fields = ui::vbox(8);
        let (layout, selected) = pref::choice_row(
            "Layout",
            &["Taskbar", "Dock"],
            usize::from(prefs.dock),
            glib::clone!(@weak self as panel, @weak slot => move |index| {
                panel.edit(|p| p.dock = index == 1);
                // Rebuild after GTK finishes toggling the radio group. The
                // new controls must read the other layout's independent look.
                glib::idle_add_local_once(glib::clone!(@weak panel, @weak slot => move || panel.mount(&slot)));
            }),
        );
        fields.add(&layout);
        fields.add(&choices(
            "Screen edge",
            &["Bottom", "Top"],
            usize::from(prefs.top),
            glib::clone!(@weak self as panel, @weak preview => move |i| {
                panel.edit(|p| p.top = i == 1);
                preview.queue_draw();
            }),
        ));
        let positions = [Align::Left, Align::Center, Align::Right];
        let align = positions.iter().position(|&p| p == look.align).unwrap_or(0);
        fields.add(&choices(
            "Alignment",
            &["Left", "Center", "Right"],
            align,
            glib::clone!(@weak self as panel, @weak preview => move |i| {
                panel.edit(|p| p.look().align = positions[i]);
                preview.queue_draw();
            }),
        ));
        line.pack_start(&preview, true, true, 0);
        line.pack_start(&fields, true, true, 0);
        placement.add(&line);
        body.add(&placement);
        let size = group("Size and appearance");
        size.set_spacing(4);
        let add = |name, bounds, unit, field: Number| {
            let n = *field(&mut self.settings.get());
            pref::slider(
                &size,
                name,
                bounds,
                1,
                n,
                unit,
                glib::clone!(@weak self as panel, @weak preview => move |v| {
                    panel.edit(|p| *field(p) = v);
                    preview.queue_draw();
                }),
            );
        };
        add("Icon size", 16..=40, " px", |p| &mut p.look().size);
        add("Icon spacing", 0..=12, " px", |p| &mut p.look().spacing);
        add("Opacity", 35..=100, "%", |p| &mut p.look().opacity);
        if prefs.dock {
            add("Screen gap", 0..=30, " px", |p| &mut p.look().gap);
        }
        size.add(&self.checks(
            &[
                ("Show labels", |p| &mut p.look().labels),
                ("Magnify on hover", |p| &mut p.look().zoom),
            ],
            Some(&preview),
        ));
        body.add(&size);
        (body, selected)
    }

    fn behavior(self: &Rc<Self>) -> gtk::Box {
        let body = ui::vbox(14);
        let hide = group("");
        let row = ui::hbox(8);
        row.pack_start(&ui::label("Visibility", "pref-title"), true, true, 0);
        let policy = gtk::ComboBoxText::new();
        policy.set_width_request(252);
        policy.set_widget_name("Taskbar visibility");
        if let Some(accessible) = policy.accessible() {
            accessible.set_name("Taskbar visibility");
        }
        let options = [
            (
                Visibility::Always,
                "Always visible",
                "Reserve room along the edge for the panel.",
            ),
            (
                Visibility::Auto,
                "Auto-hide",
                "Hide when the pointer leaves. Touch the screen edge to reveal.",
            ),
            (
                Visibility::Dodge,
                "Hide when covered",
                "Hide when any window overlaps the panel.",
            ),
            (
                Visibility::DodgeActive,
                "Hide for the active window",
                "Hide only when the focused window overlaps the panel.",
            ),
            (
                Visibility::Maximized,
                "Hide when maximized",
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
        hide.add(&row);
        hide.add(&help);
        body.add(&hide);
        let timing = group("Hide and reveal");
        timing.set_spacing(5);
        let add = |name, bounds, step, unit, field: Number| {
            let n = *field(&mut self.settings.get());
            pref::slider(
                &timing,
                name,
                bounds,
                step,
                n,
                unit,
                glib::clone!(@weak self as panel => move |v| panel.edit(|p| *field(p) = v)),
            );
        };
        add("Hide delay", 0..=2000, 50, " ms", |p| &mut p.hide_ms);
        add("Reveal delay", 0..=600, 10, " ms", |p| &mut p.reveal_ms);
        add("Reveal edge", 2..=14, 1, " px", |p| &mut p.hit_area);
        timing.add(&self.checks(
            &[
                ("Slide animation", |p| &mut p.animate),
                ("Group app windows", |p| &mut p.group),
            ],
            None,
        ));
        body.add(&timing);
        let detection = if self.windows.supported() {
            "Aster checks windows on this display. Menus keep the panel visible."
        } else {
            "This preview detects the terminal drawer. A nested Aster desktop or Aster login also detects app windows."
        };
        body.add(&ui::paragraph(detection, "pref-help"));
        body
    }

    fn items(self: &Rc<Self>) -> gtk::Box {
        let body = ui::vbox(14);
        let add = |title: &str, flags: &[Flag]| {
            let group = group(title);
            group.add(&self.checks(flags, None));
            body.add(&group);
        };
        add(
            "Apps and tools",
            &[
                ("Search apps", |p| &mut p.search),
                ("Projects", |p| &mut p.projects),
                ("Agents", |p| &mut p.agents),
                ("Terminal", |p| &mut p.terminal),
                ("Assistant", |p| &mut p.assistant),
                ("Widgets", |p| &mut p.widgets),
                ("Lumen files", |p| &mut p.files),
            ],
        );
        add(
            "System tray",
            &[
                ("Clipboard", |p| &mut p.clipboard),
                ("Recycle bin", |p| &mut p.trash),
                ("System & notifications", |p| &mut p.status),
                ("Keyboard shortcuts", |p| &mut p.keyboard),
            ],
        );
        add(
            "Clock",
            &[
                ("Clock", |p| &mut p.clock),
                ("Show date", |p| &mut p.date),
                ("24-hour clock", |p| &mut p.hours24),
            ],
        );
        body.add(&ui::paragraph("Drag apps and tools on the panel to reorder them for this workspace. Tray order is shared.","pref-help"));
        body
    }

    fn checks(self: &Rc<Self>, flags: &[Flag], preview: Option<&gtk::DrawingArea>) -> gtk::Grid {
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
            let preview = preview.map(|p| p.downgrade());
            check.connect_toggled(glib::clone!(@weak self as panel => move |button| {
                if !button.is_mapped() { return; }
                panel.edit(|p| *field(p) = button.is_active());
                if let Some(image) = preview.as_ref().and_then(|p| p.upgrade()) {
                    image.queue_draw();
                }
            }));
            grid.attach(&check, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        grid
    }
}

/// A diagram shows the requested layout even when the current desktop
/// must temporarily collapse its labels or spacing to fit a small screen.
fn draw_layout(cr: &cairo::Context, w: f64, h: f64, p: Settings) {
    pref::backdrop(cr, w, h);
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
