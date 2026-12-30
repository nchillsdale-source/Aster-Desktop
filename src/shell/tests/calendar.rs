//! Use real GTK controls on an isolated Wayland seat, including a second
//! calendar constructed from disk. No changes to the host clock or alarms.
use super::*;
use crate::{calendar::Calendar, config};
use glib::DateTime;
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt};

fn entry(shell: &Shell, id: &str) -> gtk::Entry {
    named(shell, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast()
        .unwrap()
}

fn period(shell: &Shell, key: &str) -> gtk::ComboBoxText {
    named(shell, &format!("{key}-period"))
        .unwrap_or_else(|| panic!("missing period for {key}"))
        .downcast()
        .unwrap()
}

fn label(shell: &Shell, id: &str) -> String {
    named(shell, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .into()
}

fn saved() -> Value {
    config::load("calendar")
}

fn day(shell: &Shell, date: &str) -> gtk::Button {
    button(shell, &format!("calendar-day-{date}"))
}

fn has_marker(day: &gtk::Button, kind: &str) -> bool {
    tree(day).iter().any(|w| {
        w.is_mapped()
            && w.style_context().has_class("calendar-dot")
            && w.style_context().has_class(kind)
    })
}

fn choose_february(shell: &Shell, year: i32) {
    click(shell, "calendar-month");
    named(shell, "calendar-year")
        .unwrap()
        .downcast::<gtk::SpinButton>()
        .unwrap()
        .set_value(year as f64);
    click(shell, "calendar-month-2");
}

fn only_day_stop(shell: &Shell, date: &str) {
    let grid = named(shell, "calendar-grid").unwrap();
    let stops: Vec<_> = tree(&grid)
        .into_iter()
        .filter(|w| w.can_focus() && w.is_mapped() && w.is_sensitive())
        .collect();
    assert_eq!(stops.len(), 1, "one Tab stop for the entire calendar");
    let selected = day(shell, date);
    assert_eq!(&stops[0], selected.upcast_ref::<gtk::Widget>());
    assert!(selected.is_focus());
    assert!(selected
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains("Selected"));
}

fn fit(shell: &Shell) {
    let popup = shell.popup.borrow();
    let surface = &popup.as_ref().unwrap().surface;
    let (x, y) = surface.translate_coordinates(&shell.stage, 0, 0).unwrap();
    let (w, h) = (surface.allocated_width(), surface.allocated_height());
    assert!(
        x >= 0
            && y >= 0
            && x + w <= shell.stage.allocated_width()
            && y + h <= shell.stage.allocated_height(),
        "out of bounds {w}×{h} at {x},{y}"
    );
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_vacation() {
    // Confined to this fixture's private process, before loading GTK.
    env::set_var("TZ", "America/Chicago");
    let shell = private_shell("calendar-vacation");
    shell.taskbar().set_hours24(true);
    click(&shell, "Calendar");
    choose_february(&shell, 2027);
    // A click gives the new selection keyboard focus. Crossing the
    // month boundary must move that focus to the correct reused cell.
    click(&shell, "calendar-day-2027-02-28");
    only_day_stop(&shell, "2027-02-28");
    send_key(&shell, key::Right);
    only_day_stop(&shell, "2027-03-01");
    send_key(&shell, key::Page_Up);
    only_day_stop(&shell, "2027-02-01");
    let calendar = named(&shell, "calendar").unwrap();
    assert!(calendar.child_focus(gtk::DirectionType::TabForward));
    assert!(button(&shell, "calendar-all").is_focus());
    assert!(calendar.child_focus(gtk::DirectionType::TabBackward));
    only_day_stop(&shell, "2027-02-01");
    click(&shell, "calendar-add-event");
    entry(&shell, "calendar-title").set_text("Winter vacation");
    click(&shell, "calendar-color-lagoon");
    assert_eq!(entry(&shell, "calendar-color").text(), "#51D8DD");
    entry(&shell, "calendar-notes").set_text("Cabin by the lake");
    click(&shell, "calendar-all-day");
    assert!(named(&shell, "calendar-time").is_none());
    click(&shell, "calendar-end-date-pick");
    only_day_stop(&shell, "2027-02-01");
    send_key(&shell, key::Down);
    only_day_stop(&shell, "2027-02-08");
    press(&shell, Mod::empty(), key::Escape);
    assert_eq!(entry(&shell, "calendar-title").text(), "Winter vacation");
    click(&shell, "calendar-end-date-pick");
    fit(&shell);
    screenshot(&shell, "calendar-pick");
    click(&shell, "calendar-day-2027-02-28");
    assert_eq!(entry(&shell, "calendar-date").text(), "2027-02-01");
    assert_eq!(entry(&shell, "calendar-end-date").text(), "2027-02-28");
    assert_eq!(
        label(&shell, "calendar-duration"),
        "28 days · includes end date"
    );
    fit(&shell);
    screenshot(&shell, "calendar-vacation");
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][0]["end"]["day"], "2027-02-28");
    let path = config::directory().join("calendar.json");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    for n in 1..=28 {
        let cell = day(&shell, &format!("2027-02-{n:02}"));
        assert!(has_marker(&cell, "event"), "missing day {n}");
        let text = tree(&cell)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Label>().ok())
            .unwrap();
        let (x, y) = text.translate_coordinates(&cell, 0, 0).unwrap();
        assert!((2 * x + text.allocated_width() - cell.allocated_width()).abs() <= 1);
        assert!((2 * y + text.allocated_height() - cell.allocated_height()).abs() <= 1);
    }
    assert!(!has_marker(&day(&shell, "2027-01-31"), "event"));
    assert!(!has_marker(&day(&shell, "2027-03-01"), "event"));
    click(&shell, "calendar-day-2027-02-12");
    assert!(named(&shell, "calendar-edit-1").is_some());
    screenshot(&shell, "calendar-month");
    click(&shell, "calendar-edit-1");
    entry(&shell, "calendar-notes").set_text("Lake cabin");
    click(&shell, "calendar-save");
    assert!(day(&shell, "2027-02-12")
        .style_context()
        .has_class("chosen"));
    click(&shell, "calendar-add-event");
    entry(&shell, "calendar-title").set_text("Mountain retreat");
    click(&shell, "calendar-color-rose");
    entry(&shell, "calendar-time").set_text("23:45");
    click(&shell, "30 min");
    assert_eq!(entry(&shell, "calendar-end-date").text(), "2027-02-13");
    assert_eq!(entry(&shell, "calendar-end-time").text(), "00:15");
    click(&shell, "2 Hours");
    entry(&shell, "calendar-time").set_text("10:00");
    assert_eq!(entry(&shell, "calendar-end-time").text(), "12:00");
    entry(&shell, "calendar-time").set_text("09:15");
    entry(&shell, "calendar-end-date").set_text("2027-02-11");
    click(&shell, "calendar-save");
    assert!(label(&shell, "calendar-error").contains("after the start"));
    assert_eq!(saved()["items"].as_array().unwrap().len(), 1);
    entry(&shell, "calendar-end-date").set_text("2027-02-15");
    entry(&shell, "calendar-end-time").set_text("16:45");
    assert_eq!(label(&shell, "calendar-duration"), "3d 7h 30m");
    click(&shell, "calendar-save");
    click(&shell, "calendar-edit-2");
    assert_eq!(entry(&shell, "calendar-end-time").text(), "16:45");
    assert_eq!(entry(&shell, "calendar-color").text(), "#FF8AAE");
    screenshot(&shell, "calendar-range");
    click(&shell, "calendar-save");
    click(&shell, "calendar-add-task");
    entry(&shell, "calendar-title").set_text("Pack hiking boots");
    click(&shell, "calendar-save");
    assert!(has_marker(&day(&shell, "2027-02-12"), "task"));
    click(&shell, "calendar-toggle-3");
    assert_eq!(saved()["items"][2]["done"], true);
    assert!(!has_marker(&day(&shell, "2027-02-12"), "task"));
    click(&shell, "calendar-toggle-3");
    screenshot(&shell, "calendar-agenda");
    click(&shell, "calendar-day-2027-02-15");
    assert!(named(&shell, "calendar-edit-2").is_some());
    click(&shell, "calendar-day-2027-02-16");
    assert!(named(&shell, "calendar-edit-2").is_none());
    click(&shell, "calendar-all");
    click(&shell, "calendar-list-task");
    click(&shell, "calendar-edit-3");
    click(&shell, "calendar-delete");
    assert_eq!(saved()["items"].as_array().unwrap().len(), 3);
    click(&shell, "calendar-delete");
    assert_eq!(saved()["items"].as_array().unwrap().len(), 2);

    // A new appointment rounds to the next five minutes. Its first
    // displayed hour must already follow the DST-safe preset rules.
    shell
        .calendar
        .test_new_event_at(&DateTime::from_local(2027, 3, 14, 1, 25, 0.).unwrap());
    pump(60);
    assert_eq!(entry(&shell, "calendar-time").text(), "01:30");
    assert_eq!(entry(&shell, "calendar-end-time").text(), "03:30");
    assert_eq!(label(&shell, "calendar-duration"), "1h");
    click(&shell, "calendar-cancel");
    shell
        .calendar
        .test_new_event_at(&DateTime::from_local(2027, 11, 7, 0, 25, 0.).unwrap());
    pump(60);
    assert!(entry(&shell, "calendar-end-time").text().is_empty());
    assert!(label(&shell, "calendar-error").contains("clock changes"));
    click(&shell, "calendar-cancel");

    click(&shell, "calendar-month");
    named(&shell, "calendar-year")
        .unwrap()
        .downcast::<gtk::SpinButton>()
        .unwrap()
        .set_value(9999.);
    click(&shell, "calendar-month-12");
    let blank = named(&shell, "calendar-grid")
        .unwrap()
        .downcast::<gtk::Grid>()
        .unwrap()
        .child_at(6, 6)
        .unwrap();
    assert_eq!(blank.widget_name(), "calendar-empty-day");
    assert!(!blank.is_sensitive());
    assert!(blank
        .accessible()
        .and_then(|a| a.name())
        .unwrap_or_default()
        .is_empty());
    click(&shell, "calendar-add-event");
    click(&shell, "calendar-all-day");
    entry(&shell, "calendar-date").set_text("0001-01-01");
    entry(&shell, "calendar-end-date").set_text("9999-12-31");
    assert_eq!(
        label(&shell, "calendar-duration"),
        "3652059 days · includes end date"
    );
    click(&shell, "calendar-cancel");

    // A new instance must reconstruct the same date markers from disk.
    shell.close();
    let reloaded = Calendar::new();
    let root = reloaded.panel(true);
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    host.add(&root);
    host.show_all();
    pump(150);
    let find = |name: &str| {
        tree(&root)
            .into_iter()
            .find(|w| w.is_mapped() && w.widget_name() == name)
            .unwrap()
    };
    find("calendar-all")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    pump(70);
    find("calendar-edit-2")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    pump(70);
    for (name, value) in [
        ("calendar-date", "2027-02-12"),
        ("calendar-color", "#FF8AAE"),
        ("calendar-time", "09:15"),
        ("calendar-end-date", "2027-02-15"),
        ("calendar-end-time", "16:45"),
    ] {
        assert_eq!(find(name).downcast::<gtk::Entry>().unwrap().text(), value);
    }
    host.close();
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_alarm() {
    let shell = private_shell("calendar-alarm");
    shell.show(Page::Status(true));
    pump(80);
    click(&shell, "notification-dnd");
    shell.show(Page::Calendar);
    pump(100);
    click(&shell, "calendar-add-alarm");
    // An arbitrary future date lets us advance just the calendar scheduler
    // without waiting for a real alarm or changing any system time settings.
    let year = DateTime::now_local().unwrap().year() + 1;
    let ring = DateTime::from_local(year, 2, 1, 7, 25, 0.).unwrap();
    entry(&shell, "calendar-date").set_text(&format!("{year}-02-01"));
    entry(&shell, "calendar-title").set_text("Leave for the airport");
    entry(&shell, "calendar-notes").set_text("Private note that must not reach the inbox");
    entry(&shell, "calendar-time").set_text("7:25");
    period(&shell, "calendar-time").set_active(Some(0));
    screenshot(&shell, "calendar-alarm");
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][0]["enabled"], true);
    click(&shell, "calendar-toggle-1");
    assert_eq!(saved()["items"][0]["enabled"], false);
    click(&shell, "calendar-toggle-1");
    click(&shell, "calendar-edit-1");
    entry(&shell, "calendar-title").set_text("Head to the airport");
    shell.calendar_tick(&ring);
    pump(100);
    assert_eq!(
        entry(&shell, "calendar-title").text(),
        "Head to the airport"
    );
    click(&shell, "calendar-save");
    let state = saved();
    assert_eq!(state["items"][0]["enabled"], false);
    assert_eq!(state["items"][0]["pending"], ring.to_unix());
    assert!(named(&shell, "calendar-snooze").is_some());
    for id in ["calendar-snooze", "calendar-dismiss", "calendar-edit-1"] {
        let spoken = named(&shell, id)
            .unwrap()
            .accessible()
            .unwrap()
            .name()
            .unwrap();
        assert!(spoken.contains("Head to the airport"));
        assert!(!spoken.contains("Private note"));
    }
    shell.close();
    shell.show(Page::Status(true));
    pump(120);
    let labels = all_widgets(&shell)
        .into_iter()
        .filter(|w| w.is_mapped())
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|w| w.text().to_string())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|s| s.contains("Leave for the airport")));
    assert!(!labels.iter().any(|s| s.contains("Private note")));
    assert!(shell.banner.upgrade().is_none_or(|b| !b.is_mapped()));
    shell.show(Page::Calendar);
    pump(100);
    screenshot(&shell, "calendar-ringing");
    let begin = DateTime::now_local().unwrap().to_unix();
    click(&shell, "calendar-snooze");
    let due = saved()["items"][0]["snooze"].as_i64().unwrap();
    assert!((300..=302).contains(&(due - begin)));
    assert!(named(&shell, "calendar-snooze").is_none());
    assert_eq!(
        shell.calendar_tick(&DateTime::from_unix_local(due - 1).unwrap()),
        1
    );
    assert!(named(&shell, "calendar-snooze").is_none());
    shell.calendar_tick(&DateTime::from_unix_local(due).unwrap());
    pump(80);
    click(&shell, "calendar-dismiss");
    assert!(saved()["items"][0]["pending"].is_null());
    assert!(saved()["items"][0]["snooze"].is_null());
    shell.calendar_tick(&DateTime::from_unix_local(due + 60).unwrap());
    assert!(named(&shell, "calendar-dismiss").is_none());
    // A snoozed, disarmed one-shot can be canceled without attempting
    // to enable its now-expired original alarm.
    click(&shell, "calendar-add-alarm");
    entry(&shell, "calendar-date").set_text(&format!("{year}-02-01"));
    entry(&shell, "calendar-title").set_text("Second alarm");
    entry(&shell, "calendar-time").set_text("7:25");
    period(&shell, "calendar-time").set_active(Some(0));
    click(&shell, "calendar-save");
    shell.calendar_tick(&ring);
    pump(50);
    click(&shell, "calendar-snooze");
    click(&shell, "calendar-cancel-snooze-2");
    assert!(saved()["items"][1]["snooze"].is_null());
    assert_eq!(saved()["items"][1]["enabled"], false);

    // The checkbox must stay available when a timed task is snoozed.
    click(&shell, "calendar-add-task");
    entry(&shell, "calendar-title").set_text("Pack passport");
    entry(&shell, "calendar-date").set_text(&format!("{year}-02-01"));
    click(&shell, "calendar-all-day");
    entry(&shell, "calendar-time").set_text("7:25");
    period(&shell, "calendar-time").set_active(Some(0));
    named(&shell, "calendar-reminder")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
        .set_active(Some(1));
    click(&shell, "calendar-save");
    shell.calendar_tick(&ring);
    pump(50);
    click(&shell, "calendar-snooze");
    assert!(named(&shell, "calendar-cancel-snooze-3").is_some());
    click(&shell, "calendar-toggle-3");
    let state = saved();
    assert_eq!(state["items"][2]["done"], true);
    assert!(state["items"][2]["snooze"].is_null());
    assert!(state["items"][2]["pending"].is_null());
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_failed_save_protects_draft_and_unreadable_calendar() {
    let shell = private_shell("calendar-failure");
    click(&shell, "Calendar");
    click(&shell, "calendar-add-task");
    entry(&shell, "calendar-title").set_text("Review packing list");
    let path = config::directory().join("calendar.json");
    fs::create_dir_all(&path).unwrap();
    click(&shell, "calendar-save");
    assert!(label(&shell, "calendar-error").contains("Could not save"));
    assert_eq!(
        entry(&shell, "calendar-title").text(),
        "Review packing list"
    );
    fs::remove_dir(&path).unwrap();
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][0]["title"], "Review packing list");
    shell.close();
    fs::write(&path, "invalid calendar").unwrap();
    let host = gtk::Window::new(gtk::WindowType::Toplevel);
    let calendar = Calendar::new();
    let panel = calendar.panel(true);
    host.add(&panel);
    host.show_all();
    pump(90);
    let add = tree(&panel)
        .into_iter()
        .find(|w| w.widget_name() == "calendar-add-event")
        .unwrap();
    assert!(!add.is_sensitive());
    assert_eq!(fs::read_to_string(&path).unwrap(), "invalid calendar");
    host.close();
    shell.window.close();
}

/// Sample the final selected-day button, including the peach background
/// beneath each colored dot. A model-only assertion misses theme overrides
/// and accidental replacement of every selected color with the same shade.
fn dot_pixels(button: &gtk::Button, expected: &[[u8; 3]]) {
    let width = button.allocated_width();
    let height = button.allocated_height();
    let mut image = cairo::ImageSurface::create(cairo::Format::Rgb24, width, height).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    button.draw(&cr);
    drop(cr);
    let stride = image.stride() as usize;
    let data = image.data().unwrap();
    let bottom = &data[stride * (height as usize - 10)..];
    for [red, green, blue] in expected {
        let count = bottom
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| {
                let [_, r, g, b] = u32::from_ne_bytes(**pixel).to_be_bytes();
                red.abs_diff(r) < 4 && green.abs_diff(g) < 4 && blue.abs_diff(b) < 4
            })
            .count();
        assert!(
            count >= 3,
            "missing dot #{red:02X}{green:02X}{blue:02X} on {} ({count} pixels)",
            button.widget_name()
        );
    }
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_event_colors() {
    let shell = private_shell("calendar-colors");
    shell.taskbar().set_hours24(true);
    config::save("language", &serde_json::json!({"week":"monday"})).unwrap();
    crate::locale::initialize();
    click(&shell, "Calendar");
    choose_february(&shell, 2027);
    click(&shell, "calendar-day-2027-02-12");
    click(&shell, "calendar-add-event");
    entry(&shell, "calendar-title").set_text("Winter vacation");
    click(&shell, "calendar-all-day");
    entry(&shell, "calendar-date").set_text("2027-02-01");
    entry(&shell, "calendar-end-date").set_text("2027-02-28");
    // Never accept a different calendar date or color by silently
    // truncating an overlong paste before validation.
    for (field, pasted) in [
        ("calendar-date", "2027-02-011"),
        ("calendar-end-date", "2027-02-281"),
        ("calendar-color", "#AABBCC11"),
    ] {
        let input = entry(&shell, field);
        let previous = input.text();
        input.set_text(pasted);
        click(&shell, "calendar-save");
        assert!(named(&shell, "calendar-error").is_some());
        assert_eq!(entry(&shell, field).text(), pasted);
        input.set_text(&previous);
    }
    click(&shell, "calendar-color-iris");
    click(&shell, "calendar-save");
    click(&shell, "calendar-day-2027-02-12");
    for (name, start, end, color) in [
        ("Snowshoe tour", "09:00", "11:30", "sun"),
        ("Lunch at the lodge", "12:30", "13:45", "lagoon"),
    ] {
        click(&shell, "calendar-add-event");
        entry(&shell, "calendar-title").set_text(name);
        entry(&shell, "calendar-time").set_text(start);
        entry(&shell, "calendar-end-time").set_text(end);
        click(&shell, &format!("calendar-color-{color}"));
        fit(&shell);
        if color == "sun" {
            screenshot(&shell, "calendar-swatches");
        }
        click(&shell, "calendar-save");
    }
    screenshot(&shell, "calendar-colors");
    let selected = day(&shell, "2027-02-12");
    assert!(selected
        .tooltip_text()
        .unwrap()
        .contains("3 events (Iris, Sun, Lagoon)"));
    dot_pixels(
        &selected,
        &[[192, 159, 255], [248, 209, 101], [81, 216, 221]],
    );
    dot_pixels(&day(&shell, "2027-02-23"), &[[192, 159, 255]]);
    click(&shell, "calendar-edit-1");
    let input = entry(&shell, "calendar-color");
    input.set_text("#facegg");
    click(&shell, "calendar-save");
    assert!(label(&shell, "calendar-error").contains("swatch"));
    assert_eq!(saved()["items"][0]["color"], "#C09FFF");
    input.set_text("#1122aa");
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][0]["color"], "#1122AA");
    for n in [1, 12, 28] {
        dot_pixels(&day(&shell, &format!("2027-02-{n:02}")), &[[17, 34, 170]]);
    }
    click(&shell, "calendar-edit-1");
    assert_eq!(entry(&shell, "calendar-color").text(), "#1122AA");
    click(&shell, "calendar-cancel");
    for (n, hex) in ["#FFD0A8", "#000000", "#ffffff"].into_iter().enumerate() {
        click(&shell, "calendar-add-event");
        entry(&shell, "calendar-title").set_text(&format!("Additional event {n}"));
        entry(&shell, "calendar-color").set_text(hex);
        click(&shell, "calendar-save");
    }
    assert!(day(&shell, "2027-02-12")
        .tooltip_text()
        .unwrap()
        .contains("6 events"));
    assert!(day(&shell, "2027-02-12")
        .tooltip_text()
        .unwrap()
        .contains("more"));
    click(&shell, "calendar-list-next");
    assert!(named(&shell, "calendar-edit-6").is_some());

    // A Friday remains a Friday when the grid starts on Monday.
    click(&shell, "calendar-edit-6");
    named(&shell, "calendar-repeat")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
        .set_active(Some(3));
    click(&shell, "calendar-save");
    assert!(day(&shell, "2027-02-19")
        .tooltip_text()
        .unwrap()
        .contains("2 events"));
    assert!(day(&shell, "2027-02-20")
        .tooltip_text()
        .unwrap()
        .contains("1 event"));
    click(&shell, "calendar-day-2027-02-19");
    assert!(named(&shell, "calendar-edit-6").is_some());
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_compact() {
    env::set_var("GTK_THEME", "Breeze-Dark");
    let shell = private_shell("calendar-compact");
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(240);
    }
    click(&shell, "Calendar");
    click(&shell, "calendar-add-event");
    entry(&shell, "calendar-title").set_text("Evening walk");
    click(&shell, "calendar-color-leaf");
    let field = entry(&shell, "calendar-color");
    assert_eq!(field.text(), "#92DE86");
    fit(&shell);
    let root = named(&shell, "calendar")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    assert!(!root.is_overlay_scrolling());
    assert!(!root.hscrollbar().unwrap().is_mapped());
    if !shell.nested {
        assert!(root.vscrollbar().unwrap().is_mapped());
        let (field_left, _) = field.translate_coordinates(&root, 0, 0).unwrap();
        let bar = root.vscrollbar().unwrap();
        let (right, _) = bar.translate_coordinates(&root, 0, 0).unwrap();
        assert!(field_left + field.allocated_width() <= right);
        screenshot(&shell, "calendar-compact");
        let pos = root.vadjustment();
        pos.set_value(pos.upper() - pos.page_size());
        pump(100);
        let save = button(&shell, "calendar-save");
        let (_, y) = save.translate_coordinates(&root, 0, 0).unwrap();
        assert!(y > 0 && y + save.allocated_height() <= root.allocated_height() + 1);
    }
    click(&shell, "calendar-save");
    fit(&shell);
    assert_eq!(saved()["items"][0]["color"], "#92DE86");
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn calendar_clock_format() {
    let shell = private_shell("calendar-clock");
    let year = DateTime::now_local().unwrap().year() + 1;
    let show = |clock: &str| {
        shell.show_setting("language");
        pump(130);
        click(&shell, clock);
        shell.close();
        pump(70);
        click(&shell, "Calendar");
        choose_february(&shell, year);
    };
    show("12-Hour");
    click(&shell, "calendar-add-event");
    entry(&shell, "calendar-title").set_text("Observatory visit");
    let from = entry(&shell, "calendar-time");
    let to = entry(&shell, "calendar-end-time");
    let am_pm = period(&shell, "calendar-time");
    let ending = period(&shell, "calendar-end-time");
    // Simulate GTK inserting the user's whole clipboard selection.
    from.set_text("");
    let mut cursor = 0;
    from.insert_text("11:45 PM", &mut cursor);
    assert_eq!(from.text(), "11:45");
    assert_eq!(am_pm.active_text().unwrap(), "PM");
    am_pm.set_active(Some(0));
    click(&shell, "30 min");
    assert_eq!(am_pm.active_text().unwrap(), "AM");
    assert_eq!(to.text(), "12:15");
    assert_eq!(ending.active_text().unwrap(), "PM");
    // A period change alone must move the preset across midnight.
    am_pm.set_active(Some(1));
    assert_eq!(to.text(), "12:15");
    assert_eq!(ending.active_text().unwrap(), "AM");
    assert_eq!(
        entry(&shell, "calendar-end-date").text(),
        format!("{year}-02-02")
    );
    assert_eq!(label(&shell, "calendar-duration"), "30m");
    ending.set_active(Some(1));
    assert_eq!(label(&shell, "calendar-duration"), "12h 30m");
    // A manual period selection pins that endpoint until another preset.
    from.set_text("11:30");
    assert_eq!(label(&shell, "calendar-duration"), "12h 45m");
    from.set_text("11:45");
    click(&shell, "30 min");
    fit(&shell);
    screenshot(&shell, "calendar-12h");
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][0]["minute"], 1425);
    assert_eq!(saved()["items"][0]["end"]["minute"], 15);

    click(&shell, "calendar-add-task");
    entry(&shell, "calendar-title").set_text("Pack telescope");
    let due = period(&shell, "calendar-time");
    assert!(!due.is_sensitive());
    click(&shell, "calendar-all-day");
    assert!(due.is_sensitive());
    entry(&shell, "calendar-time").set_text("12:00");
    due.set_active(Some(1));
    click(&shell, "calendar-save");
    assert_eq!(saved()["items"][1]["minute"], 720);

    click(&shell, "calendar-add-alarm");
    entry(&shell, "calendar-title").set_text("Midnight reminder");
    entry(&shell, "calendar-time").set_text("00:00");
    click(&shell, "calendar-save");
    assert!(label(&shell, "calendar-error").contains("AM or PM"));
    entry(&shell, "calendar-time").set_text("12:00");
    period(&shell, "calendar-time").set_active(Some(0));
    click(&shell, "calendar-save");
    let before = saved();
    assert_eq!(before["items"][2]["minute"], 0);
    screenshot(&shell, "calendar-agenda-12h");

    // Toggle via Aster Settings, then revisit all three original entries.
    // Loading the same saved minutes in another format must never reschedule.
    shell.close();
    show("24-Hour");
    for (id, expected) in [(1, "23:45"), (2, "12:00"), (3, "00:00")] {
        click(&shell, &format!("calendar-edit-{id}"));
        assert_eq!(entry(&shell, "calendar-time").text(), expected);
        assert!(named(&shell, "calendar-time-period").is_none());
        if id == 1 {
            assert_eq!(entry(&shell, "calendar-end-time").text(), "00:15");
            assert!(named(&shell, "calendar-end-time-period").is_none());
            screenshot(&shell, "calendar-24h");
            let start = entry(&shell, "calendar-time");
            start.set_text("");
            let mut cursor = 0;
            start.insert_text("11:45 p. m.", &mut cursor);
            assert_eq!(start.text(), "23:45");
        }
        click(&shell, "calendar-save");
    }
    assert_eq!(saved(), before);

    // The panel's clock toggle is another route to the same preference.
    shell.close();
    shell.taskbar().set_hours24(false);
    click(&shell, "Calendar");
    choose_february(&shell, year);
    click(&shell, "calendar-edit-1");
    assert_eq!(entry(&shell, "calendar-time").text(), "11:45");
    assert_eq!(period(&shell, "calendar-time").active_text().unwrap(), "PM");
    assert_eq!(entry(&shell, "calendar-end-time").text(), "12:15");
    assert_eq!(
        period(&shell, "calendar-end-time").active_text().unwrap(),
        "AM"
    );
    click(&shell, "calendar-all-day");
    assert!(named(&shell, "calendar-time-period").is_none());
    assert!(named(&shell, "calendar-end-time-period").is_none());
    shell.window.close();
}
