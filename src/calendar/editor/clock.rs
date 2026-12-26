//! Local clock entry shared by event endpoints, due times and alarms.
//! The period is a selection, never a piece of free text to translate.
//! A draft owns the format that was active when the calendar opened.
use super::super::model::{parse_time, Period};
use crate::{
    locale::{self, tr},
    ui,
};
use gtk::prelude::*;

pub(super) struct ClockField {
    pub row: gtk::Box,
    pub digits: gtk::Entry,
    period: Option<gtk::ComboBoxText>,
}

impl ClockField {
    pub fn new(key: &str, name: &str, minute: u16, hours24: bool) -> Self {
        let row = ui::hbox(5);
        // Size the entry for the digits but don't cut a pasted "11:45 PM"
        // down to "11:45" before we have seen the period. Unexpected input
        // stays invalid instead of silently scheduling the wrong half-day.
        let digits = super::entry(key, &locale::time_digits(minute, hours24), "HH:MM", 32);
        digits.set_width_chars(5);
        digits.set_max_width_chars(5);
        digits.set_alignment(0.5);
        digits.style_context().add_class("calendar-clock");
        digits.set_tooltip_text(Some(if hours24 {
            tr("24-hour time · HH:MM")
        } else {
            tr("12-hour time · H:MM · Press A or P to choose AM or PM")
        }));
        if let Some(accessible) = digits.accessible() {
            accessible.set_name(tr(name));
        }
        row.pack_start(&digits, true, true, 0);
        let period = (!hours24).then(|| {
            let menu = gtk::ComboBoxText::new();
            menu.set_widget_name(&format!("{key}-period"));
            menu.style_context().add_class("calendar-period");
            menu.append_text(locale::period(false));
            menu.append_text(locale::period(true));
            menu.set_active(Some(u32::from(minute >= 720)));
            let label = format!("{} · {}", tr(name), tr("AM or PM"));
            menu.set_tooltip_text(Some(&label));
            if let Some(accessible) = menu.accessible() {
                accessible.set_name(&label);
            }
            // Leave Ctrl+A, Alt shortcuts, paste and the input method alone.
            // This also works when a full five-character time is selected.
            digits.connect_key_press_event(glib::clone!(@weak menu => @default-return glib::Propagation::Proceed, move |_, event| {
                use gdk::ModifierType as M;
                if event.state().intersects(M::CONTROL_MASK | M::MOD1_MASK | M::MOD4_MASK | M::SUPER_MASK | M::META_MASK | M::HYPER_MASK) {
                    return glib::Propagation::Proceed;
                }
                match event.keyval().to_unicode().map(|key| key.to_ascii_lowercase()) {
                    Some('a') => menu.set_active(Some(0)),
                    Some('p') => menu.set_active(Some(1)),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }));
            row.add(&menu);
            menu
        });
        // GTK inserts the full pasted string in one operation. Normalize a
        // complete time only when replacing the whole field. Partial edits
        // must never be interpreted as a second, unrelated time.
        let picker = period.clone();
        digits.connect_insert_text(move |field, text, position| {
            if *position != 0 || !field.text().is_empty() {
                return;
            }
            let Some(at) = pasted_time(text) else { return };
            field.stop_signal_emission_by_name("insert-text");
            if let Some(menu) = &picker {
                menu.set_active(Some(u32::from(at >= 720)));
            }
            // Digits contain no period, so the nested insertion terminates.
            field.insert_text(&locale::time_digits(at, hours24), position);
        });
        row.show_all();
        Self {
            row,
            digits,
            period,
        }
    }

    pub fn read(&self) -> Result<u16, &'static str> {
        let period = match &self.period {
            None => None,
            Some(menu) => Some(match menu.active() {
                Some(0) => Period::Am,
                Some(1) => Period::Pm,
                _ => return Err("Choose AM or PM."),
            }),
        };
        parse_time(&self.digits.text(), period)
    }

    /// Presets can cross noon, midnight or a local daylight-saving boundary.
    /// Always derive both controls from the same resolved ending minute.
    pub fn set(&self, minute: u16) {
        self.digits
            .set_text(&locale::time_digits(minute, self.period.is_none()));
        if let Some(menu) = &self.period {
            menu.set_active(Some(u32::from(minute >= 720)));
        }
    }

    pub fn connect_changed(&self, callback: impl Fn() + Clone + 'static) {
        if let Some(menu) = &self.period {
            let changed = callback.clone();
            menu.connect_changed(move |_| changed());
        }
        self.digits.connect_changed(move |_| callback());
    }
}

/// A pasted agenda time may come from either supported language. Avoid
/// looking for a single separating space, since "p. m." includes its own.
fn pasted_time(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.len() > 24 || text.ends_with(|ch: char| ch.is_ascii_digit()) {
        return None;
    }
    let split = text.rfind(|ch: char| ch.is_ascii_digit())? + 1;
    let period = match text[split..].trim().to_ascii_lowercase().as_str() {
        "am" | "a.m." | "a. m." => Period::Am,
        "pm" | "p.m." | "p. m." => Period::Pm,
        _ => return None,
    };
    parse_time(&text[..split], Some(period)).ok()
}

#[test]
fn pasted_period_is_never_discarded_or_guessed() {
    for (pasted, at) in [
        ("11:45 PM", 1425),
        ("9:00 p. m.", 1260),
        ("12:00AM", 0),
        ("  1:00 a.m. ", 60),
    ] {
        assert_eq!(pasted_time(pasted), Some(at));
    }
    for malformed in [
        "10:00",
        "23:00 PM",
        "11:00 PM later",
        "12:99pm",
        "0:00 AM",
        "AM",
        "🕘",
    ] {
        assert_eq!(pasted_time(malformed), None);
    }
}
