//! Untrusted clients can propose a new calendar entry. They cannot supply
//! an ID, delivery state or an existing entry to overwrite. The normal
//! editor owns the only Save path, including its last-minute time checks.
use super::{
    model::{parse_time, time, Day, End, Item, Kind, Repeat},
    Calendar,
};
use crate::locale::tr;
use glib::DateTime;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    kind: Kind,
    title: String,
    date: String,
    time: Option<String>,
    end_date: Option<String>,
    end_time: Option<String>,
    color: Option<String>,
    notes: Option<String>,
    repeat: Option<Repeat>,
    reminder_minutes: Option<u16>,
    sound: Option<bool>,
}

pub(crate) struct Draft(Item);

fn minute(text: &str) -> Result<u16, &'static str> {
    // The editor accepts a shorthand hour. Wire values deliberately use
    // one canonical 24-hour form, even with AM/PM selected on the desktop.
    if text.len() != 5 || text.trim() != text {
        return Err("Use a local time in HH:MM format.");
    }
    parse_time(text, None)
}

fn day(text: &str) -> Result<Day, &'static str> {
    if text.len() != 10 {
        return Err("Use a date in YYYY-MM-DD format.");
    }
    text.parse()
}

impl Draft {
    pub(crate) fn parse(args: Value) -> Result<Self, &'static str> {
        const INVALID: &str = "Expected a new calendar event, alarm or task.";
        // serde accepts null for Option fields, but the tool schema allows
        // omission only. Reject it here too, including direct socket calls.
        if args
            .as_object()
            .is_none_or(|map| map.values().any(Value::is_null))
        {
            return Err(INVALID);
        }
        let fields: Fields = serde_json::from_value(args).map_err(|_| INVALID)?;
        let now = DateTime::now_local().map_err(|_| "Local time is unavailable.")?;
        let date = day(&fields.date)?;
        let mut item = Item::draft(fields.kind, date, &now);
        // Drop the editor's suggestion for "five minutes from now", which
        // can even be on a different date just before local midnight.
        item.day = date;
        item.title = fields.title;
        item.notes = fields.notes.unwrap_or_default();
        if item.title.chars().chain(item.notes.chars()).any(|c| {
            c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }) {
            return Err("Use plain, single-line text in calendar drafts.");
        }
        item.minute = fields.time.as_deref().map(minute).transpose()?;
        item.repeat = fields.repeat.unwrap_or(Repeat::Once);
        if item.kind == Kind::Event {
            let end = fields
                .end_date
                .as_deref()
                .map(day)
                .transpose()?
                .unwrap_or(date);
            item.end = Some(End {
                day: end,
                minute: fields.end_time.as_deref().map(minute).transpose()?,
            });
            if let Some(color) = fields.color {
                if !color.starts_with('#') {
                    return Err("Use a color in #RRGGBB format.");
                }
                item.color = color.parse()?;
            }
        } else if fields.end_date.is_some() || fields.end_time.is_some() || fields.color.is_some() {
            return Err("Only events have an end date, end time or color.");
        }
        if item.kind == Kind::Alarm {
            if fields.reminder_minutes.is_some() {
                return Err("Alarms fire at their specified time.");
            }
            item.sound = fields.sound.unwrap_or(true);
        } else {
            if fields.sound.is_some() {
                return Err("Only alarms have a sound option.");
            }
            item.reminder = fields.reminder_minutes;
        }
        // Validate real civil dates, matching endpoints, local DST gaps,
        // recurrence, title lengths and future reminders with the editor's
        // own rules. This only initializes the in-memory copy.
        item.scheduled(now.to_unix())?;
        Ok(Self(item))
    }

    pub(crate) fn kind(&self) -> &'static str {
        self.0.kind.label()
    }

    /// Local review only. Neither this text nor the final editor contents
    /// are ever returned to a client or stored in the approval history.
    pub(crate) fn preview(&self, hours24: bool) -> String {
        let item = &self.0;
        let stamp = |date: Day, minute: Option<u16>| match minute {
            Some(m) => format!("{} {}", date.iso(), time(m, hours24)),
            None => date.iso(),
        };
        let mut when = stamp(item.day, item.minute);
        if let Some(end) = item.end {
            when.push_str(" → ");
            when.push_str(&stamp(end.day, end.minute));
            if item.minute.is_none() {
                when.push_str(&format!(" · {}", tr("All day")));
            }
            when.push_str(&format!(" · {}", item.color.hex()));
        }
        let mut details = vec![item.title.clone(), when, item.repeat.label().to_owned()];
        if item.kind == Kind::Alarm {
            details.push(
                if item.sound {
                    tr("Play alarm sound")
                } else {
                    tr("Silent")
                }
                .into(),
            );
        } else if let Some(minutes) = item.reminder {
            details.push(format!("{minutes} {}", tr("minutes before")));
        }
        if !item.notes.is_empty() {
            details.push(item.notes.clone());
        }
        details.join("\n")
    }
}

impl Calendar {
    pub(crate) fn prepare(&self, draft: &Draft) -> Result<(), &'static str> {
        if self.locked {
            return Err("The local calendar is unavailable.");
        }
        let view = self.open.borrow().upgrade().ok_or("Calendar is closed.")?;
        let mut item = draft.0.clone();
        let now = DateTime::now_local().map_err(|_| "Local time is unavailable.")?;
        item.scheduled(now.to_unix())?;
        view.select(item.day, false);
        // No duration preset. A new, unsaved entry can have an explicit
        // end time or a multi-day inclusive range just like a saved one.
        view.edit_with_duration(item, None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manual_end_color_and_inclusive_last_day_survive_parsing() {
        let draft = Draft::parse(json!({"kind":"event","date":"2032-02-01","title":"Trip",
            "end_date":"2032-02-29","color":"#a3f1B0"}))
        .unwrap();
        assert_eq!(draft.0.id, 0);
        assert_eq!(draft.0.minute, None);
        assert!(draft.0.listed_on(day("2032-02-29").unwrap()));
        assert!(!draft.0.listed_on(day("2032-03-01").unwrap()));
        assert_eq!(draft.0.color.hex(), "#A3F1B0");
        let timed = Draft::parse(json!({"kind":"event","date":"2032-02-01","title":"Shift",
            "time":"23:55","end_date":"2032-02-02","end_time":"02:45"}))
        .unwrap();
        assert_eq!(timed.0.end.unwrap().minute, Some(165));
        assert!(timed.preview(true).contains("23:55"));
        assert!(timed.preview(false).contains("11:55"));
        let alarm = Draft::parse(json!({"kind":"alarm","date":"2032-02-01","title":"Wake",
            "time":"06:00","repeat":"weekdays","sound":false}))
        .unwrap();
        assert_eq!(alarm.0.reminder, Some(0));
        assert!(!alarm.0.sound);
        assert!(Draft::parse(json!({"kind":"task","date":"2032-02-01","title":"Pack"})).is_ok());
    }

    #[test]
    fn reject_invalid_or_ignored_fields_and_private_delivery_state() {
        for extra in [
            json!({"id":1}),
            json!({"pending":1}),
            json!({"date":"2031-02-29"}),
            json!({"title":"\u{202e}hide"}),
            json!({"notes":"one\ntwo"}),
            json!({"notes":null}),
            json!({"color":"000000"}),
            json!({"time":"9:00","end_time":"11:00"}),
            json!({"time":"24:00","end_time":"11:00"}),
            json!({"time":"12:00"}),
            json!({"end_time":"12:00"}),
            json!({"time":"12:00","end_time":"11:00"}),
            json!({"time":"12:00","end_time":"13:00","reminder_minutes":1441}),
            json!({"end_date":"2031-12-10"}),
            json!({"reminder_minutes":0}),
            json!({"kind":"task","repeat":"daily"}),
            json!({"kind":"task","color":"#F6A337"}),
            json!({"kind":"alarm"}),
            json!({"kind":"alarm","time":"11:00","reminder_minutes":30}),
            json!({"kind":"task","sound":false}),
            json!({"kind":"task","end_date":"2032-02-02"}),
        ] {
            let mut args = json!({"kind":"event","date":"2032-02-01","title":"Trip"});
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert!(Draft::parse(args.clone()).is_err(), "accepted {args}");
        }
    }
}
