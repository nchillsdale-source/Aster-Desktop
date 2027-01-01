//! Shared by the Studio editor, preset switches and import previews.
//! Sliders and button changes update a draft owned by Theme Studio.
use super::{Decorations, Side, Style, MAX_HEIGHT, MAX_RADIUS, MIN_HEIGHT};
use crate::{locale::tr, ui, ui::preferences as pref};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

const SIDES: [Side; 2] = [Side::Left, Side::Right];
const STYLES: [Style; 3] = [Style::Classic, Style::Round, Style::Color];

struct Draft {
    value: Cell<Decorations>,
    change: Box<dyn Fn(Decorations)>,
}

impl Draft {
    fn edit(&self, update: impl FnOnce(&mut Decorations)) {
        let mut value = self.value.get();
        update(&mut value);
        if self.value.replace(value) != value {
            (self.change)(value);
        }
    }
}

#[derive(Clone)]
pub(in crate::appearance) struct Editor {
    pub(in crate::appearance) root: gtk::Box,
    draft: Rc<Draft>,
    height: gtk::Scale,
    radius: gtk::Scale,
    side: Vec<gtk::RadioButton>,
    style: Vec<gtk::RadioButton>,
}

impl Editor {
    pub(in crate::appearance) fn new(
        initial: Decorations,
        change: impl Fn(Decorations) + 'static,
    ) -> Self {
        let initial = initial.normalized();
        let draft = Rc::new(Draft {
            value: Cell::new(initial),
            change: Box::new(change),
        });
        let root = pref::group(tr("Window Decorations"));
        root.set_widget_name("window-decorations");
        let height = pref::slider(
            &root,
            tr("Title bar height"),
            i32::from(MIN_HEIGHT)..=i32::from(MAX_HEIGHT),
            1,
            initial.height.into(),
            " px",
            glib::clone!(@strong draft => move |n| draft.edit(|d| d.height = n as u8)),
        );
        height.set_widget_name("decoration-height");
        let radius = pref::slider(
            &root,
            tr("Corner radius"),
            0..=i32::from(MAX_RADIUS),
            1,
            initial.radius.into(),
            " px",
            glib::clone!(@strong draft => move |n| draft.edit(|d| d.radius = n as u8)),
        );
        radius.set_widget_name("decoration-radius");
        // Keep the tracks aligned when a translation or a larger font
        // makes one caption wider than the standard label column.
        let captions = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        for scale in [&height, &radius] {
            for label in scale.list_mnemonic_labels() {
                captions.add_widget(&label);
            }
        }
        let (row, side) = pref::choice_buttons(
            tr("Buttons"),
            &[tr("Left"), tr("Right")],
            SIDES.iter().position(|v| *v == initial.side).unwrap(),
            glib::clone!(@strong draft => move |i| draft.edit(|d| d.side = SIDES[i])),
        );
        for (button, id) in side.iter().zip(["decoration-left", "decoration-right"]) {
            button.set_widget_name(id);
        }
        root.add(&row);
        let (row, style) = pref::choice_buttons(
            tr("Button style"),
            &[tr("Classic"), tr("Round"), tr("Color")],
            STYLES.iter().position(|v| *v == initial.style).unwrap(),
            glib::clone!(@strong draft => move |i| draft.edit(|d| d.style = STYLES[i])),
        );
        for (button, id) in
            style
                .iter()
                .zip(["decoration-classic", "decoration-round", "decoration-color"])
        {
            button.set_widget_name(id);
        }
        root.add(&row);
        root.add(&ui::paragraph(
            tr("These controls style Aster and Lumen windows. Other apps can draw their own title bars."),
            "pref-help",
        ));
        Self {
            root,
            draft,
            height,
            radius,
            side,
            style,
        }
    }

    pub(in crate::appearance) fn sync(&self, value: Decorations) {
        // Set the full value first. GTK may synchronously notify us about
        // one field while updating the rest. No partial draft escapes.
        let value = value.normalized();
        self.draft.value.set(value);
        self.height.set_value(value.height.into());
        self.radius.set_value(value.radius.into());
        for (button, side) in self.side.iter().zip(SIDES) {
            if value.side == side {
                button.set_active(true);
            }
        }
        for (button, style) in self.style.iter().zip(STYLES) {
            if value.style == style {
                button.set_active(true);
            }
        }
    }
}
