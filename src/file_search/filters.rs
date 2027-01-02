//! Shared by the name index and Lumen's bounded folder reader. A search
//! stores the calendar choice, never a stale date calculated at save time.
use crate::locale::tr;
use glib::DateTime;
use serde::{Deserialize, Serialize};
use std::{fs::Metadata, io, os::unix::fs::MetadataExt, path::Path};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Category {
    #[default]
    Any,
    Files,
    Folders,
    Documents,
    Pdf,
    Images,
    Audio,
    Video,
    Archives,
    Code,
}

impl Category {
    pub const ALL: [(Self, &'static str); 10] = [
        (Self::Any, "Any type"),
        (Self::Files, "Files"),
        (Self::Folders, "Folders"),
        (Self::Documents, "Documents"),
        (Self::Pdf, "PDF"),
        (Self::Images, "Images"),
        (Self::Audio, "Audio"),
        (Self::Video, "Video"),
        (Self::Archives, "Archives"),
        (Self::Code, "Source code"),
    ];

    // Match extensions even for empty files. Never sniff the contents.
    pub fn matches(self, name: &Path, folder: bool) -> bool {
        match self {
            Self::Any => return true,
            Self::Folders => return folder,
            _ if folder => return false,
            Self::Files => return true,
            _ => (),
        }
        let Some(ext) = name.extension() else {
            return false;
        };
        let types = match self {
            Self::Documents => "txt md rtf doc docx docm odt ods odp pdf csv tsv xls xlsx xlsm ppt pptx pages numbers key epub",
            Self::Pdf => "pdf",
            Self::Images => "jpg jpeg jfif png gif webp avif bmp tif tiff heic heif jxl ico svg svgz raw dng cr2 nef psd xcf",
            Self::Audio => "mp3 flac wav ogg oga opus m4a aac wma aiff aif mid midi",
            Self::Video => "mp4 m4v mov mkv avi webm mpg mpeg ts m2ts ogv wmv flv 3gp",
            Self::Archives => "zip 7z rar tar gz tgz bz2 tbz tbz2 xz txz zst tzst lz lz4 cab cpio jar",
            Self::Code => "rs py js jsx ts tsx c h cpp cc hpp cs sh bash go java kt rb html css php lua sql swift dart vue xml toml json yaml yml",
            _ => return false,
        };
        types
            .split_ascii_whitespace()
            .any(|s| ext.eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Period {
    #[default]
    Any,
    Today,
    Yesterday,
    Week,
    Seven,
    Thirty,
    Month,
    Custom,
}

impl Period {
    pub const ALL: [(Self, &'static str); 8] = [
        (Self::Any, "Any time"),
        (Self::Today, "Today"),
        (Self::Yesterday, "Yesterday"),
        (Self::Week, "This week"),
        (Self::Seven, "Last 7 days"),
        (Self::Thirty, "Last 30 days"),
        (Self::Month, "This month"),
        (Self::Custom, "Custom dates"),
    ];
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Filters {
    pub category: Category,
    pub modified: Period,
    pub start: String,
    pub end: String,
    pub min: Option<u64>,
    pub max: Option<u64>,
}

fn day(text: &str) -> Option<DateTime> {
    if text.len() != 10
        || !text.is_ascii()
        || text.as_bytes()[4] != b'-'
        || text.as_bytes()[7] != b'-'
    {
        return None;
    }
    let part = |s: &str| {
        if s.bytes().all(|v| v.is_ascii_digit()) {
            s.parse::<i32>().ok()
        } else {
            None
        }
    };
    DateTime::from_local(
        part(&text[..4])?,
        part(&text[5..7])?,
        part(&text[8..])?,
        0,
        0,
        0.,
    )
    .ok()
}

#[derive(Debug)]
pub(crate) enum Field {
    Type,
    Minimum,
    Start,
    End,
    Modified,
}

impl Filters {
    pub fn active(&self) -> bool {
        self.category != Category::Any || self.needs_metadata()
    }

    pub fn needs_metadata(&self) -> bool {
        self.modified != Period::Any || self.min.is_some() || self.max.is_some()
    }

    pub fn validate(&self) -> Result<(), (Field, &'static str)> {
        if self.category == Category::Folders && (self.min.is_some() || self.max.is_some()) {
            return Err((Field::Type, "Size limits only apply to files."));
        }
        if self.min.zip(self.max).is_some_and(|(lo, hi)| lo > hi) {
            return Err((Field::Minimum, "Minimum size must be at most the maximum."));
        }
        if self.modified == Period::Custom {
            const FORMAT: &str = "Enter a start or end date in YYYY-MM-DD format.";
            if (self.start.is_empty() && self.end.is_empty())
                || (!self.start.is_empty() && day(&self.start).is_none())
            {
                return Err((Field::Start, FORMAT));
            }
            if !self.end.is_empty() && day(&self.end).and_then(|v| v.add_days(1).ok()).is_none() {
                return Err((Field::End, FORMAT));
            }
            if !self.end.is_empty() && self.end < self.start {
                return Err((
                    Field::End,
                    "The end date must be on or after the start date.",
                ));
            }
        } else if !self.start.is_empty() || !self.end.is_empty() {
            return Err((Field::Modified, "Choose Custom dates to use a date range."));
        }
        Ok(())
    }

    // Compute both endpoints in local time. A day crossing a daylight-saving
    // transition may have 23 or 25 hours. The selected end date is inclusive.
    fn bounds(&self, today: &DateTime, week_start: i32) -> Option<(i64, i64)> {
        let offset = |n| today.add_days(n).ok().map(|v| v.to_unix());
        let start = match self.modified {
            Period::Any => return Some((i64::MIN, i64::MAX)),
            Period::Today => 0,
            Period::Yesterday => return Some((offset(-1)?, offset(0)?)),
            Period::Week => -(today.day_of_week() - week_start).rem_euclid(7),
            Period::Seven => -6,
            Period::Thirty => -29,
            Period::Month => 1 - today.day_of_month(),
            Period::Custom => {
                let from = if self.start.is_empty() {
                    i64::MIN
                } else {
                    day(&self.start)?.to_unix()
                };
                let to = if self.end.is_empty() {
                    i64::MAX
                } else {
                    day(&self.end)?.add_days(1).ok()?.to_unix()
                };
                return Some((from, to));
            }
        };
        Some((offset(start)?, offset(1)?))
    }

    pub fn compile(&self, week_start: i32) -> io::Result<Matcher> {
        self.validate()
            .map_err(|(_, message)| io::Error::other(message))?;
        let mut result = Matcher {
            category: self.category,
            min: self.min,
            max: self.max,
            dates: None,
        };
        if self.modified != Period::Any {
            let now = DateTime::now_local().map_err(io::Error::other)?;
            let today = DateTime::from_local(now.year(), now.month(), now.day_of_month(), 0, 0, 0.)
                .map_err(io::Error::other)?;
            result.dates = Some(
                self.bounds(&today, week_start)
                    .ok_or(io::ErrorKind::InvalidInput)?,
            );
        }
        Ok(result)
    }

    pub fn label(&self, scoped: bool) -> String {
        let n = [
            scoped,
            self.category != Category::Any,
            self.modified != Period::Any,
            self.min.is_some(),
            self.max.is_some(),
        ]
        .into_iter()
        .filter(|v| *v)
        .count();
        if n == 0 {
            tr("Filters").to_string()
        } else {
            format!("{} ({n})", tr("Filters"))
        }
    }

    pub fn summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if self.category != Category::Any {
            parts.push(tr(Category::ALL[self.category as usize].1).to_owned());
        }
        if self.modified == Period::Custom {
            parts.push(if self.start.is_empty() {
                format!("{} {}", tr("Through"), self.end)
            } else if self.end.is_empty() {
                format!("{} {}", tr("From"), self.start)
            } else {
                format!("{} – {}", self.start, self.end)
            });
        } else if self.modified != Period::Any {
            parts.push(tr(Period::ALL[self.modified as usize].1).to_owned());
        }
        if let Some(min) = self.min {
            parts.push(format!("≥ {}", size_text(min)));
        }
        if let Some(max) = self.max {
            parts.push(format!("≤ {}", size_text(max)));
        }
        parts
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Matcher {
    pub category: Category,
    min: Option<u64>,
    max: Option<u64>,
    dates: Option<(i64, i64)>,
}

impl Matcher {
    pub fn needs_metadata(&self) -> bool {
        self.dates.is_some() || self.min.is_some() || self.max.is_some()
    }

    pub fn metadata(&self, meta: &Metadata) -> bool {
        if let Some((from, to)) = self.dates {
            if !(from..to).contains(&meta.mtime()) {
                return false;
            }
        }
        // A directory's inode size isn't the size of the files inside it.
        (self.min.is_none() && self.max.is_none())
            || (meta.is_file()
                && self.min.is_none_or(|v| meta.len() >= v)
                && self.max.is_none_or(|v| meta.len() <= v))
    }
}

const UNITS: [(&str, u64); 9] = [
    ("TB", 1_000_000_000_000),
    ("TiB", 1 << 40),
    ("GB", 1_000_000_000),
    ("GiB", 1 << 30),
    ("MB", 1_000_000),
    ("MiB", 1 << 20),
    ("KB", 1_000),
    ("KiB", 1 << 10),
    ("B", 1),
];

pub(super) fn size_text(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    let (suffix, scale) = UNITS
        .into_iter()
        .find(|(_, scale)| bytes.is_multiple_of(*scale))
        .unwrap();
    format!("{} {suffix}", bytes / scale)
}

pub(super) fn size(text: &str) -> Result<Option<u64>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = "Use a whole number of bytes or a unit such as 10 MB.";
    let split = text.bytes().take_while(u8::is_ascii_digit).count();
    let number = text[..split].parse::<u64>().map_err(|_| invalid)?;
    let suffix = text[split..].trim_start();
    let scale = if suffix.is_empty() {
        1
    } else {
        UNITS
            .into_iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(suffix))
            .ok_or(invalid)?
            .1
    };
    number.checked_mul(scale).map(Some).ok_or(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_round_trip_without_truncation_or_unit_ambiguity() {
        for (text, bytes) in [
            ("0", 0),
            ("1 MB", 1_000_000),
            ("1Mib", 1 << 20),
            ("  3 GB ", 3_000_000_000),
            ("5TiB", 5 << 40),
        ] {
            assert_eq!(size(text), Ok(Some(bytes)));
        }
        assert_eq!(size(" "), Ok(None));
        for bytes in [0, 1, 1024, 1_000_000, 1 << 32, 1 << 50, u64::MAX] {
            assert_eq!(size(&size_text(bytes)), Ok(Some(bytes)));
        }
        for bad in [
            "1.5 MiB",
            "0x20",
            "-1",
            "+24",
            "1e2",
            "KB",
            "1 T",
            "18446744073709551615 KB",
            "18446744073709551616",
        ] {
            assert!(size(bad).is_err(), "{bad}");
        }
        assert!(Filters {
            min: Some(10),
            max: Some(9),
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(Filters {
            min: Some(0),
            category: Category::Folders,
            ..Default::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn relative_dates_follow_the_local_calendar_and_update_on_reopen() {
        let zone = glib::TimeZone::new(Some("America/Chicago"));
        let local = |day| DateTime::new(&zone, 2027, 3, day, 0, 0, 0.).unwrap();
        let range = |modified, today, start| {
            Filters {
                modified,
                ..Default::default()
            }
            .bounds(&local(today), start)
            .unwrap()
        };
        // Spring forward. The US daylight saving switch is Sunday March 14.
        assert_eq!(
            range(Period::Today, 14, 0),
            (local(14).to_unix(), local(15).to_unix())
        );
        assert_eq!(range(Period::Yesterday, 15, 0), range(Period::Today, 14, 0));
        assert_eq!(range(Period::Seven, 15, 0).0, local(9).to_unix());
        assert_eq!(range(Period::Seven, 16, 0).0, local(10).to_unix());
        assert_eq!(range(Period::Week, 15, 0).0, local(14).to_unix());
        assert_eq!(range(Period::Week, 15, 1).0, local(15).to_unix());
        assert_eq!(range(Period::Month, 15, 1).0, local(1).to_unix());
        let last = DateTime::new(&zone, 2027, 2, 14, 0, 0, 0.).unwrap();
        assert_eq!(range(Period::Thirty, 15, 0).0, last.to_unix());
    }

    #[test]
    fn custom_dates_are_inclusive_and_fail_closed_for_invalid_input() {
        let custom = |start: &str, end: &str| Filters {
            modified: Period::Custom,
            start: start.into(),
            end: end.into(),
            ..Default::default()
        };
        let today = day("2028-02-29").unwrap();
        let next = day("2028-03-01").unwrap();
        assert_eq!(
            custom("2028-02-29", "2028-02-29").compile(1).unwrap().dates,
            Some((today.to_unix(), next.to_unix()))
        );
        assert_eq!(
            custom("2028-02-29", "").compile(1).unwrap().dates,
            Some((today.to_unix(), i64::MAX))
        );
        assert_eq!(
            custom("", "2028-02-29").compile(1).unwrap().dates,
            Some((i64::MIN, next.to_unix()))
        );
        for (from, to) in [
            ("", ""),
            ("2027-02-29", ""),
            ("2028-03-01", "2028-02-29"),
            ("01/01/2027", ""),
            ("", "2027-13-01"),
            ("", "2027-04-31"),
            ("2027-1-1", ""),
            ("雪雪雪1", ""),
        ] {
            assert!(custom(from, to).compile(0).is_err());
        }
    }
}
