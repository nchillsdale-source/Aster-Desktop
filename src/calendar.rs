//! Profile-local calendar with a single schedule shared by all projects.
//! The panel already wakes on every minute boundary. Reuse that signal and
//! cache the next deadline instead of starting a daemon or a timer per item.
mod color;
mod dots;
mod draft;
mod editor;
mod grid;
mod model;
mod picker;
mod view;

#[cfg(test)]
mod tests;

use crate::{config, tray::notifications::Notifications};
pub(crate) use draft::Draft;
use glib::{DateTime, TimeZone};
use model::{Agenda, Day};
use std::{
    cell::{Cell, RefCell},
    fs::OpenOptions,
    io::{self, BufReader, Read},
    os::unix::fs::OpenOptionsExt,
    rc::{Rc, Weak},
};
use view::View;

pub(crate) struct Calendar {
    data: RefCell<Agenda>,
    // An invalid calendar must never be silently replaced by a blank one.
    locked: bool,
    save_failed: Cell<bool>,
    next: Cell<Option<i64>>,
    zone: RefCell<TimeZone>,
    today: Cell<Day>,
    offset: Cell<i64>,
    open: RefCell<Weak<View>>,
}

fn load() -> io::Result<Agenda> {
    const LIMIT: u64 = 20 * 1024 * 1024;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(config::directory().join("calendar.json"))?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let data: Agenda =
        serde_json::from_reader(BufReader::new(file.take(LIMIT + 1))).map_err(io::Error::other)?;
    data.check().map_err(io::Error::other)?;
    Ok(data)
}

impl Calendar {
    pub fn new() -> Rc<Self> {
        let (data, locked) = match load() {
            Ok(data) => (data, false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Agenda::default(), false),
            Err(_) => (Agenda::default(), true),
        };
        Self::from_loaded(data, locked, TimeZone::local())
    }

    fn from_loaded(data: Agenda, locked: bool, zone: TimeZone) -> Rc<Self> {
        Rc::new(Self {
            next: Cell::new(data.next_in(&zone)),
            zone: RefCell::new(zone),
            data: RefCell::new(data),
            locked,
            save_failed: Cell::new(false),
            today: Cell::new(Day::now()),
            offset: Cell::new(i64::MIN),
            open: RefCell::new(Weak::new()),
        })
    }

    pub fn focus_selected(&self) {
        if let Some(view) = self.open.borrow().upgrade() {
            view.focus_selected();
        }
    }

    pub fn back(&self) -> bool {
        self.open.borrow().upgrade().is_some_and(|view| view.back())
    }

    pub fn panel(self: &Rc<Self>, hours24: bool) -> gtk::Widget {
        View::build(self.clone(), hours24)
    }

    /// Keep the existing file and displayed state on a failed user save.
    /// The editor stays open, with its draft intact and a visible error.
    fn change(
        &self,
        edit: impl FnOnce(&mut Agenda) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.locked {
            return Err("Cannot read calendar.json. The existing file is protected.");
        }
        let mut copy = self.data.borrow().clone();
        edit(&mut copy)?;
        copy.check()?;
        config::save("calendar", &copy)
            .map_err(|_| "Could not save the calendar. Check free space and permissions.")?;
        let zone = TimeZone::local();
        self.next.set(copy.next_in(&zone));
        self.zone.replace(zone);
        self.data.replace(copy);
        self.save_failed.set(false);
        Ok(())
    }

    /// Normally the panel wakes only at minute boundaries. A snooze is
    /// relative to the click, so let that same clock wake a few seconds
    /// earlier if a reminder would otherwise be delayed by up to a minute.
    pub fn next_wake(&self, now: &DateTime) -> i64 {
        let until_minute = i64::from((60 - now.second()).max(1));
        self.next
            .get()
            .map_or(until_minute, |t| (t - now.to_unix()).clamp(1, until_minute))
    }

    /// Two zones may share today's UTC offset yet disagree on a future
    /// reminder after one of them changes clocks. GLib zones are immutable.
    /// Reuse the cached deadline while the local zone object is unchanged.
    fn refresh_zone(&self, zone: &TimeZone) -> bool {
        if *self.zone.borrow() == *zone {
            return false;
        }
        self.next.set(self.data.borrow().next_in(zone));
        self.zone.replace(zone.clone());
        true
    }

    pub fn tick(&self, now: &DateTime, notifications: &Rc<Notifications>) {
        let day = Day::of(now);
        let date_changed = self.today.replace(day) != day;
        let zone = TimeZone::local();
        let zone_changed = self.refresh_zone(&zone);
        // A clock change can move the displayed wall time of a snooze.
        let offset = now.utc_offset().as_seconds();
        let clock_changed = self.offset.replace(offset) != offset || zone_changed;
        let was_failed = self.save_failed.get();
        let due = self.next.get().is_some_and(|t| t <= now.to_unix());
        if due {
            let mut data = self.data.borrow_mut();
            let (alert, next) = data.tick_in(now.to_unix(), &zone);
            self.next.set(next);
            // A failing disk must not suppress an alarm or repeat it each
            // minute. Keep its pending acknowledgement in memory and retry.
            self.save_failed
                .set(config::save("calendar", &*data).is_err());
            drop(data);
            if let Some(alert) = alert {
                let heading = match alert.count {
                    1 if alert.missed => {
                        crate::locale::tr(&format!("Missed {}", alert.kind.english_label()))
                            .to_owned()
                    }
                    1 => alert.kind.label().to_owned(),
                    n => format!("{n} {}", crate::locale::tr("reminders")),
                };
                notifications.calendar(&heading, &alert.name, alert.sound);
            }
        } else if self.save_failed.get() && config::save("calendar", &*self.data.borrow()).is_ok() {
            self.save_failed.set(false);
        }
        if due || date_changed || clock_changed || was_failed != self.save_failed.get() {
            if let Some(view) = self.open.borrow().upgrade() {
                view.update(
                    date_changed || clock_changed,
                    due || was_failed != self.save_failed.get(),
                );
            }
        }
    }
}
