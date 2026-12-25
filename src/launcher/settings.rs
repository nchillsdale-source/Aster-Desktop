//! Every setting is directly actionable, with no nested preferences dialog.

use super::{Accent, Launcher, Panel, Preferences, SwitchPanel};
use gtk::{prelude::*, Orientation::Horizontal, Orientation::Vertical};
use std::rc::Rc;

const TONES: [Accent; 4] = [Accent::Apricot, Accent::Sky, Accent::Mint, Accent::Lilac];

pub(super) fn build(launcher: &Launcher, switch: SwitchPanel) -> gtk::Widget {
    let root = gtk::Box::new(Vertical, 10);
    root.set_size_request(448, -1);
    let prefs = launcher.prefs.borrow();
    root.style_context().add_class(prefs.accent.class());

    let heading = gtk::Box::new(Horizontal, 8);
    let title = gtk::Label::new(Some("Start menu"));
    title.style_context().add_class("launch-title");
    heading.pack_start(&title, false, false, 0);
    let done = gtk::Button::with_label("Done");
    done.style_context().add_class("launch-done");
    done.connect_clicked(glib::clone!(@strong switch => move |_| switch(Panel::Menu)));
    heading.pack_end(&done, false, false, 0);
    root.add(&heading);

    let note = gtk::Label::new(None);
    note.style_context().add_class("launch-note");
    save_status(&note, &prefs);

    // All two-way choices have the same control, spacing, and keyboard model.
    // These setters operate on data alone, keeping GTK out of Preferences.
    type Pair = (
        &'static str,
        [&'static str; 2],
        bool,
        fn(&mut Preferences, bool),
    );
    let options: [Pair; 5] = [
        ("Layout", ["List", "Grid"], prefs.grid, |p, v| p.grid = v),
        ("Spacing", ["Roomy", "Compact"], prefs.compact, |p, v| {
            p.compact = v
        }),
        (
            "Search field",
            ["Top", "Bottom"],
            prefs.search_bottom,
            |p, v| p.search_bottom = v,
        ),
        (
            "Open to",
            ["All apps", "Favorites"],
            prefs.open_favorites,
            |p, v| p.open_favorites = v,
        ),
        (
            "After launch",
            ["Close menu", "Stay open"],
            prefs.keep_open,
            |p, v| p.keep_open = v,
        ),
    ];
    for (name, labels, active, set) in options {
        let row = choices(
            name,
            &labels,
            usize::from(active),
            glib::clone!(
                @weak prefs.workspace as _current, @strong launcher, @weak note => move |selected| {
                    launcher.edit(|p| set(p, selected == 1));
                    save_status(&note, &launcher.prefs.borrow());
                }
            ),
        );
        root.add(&row);
    }

    let current = TONES.iter().position(|&a| a == prefs.accent).unwrap_or(0);
    let accents = choices(
        "Accent",
        &["Apricot", "Sky", "Mint", "Lilac"],
        current,
        glib::clone!(
            @weak prefs.workspace as _current, @strong launcher, @weak root, @weak note => move |selected| {
                let accent = TONES[selected];
                let style = root.style_context();
                style.remove_class(launcher.prefs.borrow().accent.class());
                style.add_class(accent.class());
                launcher.edit(|p| p.accent = accent);
                save_status(&note, &launcher.prefs.borrow());
            }
        ),
    );
    root.add(&accents);

    let footer = gtk::Box::new(Horizontal, 6);
    footer.pack_start(&note, false, false, 0);
    let reset = gtk::Button::with_label("Reset defaults");
    reset.set_tooltip_text(Some("Restore the menu settings and keep your favorites"));
    reset.connect_clicked(
        glib::clone!(@weak prefs.workspace as _current, @strong launcher => move |_| {
            launcher.edit(Preferences::reset);
            switch(Panel::Settings);
        }),
    );
    footer.pack_end(&reset, false, false, 0);
    root.add(&footer);
    glib::idle_add_local_once(
        glib::clone!(@weak prefs.workspace as _current, @weak done => move || done.grab_focus()),
    );
    root.upcast()
}

fn save_status(note: &gtk::Label, prefs: &Preferences) {
    if prefs.unsaved {
        note.set_text("Couldn’t save to disk");
        note.style_context().add_class("launch-error");
    } else {
        note.set_text("Changes save automatically");
        note.style_context().remove_class("launch-error");
    }
}

/// GTK radio groups retain native arrow-key and accessibility behavior even
/// when styled as a segmented control. Set initial state *before* binding its
/// signal, since just opening Settings must never cause a configuration write.
fn choices(
    name: &str,
    labels: &[&str],
    selected: usize,
    change: impl Fn(usize) + 'static,
) -> gtk::Box {
    let row = gtk::Box::new(Horizontal, 8);
    row.pack_start(&gtk::Label::new(Some(name)), false, false, 0);
    let group = gtk::Box::new(Horizontal, 2);
    group.set_homogeneous(true);
    group.set_size_request(292, -1);
    group.style_context().add_class("launch-segments");

    let change = Rc::new(change);
    let mut first: Option<gtk::RadioButton> = None;
    for (i, label) in labels.iter().enumerate() {
        let item = gtk::RadioButton::with_label(label);
        if let Some(leader) = &first {
            item.join_group(Some(leader));
        } else {
            first = Some(item.clone());
        }
        item.set_mode(false);
        item.style_context().add_class("launch-choice");
        item.set_active(i == selected);
        if let Some(accessible) = item.accessible() {
            accessible.set_name(&format!("{name}, {label}"));
        }
        item.connect_toggled(glib::clone!(@strong change => move |button| {
            if button.is_active() {
                change(i);
            }
        }));
        group.add(&item);
    }
    row.pack_end(&group, false, false, 0);
    row
}
