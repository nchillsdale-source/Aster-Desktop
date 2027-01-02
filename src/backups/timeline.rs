//! A local timeline for one Aster profile. Portable backups remain unchanged.
//! Automatic checkpoints contain only the typed, transferable preferences.
//! A user can separately opt in to window positions on a manual checkpoint.
mod changes;
#[cfg(test)]
mod tests;

use super::{
    files, recovery,
    schema::{Snapshot, GROUPS},
    selection::Selection,
    Plan, Result,
};
use crate::shell::{valid_layout, Slot};
pub(super) use changes::compare;
pub(crate) use changes::Change;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, sync::Mutex};

pub(crate) fn count(n: usize) -> String {
    format!(
        "{n} {}",
        crate::locale::tr(if n == 1 {
            "setting selected"
        } else {
            "settings selected"
        })
    )
}

pub(crate) const FILE: &str = "desktop-checkpoints.json";
const AUTOMATIC: usize = 24;
pub(crate) const MANUAL: usize = 12;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const INVALID: &str = "Checkpoint history is unreadable. Your existing file has been left alone.";
const STALE: &str = "The timeline changed. Refresh it before continuing.";
const FAILED: &str = "Could not save the checkpoint history. Check permissions and free space.";
// Shell instances already hold an exclusive profile lock. This also
// serializes a delayed automatic capture with manual edits in the same app.
static WRITER: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Arrangement {
    pub project: u64,
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Point {
    id: String,
    pub name: String,
    pub automatic: bool,
    settings: Snapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrangement: Option<Arrangement>,
}

impl Point {
    pub fn timestamp(&self) -> i64 {
        self.settings.exported_at
    }
    pub fn changes_from(&self, earlier: &Self) -> Vec<Change> {
        changes::compare(&earlier.settings, &self.settings)
    }
    fn valid(&self) -> bool {
        self.id.len() == 36
            && self.id.is_ascii()
            && !self.id.contains(char::from(0))
            && glib::uuid_string_is_valid(&self.id)
            && valid_name(&self.name)
            && (!self.automatic || self.name.is_empty() && self.arrangement.is_none())
            && self
                .arrangement
                .as_ref()
                .is_none_or(|layout| valid_layout(&layout.slots))
            && self.settings.validate().is_ok()
    }
}

fn valid_name(name: &str) -> bool {
    name.chars().count() <= 48
        && name.trim() == name
        && name == crate::text::external_label(name, 48)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct History {
    version: u8,
    pub automatic: bool,
    pub points: Vec<Point>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            version: 1,
            automatic: false,
            points: vec![],
        }
    }
}

impl History {
    fn validate(&self) -> Result<()> {
        let manual = self.manual();
        let mut ids = BTreeSet::new();
        if self.version != 1
            || manual > MANUAL
            || self.points.len() - manual > AUTOMATIC
            || self.points.iter().any(|p| !p.valid() || !ids.insert(&p.id))
        {
            return Err(INVALID.into());
        }
        Ok(())
    }

    pub fn manual(&self) -> usize {
        self.points.iter().filter(|p| !p.automatic).count()
    }

    fn load(root: &Path) -> Result<Self> {
        let Some(value) = files::private(&root.join(FILE), MAX_BYTES).map_err(|_| INVALID)? else {
            return Ok(Self::default());
        };
        let data: Self = serde_json::from_value(value).map_err(|_| INVALID)?;
        data.validate()?;
        Ok(data)
    }

    fn save(&self, root: &Path) -> Result<()> {
        self.validate()?;
        files::replace(root, FILE, self).map_err(|_| FAILED.into())
    }

    fn add(
        &mut self,
        root: &Path,
        name: String,
        automatic: bool,
        arrangement: Option<Arrangement>,
    ) -> Result<bool> {
        if !automatic && self.manual() >= MANUAL {
            return Err("Remove a manual checkpoint to make room for another.".into());
        }
        if !valid_name(&name) {
            return Err("Use up to 48 visible characters for the checkpoint name.".into());
        }
        let settings = recovery::collect(root, &GROUPS)
            .map_err(|_| "Could not read all desktop settings. No checkpoint was saved.")?;
        if automatic {
            if self
                .points
                .first()
                .is_some_and(|p| p.settings.settings == settings.settings)
            {
                return Ok(false);
            }
            if self.points.len() - self.manual() >= AUTOMATIC {
                if let Some(index) = self.points.iter().rposition(|p| p.automatic) {
                    self.points.remove(index);
                }
            }
        }
        self.points.insert(
            0,
            Point {
                id: glib::uuid_string_random().to_string(),
                automatic,
                name,
                arrangement,
                settings,
            },
        );
        Ok(true)
    }

    pub fn automatic_check(root: &Path) -> Result<bool> {
        let _guard = WRITER.lock().map_err(|_| FAILED)?;
        let mut data = Self::load(root)?;
        if !data.automatic || !data.add(root, String::new(), true, None)? {
            return Ok(false);
        }
        data.save(root)?;
        Ok(true)
    }

    pub fn enabled(root: &Path) -> Result<bool> {
        Self::load(root).map(|h| h.automatic)
    }
}

pub(crate) enum Edit {
    Open,
    Automatic(bool),
    Save(String, Option<Arrangement>),
    Delete(Box<Point>),
    // Clear only the checkpoints the review actually listed. An automatic
    // capture while the confirmation is open requires a fresh review.
    Clear(Vec<String>),
}

pub(crate) struct View {
    pub history: History,
    /// An outdated delete confirmation returns the current records for
    /// review. No write took place and the request must never be retried.
    pub deletion_refused: bool,
    pub pending: bool,
    pub blocked: bool,
    pub selected: usize,
    pub changes: Vec<Vec<Change>>,
}

impl View {
    pub fn ids(&self) -> Vec<String> {
        self.history.points.iter().map(|p| p.id.clone()).collect()
    }
}

pub(crate) fn update(root: &Path, edit: Edit) -> Result<View> {
    let _guard = WRITER.lock().map_err(|_| FAILED)?;
    let mut history = History::load(root)?;
    let mut deletion_refused = false;
    match edit {
        Edit::Open => (),
        Edit::Automatic(active) => {
            history.automatic = active;
            if active {
                history.add(root, String::new(), true, None)?;
            }
            history.save(root)?;
        }
        Edit::Save(name, arrangement) => {
            history.add(root, name.trim().to_owned(), false, arrangement)?;
            history.save(root)?;
        }
        Edit::Delete(point) => {
            if let Some(index) = history.points.iter().position(|p| *p == *point) {
                history.points.remove(index);
                history.save(root)?;
            } else {
                deletion_refused = true;
            }
        }
        Edit::Clear(ids) => {
            if history.points.iter().map(|p| &p.id).eq(ids.iter()) {
                history = History::default();
                history.save(root)?;
            } else {
                deletion_refused = true;
            }
        }
    }
    let plan = Plan::load(root);
    let pending = plan.as_ref().is_ok_and(|p| p.pending.is_some());
    let blocked = plan.as_ref().is_err() || plan.as_ref().is_ok_and(|p| p.recovery.is_some());
    let selected = plan.map(|p| p.pending_fields.0.len()).unwrap_or_default();
    // Use adjacent points for the chronological summary. A separate
    // comparison runs on demand against current values before restoring.
    let changes = history
        .points
        .windows(2)
        .map(|pair| pair[0].changes_from(&pair[1]))
        .collect();
    Ok(View {
        history,
        deletion_refused,
        pending,
        blocked,
        selected,
        changes,
    })
}

/// Never return an arbitrary app ID or a path as a settings monitor target.
pub(crate) fn watches(name: &str) -> bool {
    name.strip_suffix(".json")
        .is_some_and(|key| GROUPS.iter().any(|g| g.files().contains(&key)))
}

pub(crate) struct Prepared(Snapshot, Selection);

impl Prepared {
    pub fn schedule(self, root: &Path) -> Result<()> {
        Plan::queue_selection(root, self.0, self.1)
    }
}

#[derive(Clone)]
pub(crate) struct Review {
    pub point: Point,
    pub changes: Vec<Change>,
    pub blocked: bool,
    current: Snapshot,
}

impl Review {
    pub fn read(root: &Path, point: Point) -> Result<Self> {
        if !History::load(root)?.points.contains(&point) {
            return Err(STALE.into());
        }
        let current = recovery::collect(root, &point.settings.groups())
            .map_err(|_| "Could not compare saved settings. Check your profile and try again.")?;
        let blocked = !Plan::load(root).is_ok_and(|plan| plan.pending.is_none());
        let changes = changes::compare(&current, &point.settings);
        Ok(Self {
            point,
            changes,
            blocked,
            current,
        })
    }

    pub fn prepare(&self, root: &Path, keys: BTreeSet<String>) -> Result<Prepared> {
        if keys.is_empty()
            || !keys
                .iter()
                .all(|id| self.changes.iter().any(|change| &change.id == id))
        {
            return Err("Select a setting to restore.".into());
        }
        if !History::load(root)?.points.contains(&self.point) {
            return Err(STALE.into());
        }
        let selected = Selection(keys);
        let groups: Vec<_> = self
            .point
            .settings
            .groups()
            .into_iter()
            .filter(|g| g.files().iter().any(|f| selected.includes_file(f)))
            .collect();
        let target = self.point.settings.selected(&groups)?;
        let current = recovery::collect(root, &groups)?;
        // Ignore changes to unrelated preferences, but never silently
        // overwrite a selected value that changed since the comparison.
        let previous = self.current.selected(&groups)?;
        if selected.apply(&previous, &current)?.settings != current.settings {
            return Err("A selected setting changed. Compare the checkpoint again.".into());
        }
        let next = selected.apply(&target, &current)?;
        Ok(Prepared(next, selected))
    }
}

pub(crate) fn cancel(root: &Path) -> Result<()> {
    let plan = Plan::load(root)?;
    if plan.pending_fields.is_empty() {
        return Err(STALE.into());
    }
    Plan::cancel(root)
}
