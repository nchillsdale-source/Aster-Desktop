//! Worker-only name expansion and validation. This module never writes.
//! Reject swaps, cycles and occupied destinations in the preview both to
//! avoid temporary names and to keep every operation independently undoable.
use super::super::operations::{name_error, Stamp, TrashPaths};
use gio::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

pub(super) const CHANGED: &str = "Item changed. Refresh and try again.";
pub(super) const EXISTS: &str = "Name already in use";
const OVERLAP: &str = "Rename this parent folder separately.";
const DUPLICATE: &str = "Two items would have the same name.";
const HARD_LINKS: &str = "Rename hard links to this file separately.";

#[derive(Clone, Debug)]
pub(super) struct Rules {
    pub pattern: String,
    pub find: String,
    pub replacement: String,
    pub first: usize,
    pub digits: usize,
    pub keep_extension: bool,
}

impl Rules {
    /// Only parse tokens in the template. The original filename and any
    /// replacement text are literal even when they include "{n}" or "{name}".
    fn expand(&self, original: &str, folder: bool, index: usize) -> String {
        let (stem, extension) = if self.keep_extension && !folder {
            original
                .rsplit_once('.')
                .filter(|(name, ext)| !name.is_empty() && !ext.is_empty())
                .map_or((original, ""), |(name, _)| (name, &original[name.len()..]))
        } else {
            (original, "")
        };
        let name = if self.find.is_empty() {
            stem.to_owned()
        } else {
            stem.replace(&self.find, &self.replacement)
        };
        let number = format!(
            "{:0width$}",
            self.first.saturating_add(index),
            width = self.digits.clamp(1, 6)
        );
        let mut out = String::new();
        let mut rest = self.pattern.as_str();
        while !rest.is_empty() && out.len() <= 255 {
            if let Some(tail) = rest.strip_prefix("{name}") {
                // Stop immediately on a too-long name. A large replacement
                // repeated in the template must never grow the preview model.
                out.extend(name.chars().take(256));
                rest = tail;
            } else if let Some(tail) = rest.strip_prefix("{n}") {
                out.push_str(&number);
                rest = tail;
            } else if let Some(ch) = rest.chars().next() {
                out.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
        if out.is_empty() {
            return out;
        }
        out.push_str(extension);
        out
    }
}

#[derive(Clone, Debug)]
pub(super) struct Change {
    pub from: PathBuf,
    pub to: PathBuf,
    pub stamp: Stamp,
    pub parent: Stamp,
}

pub(super) struct Row {
    pub path: PathBuf,
    pub name: String,
    pub action: Result<Option<Change>, &'static str>,
}

pub(super) struct Preview(pub Vec<Row>);

impl Preview {
    pub fn ready(&self) -> bool {
        self.0.iter().all(|row| row.action.is_ok())
            && self.0.iter().any(|row| matches!(row.action, Ok(Some(_))))
    }

    pub fn changes(self) -> Option<Vec<Change>> {
        if !self.ready() {
            return None;
        }
        Some(
            self.0
                .into_iter()
                .filter_map(|row| row.action.ok().flatten())
                .collect(),
        )
    }
}

fn check(
    path: &Path,
    stamp: Stamp,
    rules: &Rules,
    index: usize,
    bins: &TrashPaths,
    name: &mut String,
) -> Result<Option<Change>, &'static str> {
    let parent = path.parent().filter(|p| p.is_absolute()).ok_or(CHANGED)?;
    let original = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Name is not UTF-8.")?;
    if name_error(original).is_some() {
        return Err("Unsupported original name");
    }
    // Resolve only the parent. Renaming a symlink must leave its target
    // (including a broken target) completely alone.
    let physical = parent.canonicalize().map_err(|_| CHANGED)?;
    if physical != parent {
        return Err(CHANGED);
    }
    let source = fs::symlink_metadata(path).map_err(|_| CHANGED)?;
    if Stamp::new(&source) != stamp {
        return Err(CHANGED);
    }
    *name = rules.expand(original, source.is_dir(), index);
    if let Some(reason) = name_error(name) {
        return Err(reason);
    }
    let to = parent.join(&*name);
    if bins.reserved(path) || bins.reserved(&to) {
        return Err("Restore this item before renaming it.");
    }
    if *path == to {
        return Ok(None);
    }
    match fs::symlink_metadata(&to) {
        Ok(_) => return Err(EXISTS),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err("Cannot check the destination."),
    }
    let folder = fs::symlink_metadata(parent).map_err(|_| CHANGED)?;
    if !folder.is_dir() {
        return Err(CHANGED);
    }
    Ok(Some(Change {
        from: path.to_owned(),
        to,
        stamp,
        parent: Stamp::new(&folder),
    }))
}

pub(super) fn preview(
    selection: &[(PathBuf, Stamp)],
    rules: &Rules,
    cancel: &gio::Cancellable,
) -> Option<Preview> {
    let bins = TrashPaths::load();
    let selected = selection
        .iter()
        .map(|(path, _)| path.as_path())
        .collect::<HashSet<_>>();
    let mut destinations = HashMap::new();
    let mut identities = HashMap::new();
    let mut rows: Vec<Row> = Vec::with_capacity(selection.len());
    for (i, (path, stamp)) in selection.iter().enumerate() {
        if cancel.is_cancelled() {
            return None;
        }
        let mut name = String::new();
        let mut action = check(path, *stamp, rules, i, &bins, &mut name);
        if let Ok(Some(change)) = &action {
            if path.ancestors().skip(1).any(|p| selected.contains(p)) {
                action = Err(OVERLAP);
            } else if let Some(previous) = destinations.insert(change.to.clone(), i) {
                rows[previous].action = Err(DUPLICATE);
                action = Err(DUPLICATE);
            } else if let Some(previous) = identities.insert(stamp.id, i) {
                // Changing a hard link's name updates ctime on all links
                // to that inode. Don't invalidate our own next identity check.
                rows[previous].action = Err(HARD_LINKS);
                action = Err(HARD_LINKS);
            }
        }
        rows.push(Row {
            path: path.clone(),
            name,
            action,
        });
    }
    Some(Preview(rows))
}
