//! Per-display mode, scale and rotation. Presets and exact scale share
//! the same 1/1000 wire units, including scales read from the compositor.
use super::{color, layout::Output, on_selection, rotation, ui, Choice, Layout, Mode, Page, Scope};
use crate::locale::tr;
use glib::clone;
use gtk::prelude::*;
use std::rc::Rc;

fn dimensions(current: Choice) -> String {
    let (w, h) = current.logical();
    format!(
        "{w} × {h} {}   ·   {}   {}, {}",
        tr("logical pixels"),
        tr("Position"),
        current.x,
        current.y
    )
}

impl Page {
    fn scale(self: &Rc<Self>, o: &Output, current: Choice, size: &gtk::Label) -> gtk::Box {
        let row = ui::hbox(14);
        let field = ui::vbox(5);
        let caption = ui::paragraph(tr("Scale"), "pref-title");
        let combo = gtk::ComboBoxText::new();
        combo.set_widget_name("display-scale");
        ui::accessible_name(&combo, tr("Scale"));
        caption.set_mnemonic_widget(Some(&combo));
        field.add(&caption);
        field.add(&combo);
        row.pack_start(&field, true, true, 0);
        let mut presets = vec![
            1000, 1100, 1200, 1250, 1333, 1400, 1500, 1600, 1750, 2000, 2250, 2500, 2750, 3000,
            3500, 4000,
        ];
        presets.extend([current.scale, o.current.scale]);
        presets.sort_unstable();
        presets.dedup();
        let label = |s| format!("{}%", f64::from(s) / 10.);
        for &s in &presets {
            combo.append(Some(&s.to_string()), &label(s));
        }
        combo.set_active_id(Some(&current.scale.to_string()));
        on_selection(
            &combo,
            clone!(@weak self as page => move |c| {
                let Some(value) = c.active_id().and_then(|id| id.parse::<i32>().ok()) else {return};
                // Programmatic selection following numeric entry must leave
                // the entry, cursor and any active increment button in place.
                if page.draft.borrow().as_ref().is_some_and(|d| value != d.choices[d.selected].scale) {
                    page.change(|d| {
                        let before = d.choices[d.selected];
                        d.choices[d.selected].scale = value;
                        Layout::adapt(&mut d.choices, d.selected, before);
                    });
                }
            }),
        );
        // Preserve an unusual pre-existing scale exactly until the user
        // chooses an editable preset. Never present a silently clamped value.
        if !(1000..=4000).contains(&current.scale) {
            return row;
        }
        let field = ui::vbox(5);
        let caption = ui::paragraph(tr("Exact scale (%)"), "pref-title");
        let number = gtk::SpinButton::with_range(100., 400., 1.);
        number.set_widget_name("display-scale-value");
        number.set_numeric(true);
        number.set_digits(1);
        number.set_width_chars(5);
        number.set_value(f64::from(current.scale) / 10.);
        number.set_height_request(44);
        ui::preferences::scroll_page_first(&number);
        ui::accessible_name(&number, tr("Exact scale (%)"));
        caption.set_mnemonic_widget(Some(&number));
        field.add(&caption);
        field.add(&number);
        row.add(&field);
        let extra = std::cell::Cell::new(false);
        number.connect_value_changed(clone!(@weak self as page, @weak combo, @weak size => move |spin| {
            if !spin.is_mapped() || !spin.is_sensitive() { return; }
            let value = (spin.value() * 10.).round() as i32;
            page.adjust(|d| {
                let before = d.choices[d.selected];
                d.choices[d.selected].scale = value;
                Layout::adapt(&mut d.choices, d.selected, before);
                size.set_text(&dimensions(d.choices[d.selected]));
                if let Some(container) = page.root.upgrade()
                    .and_then(|root| super::find_field(root.upcast_ref(), "display-map"))
                    .and_then(|w| w.downcast::<gtk::Box>().ok()) {
                    for child in container.children() { container.remove(&child); }
                    container.add(&page.diagram(d));
                    container.show_all();
                }
            });
            if extra.replace(!presets.contains(&value)) { ComboBoxTextExt::remove(&combo, presets.len() as i32); }
            if extra.get() { combo.append(Some(&value.to_string()), &label(value)); }
            combo.set_active_id(Some(&value.to_string()));
        }));
        row
    }

    pub(super) fn modes(
        self: &Rc<Self>,
        card: &gtk::Box,
        scope: Scope,
        o: &Output,
        current: Choice,
    ) {
        if scope == Scope::Login {
            let mut resolutions = o.modes.clone();
            resolutions.dedup_by_key(|m| (m.w, m.h));
            let rates = o
                .modes
                .iter()
                .copied()
                .filter(|m| (m.w, m.h) == (current.mode.w, current.mode.h))
                .collect::<Vec<_>>();
            let a = resolutions
                .iter()
                .position(|m| (m.w, m.h) == (current.mode.w, current.mode.h))
                .unwrap_or(0);
            let b = rates.iter().position(|m| *m == current.mode).unwrap_or(0);
            let row = ui::hbox(12);
            let preferred = o.preferred;
            let labels = resolutions
                .iter()
                .map(|m| m.resolution())
                .collect::<Vec<_>>();
            let resolution = self.picker(
                "display-resolution",
                "Resolution",
                &labels,
                a,
                move |d, i| {
                    let r = resolutions[i];
                    let value = &mut d.choices[d.selected];
                    let same = Mode {
                        mhz: value.mode.mhz,
                        ..r
                    };
                    value.mode = if d.layout.outputs[d.selected].modes.contains(&same) {
                        same
                    } else {
                        preferred.filter(|m| (m.w, m.h) == (r.w, r.h)).unwrap_or(r)
                    };
                },
            );
            let rate = self.picker(
                "display-refresh-rate",
                "Refresh Rate",
                &rates.iter().map(|m| m.rate()).collect::<Vec<_>>(),
                b,
                move |d, i| d.choices[d.selected].mode = rates[i],
            );
            row.pack_start(&resolution, true, true, 0);
            row.pack_start(&rate, true, true, 0);
            card.add(&row);
        } else {
            card.add(&ui::paragraph(
                &format!(
                    "{}   ·   {} {}",
                    current.mode.resolution(),
                    current.mode.rate(),
                    tr("virtual refresh. Resize the outer window to change resolution.")
                ),
                "pref-help",
            ));
        }

        let size = ui::paragraph(&dimensions(current), "pref-help");
        size.set_widget_name("display-logical-size");
        let row = self.scale(o, current, &size);
        if scope == Scope::Login {
            let names = (0..4).map(|i| rotation(i).to_owned()).collect::<Vec<_>>();
            let rotate = self.picker(
                "display-rotation",
                "Rotation",
                &names,
                (current.transform % 4) as usize,
                |d, i| {
                    let value = &mut d.choices[d.selected];
                    value.transform = (value.transform & 4) | (i as u32);
                },
            );
            row.pack_start(&rotate, true, true, 0);
        }

        card.add(&row);
        card.add(&size);
        if scope == Scope::Virtual {
            card.add(&self.sync_row(o, current));
            card.add(&color::login_hint());
        }
    }
}
