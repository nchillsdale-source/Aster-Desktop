//! Custom zones are fractions of the usable area, independent of output
//! names and scaling. Built-ins are immutable. Only a named copy is saved.
mod editor;

use super::{protocol::*, service::Endpoint, tr, Scope, Shell};
use crate::config;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

pub(in crate::shell::settings) use editor::panel;

const FILE: &str = "snap-zones";
const CUSTOM_LIMIT: usize = 8;
const PRESETS: [(&str, &[Region]); 4] = [
    (
        "Wide Center",
        &[
            [0, 0, 2500, UNIT],
            [2500, 0, 5000, UNIT],
            [7500, 0, 2500, UNIT],
        ],
    ),
    (
        "Three Columns",
        &[
            [0, 0, 3333, UNIT],
            [3333, 0, 3334, UNIT],
            [6667, 0, 3333, UNIT],
        ],
    ),
    ("Two Columns", &[[0, 0, 5000, UNIT], [5000, 0, 5000, UNIT]]),
    (
        "Four Corners",
        &[
            [0, 0, 5000, 5000],
            [5000, 0, 5000, 5000],
            [0, 5000, 5000, 5000],
            [5000, 5000, 5000, 5000],
        ],
    ),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Custom {
    name: String,
    regions: Vec<Region>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Profiles {
    enabled: bool,
    active: usize,
    custom: Vec<Custom>,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            enabled: true,
            active: 0,
            custom: vec![],
        }
    }
}

thread_local! {
    static EDITOR: RefCell<std::rc::Weak<editor::Editor>> = RefCell::default();
    pub(super) static CHANGES: crate::ui::preferences::Observers = Default::default();
    static REVISION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl Profiles {
    /// Keep existing profiles useful across the upgrade. A project follows
    /// Home until an explicit edit or cycle saves a private copy. Merely
    /// opening Settings or switching projects never creates a copy.
    pub(super) fn load_for(project: u64) -> Self {
        Self::read(project).0
    }

    fn read(project: u64) -> (Self, bool) {
        if project != 0 {
            if let Some(own) = config::load_for::<Option<Self>>(project, FILE) {
                return (own.validated(), false);
            }
        }
        (config::load::<Self>(FILE).validated(), project != 0)
    }

    fn validated(self) -> Self {
        if self.active >= self.count()
            || self.custom.len() > CUSTOM_LIMIT
            || self.custom.iter().enumerate().any(|(i, c)| {
                !valid_id(&c.name)
                    || c.name.chars().count() > 40
                    || c.regions.is_empty()
                    || !valid_zones(&c.regions)
                    || self.custom[..i]
                        .iter()
                        .any(|p| p.name.eq_ignore_ascii_case(&c.name))
            })
        {
            return Self::default();
        }
        self
    }

    fn count(&self) -> usize {
        PRESETS.len() + self.custom.len()
    }

    fn name(&self, index: usize) -> &str {
        if let Some((name, _)) = PRESETS.get(index) {
            tr(name)
        } else {
            &self.custom[index - PRESETS.len()].name
        }
    }

    pub(super) fn active_name(&self) -> &str {
        self.name(self.active)
    }

    pub(super) fn current(&self) -> &[Region] {
        if let Some((_, zones)) = PRESETS.get(self.active) {
            zones
        } else {
            &self.custom[self.active - PRESETS.len()].regions
        }
    }

    fn save_named(&mut self, name: &str, regions: &[Region]) -> Result<(), &'static str> {
        let name = name.trim();
        if !valid_id(name) || name.chars().count() > 40 {
            return Err("Enter a short name for this layout.");
        }
        if regions.is_empty() || !valid_zones(regions) {
            return Err("Draw up to nine distinct zones, each at least 5% wide and tall.");
        }
        if let Some(i) = (0..self.count()).find(|&i| self.name(i).eq_ignore_ascii_case(name)) {
            if i < PRESETS.len() || i != self.active {
                return Err("That layout name is already in use.");
            }
            self.custom[i - PRESETS.len()].regions = regions.to_vec();
        } else {
            if self.custom.len() >= CUSTOM_LIMIT {
                return Err("Remove a custom layout before adding another.");
            }
            self.custom.push(Custom {
                name: name.to_owned(),
                regions: regions.to_vec(),
            });
            self.active = self.count() - 1;
        }
        Ok(())
    }

    fn persist(&self, scope: &Scope) -> Result<(), &'static str> {
        if !scope.current() {
            return Err("The workspace changed. Open Snap Zones again.");
        }
        config::save_for(scope.project, FILE, self)
            .map_err(|_| "Could not save this choice. Check that your profile is writable.")?;
        CHANGES.with(|listeners| listeners.notify());
        if let Some(endpoint) = Endpoint::current() {
            self.publish(&endpoint);
        }
        Ok(())
    }

    pub(super) fn publish(&self, endpoint: &Endpoint) {
        let zones = if self.enabled {
            self.current().to_vec()
        } else {
            vec![]
        };
        let revision = REVISION.with(|n| {
            n.set(n.get().wrapping_add(1));
            n.get()
        });
        endpoint.request(Request::Manage(Tool::Zones(zones)), move |reply| {
            if !matches!(reply, Reply::Configured) && REVISION.with(|n| n.get()) == revision {
                if let Some(editor) = active_editor() {
                    editor.message("Layout saved. Aster could not apply it to this session.");
                }
            }
        });
    }
}

fn active_editor() -> Option<std::rc::Rc<editor::Editor>> {
    EDITOR.with_borrow(|e| e.upgrade().filter(|editor| editor.scope.current()))
}

pub(super) fn cycle(shell: &std::rc::Rc<Shell>) -> Result<String, &'static str> {
    let scope = Scope::new(shell);
    let mut prefs = Profiles::load_for(scope.project);
    if !prefs.enabled {
        return Err("Enable Custom Snap Zones in Settings first.");
    }
    let editor = active_editor();
    if editor.as_ref().is_some_and(|e| e.editing()) {
        return Err("Save or reset the current zones first.");
    }
    prefs.active = (prefs.active + 1) % prefs.count();
    prefs.persist(&scope)?;
    let name = prefs.name(prefs.active).to_owned();
    if let Some(editor) = editor {
        editor.open(prefs, false);
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_project_selection_or_custom_zones_use_safe_defaults() {
        let invalid = Profiles {
            active: usize::MAX,
            ..Profiles::default()
        };
        assert_eq!(invalid.validated(), Profiles::default());
        let malformed = Profiles {
            active: PRESETS.len(),
            custom: vec![Custom {
                name: "Bad".into(),
                regions: vec![[0, 0, 0, UNIT]],
            }],
            ..Profiles::default()
        };
        assert_eq!(malformed.validated(), Profiles::default());
    }

    #[test]
    fn zones_reject_unsafe_bounds_duplicates_and_ambiguous_names() {
        for (_, regions) in PRESETS {
            assert!(valid_zones(regions));
            assert_eq!(
                regions.iter().map(|r| r[2] * r[3]).sum::<i32>(),
                UNIT * UNIT
            );
        }
        for bad in [
            [i32::MIN, 0, 1000, 1000],
            [0, 0, i32::MAX, UNIT],
            [0, 0, UNIT, 499],
            [9501, 0, 500, 500],
        ] {
            assert!(!valid_zones(&[bad]));
        }
        assert!(!valid_zones(&[[0, 0, 5000, 5000]; 2]));
        let mut p = Profiles::default();
        let r = [[100, 500, 2000, 3000]];
        assert!(p.save_named("", &r).is_err());
        assert!(p.save_named(p.name(0).to_owned().as_str(), &r).is_err());
        p.save_named(" Edit ", &r).unwrap();
        assert_eq!(p.current(), &r);
        assert_eq!(p.name(p.active), "Edit");
        p.save_named("Edit", PRESETS[1].1).unwrap();
        assert_eq!(p.custom.len(), 1);
        p.active = 0;
        assert!(p.save_named("edit", &r).is_err());
        assert_eq!(p.current(), PRESETS[0].1);
    }
}
