//! Render Aster's small set of date shapes without setlocale(). GLib
//! supplies civil dates and weekdays. Spelling and order are separate so
//! changing a column or a month name cannot reschedule an alarm.
use super::{Language, Order, Preferences, Week};

struct Names {
    months: [&'static str; 12],
    short: [&'static str; 12],
    days: [&'static str; 7],
    abbreviated: [&'static str; 7],
    period: [&'static str; 2],
}

#[rustfmt::skip]
const EN: Names = Names {
    months: ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    abbreviated: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    period: ["AM", "PM"],
};

#[rustfmt::skip]
const ES: Names = Names {
    months: ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    short: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
    days: ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
    abbreviated: ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
    period: ["a. m.", "p. m."],
};

impl Preferences {
    fn names(self) -> &'static Names {
        match self.language {
            Language::English => &EN,
            Language::Spanish => &ES,
        }
    }

    pub(super) fn week_offset(self) -> i32 {
        match self.week {
            Week::Sunday => 0,
            Week::Monday => 1,
            Week::Automatic => i32::from(self.language == Language::Spanish),
        }
    }

    pub(super) fn period(self, pm: bool) -> &'static str {
        self.names().period[usize::from(pm)]
    }

    pub(super) fn time(self, minute: u16, hours24: bool) -> String {
        let digits = super::time_digits(minute, hours24);
        if hours24 {
            digits
        } else {
            format!("{digits} {}", self.period(minute >= 720))
        }
    }

    pub(super) fn date(self, dt: &glib::DateTime, format: &str) -> String {
        let names = self.names();
        let (year, month, day) = (dt.year(), dt.month(), dt.day_of_month());
        let i = (month - 1) as usize;
        let weekday = (dt.day_of_week() - 1) as usize;
        let spanish = self.language == Language::Spanish;
        let first = self.date == Order::DayFirst || (self.date == Order::Automatic && spanish);

        // Only full date shapes obey ISO order. Month-only headings and
        // weekdays keep their human names, including the calendar picker.
        let stamp = |full: bool, with_year: bool| {
            if self.date == Order::Iso {
                return format!("{year:04}-{month:02}-{day:02}");
            }
            let name = if full {
                names.months[i]
            } else {
                names.short[i]
            };
            let mut text = if first && full && spanish {
                format!("{day} de {name}")
            } else if first {
                format!("{day} {name}")
            } else {
                format!("{name} {day}")
            };
            if with_year {
                text.push_str(if !first && format != "%b %-d %Y" {
                    ", "
                } else if full && spanish {
                    " de "
                } else {
                    " "
                });
                text.push_str(&year.to_string());
            }
            text
        };
        match format {
            "%b" => names.short[i].into(),
            "%B" => names.months[i].into(),
            "%a" => names.abbreviated[weekday].into(),
            "%A" => names.days[weekday].into(),
            "%B %Y" => format!("{} {year}", names.months[i]),
            "%b %-d" => stamp(false, false),
            "%b %-d, %Y" | "%b %-d %Y" => stamp(false, true),
            "%a, %b %-d" => format!("{}, {}", names.abbreviated[weekday], stamp(false, false)),
            "%A, %b %-d" => format!("{}, {}", names.days[weekday], stamp(false, false)),
            "%A, %B %-d" => format!("{}, {}", names.days[weekday], stamp(true, false)),
            "%A, %B %e, %Y" => format!("{}, {}", names.days[weekday], stamp(true, true)),
            "%p" => names.period[usize::from(dt.hour() >= 12)].into(),
            "%-I:%M %p" | "%H:%M" => {
                self.time((dt.hour() * 60 + dt.minute()) as u16, format == "%H:%M")
            }
            _ => dt
                .format(format)
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "–".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_spanish_formats_keep_the_same_civil_day() {
        let sample = glib::DateTime::from_utc(2028, 2, 29, 13, 5, 0.).unwrap();
        let mut prefs = Preferences::default();
        assert_eq!(prefs.date(&sample, "%a, %b %-d"), "Tue, Feb 29");
        assert_eq!(
            prefs.date(&sample, "%A, %B %e, %Y"),
            "Tuesday, February 29, 2028"
        );
        assert_eq!(prefs.date(&sample, "%b %-d %Y"), "Feb 29 2028");
        assert_eq!(prefs.week_offset(), 0);
        assert_eq!(prefs.time(0, false), "12:00 AM");
        prefs.language = Language::Spanish;
        assert_eq!(prefs.date(&sample, "%a, %b %-d"), "mar, 29 feb");
        assert_eq!(
            prefs.date(&sample, "%A, %B %e, %Y"),
            "martes, 29 de febrero de 2028"
        );
        assert_eq!(prefs.date(&sample, "%b %-d %Y"), "29 feb 2028");
        assert_eq!(prefs.week_offset(), 1);
        assert_eq!(prefs.time(0, false), "12:00 a. m.");
        assert_eq!(prefs.time(720, false), "12:00 p. m.");
        assert_eq!(prefs.date(&sample, "%-I:%M %p"), "1:05 p. m.");
        assert_eq!(prefs.date(&sample, "%H:%M"), "13:05");
        assert_eq!(prefs.time(1439, true), "23:59");
        prefs.week = Week::Sunday;
        prefs.date = Order::MonthFirst;
        assert_eq!(prefs.week_offset(), 0);
        assert_eq!(prefs.date(&sample, "%b %-d"), "feb 29");
        prefs.date = Order::Iso;
        assert_eq!(prefs.date(&sample, "%b %-d"), "2028-02-29");
        assert_eq!(prefs.date(&sample, "%B %Y"), "febrero 2028");
        assert_eq!(prefs.date(&sample, "%a"), "mar");
        assert_eq!(prefs.date(&sample, "%-I:%M"), "1:05");
    }

    #[test]
    fn profile_round_trips_and_unknown_strings_stay_visible() {
        let user = "Editor X 3.0";
        assert_eq!(super::super::spanish::tr(user), user);
        let saved = Preferences {
            language: Language::Spanish,
            date: Order::Iso,
            week: Week::Sunday,
        };
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<Preferences>(&json).unwrap(), saved);
        assert!(serde_json::from_str::<Preferences>(r#"{"language":"system"}"#).is_err());
        assert_eq!(
            serde_json::from_str::<Preferences>("{}").unwrap(),
            Preferences::default()
        );
    }
}
