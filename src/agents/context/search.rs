//! A query searches the bounded, already discovered file list. No index,
//! external process, or stored query. Each hit holds a short line and the
//! version of the file it came from, never a copy of the entire project.

use super::{allowed_path, check, files, Overview, MAX_CHOICES};
use crate::{locale::tr, workspaces::Project};
use std::{
    fs::{File, Metadata},
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::fs::MetadataExt,
    sync::{atomic::AtomicBool, Arc},
    time::SystemTime,
};

const MAX_MATCHES: usize = 40;
pub(in crate::agents) const QUERY_LIMIT: usize = 128;
const CHANGED: &str = "This file changed or is no longer available. Search again.";
const MOVED: &str = "The project folder changed. Return to Project Overview and rescan it.";

/// Birth time, when supported, also detects reuse of the same inode after a
/// deletion. Folder modification times would reject normal project edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity(u64, u64, Option<SystemTime>);

impl Identity {
    fn of(m: &Metadata) -> Self {
        Self(m.dev(), m.ino(), m.created().ok())
    }

    pub(super) fn directory(folder: &File) -> Result<Self, String> {
        Ok(Self::of(&folder.metadata().map_err(|_| MOVED)?))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Version(Identity, i64, i64, u64);

impl Version {
    fn of(m: &Metadata) -> Self {
        Self(Identity::of(m), m.ctime(), m.ctime_nsec(), m.len())
    }
}

#[derive(Clone)]
pub(in crate::agents) struct Scope {
    pub project: Project,
    root: Identity,
    paths: Arc<[String]>,
    partial: bool,
}

#[derive(Clone)]
pub(in crate::agents) struct Hit {
    pub path: String,
    pub line: usize,
    pub snippet: String,
    column: usize,
    version: Version,
    fingerprint: u64,
}

/// Some filesystems only record whole-second changes. Catch same-size
/// rewrites during that second without retaining a full file per result.
/// This is only a cache check. File permissions and the exact reviewed
/// excerpt are checked independently before attaching.
fn fingerprint(text: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    hash.finish()
}

impl Hit {
    pub fn label(&self) -> String {
        format!("{}:{}", self.path, self.line)
    }

    /// GTK uses Unicode character offsets, not UTF-8 byte offsets. Include
    /// the line marker that preview() inserts before the original text.
    pub fn excerpt_position(&self) -> (i32, i32) {
        let row = self.line.saturating_sub(1).min(2);
        let prefix = format!("> {:>5} | ", self.line);
        (row as i32, (prefix.len() + self.column) as i32)
    }
}

#[derive(Default)]
pub(in crate::agents) struct Results {
    pub hits: Vec<Hit>,
    scanned: usize,
    skipped: usize,
    partial: bool,
    truncated: bool,
}

impl Results {
    /// Format on the GTK thread, using the current profile's language.
    pub fn message(&self) -> String {
        let matches = match self.hits.len() {
            0 => tr("No matches").to_owned(),
            1 => tr("1 matching line").to_owned(),
            n => format!("{n} {}", tr("matching lines")),
        };
        let files = if self.scanned == 1 {
            tr("1 file searched").to_owned()
        } else {
            format!("{} {}", self.scanned, tr("files searched"))
        };
        let mut message = format!("{matches} · {files}");
        if self.skipped > 0 {
            message.push_str(&format!(" · {} {}", self.skipped, tr("skipped")));
        }
        if self.truncated {
            message.push_str(" · ");
            message.push_str(tr("Partial results. Refine your search to see more."));
        } else if self.partial {
            message.push_str(" · ");
            message.push_str(tr("Partial results. The project scan reached a limit."));
        }
        message
    }
}

fn permitted(project: &Project) -> bool {
    let access = project.access;
    project.id != 0
        && !project.archived
        && project.root.is_some()
        && access.overview
        && access.files
        && access.search
}

/// Apply the full-file preview rules before looking for *any* match. Also
/// reject formatting controls that could reorder a file or line reference.
fn read(root: &File, path: &str) -> Result<(String, Version), String> {
    if !allowed_path(path) {
        return Err(CHANGED.into());
    }
    let (text, info) = files::read_versioned(root, path).map_err(|_| CHANGED)?;
    crate::agents::actions::check_text(&text).map_err(|_| CHANGED)?;
    Ok((text, Version::of(&info)))
}

impl Scope {
    /// A model budget change keeps the open Overview alive. It changes
    /// neither the folder nor the grants used by this local file reader.
    pub fn applies_to(&self, current: &Project) -> bool {
        let initial = &self.project;
        current.id == initial.id
            && current.root == initial.root
            && current.name == initial.name
            && current.archived == initial.archived
            && current.access.same_permissions(initial.access)
    }

    pub fn new(project: &Project, overview: &Overview) -> Option<Self> {
        permitted(project).then(|| Self {
            project: project.clone(),
            root: overview.root,
            paths: Arc::from(&overview.files[..]),
            partial: overview.partial,
        })
    }

    /// Reopen the selected folder through the same descriptor boundary used
    /// during discovery. Keep one handle for the operation and verify that
    /// the workspace still refers to it before returning any content.
    fn open(&self, cancelled: &AtomicBool) -> Result<File, String> {
        check(cancelled)?;
        if !permitted(&self.project) {
            return Err("Project search is turned off.".into());
        }
        self.project.check_folder().map_err(|_| MOVED)?;
        let root = files::project(self.project.root.as_deref().ok_or(MOVED)?)?;
        if Identity::directory(&root)? != self.root {
            return Err(MOVED.into());
        }
        check(cancelled)?;
        Ok(root)
    }

    pub fn search(
        &self,
        query: &str,
        match_case: bool,
        cancelled: &AtomicBool,
    ) -> Result<Results, String> {
        if query.trim().is_empty()
            || query.chars().count() > QUERY_LIMIT
            || query.contains(char::is_control)
        {
            return Err("Enter up to 128 characters on one line.".into());
        }
        let root = self.open(cancelled)?;
        let mut result = Results {
            partial: self.partial,
            ..Results::default()
        };
        let folded_query = (!match_case).then(|| query.to_lowercase());
        let needle = folded_query.as_deref().unwrap_or(query);
        'files: for path in self.paths.iter().take(MAX_CHOICES) {
            check(cancelled)?;
            let Ok((text, version)) = read(&root, path) else {
                result.skipped += 1;
                continue;
            };
            result.scanned += 1;
            let mut digest = None;
            // Fold at most once per file, not once per line. Keep the raw
            // lines for display, preserving whitespace and original case.
            let folded = (!match_case).then(|| text.to_lowercase());
            let haystack = folded.as_deref().unwrap_or(&text);
            // A one-line query cannot straddle line endings. Most files
            // miss, so skip splitting and searching every line on a miss.
            if !haystack.contains(needle) {
                continue;
            }
            for (index, (line, candidate)) in text.lines().zip(haystack.lines()).enumerate() {
                check(cancelled)?;
                let Some(position) = candidate.find(needle) else {
                    continue;
                };
                // Stop at the first additional match so exactly 40 hits
                // don't force a spurious "partial results" warning.
                if result.hits.len() == MAX_MATCHES {
                    result.truncated = true;
                    break 'files;
                }
                // A lowercase character can expand into several characters.
                // Map the offset to the original before clipping a long line.
                let column = if match_case || line.is_ascii() {
                    line[..position].chars().count()
                } else {
                    let mut offset = 0;
                    line.chars()
                        .take_while(|c| {
                            offset += c.to_lowercase().map(char::len_utf8).sum::<usize>();
                            offset <= position
                        })
                        .count()
                };
                let start = column.saturating_sub(28);
                let mut snippet = String::new();
                if start > 0 {
                    snippet.push('…');
                }
                let mut tail = line.chars().skip(start);
                snippet.extend(tail.by_ref().take(160));
                if tail.next().is_some() {
                    snippet.push('…');
                }
                result.hits.push(Hit {
                    path: path.clone(),
                    line: index + 1,
                    column,
                    snippet,
                    version,
                    fingerprint: *digest.get_or_insert_with(|| fingerprint(&text)),
                });
            }
        }
        self.open(cancelled)?;
        Ok(result)
    }

    /// Called both when opening a link and again when attaching an excerpt.
    /// Never let a new file silently replace the one the user reviewed.
    pub fn preview(&self, hit: &Hit, cancelled: &AtomicBool) -> Result<String, String> {
        if self.paths.binary_search(&hit.path).is_err() {
            return Err(CHANGED.into());
        }
        let root = self.open(cancelled)?;
        let (text, version) = read(&root, &hit.path)?;
        if version != hit.version || fingerprint(&text) != hit.fingerprint {
            return Err(CHANGED.into());
        }
        let start = hit.line.saturating_sub(2).max(1);
        let mut excerpt = Vec::new();
        for (index, line) in text
            .lines()
            .enumerate()
            .skip(start - 1)
            .take(hit.line + 3 - start)
        {
            let number = index + 1;
            let marker = if number == hit.line { '>' } else { ' ' };
            excerpt.push(format!("{marker} {number:>5} | {line}"));
        }
        let current = files::metadata(&self.open(cancelled)?, &hit.path).map_err(|_| CHANGED)?;
        if !files::regular(&current) || Version::of(&current) != version {
            return Err(CHANGED.into());
        }
        check(cancelled)?;
        Ok(excerpt.join("\n"))
    }
}

#[cfg(test)]
mod tests;
