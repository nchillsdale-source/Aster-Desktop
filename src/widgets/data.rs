//! Share one set of system readings across the live widgets. CPU usage needs
//! the difference between consecutive samples. Disk capacity changes slowly
//! enough to refresh once a minute.
//!
//! Expand known template fields from these readings so adding a second
//! monitor card doesn't trigger another pass over the same kernel counters.

use gio::prelude::*;
use std::{
    fs,
    io::{BufRead, BufReader},
};

#[derive(Clone, Copy, Default, Debug)]
struct Cpu {
    idle: u64,
    total: u64,
}

impl Cpu {
    fn parse(stat: &str) -> Option<Self> {
        let mut line = stat.lines().next()?.split_whitespace();
        if line.next()? != "cpu" {
            return None;
        }
        // Linux accounts guest time in user/nice already. The first eight
        // columns run from user to steal, so summing more would double count.
        let mut fields = [0u64; 8];
        for field in &mut fields {
            *field = line.next()?.parse().ok()?;
        }
        Some(Self {
            idle: fields[3] + fields[4],
            total: fields.iter().sum(),
        })
    }

    fn usage(self, previous: Self) -> Option<u8> {
        percentage(
            self.total.checked_sub(previous.total)?,
            self.idle.checked_sub(previous.idle)?,
        )
    }
}

fn percentage(total: u64, available: u64) -> Option<u8> {
    (total > 0)
        .then(|| (100. * total.saturating_sub(available) as f64 / total as f64).round() as u8)
}

fn memory(info: &str) -> Option<u8> {
    let field = |prefix| {
        info.lines().find_map(|line| {
            line.strip_prefix(prefix)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
    };
    percentage(field("MemTotal:")?, field("MemAvailable:")?)
}

fn disk() -> Option<u8> {
    let info = gio::File::for_path("/")
        .query_filesystem_info("filesystem::size,filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    percentage(
        info.attribute_uint64("filesystem::size"),
        info.attribute_uint64("filesystem::free"),
    )
}

#[derive(Default)]
pub(super) struct Readings {
    last_cpu: Option<Cpu>,
    pub values: [Option<u8>; 3],
    disk_age: u8,
}

impl Readings {
    /// A delta spanning a film or a long fullscreen game is not a live
    /// CPU percentage. Start a new interval on return and refresh the
    /// disk reading too, since the minute counter was suspended.
    pub fn skip_interval(&mut self) {
        self.last_cpu = None;
        self.disk_age = 0;
    }

    pub fn update(&mut self) {
        // The first line holds the aggregate. Do not copy all per-core
        // and interrupt counters into a String every time a widget ticks.
        let next = fs::File::open("/proc/stat").ok().and_then(|file| {
            let mut line = String::new();
            BufReader::with_capacity(256, file)
                .read_line(&mut line)
                .ok()?;
            Cpu::parse(&line)
        });
        self.values[0] = next
            .zip(self.last_cpu)
            .and_then(|(now, then)| now.usage(then));
        self.last_cpu = next;
        self.values[1] = fs::read_to_string("/proc/meminfo")
            .ok()
            .as_deref()
            .and_then(memory);
        // File system capacity changes slowly. Poll it only once a minute.
        if self.disk_age == 0 {
            self.values[2] = disk();
        }
        self.disk_age = (self.disk_age + 1) % 20;
    }

    pub fn format(&self, index: usize) -> String {
        self.values[index].map_or_else(|| "–".to_string(), |v| format!("{v}%"))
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
    fn accurate_linux_deltas_exclude_guest_and_count_iowait_as_idle() {
        let old = Cpu::parse("cpu 40 0 20 30 10 0 0 0 5 0").unwrap();
        let new = Cpu::parse("cpu 50 0 30 100 20 0 0 0 8 0").unwrap();
        assert_eq!(new.usage(old), Some(20));
        assert_eq!(old.usage(new), None);
        assert_eq!(old.usage(old), None);
        assert_eq!(memory("MemTotal: 8000 kB\nMemAvailable: 2000 kB"), Some(75));
        assert_eq!(memory("MemTotal: 0 kB"), None);
        let mut counters = Readings {
            last_cpu: Some(new),
            disk_age: 5,
            ..Default::default()
        };
        counters.skip_interval();
        assert!(counters.last_cpu.is_none());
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
