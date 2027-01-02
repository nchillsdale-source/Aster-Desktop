//! Field-level restores use the same allowlist as portable backups. The
//! review records identifiers from the schema, never a user-supplied path.
//! Apply the selection again at sign-in so later edits to other fields win.
use super::{
    schema::{Fields, Snapshot},
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Selection(pub BTreeSet<String>);

const DESIGN: &[&str] = &[
    "/tone",
    "/accent",
    "/glass/enabled",
    "/glass/transparency",
    "/glass/blur",
    "/glass/reflection",
    "/glass/shadow",
    "/decorations/style",
    "/decorations/side",
    "/decorations/radius",
    "/decorations/height",
];

pub(super) struct Field<'a> {
    pub file: &'a str,
    pub key: &'a str,
    pub part: String,
}

impl Field<'_> {
    pub fn id(&self) -> String {
        format!("{}:{}{}", self.file, self.key, self.part)
    }

    // A missing design or view array represents defaults. Expand only
    // that fixed structure, so restoring the accent doesn't reset glass.
    fn expanded(&self, value: &Value) -> Value {
        if value.is_null() && !self.part.is_empty() {
            match self.file {
                "appearance" => crate::appearance::default_design(),
                "lumen-views" => crate::lumen::default_view_profiles(),
                _ => Value::Null,
            }
        } else {
            value.clone()
        }
    }

    pub fn value(&self, snapshot: &Snapshot) -> Value {
        self.read(&snapshot.settings[self.file][self.key])
    }

    fn read(&self, raw: &Value) -> Value {
        if self.part.is_empty() {
            raw.clone()
        } else {
            self.expanded(raw)
                .pointer(&self.part)
                .cloned()
                .unwrap_or_default()
        }
    }

    fn copy(&self, from: &Snapshot, into: &mut Snapshot) -> Result<()> {
        let fields = into
            .settings
            .get_mut(self.file)
            .ok_or("That setting is unavailable.")?;
        self.copy_into(from, fields)
    }

    fn copy_into(&self, from: &Snapshot, fields: &mut Fields) -> Result<()> {
        let current = fields
            .get_mut(self.key)
            .ok_or("That setting is unavailable.")?;
        if self.part.is_empty() {
            *current = self.value(from);
        } else {
            let mut expanded = self.expanded(current);
            let target = expanded
                .pointer_mut(&self.part)
                .ok_or("That setting is unavailable.")?;
            let value = self.value(from);
            if *target != value {
                *target = value;
                *current = expanded;
            }
        }
        Ok(())
    }
}

/// Recovery runs after an interruption, possibly after more edits. The
/// journal records the exact target as well as the old document. Preserve
/// new choices even if they share a nested design or view with the target.
pub(super) fn rollback(
    file: &str,
    pending: &Snapshot,
    old: &Snapshot,
    current: &Fields,
) -> Result<Fields> {
    let mut restored = current.clone();
    for (key, value) in &mut restored {
        if *value == pending.settings[file][key] {
            *value = old.settings[file][key].clone();
        }
    }
    if matches!(file, "appearance" | "lumen-views") {
        for field in fields(pending)
            .into_iter()
            .filter(|f| f.file == file && !f.part.is_empty())
        {
            let raw = &current[field.key];
            if *raw != pending.settings[file][field.key] && field.read(raw) == field.value(pending)
            {
                field.copy_into(old, &mut restored)?;
            }
        }
    }
    Ok(restored)
}

pub(super) fn fields(snapshot: &Snapshot) -> Vec<Field<'_>> {
    let mut out = vec![];
    for (file, map) in &snapshot.settings {
        for key in map.keys() {
            let mut push = |part| out.push(Field { file, key, part });
            match (file.as_str(), key.as_str()) {
                ("appearance", "current") => {
                    for part in DESIGN {
                        push((*part).to_owned());
                    }
                }
                ("lumen-views", "profiles") => {
                    for i in 0..super::schema::VIEW_MODES.len() {
                        for name in ["size", "spacing"] {
                            push(format!("/{i}/{name}"));
                        }
                    }
                }
                _ => push(String::new()),
            }
        }
    }
    out
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn validate(&self, snapshot: Option<&Snapshot>) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let invalid = "The list of settings to restore is invalid.";
        let saved = snapshot.ok_or(invalid)?;
        let valid = self.for_snapshot(saved);
        if valid != *self
            || saved
                .groups()
                .iter()
                .any(|group| !group.files().iter().any(|file| self.includes_file(file)))
        {
            return Err(invalid.into());
        }
        Ok(())
    }

    pub fn includes_file(&self, file: &str) -> bool {
        self.0
            .iter()
            .any(|id| id.split_once(':').is_some_and(|(name, _)| name == file))
    }

    pub fn for_snapshot(&self, snapshot: &Snapshot) -> Self {
        Self(
            fields(snapshot)
                .into_iter()
                .map(|field| field.id())
                .filter(|id| self.0.contains(id))
                .collect(),
        )
    }

    /// An empty mask means the user approved whole groups in Backup &
    /// Restore. The timeline explicitly refuses an empty field selection.
    pub fn apply(&self, source: &Snapshot, current: &Snapshot) -> Result<Snapshot> {
        if self.is_empty() {
            return Ok(source.clone());
        }
        self.validate(Some(source))?;
        if source.groups() != current.groups() {
            return Err("The selected settings have changed. Review them again.".into());
        }
        let mut result = current.clone();
        result.exported_at = source.exported_at;
        for field in fields(source) {
            if self.0.contains(&field.id()) {
                field.copy(source, &mut result)?;
            }
        }
        result.validate()?;
        Ok(result)
    }
}
