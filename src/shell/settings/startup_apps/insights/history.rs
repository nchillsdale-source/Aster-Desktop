//! Persist only aggregate, bounded observations. The manual process list,
//! its PIDs, names, parent relationships and launch evidence cannot be
//! serialized through these types. Neither file is part of Settings backup.
use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub(super) const PREF: &str = "startup-insights.json";
pub(super) const RECORDS: &str = "startup-insights-history.json";
pub(super) const SCHEDULE: [u64; 3] = [20, 25, 30];
pub(super) const MAX_PROCESSES: usize = 512;
pub(super) const MAX_KIB: u64 = 1 << 40;
const KEEP: usize = 5;
const MAX_BYTES: u64 = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum Group {
    Desktop,
    Helpers,
    Personal,
    Project,
    Services,
    Other,
}

impl Group {
    pub const STARTUP: [Group; 4] = [Self::Desktop, Self::Helpers, Self::Personal, Self::Project];

    pub const ALL: [Group; 6] = [
        Self::Desktop,
        Self::Helpers,
        Self::Personal,
        Self::Project,
        Self::Services,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Aster desktop",
            Self::Helpers => "Session helpers",
            Self::Personal => "Startup Manager apps",
            Self::Project => "Project Apps",
            Self::Services => "Other user services",
            Self::Other => "Other processes",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Total {
    pub count: usize,
    pub missing: usize,
    pub kib: u64,
}

impl Total {
    pub fn add(&mut self, kib: Option<u64>) {
        self.count += 1;
        if let Some(value) = kib {
            self.kib += value;
        } else {
            self.missing += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    pub groups: [Total; Group::ALL.len()],
    pub limited: bool,
}

impl Sample {
    pub fn total(&self) -> Total {
        self.sum(&Group::ALL)
    }

    pub fn sum(&self, groups: &[Group]) -> Total {
        groups.iter().fold(Total::default(), |mut sum, &group| {
            let item = self.groups[group as usize];
            sum.count += item.count;
            sum.missing += item.missing;
            sum.kib += item.kib;
            sum
        })
    }

    pub fn partial(&self) -> bool {
        self.limited || self.total().missing != 0
    }

    fn valid(&self) -> bool {
        self.groups.iter().all(|group| {
            group.count <= MAX_PROCESSES
                && group.missing <= group.count
                && group.kib <= MAX_KIB
                && (group.count > group.missing || group.kib == 0)
        }) && (1..=MAX_PROCESSES).contains(&self.total().count)
            && self.total().count > self.total().missing
    }
}

/// Track omissions in all three passes, including the two outside the
/// median. Missing PSS in a separate service must not hide the desktop's
/// change, but even one capped pass rules out all comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Coverage {
    capped: bool,
    unavailable: [bool; Group::ALL.len()],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SignIn {
    pub when: i64,
    pub seconds: u64,
    pub sample: Sample,
    pub low: u64,
    pub high: u64,
    pub partial: bool,
    #[serde(default)]
    coverage: Option<Coverage>,
}

impl SignIn {
    // Pick one whole snapshot rather than taking independent medians for
    // each group. The visible breakdown then adds up to the displayed total.
    pub fn summarize(when: i64, samples: [Sample; 3]) -> Option<Self> {
        if !samples.iter().all(Sample::valid) {
            return None;
        }
        let mut indices = [0usize, 1, 2];
        indices.sort_by_key(|&i| samples[i].total().kib);
        let [low, mid, high] = indices;
        let entry = Self {
            when,
            seconds: SCHEDULE[mid],
            sample: samples[mid],
            low: samples[low].total().kib,
            high: samples[high].total().kib,
            partial: samples.iter().any(Sample::partial),
            coverage: Some(Coverage {
                capped: samples.iter().any(|s| s.limited),
                unavailable: Group::ALL
                    .map(|g| samples.iter().any(|s| s.groups[g as usize].missing != 0)),
            }),
        };
        entry.valid().then_some(entry)
    }

    fn valid(&self) -> bool {
        (1..=253_402_300_799).contains(&self.when)
            && SCHEDULE.contains(&self.seconds)
            && self.sample.valid()
            && self.low <= self.sample.total().kib
            && self.sample.total().kib <= self.high
            && self.high <= MAX_KIB
            && (!self.sample.partial() || self.partial)
            && self.coverage.is_none_or(|c| {
                (!self.sample.limited || c.capped)
                    && self.partial == (c.capped || c.unavailable.contains(&true))
                    && self
                        .sample
                        .groups
                        .iter()
                        .zip(c.unavailable)
                        .all(|(g, missing)| g.missing == 0 || missing)
            })
    }

    pub fn capped(&self) -> bool {
        self.sample.limited || self.coverage.is_some_and(|c| c.capped)
    }

    fn complete(&self, groups: &[Group]) -> bool {
        // Older partial entries do not prove which groups were readable.
        !self.partial
            || self
                .coverage
                .is_some_and(|c| !c.capped && groups.iter().all(|&g| !c.unavailable[g as usize]))
    }

    pub fn change(&self, previous: &Self, groups: &[Group]) -> Option<i64> {
        (self.complete(groups) && previous.complete(groups))
            .then(|| self.sample.sum(groups).kib as i64 - previous.sample.sum(groups).kib as i64)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct History {
    version: u8,
    pub logins: Vec<SignIn>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            version: 1,
            logins: Vec::new(),
        }
    }
}

// Both files authorize or contain private measurements. Only Aster's
// own private regular files are eligible. A named pipe cannot stall login.
fn read<T: serde::de::DeserializeOwned + Default>(path: &Path, cap: u64) -> io::Result<T> {
    let file = match fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
    {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        result => result?,
    };
    let info = file.metadata()?;
    // SAFETY: geteuid reads this process's effective UID without arguments.
    if !info.is_file() || info.uid() != unsafe { libc::geteuid() } || info.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if info.len() > cap {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(info.len() as usize + 1);
    file.take(info.len() + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != info.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

pub(super) fn enabled(root: &Path) -> io::Result<bool> {
    read(&root.join(PREF), 16)
}

pub(super) fn set_enabled(root: &Path, next: bool) -> io::Result<()> {
    enabled(root)?;
    config::write(&root.join(PREF), &next)
}

impl History {
    pub fn load(root: &Path) -> io::Result<Self> {
        let saved: Self = read(&root.join(RECORDS), MAX_BYTES)?;
        if saved.version != 1
            || saved.logins.len() > KEEP
            || !saved.logins.iter().all(SignIn::valid)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(saved)
    }

    pub fn record(root: &Path, summary: SignIn) -> io::Result<()> {
        // A delayed callback must never opt itself in or reset a damaged
        // history. The shell's claim prevents two samples for one login.
        if !enabled(root)? || !summary.valid() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut history = Self::load(root)?;
        history.logins.insert(0, summary);
        history.logins.truncate(KEEP);
        config::write(&root.join(RECORDS), &history)
    }

    pub fn clear(root: &Path) -> io::Result<()> {
        let path = root.join(RECORDS);
        match fs::symlink_metadata(&path) {
            Ok(info) if info.is_file() => fs::remove_file(path),
            Ok(_) => Err(io::ErrorKind::InvalidInput.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn sample(a: u64, b: Option<u64>) -> Sample {
        let mut result = Sample::default();
        result.groups[0].add(Some(a));
        result.groups[1].add(b);
        result
    }

    #[test]
    fn median_is_a_real_sample_and_partial_readings_prevent_deltas() {
        let low = sample(3, Some(1));
        let mid = sample(2, Some(3));
        let high = sample(1, Some(8));
        let entry = SignIn::summarize(30, [mid, high, low]).unwrap();
        assert_eq!(
            (entry.seconds, entry.sample, entry.low, entry.high),
            (20, mid, 4, 9)
        );
        assert_eq!(entry.change(&entry, &Group::ALL), Some(0));
        let denied = SignIn::summarize(50, [mid, high, sample(2, None)]).unwrap();
        assert_eq!(denied.sample, mid);
        assert_eq!(entry.change(&denied, &Group::ALL), None);
        assert_eq!(entry.change(&denied, &Group::STARTUP), None);
        assert_eq!(entry.change(&denied, &[Group::Desktop]), Some(0));
        let short = SignIn::summarize(
            50,
            [
                mid,
                high,
                Sample {
                    limited: true,
                    ..low
                },
            ],
        )
        .unwrap();
        assert_eq!(short.change(&entry, &Group::ALL), None);
        assert_eq!(short.change(&entry, &[Group::Desktop]), None);
        assert!(short.capped());
        assert!(SignIn::summarize(50, [mid, high, Sample::default()]).is_none());
    }

    #[test]
    fn an_unreadable_service_blocks_only_its_group_and_account_delta() {
        let make = |desktop| {
            let mut sample = sample(desktop, Some(74));
            sample.groups[Group::Other as usize].add(Some(125));
            sample.groups[Group::Other as usize].add(None);
            sample
        };
        let first = SignIn::summarize(40, [make(100); 3]).unwrap();
        let second = SignIn::summarize(45, [make(90); 3]).unwrap();
        assert_eq!(second.change(&first, &Group::STARTUP), Some(-10));
        assert_eq!(second.change(&first, &[Group::Desktop]), Some(-10));
        assert_eq!(second.change(&first, &[Group::Other]), None);
        assert_eq!(second.change(&first, &Group::ALL), None);
        let old = SignIn {
            coverage: None,
            ..first
        };
        assert!(old.valid());
        assert_eq!(second.change(&old, &Group::STARTUP), None);
        let mut corrupt = second;
        corrupt.coverage.as_mut().unwrap().unavailable[Group::Other as usize] = false;
        assert!(!corrupt.valid());
    }

    #[test]
    fn history_is_opt_in_private_bounded_and_can_be_cleared_without_resetting_preference() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(RECORDS);
        assert!(!enabled(root).unwrap());
        let sample = sample(1024, Some(500));
        let mut entry = SignIn::summarize(42, [sample; 3]).unwrap();
        assert!(History::record(root, entry).is_err());
        assert!(!path.exists());
        set_enabled(root, true).unwrap();
        for i in 1..=8 {
            entry.when = i;
            History::record(root, entry).unwrap();
        }
        let logins = History::load(root).unwrap().logins;
        assert_eq!(
            logins.iter().map(|entry| entry.when).collect::<Vec<_>>(),
            [8, 7, 6, 5, 4]
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let raw = fs::read_to_string(&path).unwrap();
        for field in [
            "pid",
            "name",
            "command",
            "service",
            "folder",
            "environment",
            "desktop_id",
        ] {
            assert!(!raw.contains(field));
        }
        History::clear(root).unwrap();
        assert!(enabled(root).unwrap());
        assert!(!path.exists());
        History::clear(root).unwrap();
    }

    #[test]
    fn unreadable_data_is_never_reset_or_followed_automatically() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let record = root.join(RECORDS);
        let pref = root.join(PREF);
        let sample = sample(10, Some(1));
        let entry = SignIn::summarize(66, [sample; 3]).unwrap();
        set_enabled(root, true).unwrap();
        symlink(&pref, &record).unwrap();
        assert!(History::load(root).is_err());
        assert!(History::record(root, entry).is_err());
        assert!(History::clear(root).is_err());
        fs::remove_file(&record).unwrap();
        for broken in [
            String::from("{"),
            String::from(r#"{"version":42,"logins":[]}"#),
            " ".repeat(MAX_BYTES as usize + 1),
        ] {
            config::write_bytes(&record, broken.as_bytes()).unwrap();
            assert!(History::record(root, entry).is_err());
            assert_eq!(fs::read_to_string(&record).unwrap(), broken);
        }
        History::clear(root).unwrap();
        fs::set_permissions(&pref, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(enabled(root).is_err());
        assert!(History::record(root, entry).is_err());
        fs::remove_file(&pref).unwrap();
        symlink(&record, &pref).unwrap();
        assert!(enabled(root).is_err());
        assert!(set_enabled(root, true).is_err());
        assert!(!record.exists());
    }
}
