//! Local conversions with stable group IDs and unit symbols. A profile
//! never stores a translated name or a row index. For each unit the
//! reference value is (input + offset) × scale.
use super::{model::Card, Binding};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc};

const MAX_INPUT: i32 = 32;

struct Unit(&'static str, f64, f64);
struct Group {
    id: &'static str,
    title: &'static str,
    units: &'static [Unit],
}

const GROUPS: &[Group] = &[
    Group {
        id: "length",
        title: "Length",
        units: &[
            Unit("mi", 1609.344, 0.),
            Unit("km", 1000., 0.),
            Unit("m", 1., 0.),
            Unit("cm", 0.01, 0.),
            Unit("mm", 0.001, 0.),
            Unit("in", 0.0254, 0.),
            Unit("ft", 0.3048, 0.),
            Unit("yd", 0.9144, 0.),
        ],
    },
    Group {
        id: "mass",
        title: "Mass",
        units: &[
            Unit("lb", 0.45359237, 0.),
            Unit("kg", 1., 0.),
            Unit("g", 0.001, 0.),
            Unit("mg", 0.000001, 0.),
            Unit("oz", 0.45359237 / 16., 0.),
            Unit("t", 1000., 0.),
        ],
    },
    Group {
        id: "temperature",
        title: "Temperature",
        units: &[
            Unit("°F", 5. / 9., -32.),
            Unit("°C", 1., 0.),
            Unit("K", 1., -273.15),
        ],
    },
    Group {
        id: "speed",
        title: "Speed",
        units: &[
            Unit("mph", 1609.344 / 3600., 0.),
            Unit("km/h", 1000. / 3600., 0.),
            Unit("m/s", 1., 0.),
            Unit("ft/s", 0.3048, 0.),
            Unit("kn", 1852. / 3600., 0.),
        ],
    },
    Group {
        id: "volume",
        title: "Volume (US)",
        units: &[
            Unit("gal", 3.785411784, 0.),
            Unit("L", 1., 0.),
            Unit("mL", 0.001, 0.),
            Unit("cup", 3.785411784 / 16., 0.),
            Unit("fl oz", 3.785411784 / 128., 0.),
            Unit("tbsp", 3.785411784 / 256., 0.),
            Unit("tsp", 3.785411784 / 768., 0.),
        ],
    },
    Group {
        id: "storage",
        title: "Data Size",
        units: &[
            Unit("GB", 1e9, 0.),
            Unit("GiB", 1073741824., 0.),
            Unit("B", 1., 0.),
            Unit("kB", 1e3, 0.),
            Unit("KiB", 1024., 0.),
            Unit("MB", 1e6, 0.),
            Unit("MiB", 1048576., 0.),
            Unit("TB", 1e12, 0.),
            Unit("TiB", 1099511627776., 0.),
        ],
    },
    Group {
        id: "duration",
        title: "Duration",
        units: &[
            Unit("h", 3600., 0.),
            Unit("min", 60., 0.),
            Unit("s", 1., 0.),
            Unit("ms", 0.001, 0.),
            Unit("d", 86400., 0.),
            Unit("wk", 604800., 0.),
        ],
    },
];

impl Group {
    fn find(id: &str) -> &'static Self {
        GROUPS
            .iter()
            .find(|group| group.id == id)
            .unwrap_or(&GROUPS[0])
    }

    fn unit(&self, symbol: &str) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.0 == symbol)
    }

    fn convert(&self, from: &str, to: &str, value: f64) -> Option<f64> {
        let Unit(_, from_scale, from_offset) = self.unit(from)?;
        let Unit(_, to_scale, to_offset) = self.unit(to)?;
        // Compute the ratio first. Converting a large finite number
        // between the same two units must not overflow en route.
        let result = if from == to {
            value
        } else {
            let reference = (value + from_offset) * (from_scale / to_scale);
            let result = reference - to_offset;
            // Affine temperature conversions can lose the last bit at
            // zero. Avoid reporting -459.67 °F as a negative kelvin.
            if result.abs() <= to_offset.abs() * f64::EPSILON {
                0.
            } else {
                result
            }
        };
        result.is_finite().then_some(result)
    }
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.len() > MAX_INPUT as usize {
        return None;
    }
    let parsed: f64 = text.replace(',', ".").parse().ok()?;
    parsed.is_finite().then_some(parsed)
}

fn display(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    let trim = |s: &str| s.trim_end_matches('0').trim_end_matches('.').to_owned();
    if (1e-4..1e9).contains(&value.abs()) {
        trim(&format!("{value:.10}"))
    } else {
        let formatted = format!("{value:.9e}");
        let (mantissa, exponent) = formatted.split_once('e').unwrap();
        format!("{}e{exponent}", trim(mantissa))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Pair {
    group: String,
    from: String,
    to: String,
    amount: String,
}

impl Default for Pair {
    fn default() -> Self {
        let group = &GROUPS[0];
        Self {
            group: group.id.into(),
            from: group.units[0].0.into(),
            to: group.units[1].0.into(),
            amount: "1".into(),
        }
    }
}

impl Pair {
    fn normalized(&self) -> Self {
        let group = Group::find(&self.group);
        let unit = |name: &str, fallback: usize| {
            group
                .unit(name)
                .unwrap_or(&group.units[fallback])
                .0
                .to_owned()
        };
        Self {
            group: group.id.into(),
            from: unit(&self.from, 0),
            to: unit(&self.to, 1),
            amount: if number(&self.amount).is_some() {
                self.amount.trim().into()
            } else {
                "1".into()
            },
        }
    }
}

struct Converter {
    binding: Binding,
    assigning: Cell<bool>,
    category: gtk::ComboBoxText,
    from: gtk::ComboBoxText,
    to: gtk::ComboBoxText,
    amount: gtk::Entry,
    result: gtk::Label,
    copy: gtk::Button,
}

impl Converter {
    fn units(&self, group: &Group, from: &str, to: &str) {
        self.assigning.set(true);
        for (menu, id) in [(&self.from, from), (&self.to, to)] {
            menu.remove_all();
            for unit in group.units {
                menu.append(Some(unit.0), unit.0);
            }
            menu.set_active_id(Some(id));
        }
        self.assigning.set(false);
    }

    fn selected(&self) -> Option<Pair> {
        Some(Pair {
            group: self.category.active_id()?.to_string(),
            from: self.from.active_id()?.to_string(),
            to: self.to.active_id()?.to_string(),
            amount: self.amount.text().trim().to_owned(),
        })
    }

    fn refresh(&self, save: bool) {
        if self.assigning.get() {
            return;
        }
        let Some(pair) = self.selected() else { return };
        let value = number(&pair.amount);
        let result = value.and_then(|v| Group::find(&pair.group).convert(&pair.from, &pair.to, v));
        let text = match result {
            Some(n) => display(n),
            None if pair.amount.is_empty() => "—".into(),
            None if value.is_none() => tr("Enter a number").into(),
            None => tr("Outside number range").into(),
        };
        self.result.set_text(&text);
        ui::accessible_name(&self.result, &format!("{} · {text}", tr("Converted Value")));
        self.result.set_tooltip_text(Some(&text));
        self.copy.set_sensitive(result.is_some());
        // Persist a valid quantity only. Never save arbitrary pasted text
        // or partially entered numbers while the user is still typing.
        if save {
            self.binding.update(|card| {
                if value.is_some() {
                    card.conversion.amount = pair.amount;
                }
                card.conversion.group = pair.group;
                card.conversion.from = pair.from;
                card.conversion.to = pair.to;
            });
        }
    }
}

fn menu(id: &str, hint: &str) -> gtk::ComboBoxText {
    let menu = gtk::ComboBoxText::new();
    menu.set_widget_name(id);
    menu.set_height_request(44);
    ui::accessible_name(&menu, tr(hint));
    menu.set_tooltip_text(Some(tr(hint)));
    menu
}

pub(super) fn build(outer: &gtk::Box, card: &Card, binding: Binding) {
    let pair = card.conversion.normalized();
    let category = menu("widget-conversion-type", "Conversion Type");
    for group in GROUPS {
        category.append(Some(group.id), tr(group.title));
    }
    category.set_active_id(Some(&pair.group));
    let from = menu("widget-source-unit", "Source Unit");
    let to = menu("widget-target-unit", "Target Unit");
    let amount = gtk::Entry::new();
    amount.set_widget_name("widget-quantity");
    amount.set_max_length(MAX_INPUT);
    amount.set_width_chars(1);
    amount.set_text(&pair.amount);
    amount.set_tooltip_text(Some(tr(
        "Use a point or comma for decimals. Omit thousands separators.",
    )));
    ui::accessible_name(&amount, tr("Quantity"));
    // A read-only entry can clip significant digits with no indication
    // of overflow. Measure the label inside the padded field and keep
    // the full value available to keyboard selection and Copy Result.
    let result = ui::short("", "widget-number", 1);
    result.set_widget_name("widget-converted");
    result.set_selectable(true);
    super::fit_number(&result);
    let output = ui::hbox(0);
    output.style_context().add_class("widget-output");
    output.pack_start(&result, true, true, 0);
    let form = ui::vbox(6);
    form.add(&category);
    for (value, unit) in [
        (amount.upcast_ref::<gtk::Widget>(), &from),
        (output.upcast_ref::<gtk::Widget>(), &to),
    ] {
        let row = ui::hbox(6);
        unit.set_width_request(78);
        row.pack_start(value, true, true, 0);
        row.add(unit);
        form.add(&row);
    }
    let actions = ui::hbox(6);
    let swap = ui::icon_button("object-flip-horizontal-symbolic", tr("Swap Units"));
    swap.set_widget_name("widget-swap-units");
    swap.set_size_request(44, 44);
    actions.add(&swap);
    let copy = ui::button(tr("Copy Result"), "secondary");
    copy.set_widget_name("widget-copy-result");
    actions.pack_start(&copy, true, true, 0);
    form.add(&actions);
    form.set_valign(gtk::Align::Center);
    outer.pack_start(&form, true, true, 0);

    let ui = Rc::new(Converter {
        binding,
        assigning: Cell::new(false),
        category,
        from,
        to,
        amount,
        result,
        copy,
    });
    ui.units(Group::find(&pair.group), &pair.from, &pair.to);
    ui.refresh(false);
    ui.category
        .connect_changed(glib::clone!(@weak ui => move |menu| {
            let Some(id)=menu.active_id() else {return};
            let group=Group::find(&id);
            ui.units(group, group.units[0].0, group.units[1].0);
            ui.refresh(true);
        }));
    for unit in [&ui.from, &ui.to] {
        unit.connect_changed(glib::clone!(@weak ui => move |_| ui.refresh(true)));
    }
    ui.amount
        .connect_changed(glib::clone!(@weak ui => move |_| ui.refresh(true)));
    swap.connect_clicked(glib::clone!(@weak ui => move |button| {
        if !button.is_mapped() || !ui.binding.current() {return;}
        let Some(pair)=ui.selected() else {return};
        ui.assigning.set(true);
        ui.from.set_active_id(Some(&pair.to));
        ui.to.set_active_id(Some(&pair.from));
        ui.assigning.set(false);
        ui.refresh(true);
    }));
    ui.copy
        .connect_clicked(glib::clone!(@weak ui => move |button| {
            if !button.is_mapped() || !button.is_sensitive() || !ui.binding.current() {return;}
            gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&ui.result.text());
            if let Some(board)=ui.binding.workspace.upgrade() {
                (board.report)(tr("Result copied"));
            }
        }));
    outer.connect_map(move |_| ui.refresh(false));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_conversions_and_temperature_offsets() {
        let check = |group: &str, from: &str, to: &str, amount: f64, expected: f64| {
            let actual = Group::find(group).convert(from, to, amount).unwrap();
            assert!(
                (actual - expected).abs() <= 1e-10 * expected.abs().max(1.),
                "{amount} {from} → {actual} {to}"
            );
        };
        check("length", "mi", "km", 1., 1.609344);
        check("mass", "lb", "oz", 1., 16.);
        check("speed", "mph", "km/h", 60., 96.56064);
        check("volume", "gal", "mL", 1., 3785.411784);
        check("volume", "cup", "tbsp", 1., 16.);
        check("storage", "GiB", "MiB", 1., 1024.);
        check("storage", "GB", "MB", 1., 1000.);
        check("duration", "d", "min", 1., 1440.);
        check("temperature", "°F", "°C", 32., 0.);
        check("temperature", "°C", "°F", 100., 212.);
        check("temperature", "K", "°F", 0., -459.67);
        assert_eq!(
            Group::find("temperature").convert("°F", "K", -459.67),
            Some(0.)
        );
        for group in GROUPS {
            for unit in group.units {
                for to in group.units {
                    let n = group.convert(unit.0, to.0, 123.45).unwrap();
                    check(group.id, to.0, unit.0, n, 123.45);
                }
            }
        }
    }

    #[test]
    fn numeric_input_and_rendering_handle_locale_scientific_notation_and_overflow() {
        assert_eq!(number(" -1,25 "), Some(-1.25));
        assert_eq!(number("1e-10"), Some(1e-10));
        for bad in ["", "1,000.00", "1e500", "NaN", "inf", "--2", "<b>42</b>"] {
            assert_eq!(number(bad), None);
        }
        for (n, expected) in [
            (0., "0"),
            (-0., "0"),
            (1.609344, "1.609344"),
            (1e-20, "1e-20"),
            (1e10, "1e10"),
            (-123.5, "-123.5"),
        ] {
            assert_eq!(display(n), expected);
        }
        assert_eq!(Group::find("storage").convert("GiB", "B", 1e308), None);
        assert_eq!(
            Group::find("storage").convert("GiB", "GiB", 1e308),
            Some(1e308)
        );
        let malformed = Pair {
            group: "bad".into(),
            from: "°C".into(),
            to: "TiB".into(),
            amount: "invalid".into(),
        };
        assert_eq!(malformed.normalized(), Pair::default());
    }
}
