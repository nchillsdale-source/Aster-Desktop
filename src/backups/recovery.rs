//! One small local plan contains only reviewed settings, its rollback
//! projection and the previous undo point. No raw source files, user paths
//! or unreviewed extension keys are copied into it.
use super::{
    files,
    schema::{self, Group, Snapshot},
    Result,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

const PLAN: &str = "restore-plan.json";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Plan {
    pub pending: Option<Snapshot>,
    pub undo: Option<Snapshot>,
    pub recovery: Option<Snapshot>,
}

impl Plan {
    pub fn load(root: &Path) -> Result<Self> {
        let value: Self = files::journal(&root.join(PLAN))?;
        for snapshot in [&value.pending, &value.undo, &value.recovery]
            .into_iter()
            .flatten()
        {
            snapshot.validate()?;
        }
        if let Some(original) = &value.recovery {
            if value
                .pending
                .as_ref()
                .is_none_or(|p| p.groups() != original.groups())
            {
                return Err("The restore plan has inconsistent groups.".into());
            }
        }
        Ok(value)
    }

    fn save(&self, root: &Path) -> Result<()> {
        files::replace(root, PLAN, self)
    }

    pub fn queue(root: &Path, next: Snapshot) -> Result<()> {
        next.validate()?;
        let mut plan = Self::load(root)?;
        if plan.pending.is_some() {
            return Err("A restore is already scheduled.".into());
        }
        // Save the validated snapshot now. Startup never reopens a path
        // from a removable drive or trusts a file replaced after review.
        plan.pending = Some(next);
        plan.save(root)
    }

    pub fn cancel(root: &Path) -> Result<()> {
        let mut plan = Self::load(root)?;
        if plan.recovery.is_some() {
            return Err("A restore needs recovery on the next start.".into());
        }
        plan.pending = None;
        plan.save(root)
    }

    /// A shell starting with an outstanding recovery marker must finish
    /// rolling back before considering any new changes. Re-reading each
    /// file makes this idempotent even if interrupted more than once.
    fn recover(&self, root: &Path) -> Result<()> {
        let (Some(pending), Some(old)) = (&self.pending, &self.recovery) else {
            return Err("No restore is awaiting recovery.".into());
        };
        replace_groups(root, pending, old, true)?;
        Self {
            undo: self.undo.clone(),
            ..Self::default()
        }
        .save(root)
    }
}

pub(super) fn collect(root: &Path, groups: &[Group]) -> Result<Snapshot> {
    let mut snapshot = Snapshot::empty();
    for &group in groups {
        for &file in group.files() {
            let doc = files::preferences(root, file)?;
            snapshot
                .settings
                .insert(file.to_owned(), schema::project(file, &doc)?);
        }
    }
    snapshot.validate()?;
    Ok(snapshot)
}

fn replace_groups(
    root: &Path,
    before: &Snapshot,
    after: &Snapshot,
    recovering: bool,
) -> Result<()> {
    let mut failed = false;
    for group in before.groups() {
        for &file in group.files() {
            let write = || -> Result<()> {
                let mut document = files::preferences(root, file)?;
                let current = schema::project(file, &document)?;
                if current == after.settings[file] {
                    return Ok(());
                }
                if !recovering && current != before.settings[file] {
                    // A human editor or a later session changed settings
                    // outside this transaction. Do not overwrite its work.
                    return Err(format!("The {file} settings changed during restore."));
                }
                let mut values = after.settings[file].clone();
                if recovering {
                    // A failed recovery is non-fatal. A user may have
                    // changed an option before the next restart. Undo
                    // only fields still carrying the interrupted values
                    // so a newer edit cannot be lost or block recovery.
                    for (key, value) in &mut values {
                        if current[key] != before.settings[file][key] {
                            *value = current[key].clone();
                        }
                    }
                    if values == current {
                        return Ok(());
                    }
                }
                schema::merge(file, &mut document, &values);
                files::replace(root, &format!("{file}.json"), &document)
            };
            if let Err(reason) = write() {
                if !recovering {
                    return Err(reason);
                }
                // One unavailable file should not prevent recovery of all
                // unrelated documents. Leave the journal for a later retry.
                failed = true;
            }
        }
    }
    if failed {
        Err("Recovery is incomplete. Check permissions and free space, then restart Aster.".into())
    } else {
        Ok(())
    }
}

/// Called once under the application's profile lock, before any live
/// preferences are loaded. Failure never prevents the desktop from opening.
pub(super) fn start(root: &Path) -> Result<Option<String>> {
    let mut plan = Plan::load(root)?;
    let Some(pending) = plan.pending.as_ref() else {
        return Ok(None);
    };
    if plan.recovery.is_some() {
        plan.recover(root)?;
        return Ok(Some(
            "Aster recovered the settings from before the interrupted restore.".into(),
        ));
    }
    // Preflight every selected file before the first write. Capture the
    // values on disk at restart, including edits made after scheduling.
    let before = collect(root, &pending.groups())?;
    if before.settings == pending.settings {
        Plan::cancel(root)?;
        return Ok(Some(
            "The selected settings already match your backup.".into(),
        ));
    }
    plan.recovery = Some(before.clone());
    plan.save(root)?;
    let committed = replace_groups(root, &before, pending, false).and_then(|()| {
        // Publishing the new undo snapshot and clearing the recovery
        // marker in one rename is the commit point of the transaction.
        Plan {
            undo: Some(before),
            ..Plan::default()
        }
        .save(root)
    });
    if let Err(error) = committed {
        plan.recover(root)?;
        return Err(format!("{error} The previous settings were restored."));
    }
    Ok(Some(
        "Settings restored. Undo is available in Backup & restore.".into(),
    ))
}
