//! Share one set of system readings across the live widgets. CPU usage needs
//! the difference between consecutive samples. Disk capacity changes slowly
//! enough to refresh once a minute.
//!
//! Expand known template fields from these readings so adding a second
//! monitor card doesn't trigger another pass over the same kernel counters.

use super::Workspace;
use crate::tray::system::{memory_sample, storage, Cpu};
use std::{cell::Cell, rc::Rc};

/// A custom card only asks for the fields it actually contains. The
/// workspace combines these requests once when its cards are built.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Sources {
    cpu: bool,
    ram: bool,
    disk: bool,
}

impl Sources {
    pub const ALL: Self = Self {
        cpu: true,
        ram: true,
        disk: true,
    };

    pub fn for_template(text: &str) -> Self {
        Self {
            cpu: text.contains(FIELDS[3].1),
            ram: text.contains(FIELDS[4].1),
            disk: text.contains(FIELDS[5].1),
        }
    }

    pub fn combine(self, other: Self) -> Self {
        Self {
            cpu: self.cpu || other.cpu,
            ram: self.ram || other.ram,
            disk: self.disk || other.disk,
        }
    }

    pub fn interval(self) -> Option<u32> {
        if self.cpu || self.ram {
            Some(3)
        } else {
            self.disk.then_some(60)
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Readings {
    last_cpu: Option<Cpu>,
    pub values: [Option<u8>; 3],
    disk_age: u8,
}

impl Readings {
    /// A delta spanning a film or a long fullscreen game is not a live
    /// CPU percentage. Start a new interval on return.
    pub fn skip_interval(&mut self) {
        self.last_cpu = None;
        self.values[0] = None;
        self.disk_age = 0;
    }

    fn update(mut self, sources: Sources) -> Self {
        if sources.cpu {
            let next = Cpu::sample();
            self.values[0] = next
                .zip(self.last_cpu)
                .and_then(|(now, then)| now.usage(then));
            self.last_cpu = next;
        }
        if sources.ram {
            self.values[1] = memory_sample().map(|ram| (100. * ram.fraction()).round() as u8);
        }
        if sources.disk {
            if self.disk_age == 0 {
                self.values[2] = storage().map(|disk| (100. * disk.fraction()).round() as u8);
            }
            // A disk-only subscription is already on a minute cadence.
            if sources.cpu || sources.ram {
                self.disk_age = (self.disk_age + 1) % 20;
            }
        }
        self
    }

    pub fn format(&self, index: usize) -> String {
        self.values[index].map_or_else(|| "–".to_string(), |v| format!("{v}%"))
    }
}

/// The workspace owns the only strong reference between callbacks. A
/// completed worker cannot update a different visit, even for the same ID.
pub(super) struct Sampler {
    pub sources: Sources,
    seconds: u32,
    timer: Cell<Option<glib::SourceId>>,
}

impl Drop for Sampler {
    fn drop(&mut self) {
        if let Some(id) = self.timer.take() {
            id.remove();
        }
    }
}

impl Sampler {
    pub fn start(board: &Rc<Workspace>, sources: Sources) -> Option<Rc<Self>> {
        let seconds = sources.interval()?;
        let sampler = Rc::new(Self {
            sources,
            seconds,
            timer: Cell::default(),
        });
        sampler.read(board);
        Some(sampler)
    }

    fn read(self: &Rc<Self>, board: &Rc<Workspace>) {
        let previous = *board.metrics.borrow();
        let sources = self.sources;
        let weak = Rc::downgrade(self);
        let workspace = Rc::downgrade(board);
        glib::MainContext::default().spawn_local(async move {
            // A switch or unmap can retire this request before its
            // first turn on the main context.
            if weak.strong_count() == 0 {
                return;
            }
            let result = gio::spawn_blocking(move || previous.update(sources)).await;
            let (Some(sampler), Some(board)) = (weak.upgrade(), workspace.upgrade()) else {
                return;
            };
            let metrics = result.unwrap_or_default();
            board.metrics.replace(metrics);
            for view in board.views.borrow().iter() {
                if view.sources.interval().is_some() {
                    (view.refresh)(&metrics);
                }
            }
            // Schedule after completion. Even a slow filesystem query
            // cannot overlap another tick or block keyboard input.
            let id = glib::timeout_add_seconds_local_once(sampler.seconds, move || {
                if let (Some(sampler), Some(board)) = (weak.upgrade(), workspace.upgrade()) {
                    sampler.timer.take();
                    sampler.read(&board);
                }
            });
            sampler.timer.set(Some(id));
        });
    }
}

pub(super) fn date(format: &str) -> String {
    glib::DateTime::now_local()
        .map(|now| crate::locale::date(&now, format))
        .unwrap_or_else(|_| "–".into())
}

pub(super) const FIELDS: [(&str, &str); 6] = [
    ("Time", "{time}"),
    ("Date", "{date}"),
    ("Day", "{day}"),
    ("CPU", "{cpu}"),
    ("RAM", "{ram}"),
    ("Disk", "{disk}"),
];

/// Templates are deliberately plain text. No HTML, executable expressions,
/// shell commands, or implicit file/network access are interpreted here.
pub(super) fn expand(text: &str, metrics: &Readings) -> String {
    let mut result = text.to_owned();
    for (index, (_, token)) in FIELDS.iter().enumerate() {
        if result.contains(token) {
            let value = match index {
                0 => date("%H:%M"),
                1 => date("%b %-d, %Y"),
                2 => date("%A"),
                _ => metrics.format(index - 3),
            };
            result = result.replace(token, &value);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_cards_combine_only_requested_counters() {
        let fields = Sources::for_template;
        for text in ["", "{RAM}", "{clock} {date} {time} {day}", "Disk and RAM"] {
            assert_eq!(fields(text).interval(), None);
        }
        let disk = fields("{disk} {disk}");
        let ram = fields("{ram}");
        let cpu = fields("{cpu}");
        assert_eq!(disk.interval(), Some(60));
        assert_eq!(ram.interval(), Some(3));
        assert_eq!(cpu.interval(), Some(3));
        assert!(!ram.cpu && !ram.disk);
        assert!(!cpu.ram && !cpu.disk);
        assert_eq!(cpu.combine(disk).combine(ram), Sources::ALL);
        assert_eq!(Sources::ALL.interval(), Some(3));
        let mut counters = Readings {
            values: [Some(47), Some(81), None],
            disk_age: 5,
            ..Default::default()
        };
        counters.skip_interval();
        assert_eq!(counters.values, [None, Some(81), None]);
        assert_eq!(counters.disk_age, 0);
    }

    #[test]
    fn templates_only_expand_known_fields() {
        let data = Readings {
            values: [Some(23), None, Some(58)],
            ..Default::default()
        };
        assert_eq!(
            expand("{cpu}  {disk}  {cpu}  {ram} ${HOME} <b>hi</b>", &data),
            "23%  58%  23%  – ${HOME} <b>hi</b>"
        );
    }
}
