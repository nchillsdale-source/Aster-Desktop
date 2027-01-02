//! Pure scheduling checks. No GTK, personal profile or host notifications.
use super::model::*;
use glib::{DateTime, TimeZone};

impl super::Calendar {
    /// Provide a deterministic draft start to the isolated GTK fixture.
    pub(crate) fn test_new_event_at(&self, now: &DateTime) {
        let view = self.open.borrow().upgrade().expect("calendar open");
        view.edit(Item::draft(Kind::Event, Day::of(now), now));
    }
}

// Most fixtures use the test process's local zone. Individual tests can
// also supply explicit snapshots, without changing TZ under other threads.
impl Item {
    fn next(&self) -> Option<i64> {
        self.next_in(&TimeZone::local())
    }
}

impl Agenda {
    fn next(&self) -> Option<i64> {
        self.next_in(&TimeZone::local())
    }

    fn tick(&mut self, now: i64) -> Option<Ring> {
        self.tick_in(now, &TimeZone::local()).0
    }
}

fn date(text: &str) -> Day {
    text.parse().unwrap()
}

fn draft(kind: Kind, day: &str) -> Item {
    let now = DateTime::from_local(2026, 12, 25, 18, 42, 0.).unwrap();
    let mut entry = Item::draft(kind, date(day), &now);
    entry.title = "Vacation".into();
    entry
}

fn vacation() -> Item {
    let mut event = draft(Kind::Event, "2027-02-01");
    event.minute = None;
    event.end = Some(End {
        day: date("2027-02-28"),
        minute: None,
    });
    event
}

#[test]
fn vacation_includes_every_day_through_the_twenty_eighth() {
    let mut data = Agenda::default();
    data.add(vacation()).unwrap();
    let json = serde_json::to_string(&data).unwrap();
    let restored: Agenda = serde_json::from_str(&json).unwrap();
    restored.check().unwrap();
    assert_eq!(data, restored);
    let item = &restored.items[0];
    let last = date("2027-02-28");
    assert_eq!(item.day.days_to(last) + 1, 28);
    for i in -1..=28 {
        let current = item.day.shift(i).unwrap();
        assert_eq!(
            item.range_on(current),
            (0..28).contains(&i).then_some((item.day, last))
        );
    }
    assert_eq!(restored.next(), None);
}

#[test]
fn timed_span_has_one_reminder_and_excludes_midnight_on_the_next_day() {
    let mut event = vacation();
    event.minute = Some(9 * 60 + 15);
    event.end.as_mut().unwrap().minute = Some(18 * 60 + 45);
    event.reminder = Some(60);
    let start = event.day.at(555).unwrap();
    event.scheduled(start - 3601).unwrap();
    assert_eq!(event.next(), Some(start - 3600));
    assert!(event.scheduled(start - 3599).is_err());
    assert!(event.range_on(date("2027-02-28")).is_some());
    assert!(event.range_on(date("2027-03-01")).is_none());
    event.end.as_mut().unwrap().minute = Some(0);
    assert!(event.range_on(date("2027-02-28")).is_none());
    assert!(event.range_on(date("2027-02-27")).is_some());
    let mut agenda = Agenda::default();
    agenda.add(event).unwrap();
    assert_eq!(agenda.tick(start - 3600).unwrap().count, 1);
    assert!(agenda.tick(start + 86400).is_none());
    assert_eq!(agenda.next(), None);
}

#[test]
fn reject_bad_ranges_and_mixed_all_day_and_timed_endpoints() {
    let mut item = vacation();
    item.end = None;
    assert!(item.validate().is_err());
    for (day, minute, ok) in [
        ("2027-01-31", None, false),
        ("2027-02-01", Some(540), false),
        ("2027-02-01", None, true),
        ("2027-02-02", None, true),
    ] {
        item.end = Some(End {
            day: date(day),
            minute,
        });
        assert_eq!(item.validate().is_ok(), ok);
    }
    item.minute = Some(540);
    for (day, minute, ok) in [
        ("2027-01-31", Some(600), false),
        ("2027-02-01", Some(540), false),
        ("2027-02-01", Some(0), false),
        ("2027-02-01", Some(541), true),
        ("2027-02-02", Some(0), true),
        ("2027-02-02", Some(1440), false),
        ("2027-02-02", None, false),
    ] {
        item.end = Some(End {
            day: date(day),
            minute,
        });
        assert_eq!(item.validate().is_ok(), ok);
    }
}

#[test]
fn local_dates_are_strict_and_roll_across_leap_years() {
    for invalid in [
        "2027-02-29",
        "2026-04-31",
        "2026-0-01",
        "00é1-02-01",
        "2027-+2-01",
        "0000-01-01",
        "2027-01-32",
    ] {
        assert!(invalid.parse::<Day>().is_err(), "{invalid:?}");
    }
    let leap = date("2028-02-29");
    assert_eq!(leap.months(12), Some(date("2029-02-28")));
    assert_eq!(leap.shift(1), Some(date("2028-03-01")));
    assert_eq!(date("2026-12-31").shift(1), Some(date("2027-01-01")));
    for invalid in ["24:00", "17:60", "1:9", "4:00pm", "0:+1", "🕔"] {
        assert!(parse_time(invalid, None).is_err(), "{invalid:?}");
    }
    for (input, text12, text24) in [
        ("0:00", "12:00 AM", "00:00"),
        ("12:45", "12:45 PM", "12:45"),
        ("23:59", "11:59 PM", "23:59"),
    ] {
        let value = parse_time(input, None).unwrap();
        assert_eq!(time(value, false), text12);
        assert_eq!(time(value, true), text24);
    }
    let now = DateTime::from_local(2026, 12, 31, 23, 59, 30.).unwrap();
    let late = Item::draft(Kind::Event, Day::of(&now), &now);
    assert_eq!(late.day, date("2027-01-01"));
    assert_eq!(late.minute, Some(0));
    assert_eq!(
        late.end,
        Some(End {
            day: late.day,
            minute: Some(60)
        })
    );
}

#[test]
fn weekday_and_weekly_series_include_their_overnight_tails() {
    let mut event = draft(Kind::Event, "2027-02-05"); // Friday
    event.minute = Some(1380);
    event.end = Some(End {
        day: date("2027-02-06"),
        minute: Some(90),
    });
    event.repeat = Repeat::Weekdays;
    assert_eq!(
        event.range_on(date("2027-02-06")),
        Some((event.day, date("2027-02-06")))
    );
    assert!(event.range_on(date("2027-02-07")).is_none());
    assert!(event.range_on(date("2027-02-08")).is_some());
    event.repeat = Repeat::Weekly;
    assert!(event.range_on(date("2027-02-08")).is_none());
    assert_eq!(
        event.range_on(date("2027-02-13")),
        Some((date("2027-02-12"), date("2027-02-13")))
    );
    event.repeat = Repeat::Weekdays;
    event.reminder = Some(1440);
    event.scheduled(event.day.at(1439).unwrap()).unwrap();
    assert_eq!(event.next(), date("2027-02-07").at(1380));
}

#[test]
fn alarms_survive_restart_and_snooze_without_duplicate_rings() {
    let alarm = draft(Kind::Alarm, "2027-02-01");
    let at = alarm.day.at(540).unwrap();
    let mut data = Agenda::default();
    data.add(alarm).unwrap();
    assert!(data.tick(at - 1).is_none());
    let ring = data.tick(at).unwrap();
    assert_eq!(ring.count, 1);
    assert!(ring.sound && !ring.missed);
    let mut data: Agenda = serde_json::from_str(&serde_json::to_string(&data).unwrap()).unwrap();
    data.check().unwrap();
    assert!(!data.items[0].enabled);
    assert_eq!(data.items[0].pending, Some(at));
    assert!(data.tick(at).is_none());
    let alarm = data.get_mut(1).unwrap();
    alarm.pending = None;
    alarm.snooze = Some(at + 300);
    assert!(data.tick(at + 299).is_none());
    assert!(data.tick(at + 300).unwrap().sound);
    assert_eq!(data.next(), None);
    assert!(data.tick(at + 360).is_none());
}

#[test]
fn resumed_batch_names_the_newest_reminder_and_keeps_other_alarms_audible() {
    let mut data = Agenda::default();
    let today = "2027-02-01";
    for (title, minute, sound) in [
        ("Missed earlier", 485, true),
        ("Audible", 539, true),
        ("Current", 540, false),
        ("Same time", 540, false),
        ("Later", 570, true),
    ] {
        let mut alarm = draft(Kind::Alarm, today);
        alarm.title = title.into();
        alarm.minute = Some(minute);
        alarm.sound = sound;
        data.add(alarm).unwrap();
    }
    // Storage order must not dictate which reminder Snooze acts on.
    data.items.swap(2, 3);
    let now = date(today).at(540).unwrap();
    let (alert, next) = data.tick_in(now, &TimeZone::local());
    let alert = alert.unwrap();
    assert_eq!(alert.count, 4);
    assert_eq!(alert.name, "Current");
    assert!(alert.sound && !alert.missed);
    assert!(data.items[..4].iter().all(|item| item.pending.is_some()));
    assert_eq!(next, date(today).at(570));
    assert!(data.tick(now).is_none());
}

#[test]
fn missed_repeats_collapse_and_finished_tasks_stay_quiet() {
    let mut item = draft(Kind::Alarm, "2027-01-01");
    item.repeat = Repeat::Daily;
    let mut task = draft(Kind::Task, "2027-02-01");
    task.done = true;
    task.minute = Some(545);
    task.reminder = Some(0);
    let mut data = Agenda::default();
    data.add(item).unwrap();
    data.add(task).unwrap();
    let then = date("2027-02-01").at(545).unwrap();
    let ring = data.tick(then).unwrap();
    assert_eq!(ring.count, 1);
    assert!(!ring.sound && ring.missed);
    assert_eq!(data.items[0].pending, Some(then - 300));
    assert!(data.items[1].pending.is_none());
    assert!(data.tick(then).is_none());
    assert_eq!(data.next(), date("2027-02-02").at(540));
}

#[test]
fn invalid_ids_and_corrupt_schedules_are_rejected() {
    let mut data = Agenda::default();
    data.add(vacation()).unwrap();
    data.add(vacation()).unwrap();
    data.check().unwrap();
    data.items[1].id = 1;
    assert!(data.check().is_err());
    data.items[1].id = 2;
    data.items[1].checked_at = i64::MIN;
    assert!(data.check().is_err());
    assert!(serde_json::from_str::<Agenda>(
        &serde_json::to_string(&data)
            .unwrap()
            .replace("2027-02-28", "2027-02-29")
    )
    .is_err());
}

#[test]
fn daylight_saving_skips_gaps_and_keeps_local_alarm_hours() {
    // GLib caches the process time zone. Do not change it under other tests.
    if std::env::var_os("ASTER_TEST_CALENDAR_TZ").is_none() {
        let result = std::process::Command::new("/proc/self/exe")
            .args([
                "--exact",
                "calendar::tests::daylight_saving_skips_gaps_and_keeps_local_alarm_hours",
            ])
            .env("TZ", "America/Chicago")
            .env("ASTER_TEST_CALENDAR_TZ", "1")
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    let missing = date("2027-03-14");
    assert!(missing.at(150).is_none());
    let start = missing.at(90).unwrap();
    assert_eq!(super::editor::preset_end(start, 60), Some((missing, 210)));
    let fall = date("2027-11-07");
    let before = fall.at(30).unwrap();
    // The first occurrence of 01:00 cannot be uniquely entered via
    // HH:MM. Aster must not silently save an extra hour in its place.
    assert!(super::editor::preset_end(before, 30).is_none());
    assert_eq!(super::editor::preset_end(before, 120), Some((fall, 90)));
    let mut alarm = draft(Kind::Alarm, "2027-03-14");
    alarm.minute = Some(150);
    assert!(alarm.scheduled(0).is_err());
    alarm.day = date("2027-03-07");
    alarm.repeat = Repeat::Weekly;
    alarm.scheduled(alarm.day.at(150).unwrap()).unwrap();
    assert_eq!(alarm.next(), date("2027-03-21").at(150));
    let previous = missing.shift(-1).unwrap();
    assert_eq!(
        missing.at(540).unwrap() - previous.at(540).unwrap(),
        23 * 3600
    );
    assert_eq!(previous.days_to(missing), 1);
    alarm.repeat = Repeat::Daily;
    alarm.minute = Some(540);
    alarm.scheduled(previous.at(540).unwrap()).unwrap();
    assert_eq!(alarm.next(), missing.at(540));
    // At local 09:00 on Sunday a rolling 24-hour window still includes
    // Saturday at 09:00. Only Sunday's occurrence may decide the sound.
    alarm.checked_at = previous.at(539).unwrap();
    let mut data = Agenda::default();
    data.add(alarm).unwrap();
    let now = missing.at(540).unwrap();
    let ring = data.tick(now).unwrap();
    assert_eq!(ring.count, 1);
    assert!(ring.sound && !ring.missed);
    assert_eq!(data.items[0].pending, Some(now));
    assert_eq!(data.next(), missing.shift(1).unwrap().at(540));
}

#[test]
fn grid_markers_agree_with_agenda_for_every_repeat_and_midnight_end() {
    for start in [
        "2027-01-29",
        "2027-01-31",
        "2027-02-06",
        "2027-02-28",
        "2027-03-01",
    ] {
        for repeat in Repeat::ALL {
            for length in [0, 1, 2, 6, 7, 28] {
                for finish in [None, Some(0), Some(610)] {
                    if finish == Some(0) && length == 0 {
                        continue;
                    }
                    let mut item = draft(Kind::Event, start);
                    item.minute = finish.map(|_| 540);
                    item.end = Some(End {
                        day: item.day.shift(length).unwrap(),
                        minute: finish,
                    });
                    item.repeat = repeat;
                    for first_column in [0, 1] {
                        let dates = GridDates::new(date("2027-02-01"), first_column);
                        let mut marks = [super::color::Marks::default(); 42];
                        item.mark_days(&dates, &mut marks);
                        for (day, dots) in dates.days.into_iter().zip(marks) {
                            let day = day.unwrap();
                            assert_eq!(
                                dots.count > 0,
                                item.range_on(day).is_some(),
                                "{start} {repeat:?} {length} {finish:?} {day:?} {first_column}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_late_weekly_alarm_remembers_the_latest_missed_occurrence() {
    let mut alarm = draft(Kind::Alarm, "2027-02-01");
    alarm.repeat = Repeat::Weekly;
    let mut data = Agenda::default();
    data.add(alarm).unwrap();
    let missed = date("2027-03-29").at(540);
    assert!(
        data.tick(date("2027-04-01").at(540).unwrap())
            .unwrap()
            .missed
    );
    assert_eq!(data.items[0].pending, missed);
    assert_eq!(data.next(), date("2027-04-05").at(540));
}

#[test]
fn full_calendar_advances_only_the_due_series() {
    let mut data = Agenda::default();
    let mut alarm = draft(Kind::Alarm, "2027-02-01");
    alarm.repeat = Repeat::Weekly;
    let first = alarm.day.at(540).unwrap();
    for i in 0..4096 {
        alarm.minute = Some(if i == 0 { 540 } else { 541 });
        data.add(alarm.clone()).unwrap();
    }
    data.check().unwrap();
    assert_eq!(data.next(), Some(first));
    let (alerts, next) = data.tick_in(first, &TimeZone::local());
    assert_eq!(alerts.unwrap().count, 1);
    assert_eq!(next, Some(first + 60));
    assert_eq!(next, data.next());
    assert_eq!(data.items[0].pending, Some(first));
    assert!(data.items[1..].iter().all(|i| i.pending.is_none()));
}

#[test]
fn switching_zones_at_the_same_offset_recomputes_winter_deadlines() {
    // Denver and Regina agree in July, but only Denver falls back.
    let denver = TimeZone::new(Some("America/Denver"));
    let regina = TimeZone::new(Some("America/Regina"));
    let nine = |zone: &TimeZone, month| {
        DateTime::new(zone, 2027, month, 5, 9, 0, 0.)
            .unwrap()
            .to_unix()
    };
    assert_eq!(nine(&denver, 7), nine(&regina, 7));
    assert_eq!(nine(&denver, 12), nine(&regina, 12) + 3600);
    let mut data = Agenda::default();
    data.add(draft(Kind::Alarm, "2027-12-05")).unwrap();
    let calendar = super::Calendar::from_loaded(data, false, denver.clone());
    assert_eq!(calendar.next.get(), Some(nine(&denver, 12)));
    assert!(!calendar.refresh_zone(&denver));
    assert!(calendar.refresh_zone(&regina));
    assert_eq!(calendar.next.get(), Some(nine(&regina, 12)));
    let mut agenda = calendar.data.borrow_mut();
    let (ring, next) = agenda.tick_in(nine(&regina, 12), &regina);
    let ring = ring.unwrap();
    assert_eq!(ring.count, 1);
    assert!(ring.sound && !ring.missed);
    assert!(next.is_none());
    assert!(agenda.tick_in(nine(&denver, 12), &denver).0.is_none());
}

#[test]
fn one_shot_snoozed_across_midnight_is_visible_on_the_new_day() {
    let mut alarm = draft(Kind::Alarm, "2027-02-01");
    alarm.minute = Some(1438);
    alarm.enabled = false;
    let tomorrow = date("2027-02-02");
    alarm.snooze = tomorrow.at(3);
    let dates = super::grid::DayGrid::dates(tomorrow);
    let mut marks = [super::color::Marks::default(); 42];
    alarm.mark_days(&dates, &mut marks);
    assert!(!marks[1].alarm);
    assert!(marks[2].alarm);
    assert!(alarm.listed_on(tomorrow));
    alarm.snooze = None;
    assert!(!alarm.listed_on(tomorrow));
    assert_eq!(alarm.next(), None);
}

#[test]
fn delivered_occurrences_stay_dismissed_when_traveling_west() {
    // Serialize in one process and load in another. This also checks
    // persistence and avoids mutating the parent process's time zone.
    let rerun = |tz: &str, marker: &str| {
        let result = std::process::Command::new("/proc/self/exe")
            .args([
                "--exact",
                "calendar::tests::delivered_occurrences_stay_dismissed_when_traveling_west",
            ])
            .env("TZ", tz)
            .env("ASTER_TEST_TRAVEL", marker)
            .status()
            .unwrap();
        assert!(result.success());
    };
    match std::env::var("ASTER_TEST_TRAVEL").as_deref() {
        Err(_) => rerun("America/Chicago", "start"),
        Ok("start") => {
            let mut data = Agenda::default();
            for (kind, repeat) in [
                (Kind::Event, Repeat::Once),
                (Kind::Task, Repeat::Once),
                (Kind::Event, Repeat::Daily),
            ] {
                let mut item = draft(kind, "2027-04-12");
                item.minute = Some(540);
                item.repeat = repeat;
                item.reminder = Some(0);
                data.add(item).unwrap();
            }
            let now = date("2027-04-12").at(540).unwrap();
            assert_eq!(data.tick(now).unwrap().count, 3);
            for item in &mut data.items {
                item.pending = None;
            }
            rerun(
                "America/Los_Angeles",
                &serde_json::to_string(&data).unwrap(),
            );
        }
        Ok(input) => {
            let mut saved: Agenda = serde_json::from_str(input).unwrap();
            let nine = date("2027-04-12").at(540).unwrap();
            assert_eq!(nine - saved.items[0].checked_at, 7200);
            assert!(saved.tick(nine).is_none());
            let tomorrow = date("2027-04-13").at(540).unwrap();
            assert_eq!(saved.next(), Some(tomorrow));
            assert_eq!(saved.tick(tomorrow).unwrap().count, 1);
        }
    }
}

#[test]
fn color_round_trip_and_legacy_events_use_safe_defaults() {
    use super::color::{Color, PALETTE};
    let mut value = serde_json::to_value(vacation()).unwrap();
    value.as_object_mut().unwrap().remove("color");
    let mut restored: Item = serde_json::from_value(value).unwrap();
    assert_eq!(restored.color, Color::default());
    for (_, swatch) in PALETTE {
        restored.color = swatch;
        let json = serde_json::to_string(&restored).unwrap();
        assert_eq!(serde_json::from_str::<Item>(&json).unwrap(), restored);
    }
    assert_eq!("1234Ab".parse::<Color>().unwrap().hex(), "#1234AB");
    for invalid in [
        "", "##55CC0", "#ff+", "+abcd3f", "ABCDEF1", "🕗ee", "hotpink", "12345G",
    ] {
        assert!(invalid.parse::<Color>().is_err());
    }
}

#[test]
fn repeated_colors_group_and_overflow_leaves_room_for_alarms_and_tasks() {
    use super::color::{Marks, PALETTE};
    let mut marks = Marks::default();
    for (_, color) in PALETTE {
        marks.add(Kind::Event, color);
        marks.add(Kind::Event, color);
    }
    marks.add(Kind::Alarm, Default::default());
    marks.add(Kind::Task, Default::default());
    assert_eq!(marks.colors(), &PALETTE.map(|(_, c)| c)[..4]);
    assert_eq!(marks.count, 14);
    assert!(marks.more && marks.alarm && marks.task);
}

#[test]
fn calendar_clock_round_trips_each_minute_without_changing_the_day() {
    for minute in 0..1440 {
        let period = if minute < 720 { Period::Am } else { Period::Pm };
        let short = crate::locale::time_digits(minute, false);
        let long = crate::locale::time_digits(minute, true);
        assert_eq!(parse_time(&short, Some(period)), Ok(minute));
        assert_eq!(parse_time(&long, None), Ok(minute));
    }
    assert_eq!(parse_time("12:00", Some(Period::Am)), Ok(0));
    assert_eq!(parse_time("12:00", Some(Period::Pm)), Ok(720));
    assert_eq!(parse_time("01:23", Some(Period::Pm)), Ok(803));
    for invalid in ["00:00", "13:15", "24:00", "9:6", "10:60", "-1:00", "9:00p"] {
        for period in [Period::Am, Period::Pm] {
            assert!(parse_time(invalid, Some(period)).is_err(), "{invalid}");
        }
    }
}

#[test]
fn a_shared_calendar_is_protected_from_automatic_reminders_and_saves() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("calendar.json");
    crate::config::write(&path, &super::model::Agenda::default()).unwrap();
    assert!(super::load_at(&path).is_ok());
    let before = fs::read(&path).unwrap();
    let link = root.path().join("another");
    fs::hard_link(&path, &link).unwrap();
    assert!(super::load_at(&path).is_err());
    fs::remove_file(&link).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(super::load_at(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}
