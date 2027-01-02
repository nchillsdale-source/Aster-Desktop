//! Named copies of confirmed monitor setups. These are local presets,
//! never login commands. The preview worker receives only the selected
//! setup, without a profile name, filename or any desktop contents.
mod panel;
#[cfg(test)]
mod tests;

use super::{
    layout::{valid_connector, Check, Choice, Layout, Output, Scope, IDENTIFY},
    wire::Result,
};
use crate::config;
use glib::Unichar;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io::ErrorKind, path::Path};

const MAX_PROFILES: usize = 24;
const MAX_OUTPUTS: usize = 16;
const MAX_BYTES: u64 = 1 << 20;
const NAME_LIMIT: i32 = 48;
const INVALID: &str = "Could not read display-profiles.json. Your file was left intact.";
const CHANGED: &str = "The saved profiles changed. Refresh and review them again.";
const FULL: &str = "You can save up to 24 display profiles. Delete one to make room.";
const FAILED: &str = "Could not save the display profiles. Check the Aster settings folder.";
const NAME: &str = "Enter a visible name of up to 48 characters.";
const DUPLICATE: &str = "A profile already uses that name. Choose a different name.";
const DISPLAY_SET: &str = "Reconnect the same displays to the same ports to try this profile.";
const ENABLE_FIRST: &str =
    "Enable and confirm this profile’s displays in Displays first, then try again.";
const CAPABILITY: &str = "The current display mode cannot use this profile’s picture settings.";

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Screen {
    connector: String,
    make: String,
    model: String,
    // Disabled heads have no live geometry or VRR policy. Never replay
    // the fallback mode that the editor offers when enabling a display.
    #[serde(deserialize_with = "Option::deserialize")]
    active: Option<Choice>,
}

fn label(text: &str) -> bool {
    // Reject line breaks, directional overrides and invisible separators.
    !text.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    })
}

impl Screen {
    fn valid(&self) -> bool {
        valid_connector(&self.connector)
            && [&self.make, &self.model]
                .iter()
                .all(|s| s.len() <= 256 && label(s))
            && self.active.is_none_or(|v| {
                v.on && v.mode.valid()
                    && (500..=8000).contains(&v.scale)
                    && v.transform <= 7
                    && (0..=1_000_000).contains(&v.x)
                    && (0..=1_000_000).contains(&v.y)
                    && v.picture.is_none_or(|p| p.valid(u32::MAX))
            })
    }

    fn identifies(&self, output: &Output) -> bool {
        self.connector == output.name && self.make == output.make && self.model == output.model
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(in crate::displays) struct Setup(Vec<Screen>);

impl Setup {
    pub(in crate::displays) fn capture(layout: &Layout) -> Result<Self> {
        let setup = Self(
            layout
                .outputs
                .iter()
                .map(|o| Screen {
                    connector: o.name.clone(),
                    make: o.make.clone(),
                    model: o.model.clone(),
                    active: o.current.on.then_some(o.current),
                })
                .collect(),
        );
        setup.resolve(layout)?;
        Ok(setup)
    }

    fn valid(&self) -> bool {
        if !(1..=MAX_OUTPUTS).contains(&self.0.len()) {
            return false;
        }
        let mut ports = HashSet::new();
        if !self
            .0
            .iter()
            .all(|s| s.valid() && ports.insert(&s.connector))
        {
            return false;
        }
        let active = self.0.iter().filter_map(|s| s.active).collect::<Vec<_>>();
        let mut policies = active
            .iter()
            .filter_map(|v| v.picture.map(|p| p.x11_system));
        let policy = policies.next();
        policies.all(|p| Some(p) == policy) && Layout::check_geometry(&active).is_ok()
    }

    /// Match active outputs exactly, including a VRR policy first reported
    /// when a dormant screen lights up. Only the guard can authorize Keep.
    pub(in crate::displays) fn matches(&self, layout: &Layout) -> bool {
        self.0.len() == layout.outputs.len()
            && self.0.iter().all(|s| {
                layout
                    .outputs
                    .iter()
                    .any(|o| s.identifies(o) && s.active == o.current.on.then_some(o.current))
            })
    }

    /// Bind by connector and product, never enumeration order, session id
    /// or a saved protocol serial. Empty product fields must also match.
    /// Validate again in the worker against its fresh compositor snapshot.
    pub(in crate::displays) fn resolve(&self, layout: &Layout) -> Result<Vec<Choice>> {
        if self.0.len() != layout.outputs.len() {
            return Err(DISPLAY_SET);
        }
        // A working destination alone is insufficient. The desktop we
        // would restore on timeout must pass the same geometry checks.
        layout.validate(Scope::Login, &layout.choices())?;
        if !self.valid() {
            return Err(IDENTIFY);
        }
        let x11 = self
            .0
            .iter()
            .find_map(|s| s.active?.picture.map(|p| p.x11_system));
        let mut seen = HashSet::new();
        let mut values = Vec::with_capacity(self.0.len());
        for output in &layout.outputs {
            let saved = self
                .0
                .iter()
                .find(|s| s.identifies(output))
                .ok_or(DISPLAY_SET)?;
            if !seen.insert(&saved.connector) {
                return Err(IDENTIFY);
            }
            let old = output.current;
            if old.on && old.picture.is_some_and(|p| !p.valid(output.picture_caps)) {
                return Err(CAPABILITY);
            }
            let mut value = if let Some(mut target) = saved.active {
                if !old.on {
                    // Dormant connectors retain their picture internally.
                    // The driver can reveal VRR only once they are active.
                    target.sync = old.sync;
                    output.validate_picture(target).map_err(|_| ENABLE_FIRST)?;
                }
                if target
                    .picture
                    .is_some_and(|p| !p.valid(output.picture_caps))
                    && old.on
                {
                    return Err(CAPABILITY);
                }
                target
            } else {
                Choice { on: false, ..old }
            };
            if let (None, Some(policy), Some(picture)) = (saved.active, x11, &mut value.picture) {
                // X11 scaling is global even for a head being disabled.
                picture.x11_system = policy;
            }
            values.push(value);
        }
        layout.validate(Scope::Login, &values)?;
        Ok(values)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    name: String,
    setup: Setup,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Library {
    version: u8,
    profiles: Vec<Profile>,
}

fn name_key(text: &str) -> Result<glib::GString> {
    if !text
        .chars()
        .any(|c| c.is_graphical() && !c.is_zero_width() && !c.is_mark())
        || text.trim() != text
        || !label(text)
        || text.chars().count() > NAME_LIMIT as usize
    {
        return Err(NAME);
    }
    Ok(glib::normalize(
        glib::casefold(text),
        glib::NormalizeMode::AllCompose,
    ))
}

#[derive(Clone, Copy)]
enum Edit {
    Save,
    Rename(usize),
    Replace(usize),
    Delete(usize),
}

/// Only text survives a temporary page cover. Reopening a matching
/// editor always requires a new review of the current monitor snapshot.
pub(super) struct NameDraft {
    original: Option<String>,
    text: String,
}

impl Library {
    fn validate(&self) -> Check {
        if self.version != 1 || self.profiles.len() > MAX_PROFILES {
            return Err(INVALID);
        }
        let mut names = HashSet::new();
        for p in &self.profiles {
            if !p.setup.valid() {
                return Err(INVALID);
            }
            if !names.insert(name_key(&p.name)?) {
                return Err(DUPLICATE);
            }
        }
        Ok(())
    }

    fn read(path: &Path) -> Result<Self> {
        match config::read_private_limited::<Self>(path, MAX_BYTES) {
            Ok(data) => {
                data.validate().map_err(|_| INVALID)?;
                Ok(data)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self {
                version: 1,
                profiles: Vec::new(),
            }),
            Err(_) => Err(INVALID),
        }
    }

    fn unchanged(&self, path: &Path) -> Check {
        if Self::read(path)? == *self {
            Ok(())
        } else {
            Err(CHANGED)
        }
    }

    /// The shell holds the profile directory lock. Re-read before replacing
    /// to avoid silently overwriting stale selections or manual file edits.
    /// Keep the previous in-memory list intact on every failure.
    fn edit(
        &self,
        path: &Path,
        change: Edit,
        name: &str,
        layout: &Layout,
    ) -> Result<Option<String>> {
        let mut next = self.clone();
        let items = &mut next.profiles;
        let index = match change {
            Edit::Save => {
                if items.len() >= MAX_PROFILES {
                    return Err(FULL);
                }
                items.push(Profile {
                    name: name.trim().into(),
                    setup: Setup::capture(layout)?,
                });
                items.len() - 1
            }
            Edit::Rename(i) => {
                items.get_mut(i).ok_or(CHANGED)?.name = name.trim().into();
                i
            }
            Edit::Replace(i) => {
                items.get_mut(i).ok_or(CHANGED)?.setup = Setup::capture(layout)?;
                i
            }
            Edit::Delete(i) => {
                if i >= items.len() {
                    return Err(CHANGED);
                }
                items.remove(i);
                i.min(items.len().saturating_sub(1))
            }
        };
        next.validate()?;
        let bytes = serde_json::to_vec(&next).map_err(|_| FAILED)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(FAILED);
        }
        self.unchanged(path)?;
        config::write_bytes(path, &bytes).map_err(|_| FAILED)?;
        Ok(next.profiles.get(index).map(|profile| profile.name.clone()))
    }
}
