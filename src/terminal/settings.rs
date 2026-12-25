//! Preview font, opacity and drawer layout changes for all terminal tabs.
//! Anchor the popover to the workspace so resizing the drawer cannot pull
//! a slider away from the pointer.
//!
//! Treat dismissal as the save point. Compare appearance and geometry with
//! their opening values separately to avoid rewriting an unchanged section
//! on every slider movement.

use super::appearance::{DEFAULT_FAMILY, FONT_SIZES};
use super::{Appearance, Geometry, Inner};
use crate::config;
use gtk::prelude::*;
use pango::prelude::FontFamilyExt;
use std::{ops::RangeInclusive, rc::Rc};

fn row(body: &gtk::Box, name: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_width_chars(10);
    label.set_mnemonic_widget(Some(control));
    row.pack_start(&label, false, false, 0);
    row.pack_start(control, true, true, 0);
    body.add(&row);
    row
}

fn slider(
    body: &gtk::Box,
    name: &str,
    range: RangeInclusive<u8>,
    initial: u8,
    unit: &'static str,
    update: impl Fn(u8) + 'static,
) -> gtk::Scale {
    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        f64::from(*range.start()),
        f64::from(*range.end()),
        1.0,
    );
    scale.set_draw_value(false);
    scale.set_value(initial.into());
    scale.set_width_request(145);
    scale.set_round_digits(0);
    scale.set_tooltip_text(Some(name));
    let value = gtk::Label::new(Some(&format!("{initial}{unit}")));
    value.set_xalign(1.0);
    value.set_width_chars(5);
    value.style_context().add_class("slider-value");
    row(body, name, &scale).pack_end(&value, false, false, 0);
    scale.connect_value_changed(move |scale| {
        let current = scale.value().round() as u8;
        value.set_text(&format!("{current}{unit}"));
        update(current);
    });
    scale
}

/// Ask GTK for the local fixed-width fonts only when the gear is opened.
/// The generic family stays first and works even without any installed list.
fn font_picker(body: &gtk::Box, selected: &str) -> gtk::ComboBoxText {
    let picker = gtk::ComboBoxText::new();
    picker.set_widget_name("terminal-font-family");
    picker.set_tooltip_text(Some("Monospace font"));
    for cell in picker.cells() {
        if let Ok(text) = cell.downcast::<gtk::CellRendererText>() {
            text.set_ellipsize(pango::EllipsizeMode::End);
            text.set_max_width_chars(22);
        }
    }
    let mut families: Vec<_> = body
        .pango_context()
        .list_families()
        .into_iter()
        .filter(|family| family.is_monospace())
        .map(|family| family.name())
        .filter(|name| !name.eq_ignore_ascii_case(DEFAULT_FAMILY))
        .collect();
    families.sort_unstable();
    families.dedup();
    picker.append(Some(DEFAULT_FAMILY), DEFAULT_FAMILY);
    for name in families {
        picker.append(Some(&name), &name);
    }
    if !picker.set_active_id(Some(selected)) {
        // A font can disappear between sessions. Preserve the user's saved
        // choice and identify Pango's fallback until they select another.
        picker.append(Some(selected), &format!("{selected} (fallback)"));
        picker.set_active_id(Some(selected));
    }
    row(body, "Font", &picker);
    picker
}

pub(super) fn edit(inner: &Rc<Inner>) {
    let popup = inner.popover(210);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_margin(14);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let heading = gtk::Label::new(Some("Terminal settings"));
    heading.style_context().add_class("layout-heading");
    let reset = gtk::Button::with_label("Reset");
    reset.set_tooltip_text(Some("Restore default font, opacity and layout"));
    header.pack_start(&heading, false, false, 0);
    header.pack_end(&reset, false, false, 0);
    body.add(&header);

    let saved = inner.appearance.borrow().clone();
    let picker = font_picker(&body, &saved.font_family);
    let weak = Rc::downgrade(inner);
    picker.connect_changed(move |picker| {
        if let (Some(inner), Some(family)) = (weak.upgrade(), picker.active_id()) {
            inner.preview(|s| s.font_family = family.to_string());
        }
    });
    let weak = Rc::downgrade(inner);
    let size = slider(
        &body,
        "Font size",
        FONT_SIZES,
        saved.font_size,
        " pt",
        move |value| {
            if let Some(inner) = weak.upgrade() {
                inner.preview(|s| s.font_size = value);
            }
        },
    );
    size.set_widget_name("terminal-font-size");
    let weak = Rc::downgrade(inner);
    let opacity = slider(
        &body,
        "Opacity",
        0..=100,
        saved.opacity,
        "%",
        move |value| {
            if let Some(inner) = weak.upgrade() {
                inner.preview(|s| s.opacity = value);
            }
        },
    );
    opacity.set_widget_name("terminal-opacity");
    opacity.set_tooltip_text(Some("Background opacity · 0% transparent · 100% solid"));
    body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let initial = inner.geometry.get();
    let position = |name, minimum, field: fn(&mut Geometry) -> &mut u8| {
        let weak = Rc::downgrade(inner);
        let value = *field(&mut inner.geometry.get());
        slider(&body, name, minimum..=100, value, "%", move |percent| {
            if let Some(inner) = weak.upgrade() {
                let mut layout = inner.geometry.get();
                *field(&mut layout) = percent;
                inner.geometry.set(layout);
                inner.notebook.queue_resize();
            }
        })
    };
    let width = position("Width", 25, |g| &mut g.width);
    let height = position("Height", 20, |g| &mut g.height);
    let horizontal = position("Horizontal", 0, |g| &mut g.horizontal);
    let vertical = position("Vertical", 0, |g| &mut g.vertical);
    horizontal.set_tooltip_text(Some("0% left · 50% center · 100% right"));
    vertical.set_tooltip_text(Some("0% top · 50% middle · 100% bottom"));
    reset.connect_clicked(move |_| {
        let appearance = Appearance::default();
        picker.set_active_id(Some(&appearance.font_family));
        size.set_value(appearance.font_size.into());
        opacity.set_value(appearance.opacity.into());
        let default = Geometry::default();
        width.set_value(default.width.into());
        height.set_value(default.height.into());
        horizontal.set_value(default.horizontal.into());
        vertical.set_value(default.vertical.into());
    });

    let done = gtk::Button::with_label("Done");
    done.style_context().add_class("layout-done");
    body.add(&done);
    done.connect_clicked(glib::clone!(@weak popup => move |_| popup.popdown()));
    // Keep previewing on every change, but only save each changed section
    // once when the user dismisses the popup (Done, Escape or click outside).
    let weak = Rc::downgrade(inner);
    popup.connect_closed(move |_| {
        if let Some(inner) = weak.upgrade() {
            let current = inner.geometry.get();
            if current != initial {
                if let Err(error) = config::save("terminal", &current) {
                    eprintln!("Could not save terminal layout: {error}");
                }
            }
            let appearance = inner.appearance.borrow();
            if *appearance != saved {
                if let Err(error) = config::save("terminal-appearance", &*appearance) {
                    eprintln!("Could not save terminal appearance: {error}");
                }
            }
        }
    });
    inner.open_popup(&popup, &body);
}
