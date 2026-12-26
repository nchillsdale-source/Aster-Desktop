//! Inline calendar editor. A draft is not committed until Save succeeds.
//! Notes stay on this machine and never become
//! a notification payload or background AI context.
mod clock;

use super::{
    model::{Day, End, Item, Kind, Repeat},
    view::{visible, View},
};
use crate::{locale::tr, ui};
use clock::ClockField;
use glib::{clone, DateTime};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

const LEADS: [(Option<u16>, &str); 7] = [
    (None, "None"),
    (Some(0), "At the Time"),
    (Some(5), "5 Minutes Before"),
    (Some(10), "10 Minutes Before"),
    (Some(15), "15 Minutes Before"),
    (Some(60), "1 Hour Before"),
    (Some(1440), "24 Hours Before"),
];

fn field(container: &gtk::Box, name: &str, value: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = ui::hbox(9);
    let label = ui::label(tr(name), "calendar-field");
    label.set_width_chars(9);
    label.set_mnemonic_widget(Some(value));
    row.add(&label);
    row.pack_start(value, true, true, 0);
    container.add(&row);
    row
}

fn entry(key: &str, text: &str, hint: &str, limit: i32) -> gtk::Entry {
    let value = gtk::Entry::new();
    value.set_widget_name(key);
    value.set_max_length(limit);
    value.set_placeholder_text(Some(tr(hint)));
    value.set_width_chars(9);
    value.set_text(text);
    value
}

fn choose<T: Copy + PartialEq>(key: &str, options: &[(T, &str)], initial: T) -> gtk::ComboBoxText {
    let menu = gtk::ComboBoxText::new();
    menu.set_widget_name(key);
    for (_, name) in options {
        menu.append_text(tr(name));
    }
    let selected = options
        .iter()
        .position(|(op, _)| *op == initial)
        .unwrap_or(0);
    menu.set_active(Some(selected as u32));
    menu
}

/// The editor stores local times. A fall-back hour can occur twice.
/// Do not silently turn an elapsed preset into a different duration when
/// formatting the result as HH:MM discards its UTC offset.
pub(super) fn preset_end(start: i64, minutes: u16) -> Option<(Day, u16)> {
    let at = start.checked_add(i64::from(minutes) * 60)?;
    let end = DateTime::from_unix_local(at).ok()?;
    let day = Day::of(&end);
    let minute = (end.hour() * 60 + end.minute()) as u16;
    (day.at(minute) == Some(at)).then_some((day, minute))
}

struct Editor {
    original: Item,
    title: gtk::Entry,
    color: gtk::Entry,
    date: gtk::Entry,
    when: ClockField,
    all_day: gtk::CheckButton,
    end_day: gtk::Entry,
    end_time: ClockField,
    repeat: gtk::ComboBoxText,
    reminder: gtk::ComboBoxText,
    sound: gtk::CheckButton,
    enabled: gtk::CheckButton,
    notes: gtk::Entry,
    error: gtk::Label,
}

impl Editor {
    fn from(item: Item, hours24: bool) -> Self {
        let all_day = gtk::CheckButton::with_label(if item.kind == Kind::Task {
            tr("No Due Time")
        } else {
            tr("All Day")
        });
        all_day.set_widget_name("calendar-all-day");
        all_day.set_active(item.minute.is_none());
        let sound = gtk::CheckButton::with_label(tr("Play Alarm Sound"));
        sound.set_widget_name("calendar-sound");
        sound.set_active(item.sound);
        let enabled = gtk::CheckButton::with_label(tr("Enabled"));
        enabled.set_widget_name("calendar-enabled");
        enabled.set_active(item.enabled);
        let repeats = Repeat::ALL.map(|r| (r, r.label()));
        let error = ui::paragraph("", "warning");
        error.set_widget_name("calendar-error");
        visible(&error, false);
        let reminder = choose("calendar-reminder", &LEADS, item.reminder);
        // Imported or older entries may carry a valid lead time that is
        // absent from the short preset list. Never lose it on a title edit.
        if let Some(minutes) = item
            .reminder
            .filter(|_| !LEADS.iter().any(|(m, _)| *m == item.reminder))
        {
            reminder.append_text(&format!("{minutes} {}", tr("minutes before")));
            reminder.set_active(Some(LEADS.len() as u32));
        }
        Self {
            // Keep the displayed widths compact, but let the parsers see
            // trailing characters. GTK would otherwise truncate a pasted
            // date like 2027-02-011 or an eight-digit color to a valid one.
            color: entry("calendar-color", &item.color.hex(), "#RRGGBB", 32),
            title: entry(
                "calendar-title",
                &item.title,
                match item.kind {
                    Kind::Event => "Event name",
                    Kind::Task => "What needs doing?",
                    Kind::Alarm => "Alarm name",
                },
                120,
            ),
            date: entry("calendar-date", &item.day.iso(), "YYYY-MM-DD", 32),
            when: ClockField::new(
                "calendar-time",
                match item.kind {
                    Kind::Event => "Start Time",
                    Kind::Alarm => "Alarm Time",
                    Kind::Task => "Due Time",
                },
                item.minute.unwrap_or(540),
                hours24,
            ),
            all_day,
            end_day: entry(
                "calendar-end-date",
                &item.end.map_or(item.day, |end| end.day).iso(),
                "YYYY-MM-DD",
                32,
            ),
            end_time: ClockField::new(
                "calendar-end-time",
                "End Time",
                item.end.and_then(|end| end.minute).unwrap_or(600),
                hours24,
            ),
            repeat: choose("calendar-repeat", &repeats, item.repeat),
            reminder,
            sound,
            enabled,
            notes: entry(
                "calendar-notes",
                &item.notes,
                "Location or notes (optional)",
                600,
            ),
            error,
            original: item,
        }
    }

    fn form(self: &Rc<Self>, view: &Rc<View>, body: &gtk::Box, initial_duration: Option<u16>) {
        let kind = self.original.kind;
        body.add(&self.title);
        if kind == Kind::Event {
            field(body, "Color", &super::dots::choices(&self.color));
            self.event_fields(view, body, initial_duration);
        } else {
            field(body, "Date", &view.date_field(&self.date, "Choose Date"));
            let time = ui::hbox(7);
            time.pack_start(&self.when.row, true, true, 0);
            if kind == Kind::Task {
                time.add(&self.all_day);
            }
            field(body, "Time", &time);
        }
        if kind != Kind::Task {
            field(body, "Repeat", &self.repeat);
        }
        let reminder = field(body, "Remind Me", &self.reminder);
        if kind == Kind::Alarm {
            let switches = ui::hbox(16);
            switches.add(&self.enabled);
            switches.add(&self.sound);
            body.add(&switches);
        }
        let when = self.when.row.clone();
        let refresh = move |all_day: &gtk::CheckButton| {
            let timed = !all_day.is_active();
            when.set_sensitive(timed);
            reminder.set_no_show_all(false);
            reminder.show_all();
            visible(&reminder, timed && kind != Kind::Alarm);
        };
        refresh(&self.all_day);
        self.all_day.connect_toggled(refresh);
        body.add(&self.notes);
        let hint=ui::paragraph(
            tr("Local time. Reminders run while Aster is open. Do Not Disturb mutes sounds and banners."),
            "caption");
        hint.set_max_width_chars(41);
        body.add(&hint);
        body.add(&self.error);
    }

    fn event_fields(
        self: &Rc<Self>,
        view: &Rc<View>,
        body: &gtk::Box,
        initial_duration: Option<u16>,
    ) {
        let header = ui::hbox(9);
        header.add(&self.all_day);
        let duration = ui::label("", "caption");
        duration.set_widget_name("calendar-duration");
        duration.set_xalign(1.);
        header.pack_start(&duration, true, true, 0);
        body.add(&header);
        for (label, date, when) in [
            ("Starts", &self.date, &self.when),
            ("Ends", &self.end_day, &self.end_time),
        ] {
            let row = ui::hbox(8);
            let date = view.date_field(
                date,
                if label == "Starts" {
                    "Choose Start Date"
                } else {
                    "Choose End Date"
                },
            );
            row.pack_start(&date, true, true, 0);
            row.add(&when.row);
            field(body, label, &row);
        }
        // Moving the start follows the last duration preset. Typing or
        // choosing an end date pins that endpoint until the next preset.
        let preset = Rc::new(Cell::new(initial_duration));
        let syncing = Rc::new(Cell::new(false));
        let pin_end = clone!(@weak self as editor, @weak duration, @strong preset, @strong syncing => move || {
            if !syncing.get() {
                preset.set(None);
            }
            editor.sync_duration(&duration);
        });
        self.end_time.connect_changed(pin_end.clone());
        self.end_day.connect_changed(move |_| pin_end());
        let changed = Rc::new(
            clone!(@weak self as editor,@weak duration,@strong preset=>move ||{
                if let Some(minutes)=preset.get() {
                    syncing.set(true);
                    editor.suggest_end(minutes);
                    syncing.set(false);
                }
                editor.sync_duration(&duration);
            }),
        );
        // A fresh draft can already cross a clock change before the user
        // touches any field. Apply the initial hour as elapsed time too.
        // Existing events and reviewed drafts keep their chosen endpoints.
        changed();
        self.date
            .connect_changed(clone!(@strong changed => move |_| changed()));
        self.when
            .connect_changed(clone!(@strong changed => move || changed()));
        self.all_day
            .connect_toggled(clone!(@strong changed=> move |_|changed()));
        let presets = ui::hbox(6);
        presets.set_homogeneous(true);
        for (name, mins) in [
            ("30 min", 30),
            ("1 Hour", 60),
            ("2 Hours", 120),
            ("24 Hours", 1440),
        ] {
            let quick = ui::button(tr(name), "calendar-length");
            quick.connect_clicked(clone!(@strong preset,@strong changed=>move |_|{
                preset.set(Some(mins));
                changed();
            }));
            presets.add(&quick);
        }
        presets.show_all();
        visible(&presets, !self.all_day.is_active());
        self.all_day.connect_toggled(
            clone!(@weak presets=>move |check|visible(&presets,!check.is_active())),
        );
        body.add(&presets);
    }

    fn suggest_end(&self, minutes: u16) {
        let Ok(start) = self.date.text().parse::<Day>() else {
            return;
        };
        if self.all_day.is_active() {
            self.end_day.set_text(&start.iso());
            return;
        }
        // Add elapsed time, including over a spring-forward gap. Explicit
        // dates are always interpreted as the local wall time entered.
        let Ok(minute) = self.when.read() else {
            return;
        };
        let Some(at) = start.at(minute) else {
            return;
        };
        let Some((date, minute)) = preset_end(at, minutes) else {
            self.end_time.digits.set_text("");
            self.warn("The clock changes during this event. Choose an end time manually. Repeated times use the later hour.");
            return;
        };
        self.end_day.set_text(&date.iso());
        self.end_time.set(minute);
    }

    fn sync_duration(&self, label: &gtk::Label) {
        let timed = !self.all_day.is_active();
        visible(&self.when.row, timed);
        visible(&self.end_time.row, timed);
        let text = self
            .duration_label()
            .unwrap_or_else(|| tr("Check the range").into());
        label.set_text(&text);
    }

    fn duration_label(&self) -> Option<String> {
        let start = self.date.text().parse::<Day>().ok()?;
        let end = self.end_day.text().parse::<Day>().ok()?;
        if !self.all_day.is_active() {
            let from = start.at(self.when.read().ok()?)?;
            let to = end.at(self.end_time.read().ok()?)?;
            if to <= from {
                return None;
            }
            let m = (to - from) / 60;
            let mut parts = Vec::new();
            if m >= 1440 {
                parts.push(format!("{}d", m / 1440));
            }
            if m % 1440 >= 60 {
                parts.push(format!("{}h", m % 1440 / 60));
            }
            if m % 60 > 0 {
                parts.push(format!("{}m", m % 60));
            }
            Some(parts.join(" "))
        } else {
            let days = start.days_to(end) + 1;
            if days <= 0 {
                return None;
            }
            Some(if days == 1 {
                tr("1 day").into()
            } else {
                format!("{days} {}", tr("days · includes end date"))
            })
        }
    }

    fn read(&self) -> Result<Item, &'static str> {
        let mut item = self.original.clone();
        item.title = self.title.text().trim().to_owned();
        if item.kind == Kind::Event {
            item.color = self.color.text().parse()?;
        }
        item.notes = self.notes.text().trim().to_owned();
        item.day = self.date.text().parse::<Day>()?;
        let timed = item.kind == Kind::Alarm || !self.all_day.is_active();
        item.minute = if timed { Some(self.when.read()?) } else { None };
        item.end = if item.kind == Kind::Event {
            Some(End {
                day: self.end_day.text().parse::<Day>()?,
                minute: if timed {
                    Some(self.end_time.read()?)
                } else {
                    None
                },
            })
        } else {
            None
        };
        item.repeat = if item.kind == Kind::Task {
            Repeat::Once
        } else {
            Repeat::ALL[self.repeat.active().unwrap_or(0) as usize]
        };
        item.reminder = if item.kind == Kind::Alarm {
            Some(0)
        } else if !timed {
            None
        } else {
            self.reminder
                .active()
                .and_then(|index| LEADS.get(index as usize))
                .map_or(self.original.reminder, |choice| choice.0)
        };
        item.sound = item.kind == Kind::Alarm && self.sound.is_active();
        item.enabled = item.kind != Kind::Alarm || self.enabled.is_active();
        Ok(item)
    }

    fn save(&self, view: &Rc<View>) -> Result<(), &'static str> {
        let now = DateTime::now_local().map_err(|_| "Local time is unavailable.")?;
        let mut item = self.read()?;
        // Editing a week-long trip on its final day or a recurring event
        // years after its creation should not jump back to the very start.
        let current = view.selected.get();
        let selected = if item.id != 0 && item.listed_on(current) {
            current
        } else {
            item.first_date()
        };
        view.store.change(|data| {
            if item.id == 0 {
                item.scheduled(now.to_unix())?;
                data.add(item)?;
            } else {
                let existing = data.get_mut(item.id)?;
                // A reminder may fire while an editor is open. A title or
                // note change must not rearm it or discard a pending alert.
                let base = &self.original;
                if item.day == base.day
                    && item.minute == base.minute
                    && item.repeat == base.repeat
                    && item.reminder == base.reminder
                    && item.enabled == base.enabled
                {
                    if item.end != base.end {
                        item.check_local_times()?;
                    }
                    item.checked_at = existing.checked_at;
                    item.delivered = existing.delivered;
                    item.pending = existing.pending;
                    item.snooze = existing.snooze;
                    item.enabled = existing.enabled;
                } else {
                    item.scheduled(now.to_unix())?;
                }
                *existing = item;
            }
            Ok(())
        })?;
        view.selected.set(selected);
        view.back();
        Ok(())
    }

    fn warn(&self, text: &str) {
        self.error.set_text(tr(text));
        visible(&self.error, true);
    }
}

impl View {
    pub fn edit(self: &Rc<Self>, item: Item) {
        let initial_duration = (item.id == 0).then_some(60);
        self.edit_with_duration(item, initial_duration);
    }

    pub(super) fn edit_with_duration(self: &Rc<Self>, item: Item, initial_duration: Option<u16>) {
        let body = ui::vbox(11);
        let id = item.id;
        let title = format!(
            "{} {}",
            if id == 0 { "New" } else { "Edit" },
            item.kind.english_label()
        );
        let heading = self.secondary_heading(&title);
        body.add(&heading);
        let editor = Rc::new(Editor::from(item, self.hours24));
        // Editing after a delete request must remove the old confirmation.
        // Invalid-range warnings likewise expire when the draft changes.
        let delete = ui::button(tr("Delete"), "danger");
        let reset = Rc::new(clone!(@weak editor, @strong delete=>move ||{
            if editor.error.is_visible() {
                visible(&editor.error,false);
                delete.set_label(tr("Delete"));
            }
        }));
        for input in [
            &editor.title,
            &editor.color,
            &editor.date,
            &editor.end_day,
            &editor.notes,
        ] {
            input.connect_changed(clone!(@strong reset=>move |_|reset()));
        }
        for input in [&editor.when, &editor.end_time] {
            input.connect_changed(clone!(@strong reset => move || reset()));
        }
        for input in [&editor.enabled, &editor.sound, &editor.all_day] {
            input.connect_toggled(clone!(@strong reset=>move |_|reset()));
        }
        for menu in [&editor.repeat, &editor.reminder] {
            menu.connect_changed(clone!(@strong reset=>move |_|reset()));
        }
        editor.form(self, &body, initial_duration);
        let actions = ui::hbox(7);
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.set_widget_name("calendar-cancel");
        cancel.connect_clicked(clone!(@weak self as view=>move |_|{view.back();}));
        if id != 0 {
            delete.set_widget_name("calendar-delete");
            delete.connect_clicked(clone!(@weak editor,@weak self as view=>move |button|{
                if !button.is_mapped(){return;}
                if button.label().as_deref()!=Some(tr("Confirm")){
                    button.set_label(tr("Confirm"));
                    editor.warn(if editor.original.repeat==Repeat::Once {
                        "Press Confirm to delete this entry."
                    } else {"Press Confirm to delete the entire series."});
                    return;
                }
                match view.store.change(|data|{
                    data.items.retain(|entry|entry.id!=id);
                    Ok(())
                }){
                    Ok(())=>{view.back();}
                    Err(message)=>editor.warn(message),
                }
            }));
            actions.add(&delete);
        }
        let save = ui::button(if id == 0 { tr("Add") } else { tr("Save") }, "primary");
        save.set_widget_name("calendar-save");
        save.connect_clicked(clone!(@strong editor,@weak self as view=>move |button|{
            if button.is_mapped() {
                if let Err(message)=editor.save(&view){editor.warn(message);}
            }
        }));
        for input in [
            &editor.title,
            &editor.color,
            &editor.date,
            &editor.end_day,
            &editor.notes,
            &editor.when.digits,
            &editor.end_time.digits,
        ] {
            input.connect_activate(clone!(@weak save=>move |_|save.clicked()));
        }
        actions.pack_end(&save, false, false, 0);
        actions.pack_end(&cancel, false, false, 0);
        body.add(&actions);
        self.secondary("editor", &body);
        editor.title.grab_focus();
    }
}
