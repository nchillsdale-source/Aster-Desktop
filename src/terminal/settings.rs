//! Preview font, opacity and drawer layout changes for all terminal tabs.
//! Anchor the popover to the workspace so resizing the drawer cannot pull
//! a slider away from the pointer.
//!
//! The drawer gear and Aster Settings share the controls below. Apply edits
//! immediately and write each changed section once when the user leaves.

use super::appearance::{DEFAULT_FAMILY, FONT_SIZES};
use super::{Appearance, Geometry, Inner};
mod preview;
use crate::{
    config,
    locale::tr,
    ui::{self, preferences as pref},
};
use gtk::prelude::*;
use pango::prelude::FontFamilyExt;
use std::{ops::RangeInclusive, rc::Rc};

pub(super) type Form = dyn Fn(&Appearance, Geometry);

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
    embedded: bool,
    update: impl Fn(u8) + 'static,
) -> gtk::Scale {
    if embedded {
        return pref::slider(
            body,
            name,
            i32::from(*range.start())..=i32::from(*range.end()),
            1,
            i32::from(initial),
            unit,
            move |n| update(n as u8),
        );
    }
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

/// Ask GTK for local fixed-width fonts only when settings are opened.
/// The generic family stays first and works even without any installed list.
fn font_picker(body: &gtk::Box, selected: &str, embedded: bool) -> gtk::ComboBoxText {
    let picker = gtk::ComboBoxText::new();
    picker.set_widget_name("terminal-font-family");
    picker.set_tooltip_text(Some(tr("Monospace Font")));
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
        picker.append(Some(selected), &format!("{selected} ({})", tr("fallback")));
        picker.set_active_id(Some(selected));
    }
    if embedded {
        let line = ui::hbox(8);
        let title = ui::label(tr("Font"), "pref-caption");
        title.set_width_request(100);
        title.set_mnemonic_widget(Some(&picker));
        line.add(&title);
        line.pack_start(&picker, true, true, 0);
        body.add(&line);
    } else {
        row(body, tr("Font"), &picker);
    }
    picker
}

pub(super) fn edit(inner: &Rc<Inner>, button: &gtk::Button) {
    let popup = inner.popover(button);
    popup.set_widget_name("terminal-settings-popover");
    let body = controls(inner, Some(&popup));
    inner.open_popup(&popup, &body);
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class("layout-heading");
    label
}

pub(super) fn controls(inner: &Rc<Inner>, popup: Option<&gtk::Popover>) -> gtk::Box {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.style_context().add_class("terminal-layout");
    body.set_widget_name("terminal-preferences");
    let embedded = popup.is_none();
    let reset = ui::button(
        if embedded {
            tr("Reset Defaults")
        } else {
            tr("Reset")
        },
        if embedded {
            "secondary"
        } else {
            "layout-reset"
        },
    );
    reset.set_widget_name("terminal-reset");
    reset.set_tooltip_text(Some(tr("Restore default font, opacity and layout")));
    let appearance = if embedded {
        body.style_context().add_class("terminal-form");
        body.set_spacing(14);
        body.set_hexpand(true);
        body.set_valign(gtk::Align::Start);
        pref::group(tr("Appearance"))
    } else {
        // The drawer is already live behind the compact gear popover.
        // Keep its controls aligned to the original click while resizing.
        body.set_margin(14);
        let header = ui::hbox(10);
        header.pack_start(&heading(tr("Terminal Settings")), false, false, 0);
        header.pack_end(&reset, false, false, 0);
        body.add(&header);
        // The attached strip lies near the middle of the display. Reserve
        // room for the popover arrow, heading, margins and Done on either
        // side of it. Only the form scrolls at larger text sizes or when
        // there is little room, so its exit is always in reach.
        let form = ui::vbox(6);
        form.set_widget_name("terminal-settings-form");
        let scroll = ui::scroll(&form);
        let room = popup
            .and_then(|popup| {
                let anchor = popup.pointing_to()?;
                let below = popup.relative_to()?.allocated_height() - anchor.y() - anchor.height();
                Some(anchor.y().max(below))
            })
            .unwrap_or(480);
        scroll.set_propagate_natural_width(true);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height((room - 148).clamp(64, 356));
        body.add(&scroll);
        form
    };
    let current = inner.appearance.borrow().clone();
    let picker = font_picker(&appearance, &current.font_family, embedded);
    let weak = Rc::downgrade(inner);
    picker.connect_changed(move |picker| {
        if let (Some(inner), Some(family)) = (weak.upgrade(), picker.active_id()) {
            inner.preview(|s| s.font_family = family.to_string());
        }
    });
    let weak = Rc::downgrade(inner);
    let size = slider(
        &appearance,
        tr("Font Size"),
        FONT_SIZES,
        current.font_size,
        " pt",
        embedded,
        move |value| {
            if let Some(inner) = weak.upgrade() {
                inner.preview(|s| s.font_size = value);
            }
        },
    );
    size.set_widget_name("terminal-font-size");
    let weak = Rc::downgrade(inner);
    let opacity = slider(
        &appearance,
        tr("Opacity"),
        0..=100,
        current.opacity,
        "%",
        embedded,
        move |value| {
            if let Some(inner) = weak.upgrade() {
                inner.preview(|s| s.opacity = value);
            }
        },
    );
    opacity.set_widget_name("terminal-opacity");
    opacity.set_tooltip_text(Some(tr("Background opacity · 0% transparent · 100% solid")));
    let dimensions = if embedded {
        let sample = preview::sample(inner, &picker, &size, &opacity);
        appearance.add(&sample);
        appearance.reorder_child(&sample, 1);
        body.add(&appearance);
        ui::vbox(6)
    } else {
        appearance.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        appearance
    };
    let attached = gtk::CheckButton::with_label(tr("Attach to Top"));
    attached.set_widget_name("terminal-attached");
    attached.set_active(inner.geometry.get().attached());
    attached.set_tooltip_text(Some(tr("Attach or Detach Terminal  ·  Ctrl+Shift+D")));
    let attachment = ui::hbox(8);
    attachment.pack_start(&attached, true, true, 0);
    attachment.pack_end(&ui::label("Ctrl+Shift+D", "slider-value"), false, false, 0);
    if !embedded {
        dimensions.add(&attachment);
    }
    let position = |name, minimum, field: fn(&mut Geometry) -> &mut u8| {
        let weak = Rc::downgrade(inner);
        let value = *field(&mut inner.geometry.get());
        slider(
            &dimensions,
            name,
            minimum..=100,
            value,
            "%",
            embedded,
            move |percent| {
                if let Some(inner) = weak.upgrade() {
                    let mut layout = inner.geometry.get();
                    *field(&mut layout) = percent;
                    inner.set_geometry(layout);
                }
            },
        )
    };
    let width = position(tr("Width"), 25, |g| &mut g.width);
    let height = position(tr("Height"), 20, |g| &mut g.height);
    let horizontal = position(tr("Horizontal"), 0, |g| &mut g.horizontal);
    let vertical = position(tr("Vertical"), 0, |g| &mut g.vertical);
    width.set_widget_name("terminal-width");
    height.set_widget_name("terminal-height");
    horizontal.set_widget_name("terminal-horizontal");
    vertical.set_widget_name("terminal-vertical");
    horizontal.set_tooltip_text(Some(tr("0% left · 50% center · 100% right")));
    vertical.set_tooltip_text(Some(tr("0% top · 50% middle · 100% bottom")));
    // A keyboard toggle, a slider edit and dragging the preview all change
    // the same value. The equality guard avoids a second reverse update.
    vertical.connect_value_changed(glib::clone!(@weak attached => move |slider| {
        attached.set_active(slider.value() == 0.);
    }));
    attached.connect_toggled(glib::clone!(@weak inner, @weak vertical => move |button| {
        if button.is_active() != (vertical.value() == 0.) {
            vertical.set_value(if button.is_active() { 0. } else { inner.last_floating.get().into() });
        }
    }));
    if embedded {
        let group = pref::group(tr("Size and Position"));
        group.add(&attachment);
        let line = ui::hbox(14);
        let diagram = preview::position(inner, &width, &height, &horizontal, &vertical);
        // Give the miniature and the sliders the same share of spare
        // space. At narrow widths the controls keep their full labels.
        line.pack_start(&diagram, true, true, 0);
        line.pack_start(&dimensions, true, true, 0);
        group.add(&line);
        group.add(&ui::paragraph(
            tr("Drag the title bar away to detach. Move it back to the top to reattach."),
            "pref-help",
        ));
        body.add(&group);
        let footer = ui::hbox(12);
        footer.pack_start(
            &ui::short(tr("Press F12 to show the terminal"), "pref-help", 36),
            true,
            true,
            0,
        );
        footer.add(&reset);
        body.add(&footer);
    }
    // Set the controls instead of the model directly. The same handlers
    // update the numeric labels, drawer geometry and any existing tabs.
    let refresh: Rc<Form> = Rc::new(move |appearance: &Appearance, geometry: Geometry| {
        picker.set_active_id(Some(&appearance.font_family));
        size.set_value(appearance.font_size.into());
        opacity.set_value(appearance.opacity.into());
        width.set_value(geometry.width.into());
        height.set_value(geometry.height.into());
        horizontal.set_value(geometry.horizontal.into());
        vertical.set_value(geometry.vertical.into());
    });
    let defaults = refresh.clone();
    reset.connect_clicked(move |_| defaults(&Appearance::default(), Geometry::default()));

    if let Some(popup) = popup {
        let done = gtk::Button::with_label(tr("Done"));
        done.set_widget_name("terminal-settings-done");
        done.style_context().add_class("layout-done");
        body.add(&done);
        done.connect_clicked(glib::clone!(@weak popup => move |_| popup.popdown()));
        // Closed fires for Done, Escape, and clicking outside alike.
        popup.connect_closed(glib::clone!(@weak inner => move |_| commit(&inner)));
    } else {
        // A settings window can reuse a hidden section. Refresh it from
        // the current drawer state if the gear was used in the meantime.
        body.connect_map(glib::clone!(@weak inner => move |_| {
            inner.form.replace(Some(Rc::downgrade(&refresh)));
            // Updating a control can synchronously invoke preview().
            // Release the RefCell borrow before emitting those signals.
            let appearance = inner.appearance.borrow().clone();
            refresh(&appearance, inner.geometry.get());
        }));
        body.connect_unmap(glib::clone!(@weak inner => move |_| {
            inner.form.take();
            save(&inner);
        }));
        // Also handle a section discarded before its first map. A second
        // save after unmap does no I/O when the checkpoint is current.
        body.connect_destroy(glib::clone!(@weak inner => move |_| save(&inner)));
    }
    body
}

/// A persistent Settings frame can stay mapped beside the drawer. Mirror
/// a completed drag, shortcut or gear edit once, never on every motion.
/// The weak callback cannot keep a discarded page or its controls alive.
pub(super) fn commit(inner: &Inner) {
    save(inner);
    let form = inner
        .form
        .borrow()
        .as_ref()
        .and_then(std::rc::Weak::upgrade);
    if let Some(refresh) = form {
        let appearance = inner.appearance.borrow().clone();
        refresh(&appearance, inner.geometry.get());
    }
}

fn save(inner: &Inner) {
    let (saved_geometry, saved_appearance) = &mut *inner.saved.borrow_mut();
    let geometry = inner.geometry.get();
    if geometry != *saved_geometry {
        match config::save("terminal", &geometry) {
            Ok(()) => *saved_geometry = geometry,
            Err(error) => eprintln!("Could not save terminal layout: {error}"),
        }
    }
    let appearance = inner.appearance.borrow();
    if *appearance != *saved_appearance {
        match config::save("terminal-appearance", &*appearance) {
            Ok(()) => *saved_appearance = appearance.clone(),
            Err(error) => eprintln!("Could not save terminal appearance: {error}"),
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // During desktop shutdown the drawer can disappear before GTK
        // unmaps its settings page. Its weak callbacks cannot save then.
        save(self);
    }
}
