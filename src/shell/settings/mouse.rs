//! One mouse profile for this Aster login. The preview can edit its own
//! copy without asking the surrounding desktop to change any device.
use super::windows::{self, Mouse};
use crate::{
    config,
    locale::tr,
    ui::{self, preferences as pref},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

pub(super) const PREVIEW: &str =
    "This preview saves your choices here. Only an Aster login controls the mouse.";
const FILE: &str = "mouse";

pub(super) fn load() -> Mouse {
    let value: Mouse = config::load(FILE);
    if value.valid() {
        value
    } else {
        Mouse::default()
    }
}

struct Controls {
    speed: gtk::Scale,
    acceleration: gtk::CheckButton,
    smoothing: gtk::Scale,
    swap: gtk::CheckButton,
    natural: gtk::CheckButton,
    scroll: gtk::Scale,
    reset: gtk::Button,
    status: gtk::Label,
    saved: Cell<Mouse>,
    draft: Cell<Mouse>,
    pending: RefCell<Option<glib::SourceId>>,
    generation: Cell<u64>,
}

impl Controls {
    fn reflect(&self, value: Mouse) {
        // Set the model first. GTK signals during a reset or rollback
        // must not save a partially updated collection of controls.
        self.draft.set(value);
        self.speed.set_value(value.speed.into());
        self.smoothing.set_value(value.smoothing.into());
        self.scroll.set_value(value.scroll_speed.into());
        self.acceleration.set_active(value.acceleration);
        self.swap.set_active(value.swap_buttons);
        self.natural.set_active(value.natural_scroll);
        self.reset.set_sensitive(value != Mouse::default());
    }

    fn commit(self: &Rc<Self>) {
        if let Some(timer) = self.pending.take() {
            timer.remove();
        }
        let value = self.draft.get();
        if self.saved.get() == value {
            return;
        }
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        if !value.valid() || config::save(FILE, &value).is_err() {
            self.reflect(self.saved.get());
            self.status.set_text(tr(
                "Could not save this choice. Check that your profile is writable.",
            ));
            return;
        }
        self.saved.set(value);
        windows::apply_mouse(
            value,
            glib::clone!(@weak self as form => move |message| {
                if form.generation.get() == generation {
                    form.status.set_text(tr(message));
                }
            }),
        );
    }

    fn edit(self: &Rc<Self>, slider: bool, change: impl FnOnce(&mut Mouse)) {
        let mut value = self.draft.get();
        change(&mut value);
        if self.draft.get() == value {
            return;
        }
        self.reflect(value);
        if !slider {
            self.commit();
        } else if self.pending.borrow().is_none() {
            // Update the cursor during a long drag, without a config write
            // for every pointer sample. A page change flushes the last edit.
            let timer = glib::timeout_add_local_once(
                Duration::from_millis(85),
                glib::clone!(@weak self as form => move || {
                    form.pending.take();
                    form.commit();
                }),
            );
            self.pending.replace(Some(timer));
        }
    }
}

/// Place the readout above a full-width track. A long translated caption
/// can wrap without squeezing the slider or pushing its value offscreen.
fn slider(
    body: &gtk::Box,
    id: &str,
    title: &str,
    range: std::ops::RangeInclusive<i32>,
    suffix: &'static str,
    hint: &str,
) -> gtk::Scale {
    let row = ui::vbox(0);
    let heading = ui::hbox(8);
    let label = ui::paragraph(tr(title), "pref-caption");
    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        f64::from(*range.start()),
        f64::from(*range.end()),
        1.,
    );
    scale.set_round_digits(0);
    scale.set_draw_value(false);
    scale.set_widget_name(id);
    scale.set_height_request(38);
    scale.style_context().add_class("pref-adjustment");
    label.set_mnemonic_widget(Some(&scale));
    let readout = ui::label(&format!("{}{suffix}", *range.start()), "pref-value");
    readout.set_xalign(1.);
    heading.pack_start(&label, true, true, 0);
    heading.add(&readout);
    row.add(&heading);
    row.add(&scale);
    if !hint.is_empty() {
        row.add(&ui::paragraph(tr(hint), "pref-help"));
    }
    if let Some(a) = scale.accessible() {
        a.set_name(tr(title));
        a.set_description(tr(hint));
    }
    scale.connect_value_changed(move |scale| {
        readout.set_text(&format!("{}{suffix}", scale.value().round() as i32));
    });
    body.add(&row);
    scale
}

pub(super) fn panel() -> gtk::Widget {
    let page = ui::vbox(12);
    page.style_context().add_class("mouse-page");
    let header = ui::hbox(12);
    let status = ui::paragraph(
        tr(if crate::session::standalone() {
            "Applies to all mice. Touchpads keep their own settings."
        } else {
            PREVIEW
        }),
        "pref-help",
    );
    status.set_widget_name("mouse-status");
    if let Some(a) = status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    let reset = ui::button(tr("Use Defaults"), "secondary");
    reset.set_widget_name("mouse-reset");
    reset.set_height_request(44);
    reset.set_valign(gtk::Align::Center);
    ui::accessible_name(&reset, tr("Restore Default Mouse Settings"));
    header.pack_start(&status, true, true, 0);
    header.add(&reset);
    page.add(&header);

    let motion = pref::group("");
    let speed = slider(
        &motion,
        "mouse-speed",
        "Pointer Speed",
        -100..=100,
        "",
        "0 is the default speed.",
    );
    let (acceleration, _) = super::toggle(
        "mouse-acceleration",
        "Pointer Acceleration",
        "Move the mouse faster to move the pointer farther.",
    );
    motion.add(&acceleration);
    let smoothing = slider(
        &motion,
        "mouse-smoothing",
        "Mouse Smoothing",
        0..=100,
        "%",
        "Reduces jitter. Higher values can delay pointer movement.",
    );
    page.add(&motion);

    let buttons = pref::group("");
    let (swap, _) = super::toggle(
        "mouse-swap",
        "Swap Left and Right Buttons",
        "Use the right button for primary clicks. Press Space here to switch back.",
    );
    buttons.add(&swap);
    let (natural, _) = super::toggle(
        "mouse-natural",
        "Reverse Scrolling",
        "Move content in the same direction as the wheel.",
    );
    buttons.add(&natural);
    let scroll = slider(&buttons, "mouse-scroll", "Scroll Speed", 25..=300, "%", "");
    page.add(&buttons);

    let saved = load();
    let form = Rc::new(Controls {
        speed,
        acceleration,
        smoothing,
        swap,
        natural,
        scroll,
        reset,
        status,
        saved: Cell::new(saved),
        draft: Cell::new(saved),
        pending: RefCell::default(),
        generation: Cell::new(0),
    });
    form.reflect(saved);
    for (scale, update) in [
        (
            &form.speed,
            (|m: &mut Mouse, v| m.speed = v) as fn(&mut Mouse, i32),
        ),
        (&form.smoothing, |m: &mut Mouse, v| m.smoothing = v),
        (&form.scroll, |m: &mut Mouse, v| m.scroll_speed = v),
    ] {
        scale.connect_value_changed(glib::clone!(@weak form => move |s| {
            form.edit(true, |m| update(m, s.value().round() as i32));
        }));
    }
    for (toggle, update) in [
        (
            &form.acceleration,
            (|m: &mut Mouse, v| m.acceleration = v) as fn(&mut Mouse, bool),
        ),
        (&form.swap, |m: &mut Mouse, v| m.swap_buttons = v),
        (&form.natural, |m: &mut Mouse, v| m.natural_scroll = v),
    ] {
        toggle.connect_toggled(glib::clone!(@weak form => move |t| {
            form.edit(false, |m| update(m, t.is_active()));
        }));
    }
    form.reset
        .connect_clicked(glib::clone!(@weak form => move |_| {
            form.speed.grab_focus();
            form.edit(false, |m| *m = Mouse::default());
        }));
    page.connect_unmap(move |_| form.commit());
    page.upcast()
}
