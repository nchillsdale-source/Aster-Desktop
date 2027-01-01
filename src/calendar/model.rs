//! Calendar dates are *local civil dates*. Converting a date to UTC midnight
//! is only for Gregorian date arithmetic. An alarm for 08:00 must follow the
//! local clock across daylight saving changes, not repeat every 86,400 s.

use super::color::{Color, Marks};
use glib::{DateTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, str::FromStr};

const MAX_ENTRIES: usize = 4096;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(super) struct Day {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

impl Day {
    pub fn of(date: &DateTime) -> Self {
        Self {
            year: date.year(),
            month: date.month(),
            day: date.day_of_month(),
        }
    }

    pub fn now() -> Self {
        DateTime::now_local()
            .map(|dt| Self::of(&dt))
            .unwrap_or(Day {
                year: 1970,
                month: 1,
                day: 1,
            })
    }

    fn civil(self) -> Option<DateTime> {
        // Reject malformed input before calling into GLib. The constructor
        // also checks leap days and varying month lengths.
        if !(1..=9999).contains(&self.year)
            || !(1..=12).contains(&self.month)
            || !(1..=31).contains(&self.day)
        {
            return None;
        }
        DateTime::from_utc(self.year, self.month, self.day, 12, 0, 0.).ok()
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn label(self, format: &str) -> String {
        self.civil()
            .map(|d| crate::locale::date(&d, format))
            .unwrap_or_else(|| self.iso())
    }

    /// Count *calendar* days, including months with a 23- or 25-hour day.
    pub fn days_to(self, other: Self) -> i32 {
        match (self.civil(), other.civil()) {
            (Some(a), Some(b)) => ((b.to_unix() - a.to_unix()) / DAY) as i32,
            _ => 0,
        }
    }

    pub fn first(self) -> Self {
        Self { day: 1, ..self }
    }

    pub fn shift(self, days: i32) -> Option<Self> {
        self.civil()?.add_days(days).ok().map(|dt| Self::of(&dt))
    }

    pub fn months(self, offset: i32) -> Option<Self> {
        self.civil()?
            .add_months(offset)
            .ok()
            .map(|dt| Self::of(&dt))
    }

    /// Monday=1 through Sunday=7. A Sunday-first grid uses this modulo 7.
    pub fn weekday(self) -> i32 {
        self.civil().map_or(1, |dt| dt.day_of_week())
    }

    pub fn at(self, minute: u16) -> Option<i64> {
        self.at_in(minute, &TimeZone::local())
    }

    fn at_in(self, minute: u16, zone: &TimeZone) -> Option<i64> {
        if minute >= 1440 {
            return None;
        }
        let (h, m) = (i32::from(minute / 60), i32::from(minute % 60));
        let local = DateTime::new(zone, self.year, self.month, self.day, h, m, 0.).ok()?;
        // GLib shifts nonexistent, spring-forward times. Never silently
        // schedule a one-off alarm an hour later than the user entered.
        (Self::of(&local) == self && local.hour() == h && local.minute() == m)
            .then(|| local.to_unix())
    }
}

impl From<Day> for String {
    fn from(value: Day) -> Self {
        value.iso()
    }
}

impl FromStr for Day {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        const ERROR: &str = "Enter a valid date as YYYY-MM-DD.";
        let text = text.trim();
        if !text.is_ascii() || text.len() != 10 || &text[4..5] != "-" || &text[7..8] != "-" {
            return Err(ERROR);
        }
        let result = Self {
            year: text[..4].parse().map_err(|_| ERROR)?,
            month: text[5..7].parse().map_err(|_| ERROR)?,
            day: text[8..].parse().map_err(|_| ERROR)?,
        };
        if result.iso() != text || result.civil().is_none() {
            return Err(ERROR);
        }
        Ok(result)
    }
}

impl TryFrom<String> for Day {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

/// The date grid and its indicators must use the same first weekday. Keep
/// the column offset with the dates so a Monday-first calendar cannot
/// accidentally paint a weekly event one day late. Compute it once per
/// grid, without constructing 42 GLib dates for every recurring entry.
pub(super) struct GridDates {
    pub days: [Option<Day>; 42],
    first_column: i32,
}

impl GridDates {
    pub fn new(selected: Day, first_column: i32) -> Self {
        let start = selected.first();
        let skip = (start.weekday() - first_column).rem_euclid(7);
        let anchor = start.civil();
        Self {
            days: std::array::from_fn(|i| {
                let day = anchor.as_ref()?.add_days(i as i32 - skip).ok()?;
                Some(Day::of(&day))
            }),
            first_column,
        }
    }

    fn weekday(&self, index: usize) -> i32 {
        // first_column is relative to Sunday, GLib numbers Monday as 1.
        (index as i32 + self.first_column + 6) % 7 + 1
    }
}

/// The UI can supply a separate period selector. Stored minutes always
/// count from midnight, independent of the chosen language or clock style.
/// A missing time (all day) stays distinct from a real midnight value.
#[derive(Clone, Copy)]
pub(super) enum Period {
    Am,
    Pm,
}

pub(super) fn parse_time(value: &str, period: Option<Period>) -> Result<u16, &'static str> {
    let error = if period.is_some() {
        "Enter a time from 1:00 to 12:59 and choose AM or PM."
    } else {
        "Use a 24-hour time such as 09:30 or 18:45."
    };
    let (h, m) = value.trim().split_once(':').ok_or(error)?;
    if !(1..=2).contains(&h.len())
        || m.len() != 2
        || !h.bytes().chain(m.bytes()).all(|c| c.is_ascii_digit())
    {
        return Err(error);
    }
    let hours: u16 = h.parse().map_err(|_| error)?;
    let minutes: u16 = m.parse().map_err(|_| error)?;
    if minutes > 59 {
        return Err(error);
    }
    let hour = match period {
        None if hours < 24 => hours,
        Some(Period::Am) if (1..=12).contains(&hours) => hours % 12,
        Some(Period::Pm) if (1..=12).contains(&hours) => hours % 12 + 12,
        _ => return Err(error),
    };
    Ok(hour * 60 + minutes)
}

pub(super) fn time(minute: u16, hours24: bool) -> String {
    crate::locale::time(minute, hours24)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Event,
    Alarm,
    Task,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Event, Self::Alarm, Self::Task];
    pub fn label(self) -> &'static str {
        crate::locale::tr(self.english_label())
    }

    /// Compose the complete English key before translation. Stable IDs
    /// below are also used in CSS and saved data and stay lowercase.
    pub fn english_label(self) -> &'static str {
        match self {
            Self::Event => "Event",
            Self::Alarm => "Alarm",
            Self::Task => "Task",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Alarm => "alarm",
            Self::Task => "task",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Event => "x-office-calendar-symbolic",
            Self::Alarm => "alarm-symbolic",
            Self::Task => "checkbox-checked-symbolic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Repeat {
    Once,
    Daily,
    Weekdays,
    Weekly,
}

impl Repeat {
    pub const ALL: [Self; 4] = [Self::Once, Self::Daily, Self::Weekdays, Self::Weekly];
    pub fn label(self) -> &'static str {
        match self {
            Self::Once => crate::locale::tr("Once"),
            Self::Daily => crate::locale::tr("Every Day"),
            Self::Weekdays => crate::locale::tr("Weekdays"),
            Self::Weekly => crate::locale::tr("Every Week"),
        }
    }
}

/// Both endpoints are stored explicitly. For an all-day range the final date
/// is inclusive. A timed interval ends at the chosen instant, so an event
/// ending at midnight does not occupy the following day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct End {
    pub day: Day,
    pub minute: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Item {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    // Entries saved before color selection retain the original sky blue.
    #[serde(default)]
    pub color: Color,
    pub notes: String,
    pub day: Day,
    pub minute: Option<u16>,
    pub end: Option<End>,
    pub repeat: Repeat,
    /// Minutes before a timed event or task. Alarms always fire on time.
    pub reminder: Option<u16>,
    pub sound: bool,
    pub enabled: bool,
    pub done: bool,
    // Absolute time controls catch-up. A civil occurrence identifies the
    // reminder already delivered, even after traveling to another zone.
    pub checked_at: i64,
    #[serde(default)]
    pub delivered: Option<Day>,
    pub snooze: Option<i64>,
    pub pending: Option<i64>,
}

#[derive(Clone, Copy)]
enum Search {
    Next,
    Latest,
}

impl Item {
    pub fn draft(kind: Kind, day: Day, now: &DateTime) -> Self {
        let current = 60 * now.hour() + now.minute();
        let next = if day == Day::of(now) {
            (current / 5 + 1) * 5
        } else {
            9 * 60
        };
        let day = if next >= 1440 && kind != Kind::Task {
            day.shift(1).unwrap_or(day)
        } else {
            day
        };
        let start = (next % 1440) as u16;
        let end = (kind == Kind::Event).then(|| End {
            day: day.shift(i32::from((start + 60) / 1440)).unwrap_or(day),
            minute: Some((start + 60) % 1440),
        });
        Self {
            id: 0,
            kind,
            title: String::new(),
            color: Color::default(),
            notes: String::new(),
            day,
            minute: (kind != Kind::Task).then_some(start),
            end,
            repeat: Repeat::Once,
            reminder: (kind == Kind::Alarm).then_some(0),
            sound: kind == Kind::Alarm,
            enabled: true,
            done: false,
            checked_at: now.to_unix(),
            delivered: None,
            snooze: None,
            pending: None,
        }
    }

    fn starts_on(&self, day: Day) -> bool {
        day >= self.day
            && match self.repeat {
                Repeat::Once => day == self.day,
                Repeat::Daily => true,
                Repeat::Weekdays => day.weekday() <= 5,
                Repeat::Weekly => day.weekday() == self.day.weekday(),
            }
    }

    /// Find the last possible start on or before this local day. The
    /// calculation is bounded even for a series created many years ago.
    pub fn range_on(&self, day: Day) -> Option<(Day, Day)> {
        if day < self.day {
            return None;
        }
        let start = match self.repeat {
            Repeat::Once => self.day,
            Repeat::Daily => day,
            Repeat::Weekly => day.shift(-(day.weekday() - self.day.weekday()).rem_euclid(7))?,
            Repeat::Weekdays => day.shift(-(day.weekday() - 5).max(0))?,
        };
        if start < self.day {
            return None;
        }
        let Some(end) = self.end else {
            return (day == start).then_some((start, start));
        };
        let last = if start == self.day {
            end.day
        } else {
            start.shift(self.day.days_to(end.day))?
        };
        (day < last || (day == last && end.minute != Some(0))).then_some((start, last))
    }

    pub fn first_date(&self) -> Day {
        if self.repeat == Repeat::Weekdays && self.day.weekday() > 5 {
            self.day.shift(8 - self.day.weekday()).unwrap_or(self.day)
        } else {
            self.day
        }
    }

    pub fn snoozed_until(&self) -> Option<(Day, u16)> {
        let dt = DateTime::from_unix_local(self.snooze?).ok()?;
        Some((Day::of(&dt), (dt.hour() * 60 + dt.minute()) as u16))
    }

    pub fn listed_on(&self, day: Day) -> bool {
        self.range_on(day).is_some() || self.snoozed_until().is_some_and(|(on, _)| on == day)
    }

    /// The weekday and length of a series are constant across months,
    /// including for the tail of an overnight event from a preceding week.
    pub fn mark_days(&self, dates: &GridDates, marks: &mut [Marks; 42]) {
        if self.done {
            return;
        }
        // A one-shot alarm is disarmed after ringing but a snooze can
        // still be pending on the following date.
        if let Some((on, _)) = self.snoozed_until() {
            if let Some(i) = dates.days.iter().position(|d| *d == Some(on)) {
                if !self.enabled || self.range_on(on).is_none() {
                    marks[i].add(self.kind, self.color);
                }
            }
        }
        if !self.enabled {
            return;
        }
        let (last, midnight) = self
            .end
            .map_or((self.day, false), |end| (end.day, end.minute == Some(0)));
        let (first, weekday, tail) = match self.repeat {
            Repeat::Once | Repeat::Daily => (self.day, 0, 0),
            Repeat::Weekly | Repeat::Weekdays => {
                let weekday = self.day.weekday();
                // An event entered on a weekend first repeats on Monday.
                let first = if self.repeat == Repeat::Weekdays && weekday > 5 {
                    let Some(first) = self.day.shift(8 - weekday) else {
                        return;
                    };
                    first
                } else {
                    self.day
                };
                let span = if last == self.day {
                    0
                } else {
                    self.day.days_to(last) - i32::from(midnight)
                };
                (first, weekday, span)
            }
        };
        for (index, date) in dates.days.iter().enumerate() {
            let Some(day) = date else { continue };
            if *day < first {
                continue;
            }
            let active = match self.repeat {
                // The grid is in date order. A past one-off event can
                // finish on the first cell instead of checking six weeks.
                Repeat::Once if *day > last || (*day == last && midnight) => break,
                Repeat::Once | Repeat::Daily => true,
                Repeat::Weekdays => dates.weekday(index) - 5 <= tail,
                Repeat::Weekly => (dates.weekday(index) - weekday).rem_euclid(7) <= tail,
            };
            if active {
                marks[index].add(self.kind, self.color);
            }
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty()
            || self.title.chars().count() > 120
            || self.title.chars().any(char::is_control)
        {
            return Err("Use a title of 1–120 characters.");
        }
        if self.notes.chars().count() > 600 || self.notes.contains('\0') {
            return Err("Keep the notes under 601 characters.");
        }
        if self.day.civil().is_none()
            || self.minute.is_some_and(|m| m >= 1440)
            || self.reminder.is_some_and(|m| m > 1440)
        {
            return Err("Check the date, time and duration.");
        }
        if self.kind == Kind::Task && self.repeat != Repeat::Once
            || self.kind == Kind::Alarm && self.reminder != Some(0)
            || self.kind != Kind::Task && self.done
            || self.kind != Kind::Alarm && !self.enabled
            || self.reminder.is_some() && self.minute.is_none()
            || (self.kind == Kind::Event) != self.end.is_some()
        {
            return Err("Check the entry type and reminder options.");
        }
        if let Some(end) = self.end {
            if end.minute.is_some() != self.minute.is_some()
                || end.minute.is_some_and(|m| m >= 1440)
                || end.day.civil().is_none()
                || end.day < self.day
                || end.day == self.day && end.minute.is_some() && end.minute <= self.minute
            {
                return Err("Choose an end date and time after the start.");
            }
        }
        Ok(())
    }

    /// Work from the *local date* on either side of the intended alert.
    /// Adding the reminder offset first also handles a Monday event whose
    /// alert is on Sunday. Searching two weeks covers a skipped local time
    /// on one DST Sunday without scanning every day of an old series.
    fn alert_after(&self, after: i64, zone: &TimeZone) -> Option<i64> {
        self.alert_near(after, Search::Next, zone)
            .map(|(instant, _)| instant)
    }

    fn alert_near(&self, boundary: i64, direction: Search, zone: &TimeZone) -> Option<(i64, Day)> {
        if self.done || !self.enabled {
            return None;
        }
        let advance = i64::from(self.reminder?) * 60;
        let minute = self.minute?;
        let start = if self.repeat == Repeat::Once {
            self.day
        } else {
            let local = DateTime::from_unix_utc(boundary.checked_add(advance)?)
                .and_then(|dt| dt.to_timezone(zone))
                .ok()?;
            Day::of(&local).max(self.day)
        };
        for offset in 0..=14 {
            let date = start.shift(match direction {
                Search::Next => offset,
                Search::Latest => -offset,
            })?;
            if date < self.day {
                break;
            }
            if self.delivered.is_some_and(|last| date <= last) {
                if self.repeat == Repeat::Once || matches!(direction, Search::Latest) {
                    break;
                }
                continue;
            }
            if !self.starts_on(date) {
                continue;
            }
            if let Some(at) = date.at_in(minute, zone) {
                let trigger = at - advance;
                let applicable = match direction {
                    Search::Next => trigger > boundary,
                    Search::Latest => trigger <= boundary && trigger > self.checked_at,
                };
                if applicable {
                    return Some((trigger, date));
                }
            }
            if self.repeat == Repeat::Once {
                break;
            }
        }
        None
    }

    pub fn next_in(&self, zone: &TimeZone) -> Option<i64> {
        if self.done {
            return None;
        }
        self.snooze
            .into_iter()
            .chain(self.alert_after(self.checked_at, zone))
            .min()
    }

    pub fn check_local_times(&self) -> Result<(), &'static str> {
        if self.minute.is_some_and(|m| self.day.at(m).is_none())
            || self
                .end
                .is_some_and(|end| end.minute.is_some_and(|m| end.day.at(m).is_none()))
        {
            return Err("That local time does not exist. Choose a different time.");
        }
        Ok(())
    }

    pub fn scheduled(&mut self, now: i64) -> Result<(), &'static str> {
        self.validate()?;
        self.check_local_times()?;
        self.delivered = None;
        if self.reminder.is_some()
            && !self.done
            && self.enabled
            && self.alert_after(now, &TimeZone::local()).is_none()
        {
            return Err("Choose a future reminder time or turn the reminder off.");
        }
        self.checked_at = now;
        self.snooze = None;
        self.pending = None;
        Ok(())
    }

    /// Both the desktop notification and the calendar's Snooze / Dismiss
    /// card must name the same reminder. Earliest ID breaks a time tie.
    pub fn alert_priority(&self) -> (Option<i64>, std::cmp::Reverse<u64>) {
        (self.pending, std::cmp::Reverse(self.id))
    }

    fn fire(&mut self, now: i64, at: i64, zone: &TimeZone) -> i64 {
        // Collapse missed repeats to a single alert. Scan backward from
        // now, since two local 09:00 alarms can fall within 24 hours at
        // spring-forward. A missed one must not silence today's alarm.
        let regular = self.alert_near(now, Search::Latest, zone);
        if let Some((_, date)) = regular {
            self.delivered = Some(date);
        }
        let latest = regular
            .map(|(at, _)| at)
            .into_iter()
            .chain(self.snooze.filter(|t| *t <= now))
            .max()
            .unwrap_or(at);
        self.checked_at = now;
        self.pending = Some(latest);
        if self.snooze.is_some_and(|t| t <= now) {
            self.snooze = None;
        }
        if self.kind == Kind::Alarm
            && self.repeat == Repeat::Once
            && self.alert_after(now, zone).is_none()
        {
            self.enabled = false;
        }
        latest
    }
}

/// A single notification for a batch of reminders. Keep the complete
/// pending state in the agenda and copy only the title that will be shown.
pub(super) struct Ring {
    pub count: usize,
    pub name: String,
    pub kind: Kind,
    pub sound: bool,
    pub missed: bool,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Agenda {
    counter: u64,
    pub items: Vec<Item>,
}

impl Agenda {
    /// Reject the complete document on an invalid or duplicate identifier.
    /// The UI cannot safely guess which reminder the user meant to edit.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.items.len() > MAX_ENTRIES {
            return Err("This calendar is too large.");
        }
        let mut ids = HashSet::with_capacity(self.items.len());
        for item in &self.items {
            item.validate()?;
            if item.id == 0
                || item.id > self.counter
                || !ids.insert(item.id)
                || [Some(item.checked_at), item.pending, item.snooze]
                    .into_iter()
                    .flatten()
                    .any(|t| !(-62_135_596_800..=253_402_300_799).contains(&t))
            {
                return Err("Invalid calendar entry.");
            }
        }
        Ok(())
    }

    pub fn add(&mut self, mut entry: Item) -> Result<(), &'static str> {
        if self.items.len() >= MAX_ENTRIES {
            return Err("Calendar full. Remove an old entry first.");
        }
        self.counter = self.counter.checked_add(1).ok_or("Calendar is full.")?;
        entry.id = self.counter;
        self.items.push(entry);
        Ok(())
    }

    pub fn get_mut(&mut self, id: u64) -> Result<&mut Item, &'static str> {
        self.items
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or("This entry no longer exists.")
    }

    pub fn next_in(&self, zone: &TimeZone) -> Option<i64> {
        self.items
            .iter()
            .filter_map(|item| item.next_in(zone))
            .min()
    }

    /// Use one local zone snapshot for the entire scan. Future entries
    /// already tell us their next deadline. Only recompute entries that
    /// actually fired, instead of searching every series a second time.
    pub fn tick_in(&mut self, now: i64, zone: &TimeZone) -> (Option<Ring>, Option<i64>) {
        let mut newest: Option<&Item> = None;
        let mut count = 0;
        let mut sound = false;
        let mut next: Option<i64> = None;
        for item in &mut self.items {
            let Some(at) = item.next_in(zone) else {
                continue;
            };
            let upcoming = if at > now {
                Some(at)
            } else {
                let latest = item.fire(now, at, zone);
                count += 1;
                // A silent event must not mute a recently due audible
                // alarm in the same batch, even if the event is newer.
                sound |= item.sound && now - latest < 300;
                if newest.is_none_or(|old| item.alert_priority() > old.alert_priority()) {
                    newest = Some(item);
                }
                item.next_in(zone)
            };
            if let Some(t) = upcoming {
                next = Some(next.map_or(t, |current| current.min(t)));
            }
        }
        let alert = newest.map(|item| Ring {
            count,
            name: item.title.clone(),
            kind: item.kind,
            sound,
            missed: item.pending.is_some_and(|at| now - at >= 300),
        });
        (alert, next)
    }
}
