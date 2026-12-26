//! Display the same live choices inside Settings and in the right-click
//! editor. The diagram uses the real menu's layout without discovering or
//! launching applications. Only the standalone form has a Done button.

use super::{browser, Accent, Callback, Launcher, Preferences};
use crate::ui::{
    self,
    preferences::{self as pref, choices, group, rounded},
};
use gtk::prelude::*;
use std::cell::Cell;

const TONES: [Accent; 4] = [Accent::Apricot, Accent::Sky, Accent::Mint, Accent::Lilac];

/// Monitor just the settings shown on this page. A minimized editor can
/// outlive a change made through a second editor for the same workspace.
fn values(p: &Preferences) -> ([bool; 5], Accent) {
    (
        [
            p.grid,
            p.compact,
            p.search_bottom,
            p.open_favorites,
            p.keep_open,
        ],
        p.accent,
    )
}

pub(super) fn build(
    launcher: &Launcher,
    finish: Option<Callback>,
    reload: Callback,
    restore_focus: bool,
) -> gtk::Widget {
    let root = ui::vbox(12);
    root.set_widget_name("start-preferences");
    let prefs = launcher.prefs.borrow();
    root.style_context().add_class(prefs.accent.class());
    let fields = ui::vbox(12);
    let layout = group("");
    let line = ui::hbox(14);
    let preview = pref::preview(
        "start-preview",
        "Preview Start layout and accent",
        glib::clone!(@strong launcher => move |cr, w, h| draw_menu(cr, w, h, &launcher.prefs.borrow())),
    );
    let placement = ui::vbox(8);
    line.pack_start(&preview, true, true, 0);
    line.pack_start(&placement, true, true, 0);
    layout.add(&line);
    fields.add(&layout);
    let behavior = group("");
    fields.add(&behavior);
    let note = ui::short("", "pref-help", 34);
    save_status(&note, &prefs);
    type Pair = (
        &'static str,
        [&'static str; 2],
        fn(&mut Preferences) -> &mut bool,
    );
    let options: [Pair; 5] = [
        ("Layout", ["List", "Grid"], |p| &mut p.grid),
        ("Spacing", ["Roomy", "Compact"], |p| &mut p.compact),
        ("Search Field", ["Top", "Bottom"], |p| &mut p.search_bottom),
        ("Open To", ["All Apps", "Favorites"], |p| {
            &mut p.open_favorites
        }),
        ("After Launch", ["Close Menu", "Stay Open"], |p| {
            &mut p.keep_open
        }),
    ];
    let (enabled, accent) = values(&prefs);
    for (index, (name, labels, field)) in options.into_iter().enumerate() {
        let (row, active) = pref::choice_row(
            name,
            &labels,
            usize::from(enabled[index]),
            glib::clone!(@weak prefs.workspace as _current, @strong launcher, @weak preview, @weak note => move |selected| {
                launcher.edit(|p| *field(p) = selected == 1);
                save_status(&note, &launcher.prefs.borrow());
                preview.queue_draw();
            }),
        );
        if restore_focus && index == 0 {
            glib::idle_add_local_once(glib::clone!(@weak active => move || {
                if active.is_mapped() {
                    active.grab_focus();
                }
            }));
        }
        if index < 3 {
            placement.add(&row);
        } else {
            behavior.add(&row);
        }
    }
    let current = TONES.iter().position(|&a| a == accent).unwrap_or(0);
    let accents = choices(
        "Accent",
        &["Apricot", "Sky", "Mint", "Lilac"],
        current,
        glib::clone!(@weak prefs.workspace as _current, @strong launcher, @weak root, @weak preview, @weak note => move |index| {
            let accent = TONES[index];
            let style = root.style_context();
            style.remove_class(launcher.prefs.borrow().accent.class());
            style.add_class(accent.class());
            launcher.edit(|p| p.accent = accent);
            save_status(&note, &launcher.prefs.borrow());
            preview.queue_draw();
        }),
    );
    accents.style_context().add_class("launch-tones");
    behavior.add(&accents);
    let footer = ui::hbox(8);
    footer.pack_start(&note, true, true, 0);
    let reset = ui::button("Reset Defaults", "secondary");
    reset.set_tooltip_text(Some(
        "Restore menu settings and keep favorites, pins and ordering",
    ));
    reset.connect_clicked(glib::clone!(@weak prefs.workspace as _current, @strong launcher, @strong reload => move |button| {
        if button.is_mapped() {
            launcher.edit(Preferences::reset);
            reload();
        }
    }));
    footer.add(&reset);
    let seen = std::rc::Rc::new(Cell::new(values(&prefs)));
    root.connect_unmap(glib::clone!(@strong launcher, @strong seen => move |_| {
        seen.set(values(&launcher.prefs.borrow()));
    }));
    root.connect_map(glib::clone!(@strong launcher => move |root| {
        if seen.get() != values(&launcher.prefs.borrow()) {
            glib::idle_add_local_once(glib::clone!(@weak root, @strong reload => move || {
                if root.is_mapped() { reload(); }
            }));
        }
    }));
    if let Some(finish) = finish {
        let done = ui::button("Done", "primary");
        done.set_tooltip_text(Some("Return to Start"));
        done.connect_clicked(
            glib::clone!(@weak prefs.workspace as _current => move |b| if b.is_mapped() { finish() }),
        );
        footer.add(&done);
        root.pack_start(&ui::scroll(&fields), true, true, 0);
        root.add(&footer);
        let head = ui::window::header("Start Menu", "aster-apps", "Close Start Settings");
        ui::window::wrap(&head, &root).upcast()
    } else {
        root.add(&fields);
        root.add(&footer);
        root.upcast()
    }
}

fn save_status(note: &gtk::Label, prefs: &Preferences) {
    if prefs.unsaved {
        note.set_text("Couldn’t save to disk");
        note.style_context().add_class("launch-error");
    } else {
        note.set_text("Saves automatically");
        note.style_context().remove_class("launch-error");
    }
    note.set_tooltip_text(Some(&note.text()));
}

fn draw_menu(cr: &cairo::Context, w: f64, h: f64, p: &Preferences) {
    pref::backdrop(cr, w, h);
    let (cols, rows) = browser::menu_shape(p);
    let (r, g, b) = match p.accent {
        Accent::Apricot => (255, 179, 139),
        Accent::Sky => (149, 199, 255),
        Accent::Mint => (136, 225, 192),
        Accent::Lilac => (197, 176, 255),
    };
    let accent = || {
        cr.set_source_rgb(
            f64::from(r) / 255.,
            f64::from(g) / 255.,
            f64::from(b) / 255.,
        )
    };
    let width = (w - 18.).min(h * 1.2);
    let left = (w - width) / 2.;
    rounded(cr, left, 6., width, h - 12., 6.);
    cr.set_source_rgb(0.10, 0.12, 0.16);
    let _ = cr.fill();
    let x = left + 7.;
    let inner = width - 14.;
    let search = if p.search_bottom { h - 22. } else { 12. };
    let top = if p.search_bottom { 12. } else { 27. };
    accent();
    rounded(cr, x, search, inner, 10., 3.);
    cr.set_line_width(1.1);
    let _ = cr.stroke();
    rounded(cr, x + 3., search + 3., 4., 4., 2.);
    let _ = cr.fill();
    rounded(
        cr,
        x + if p.open_favorites { inner * 0.5 } else { 0. },
        top,
        inner * 0.40,
        3.,
        1.5,
    );
    let _ = cr.fill();
    let cell_w = inner / cols as f64;
    let cell_h = (h - 47.) / rows as f64;
    let side = (cell_h * 0.54).min(cell_w * 0.5);
    for i in 0..(cols * rows) {
        let x = x + (i % cols) as f64 * cell_w;
        let y = top + 9. + (i / cols) as f64 * cell_h;
        let left = if p.grid { x + (cell_w - side) / 2. } else { x };
        if i == 0 {
            accent();
        } else {
            cr.set_source_rgb(0.69, 0.75, 0.85);
        }
        rounded(cr, left, y, side, side, side * 0.25);
        let _ = cr.fill();
        if !p.grid {
            rounded(
                cr,
                x + side + 4.,
                y + side * 0.3,
                inner * (0.42 + (i % 3) as f64 * 0.11),
                2.,
                1.,
            );
            let _ = cr.fill();
        }
    }
}
