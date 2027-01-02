//! Aster's small form controls keep the same spacing, focus order and
//! accessibility in the Settings page and in standalone tool windows.
mod font;
pub(crate) mod form;
pub(crate) use font::FontPicker;

use super::*;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// A page can reveal a specific control when the user opens a search
/// result. Typing still searches only the static Settings catalog.
pub(crate) fn on_search(page: &impl IsA<gtk::Widget>, reveal: impl Fn(&str) + 'static) {
    let group = gio::SimpleActionGroup::new();
    let action = gio::SimpleAction::new("reveal", Some(glib::VariantTy::STRING));
    action.connect_activate(move |_, value| {
        if let Some(query) = value.and_then(glib::Variant::str) {
            reveal(query);
        }
    });
    group.add_action(&action);
    page.insert_action_group("settings-search", Some(&group));
}

/// Shared by editors of the same settings. A form owns its callback, so a
/// long-lived model never keeps closed windows alive. Hidden forms catch
/// up when mapped, with no polling or background work on their controls.
#[derive(Default)]
pub(crate) struct Observers(RefCell<Vec<Weak<dyn Fn()>>>);

impl Observers {
    pub(crate) fn observe(&self, owner: &impl IsA<gtk::Widget>, update: impl Fn() + 'static) {
        let owner = owner.as_ref();
        let update: Rc<dyn Fn()> = Rc::new(glib::clone!(@weak owner => move || {
            if owner.is_mapped() { update(); }
        }));
        let mut observers = self.0.borrow_mut();
        observers.retain(|observer| observer.strong_count() > 0);
        observers.push(Rc::downgrade(&update));
        owner.connect_map(move |_| update());
    }

    pub(crate) fn notify(&self) {
        // A GTK callback can switch pages synchronously. Release the borrow
        // before calling any observers, even when a second form is opened.
        let updates: Vec<_> = self.0.borrow().iter().filter_map(Weak::upgrade).collect();
        for update in updates {
            update();
        }
    }
}

/// Labels use standard GTK text so changes to the desktop font or scale
/// factor apply to both the page and any standalone version of the form.
pub(crate) fn group(title: &str) -> gtk::Box {
    let body = vbox(8);
    body.style_context().add_class("pref-group");
    if !title.is_empty() {
        // A translated heading must be able to wrap before the form is
        // measured. Otherwise even a vertically scrolling card can widen
        // the whole Settings window at high text scales.
        body.add(&paragraph(title, "pref-title"));
    }
    body
}

/// Native radio buttons support both arrow keys and assistive technology.
/// Join the group and select a value *before* connecting the signals.
/// Opening a form, remapping it and resetting the visual controls must
/// never save preferences as a side effect of building the form.
pub(crate) fn choices(
    name: &str,
    names: &[&str],
    selected: usize,
    change: impl Fn(usize) + 'static,
) -> gtk::Box {
    choice_row(name, names, selected, change).0
}

/// The selected button is also useful as a focus target after a layout
/// change rebuilds the rest of the page.
pub(crate) fn choice_row(
    name: &str,
    names: &[&str],
    selected: usize,
    change: impl Fn(usize) + 'static,
) -> (gtk::Box, gtk::RadioButton) {
    let (row, buttons) = choice_buttons(name, names, selected, change);
    (row, buttons[selected].clone())
}

/// Keep the buttons in option order for live updates. GTK radio groups
/// need not preserve insertion order and labels may be translated.
pub(crate) fn choice_buttons(
    name: &str,
    names: &[&str],
    selected: usize,
    change: impl Fn(usize) + 'static,
) -> (gtk::Box, Vec<gtk::RadioButton>) {
    let row = hbox(10);
    let group = hbox(2);
    group.set_homogeneous(true);
    group.style_context().add_class("pref-segments");
    if !name.is_empty() {
        let caption = label(name, "pref-caption");
        caption.set_width_request(91);
        row.add(&caption);
    }
    row.pack_start(&group, true, true, 0);
    let change = Rc::new(change);
    let mut buttons = Vec::with_capacity(names.len());
    for (index, text) in names.iter().enumerate() {
        let button = gtk::RadioButton::with_label(text);
        if let Some(leader) = buttons.first() {
            button.join_group(Some(leader));
        }
        button.set_widget_name(text);
        button.set_mode(false);
        button.set_active(index == selected);
        if !name.is_empty() {
            if let Some(accessible) = button.accessible() {
                accessible.set_name(&format!("{name}, {text}"));
            }
        }
        button.connect_toggled(glib::clone!(@strong change => move |button| {
            if button.is_active() && button.is_mapped() {
                change(index);
            }
        }));
        group.add(&button);
        buttons.push(button);
    }
    (row, buttons)
}

/// A small vector diagram instead of a second live desktop, app launcher
/// or terminal. GTK redraws only when its allocation or settings change.
pub(crate) fn preview(
    id: &str,
    description: &str,
    draw: impl Fn(&cairo::Context, f64, f64) + 'static,
) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(142, 106);
    area.set_widget_name(id);
    if let Some(accessible) = area.accessible() {
        accessible.set_name(description);
    }
    area.connect_draw(move |area, cr| {
        let (width, height) = (
            f64::from(area.allocated_width()),
            f64::from(area.allocated_height()),
        );
        if width >= 24. && height >= 24. {
            draw(cr, width, height);
        }
        glib::Propagation::Proceed
    });
    area
}

/// Reusable path for miniature panels, windows and menu tiles. Leave
/// filling, alpha and clipping to the caller so diagrams need no bitmaps.
pub(crate) fn rounded(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::FRAC_PI_2 as QUARTER;
    let r = r.min(w.min(h) * 0.5).max(0.);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -QUARTER, 0.);
    cr.arc(x + w - r, y + h - r, r, 0., QUARTER);
    cr.arc(x + r, y + h - r, r, QUARTER, 2. * QUARTER);
    cr.arc(x + r, y + r, r, 2. * QUARTER, 3. * QUARTER);
    cr.close_path();
}

/// A neutral gradient makes transparency and alignment visible without
/// sampling the user's wallpaper or any application windows.
pub(crate) fn backdrop(cr: &cairo::Context, w: f64, h: f64) {
    rounded(cr, 0., 0., w, h, 8.);
    cr.clip();
    let dusk = cairo::LinearGradient::new(0., 0., w * 0.65, h);
    dusk.add_color_stop_rgb(0., 0.15, 0.25, 0.40);
    dusk.add_color_stop_rgb(0.62, 0.32, 0.34, 0.53);
    dusk.add_color_stop_rgb(1., 0.61, 0.39, 0.43);
    let _ = cr.set_source(&dusk);
    let _ = cr.paint();
}

/// Let a scrolling page consume the wheel even when a slider or selector
/// is under the pointer. GTK normally edits that control before the event
/// can reach the page. Returning unhandled preserves normal propagation,
/// including smooth touchpad scrolling and scroll chaining at the edges.
pub(crate) fn scroll_page_first(control: &impl IsA<gtk::Widget>) {
    control.as_ref().connect_scroll_event(|widget, _| {
        if let Some(page) = widget
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        {
            let v = page.vadjustment();
            if v.upper() - v.lower() > v.page_size() + 0.5 {
                widget.stop_signal_emission_by_name("scroll-event");
            }
        }
        glib::Propagation::Proceed
    });
}

/// Keep one value column across related rows and avoid showing GTK's
/// transient popup over neighboring sliders while the thumb is moving.
pub(crate) fn slider(
    body: &gtk::Box,
    name: &str,
    bounds: std::ops::RangeInclusive<i32>,
    step: i32,
    initial: i32,
    suffix: &'static str,
    update: impl Fn(i32) + 'static,
) -> gtk::Scale {
    let control = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        f64::from(*bounds.start()),
        f64::from(*bounds.end()),
        f64::from(step),
    );
    scroll_page_first(&control);
    control.set_round_digits(0);
    control.set_draw_value(false);
    control.set_value(f64::from(initial));
    control.set_width_request(106);
    control.set_widget_name(name);
    control.set_tooltip_text(Some(name));
    control.style_context().add_class("pref-adjustment");
    if let Some(accessible) = control.accessible() {
        accessible.set_name(name);
    }
    let caption = label(name, "pref-caption");
    caption.set_width_request(100);
    caption.set_mnemonic_widget(Some(&control));
    let value = label(&format!("{initial}{suffix}"), "pref-value");
    value.set_width_chars(8);
    value.set_xalign(1.);
    let row = hbox(8);
    row.add(&caption);
    row.pack_start(&control, true, true, 0);
    row.add(&value);
    body.add(&row);
    control.connect_value_changed(move |scale| {
        let n = scale.value().round() as i32;
        value.set_text(&format!("{n}{suffix}"));
        update(n);
    });
    control
}
