//! Language and calendar preferences for this Aster profile. None of these
//! settings change the process locale, system timezone or a child environment.
mod adaptive_sync;
mod advanced_search;
mod appimage;
mod audio_profiles;
mod calculator;
mod canvas;
mod capture;
mod carousel;
mod clip_editor;
mod dates;
mod decorations;
pub(crate) mod devices;
mod diagnostics;
mod display_profiles;
mod downloads;
mod explain;
mod extract;
mod gaming;
mod history;
mod launcher;
mod presentation;
mod project_windows;
mod scenes;
mod settings_forms;
mod spanish;
mod startup_apps;
mod startup_insights;
mod studio;
mod studio_image;
mod studio_record;
mod support;
mod time_machine;
mod transfers;
mod transitions;
mod tray;
mod widgets;
mod window_tools;

use crate::{config, panel::Panel, ui, widgets::Board};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

// Look up the original key in each feature catalog once. A translated
// phrase might itself be a valid key in another module.
fn additional_spanish(text: &str) -> &str {
    for lookup in [
        adaptive_sync::tr,
        advanced_search::tr,
        appimage::tr,
        calculator::tr,
        canvas::tr,
        carousel::tr,
        downloads::tr,
        transfers::tr,
        capture::tr,
        clip_editor::tr,
        devices::tr,
        diagnostics::tr,
        display_profiles::tr,
        explain::tr,
        extract::tr,
        gaming::tr,
        history::tr,
        launcher::tr,
        project_windows::tr,
        scenes::tr,
        settings_forms::tr,
        startup_apps::tr,
        startup_insights::tr,
        studio::tr,
        decorations::tr,
        studio_image::tr,
        studio_record::tr,
        support::tr,
        audio_profiles::tr,
        presentation::tr,
        time_machine::tr,
        transitions::tr,
        tray::tr,
        widgets::tr,
        window_tools::tr,
    ] {
        let translated = lookup(text);
        if translated != text {
            return translated;
        }
    }
    text
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Language {
    #[default]
    English,
    Spanish,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    #[default]
    Automatic,
    MonthFirst,
    DayFirst,
    Iso,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Week {
    #[default]
    Automatic,
    Sunday,
    Monday,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    language: Language,
    date: Order,
    week: Week,
}

thread_local! {
    // UI strings are read on the GTK thread. Workers remain independent of
    // display preferences and no menu or calendar cell has to read a file.
    static PREFS: Cell<Preferences> = Cell::new(Preferences::default());
    // The taskbar already owns the 12/24-hour preference. A second copy here
    // would get out of sync on restoring a taskbar backup or editing the Dock.
    static BOARD: RefCell<Weak<Board>> = const { RefCell::new(Weak::new()) };
    static CLOCK: RefCell<Weak<Panel>> = const { RefCell::new(Weak::new()) };
    // Native windows may stay mapped while covered or minimized. A map
    // signal alone no longer keeps simultaneous clock editors in sync.
    static CLOCK_EDITORS: RefCell<Vec<(glib::WeakRef<gtk::ToggleButton>, bool)>> = const { RefCell::new(Vec::new()) };
}

/// Call after acquiring the profile lock, before constructing any shell UI.
pub(crate) fn initialize() {
    PREFS.set(config::load_for_limited(0, "language", 64 * 1024));
}

pub(crate) fn spanish() -> bool {
    PREFS.get().language == Language::Spanish
}

pub(crate) fn bind_clock(panel: &Rc<Panel>) {
    CLOCK.with_borrow_mut(|weak| *weak = Rc::downgrade(panel));
}

pub(crate) fn bind_clock_editor(button: &impl IsA<gtk::ToggleButton>, represents_24h: bool) {
    CLOCK_EDITORS.with_borrow_mut(|editors| {
        editors.retain(|(button, _)| button.upgrade().is_some());
        editors.push((button.as_ref().downgrade(), represents_24h));
    });
}

pub(crate) fn clock_changed(hours24: bool) {
    // GTK may emit toggled synchronously. Release the list before
    // changing controls, and skip buttons already reflecting this edit.
    let editors = CLOCK_EDITORS.with_borrow(|editors| editors.clone());
    for (editor, value) in editors {
        if let Some(button) = editor.upgrade() {
            let selected = value == hours24;
            // A radio group deselects the other option itself.
            if (selected || !button.is::<gtk::RadioButton>()) && selected != button.is_active() {
                button.set_active(selected);
            }
        }
    }
}

pub(crate) fn bind_board(board: &Rc<Board>) {
    BOARD.with_borrow_mut(|weak| *weak = Rc::downgrade(board));
}

fn clock() -> Option<Rc<Panel>> {
    CLOCK.with_borrow(Weak::upgrade)
}

/// Only pass interface strings. User text, protocol tags and stored IDs
/// stay exactly as supplied, even if they look like an English menu label.
pub(crate) fn tr(text: &str) -> &str {
    match PREFS.get().language {
        Language::English => text,
        Language::Spanish => spanish::tr(text),
    }
}

pub(crate) fn date(instant: &glib::DateTime, format: &str) -> String {
    PREFS.get().date(instant, format)
}

/// A separate period picker must display exactly the same digits as
/// the agenda. Never split a localized string (Spanish periods have spaces).
pub(crate) fn time_digits(minute: u16, hours24: bool) -> String {
    let (h, m) = (minute / 60, minute % 60);
    if hours24 {
        format!("{h:02}:{m:02}")
    } else {
        format!("{}:{m:02}", (h + 11) % 12 + 1)
    }
}

pub(crate) fn period(pm: bool) -> &'static str {
    PREFS.get().period(pm)
}

pub(crate) fn time(minute: u16, hours24: bool) -> String {
    PREFS.get().time(minute, hours24)
}

/// A short local wall-clock reading, shared by preview and status cards.
pub(crate) fn timestamp(now: &glib::DateTime) -> String {
    time(
        (now.hour() * 60 + now.minute()) as u16,
        clock().is_some_and(|panel| panel.hours24()),
    )
}

/// Several checkpoints can share a minute. Keep the same local time and
/// day period as the taskbar, with seconds to distinguish quick edits.
pub(crate) fn timestamp_seconds(now: &glib::DateTime) -> String {
    let hours24 = clock().is_some_and(|panel| panel.hours24());
    let digits = time_digits((now.hour() * 60 + now.minute()) as u16, hours24);
    let mut time = format!("{digits}:{:02}", now.second());
    if !hours24 {
        time.push(' ');
        time.push_str(period(now.hour() >= 12));
    }
    time
}

/// Offset from Sunday for display only. Weekday recurrences always use
/// GLib's weekday numbering, independent of the first visible column.
pub(crate) fn week_offset() -> i32 {
    PREFS.get().week_offset()
}

pub(crate) fn panel() -> gtk::Widget {
    let root = ui::vbox(14);
    form(&root);
    // Taskbar & Dock edits the shared clock format even while Settings
    // is minimized. Rebuild only after another editor changed the value.
    let current = || (PREFS.get(), clock().is_some_and(|p| p.hours24()));
    let seen = Rc::new(Cell::new(current()));
    root.connect_unmap(glib::clone!(@strong seen => move |_| seen.set(current())));
    root.connect_map(move |root| {
        if seen.get() != current() {
            rebuild(root, false);
        }
    });
    root.upcast()
}

fn example(label: &gtk::Label) {
    let Ok(now) = glib::DateTime::now_local() else {
        label.set_text("–");
        return;
    };
    let first = if week_offset() == 1 {
        "Monday"
    } else {
        "Sunday"
    };
    label.set_text(&format!(
        "{}  ·  {}\n{}  ·  {}",
        date(&now, "%A, %B %e, %Y"),
        timestamp(&now),
        tr("First Day of the Week"),
        tr(first),
    ));
}

fn change(root: &gtk::Box, preview: &gtk::Label, update: impl FnOnce(&mut Preferences)) {
    let saved = PREFS.get();
    let mut next = saved;
    update(&mut next);
    let failed = config::save("language", &next).is_err();
    if !failed {
        PREFS.set(next);
        if next.language != saved.language {
            crate::session::lock_screen::set_spanish(spanish());
        }
        if let Some(panel) = clock() {
            panel.refresh_language(next.language != saved.language);
        }
        if let Some(board) = BOARD.with_borrow(Weak::upgrade) {
            board.refresh_language(next.language != saved.language);
        }
    }
    if !failed && next.language == saved.language {
        for child in root.children() {
            if child.widget_name() == "regional-save-error" {
                root.remove(&child);
            }
        }
        example(preview);
        return;
    }
    // Wait for GTK to finish emitting toggled. A minimized page still needs
    // the new labels or save error. The weak reference releases a closed page.
    glib::idle_add_local_once(glib::clone!(@weak root => move || {
        rebuild(&root, failed);
    }));
}

fn rebuild(root: &gtk::Box, failed: bool) {
    let focused = root.is_mapped() && root.focus_child().is_some();
    for child in root.children() {
        root.remove(&child);
    }
    if failed {
        let error = ui::paragraph(
            tr("Couldn’t save the change. Previous settings restored."),
            "pref-value",
        );
        error.set_widget_name("regional-save-error");
        root.add(&error);
    }
    form(root);
    root.show_all();
    if focused {
        root.child_focus(gtk::DirectionType::TabForward);
    }
}

fn form(root: &gtk::Box) {
    use crate::ui::preferences::{choices, group};
    let prefs = PREFS.get();
    let preview = ui::paragraph("", "pref-value");
    preview.set_widget_name("regional-example");
    preview.connect_map(example);
    let language = group(tr("Display Language"));
    language.add(&choices(
        "",
        &["English", "Español"],
        prefs.language as usize,
        glib::clone!(@weak root, @weak preview => move |i| {
            change(&root, &preview, |p| p.language = [Language::English, Language::Spanish][i]);
        }),
    ));
    language.add(&ui::paragraph(tr("Reopen Settings, Start and Calendar to see the new language. Restart Aster to update all tooltips. Some tools remain in English."), "pref-help"));
    root.add(&language);

    let dates = group(tr("Calendar and Clock"));
    dates.add(&preview);
    dates.add(&choices(
        tr("Date Order"),
        &[tr("Auto"), tr("Month First"), tr("Day First"), "ISO"],
        prefs.date as usize,
        glib::clone!(@weak root, @weak preview => move |i| {
            change(&root, &preview, |p| p.date = [Order::Automatic, Order::MonthFirst, Order::DayFirst, Order::Iso][i]);
        }),
    ));
    dates.add(&choices(
        tr("Week Starts"),
        &[tr("Auto"), tr("Sunday"), tr("Monday")],
        prefs.week as usize,
        glib::clone!(@weak root, @weak preview => move |i| {
            change(&root, &preview, |p| p.week = [Week::Automatic, Week::Sunday, Week::Monday][i]);
        }),
    ));
    if let Some(panel) = clock() {
        let (row, selected) = crate::ui::preferences::choice_row(
            tr("Clock"),
            &[tr("12-Hour"), tr("24-Hour")],
            usize::from(panel.hours24()),
            glib::clone!(@weak panel, @weak preview => move |i| {
                if panel.hours24() != (i == 1) { panel.set_hours24(i == 1); }
                example(&preview);
            }),
        );
        for button in selected.group() {
            // Bind by value, not by GTK's reverse group insertion order.
            bind_clock_editor(&button, (button == selected) == panel.hours24());
        }
        dates.add(&row);
    }
    dates.add(&ui::paragraph(tr("Auto follows the language. Clock format applies to the taskbar, calendar and notifications. Enter dates as YYYY-MM-DD."), "pref-help"));
    root.add(&dates);
    root.add(&ui::paragraph(
        tr("These settings only affect Aster. Your system language and time zone stay the same."),
        "pref-help",
    ));
}
