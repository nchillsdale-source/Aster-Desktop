//! A machine-local preference list, never a log of observed playback.
//! Explicitly selected apps and devices are the only persistent entries.
use super::super::{clean, App, Key, Output, Result, Snapshot};
use crate::config;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io, path::Path};

pub(super) const LIMIT: &str = "You can save 64 audio profiles. Forget one to add another.";
pub(super) const INVALID: &str = "Could not read audio-profiles.json. Automatic restore is off. Repair the file and sign in again.";
pub(super) const CHANGED: &str =
    "The saved audio profiles changed. Automatic restore is off. Sign in again to review them.";
pub(super) const FAILED: &str =
    "Could not save audio profiles. Your previous settings are still in use.";
const MAX_PROFILES: usize = 64;
const VERSION: u8 = 1;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    version: u8,
    pub automatic: bool,
    pub profiles: Vec<Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            // No subscription or changes until the first explicit save.
            automatic: true,
            profiles: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub key: Key,
    pub name: String,
    pub level: u8,
    // Only an explicit null selects volume-only behavior. A missing
    // destination must not turn a saved headphone level into a speaker level.
    #[serde(deserialize_with = "Option::deserialize")]
    pub output: Option<Route>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Route {
    name: String,
    #[serde(deserialize_with = "Option::deserialize")]
    port: Option<String>,
    pub label: String,
}

fn valid_label(value: &str) -> bool {
    !value.is_empty() && clean(value) == value
}

fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && crate::text::external_label(value, 512) == value
}

pub(super) fn stable(key: &Key) -> bool {
    match key {
        Key::App(id, binary) => valid_id(id) && (binary.is_empty() || valid_id(binary)),
        // An application name alone is not a durable identity. Match the
        // exact binary and name as a pair when the app has no desktop ID.
        Key::Program(binary, name) => valid_id(binary) && valid_id(name),
        Key::Client(..) | Key::Single(_) => false,
    }
}

pub(super) fn independent(data: &Snapshot, app: &App) -> bool {
    app.streams.iter().all(|stream| {
        data.outputs
            .iter()
            .any(|o| o.id == stream.sink && o.independent_volume)
    })
}

impl Route {
    pub fn capture(output: &Output) -> Option<Self> {
        let route = Self {
            name: output.name.clone(),
            port: output.port.clone(),
            label: output.label.clone(),
        };
        (output.available && output.independent_volume && route.valid()).then_some(route)
    }

    fn valid(&self) -> bool {
        valid_id(&self.name)
            && self.name != "auto_null"
            && self.port.as_deref().is_none_or(valid_id)
            && valid_label(&self.label)
    }

    pub fn same_device(&self, other: &Self) -> bool {
        self.name == other.name && self.port == other.port
    }

    /// Human-readable names, transient indices and object serials can
    /// all change across reconnects. Never fall back to a similar label.
    pub fn resolve<'a>(&self, snapshot: &'a Snapshot) -> Option<&'a Output> {
        let mut candidates = snapshot.outputs.iter().filter(|o| o.name == self.name);
        let output = candidates.next()?;
        (candidates.next().is_none()
            && output.available
            && output.independent_volume
            && output.port == self.port)
            .then_some(output)
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        match config::read_private_limited::<Self>(path, 512 * 1024) {
            Ok(data) if data.valid() => Ok(data),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            _ => Err(INVALID),
        }
    }

    /// Aster holds the profile directory lock, but an external edit or
    /// removal must never silently reactivate a previously saved choice.
    pub fn unchanged(&self, path: &Path) -> Result<()> {
        if *self == Self::load(path)? {
            Ok(())
        } else {
            Err(CHANGED)
        }
    }

    fn valid(&self) -> bool {
        let mut keys = BTreeSet::new();
        self.version == VERSION
            && self.profiles.len() <= MAX_PROFILES
            && self.profiles.iter().all(|profile| {
                stable(&profile.key)
                    && keys.insert(&profile.key)
                    && valid_label(&profile.name)
                    && profile.level <= 100
                    && profile.output.as_ref().is_none_or(Route::valid)
            })
    }

    pub fn find(&self, key: &Key) -> Option<&Profile> {
        self.profiles.iter().find(|row| row.key == *key)
    }

    pub fn set(&mut self, profile: Profile) -> Result<()> {
        if let Some(previous) = self.profiles.iter_mut().find(|row| row.key == profile.key) {
            *previous = profile;
        } else if self.profiles.len() < MAX_PROFILES {
            self.profiles.push(profile);
        } else {
            return Err(LIMIT);
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if !self.valid() {
            return Err(FAILED);
        }
        config::write(path, self).map_err(|_| FAILED)
    }
}
