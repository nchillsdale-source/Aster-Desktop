//! One-file edits and sandboxed checks are separate from model delivery.
//! A model can supply draft data, never executable arguments or an approval.
//! Only a live project panel can consume a review, exactly once. All action
//! state (including the bounded undo snapshots) is session-local.
mod commands;
mod diff;
mod files;
mod filter;
#[cfg(test)]
mod tests;
mod undo;
mod worker;

use super::{Desk, Project, Screen, Status};
pub(super) use commands::Tool;
pub(super) use files::check_text;
use files::Snapshot;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{atomic::AtomicBool, Arc},
};
pub(super) use undo::Undo;
pub(super) use worker::Read;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Edit,
    Check,
}

impl Kind {
    pub fn allowed(self, p: &Project) -> bool {
        p.id != 0
            && !p.archived
            && p.root.is_some()
            && p.access.overview
            && p.access.files
            && match self {
                Self::Edit => p.access.edits,
                Self::Check => p.access.commands,
            }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Edit => "Edit File",
            Self::Check => "Run Checks",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Self::Edit => "Propose one edit as JSON with path and text. Use a relative project path and the complete replacement text, including unchanged lines and the final newline. Preserve unrelated content. Maximum 16 KiB.",
            Self::Check => "Propose one check as JSON with tool and files. Choose count for lines, words and bytes, json for valid JSON, rustfmt for Rust 2021 formatting or unittest for Python test discovery. List 1–12 relative project paths including any imports. Only those files will be available. Python requires a top-level test*.py.",
        }
    }

    pub fn schema(self) -> Value {
        let (names, fields) = match self {
            Self::Edit => (
                ["path", "text"],
                json!({
                    "path":{"type":"string"}, "text":{"type":"string"}
                }),
            ),
            Self::Check => (
                ["tool", "files"],
                json!({
                    "tool":{"type":"string","enum":["count","json","rustfmt","unittest"]},
                    "files":{"type":"array","minItems":1,"maxItems":commands::MAX_FILES,"items":{"type":"string"}}
                }),
            ),
        };
        json!({"type":"object","additionalProperties":false,"required":names,"properties":fields})
    }
}

/// A structured reply is parsed only when the user opens it. Deny unknown
/// fields, duplicate keys, unsafe paths, command lines and extra prose.
/// Imported data goes into the same editable form as manual input.
#[derive(Clone, Default)]
pub(super) struct Form {
    pub kind: Kind,
    pub path: String,
    pub text: String,
    pub tool: Tool,
    pub paths: String,
    pub loaded: Option<Snapshot>,
}

impl Form {
    /// Edit file and Run checks share a panel but keep separate drafts.
    /// Clearing one tab must never erase work hidden in the other tab.
    pub(super) fn clear_current(&mut self) {
        match self.kind {
            Kind::Edit => {
                self.path.clear();
                self.text.clear();
                self.loaded.take();
            }
            Kind::Check => {
                self.paths.clear();
                self.tool = Tool::default();
            }
        }
    }

    // An empty replacement for a named file is still an edit. Protect it
    // both when requesting a proposal and when importing a finished one.
    fn is_empty(&self) -> bool {
        self.path.is_empty()
            && self.text.is_empty()
            && self.paths.is_empty()
            && self.loaded.is_none()
    }

    pub fn proposal(kind: Kind, reply: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Edit {
            path: String,
            text: String,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Check {
            tool: Tool,
            files: Vec<String>,
        }
        let invalid = "This reply is not a supported proposal. No files were opened.";
        let mut form = Self {
            kind,
            ..Self::default()
        };
        match kind {
            Kind::Edit => {
                let edit: Edit = serde_json::from_str(reply).map_err(|_| invalid)?;
                if !super::context::allowed_path(&edit.path) {
                    return Err(invalid.into());
                }
                files::check_text(&edit.text)?;
                form.path = edit.path;
                form.text = edit.text;
            }
            Kind::Check => {
                let check: Check = serde_json::from_str(reply).map_err(|_| invalid)?;
                if !(1..=commands::MAX_FILES).contains(&check.files.len())
                    || check.files.iter().any(|p| !super::context::allowed_path(p))
                {
                    return Err(invalid.into());
                }
                form.tool = check.tool;
                form.paths = check.files.join("\n");
            }
        }
        Ok(form)
    }

    fn prepare(self, root: &Path, cancel: &AtomicBool) -> Result<Plan, String> {
        super::context::check(cancel)?;
        match self.kind {
            Kind::Edit => {
                files::check_text(&self.text)?;
                let file = Snapshot::read(root, &self.path, true)?;
                if self
                    .loaded
                    .as_ref()
                    .is_some_and(|s| s.path == self.path && s != &file)
                {
                    return Err("The file changed since you loaded it. Save your draft elsewhere and reload the file.".into());
                }
                if file.text.as_deref() == Some(&self.text) {
                    return Err("There are no changes to review.".into());
                }
                Ok(Plan::Edit {
                    file,
                    text: Some(self.text),
                    undo: false,
                })
            }
            Kind::Check => {
                let paths = self
                    .paths
                    .lines()
                    .filter(|p| !p.is_empty())
                    .take(commands::MAX_FILES + 1)
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                self.tool.validate(&paths)?;
                let inputs = paths
                    .iter()
                    .map(|p| {
                        super::context::check(cancel)?;
                        Snapshot::read(root, p, false)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Plan::Check {
                    tool: self.tool,
                    inputs,
                })
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Plan {
    // A missing destination is legal only when undoing a file creation.
    Edit {
        file: Snapshot,
        text: Option<String>,
        undo: bool,
    },
    Check {
        tool: Tool,
        inputs: Vec<Snapshot>,
    },
}

impl Plan {
    /// Fixed names only. Keep project paths, contents, command arguments
    /// and output in the protected review rather than the activity list.
    fn summary(&self) -> &'static str {
        match self {
            Self::Edit {
                undo: true,
                text: None,
                ..
            } => "Undo File Creation",
            Self::Edit { undo: true, .. } => "Undo File Edit",
            Self::Edit { file, .. } if file.text.is_none() => "Create File",
            Self::Edit { .. } => "Edit File",
            Self::Check { tool, .. } => tool.label(),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Edit { .. } => Kind::Edit,
            Self::Check { .. } => Kind::Check,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Edit { undo: true, .. } => "Review Undo",
            Self::Edit { file, .. } if file.text.is_none() => "Review New File",
            Self::Edit { .. } => "Review File Edit",
            Self::Check { .. } => "Review Command",
        }
    }

    pub fn approve(&self) -> &'static str {
        match self {
            Self::Edit { undo: true, .. } => "Undo Once",
            Self::Edit { .. } => "Apply Once",
            Self::Check { .. } => "Run Once",
        }
    }

    pub fn details(&self) -> String {
        match self {
            Self::Edit { file, text, .. } => {
                let diff = diff::changes(&file.path, file.text.as_deref(), text.as_deref());
                // GTK displays CRLF and LF alike. Make line ending changes
                // explicit while leaving every byte of the diff selectable.
                let endings =
                    |value: &Option<String>| value.as_deref().unwrap_or("").matches("\r\n").count();
                let (before, after) = (endings(&file.text), endings(text));
                let note = if before != after {
                    format!("  ·  CRLF endings {before} → {after}")
                } else {
                    String::new()
                };
                let action = if text.is_none() {
                    "Remove"
                } else if file.text.is_none() {
                    "Create"
                } else {
                    "Replace"
                };
                format!(
                    "{action}  {}\n{} → {} bytes{note}\n\n{diff}",
                    file.path,
                    file.text.as_ref().map_or(0, String::len),
                    text.as_ref().map_or(0, String::len)
                )
            }
            Self::Check { tool, inputs } => tool.review(inputs),
        }
    }

    fn execute(self, root: &Path, cancel: &AtomicBool) -> Result<(String, Option<Self>), String> {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            return Err("Action stopped.".into());
        }
        match self {
            Self::Check { tool, inputs } => tool.run(root, &inputs, cancel).map(|s| (s, None)),
            Self::Edit {
                file,
                text: Some(text),
                undo,
            } => {
                let (installed, warning) = files::publish(root, &file, &text)?;
                let message = if undo {
                    "Restored"
                } else if file.text.is_none() {
                    "Created"
                } else {
                    "Updated"
                };
                let inverse = (!undo).then_some(Self::Edit {
                    file: installed,
                    text: file.text,
                    undo: true,
                });
                let mut result = format!("{message} {}", file.path);
                if let Some(warning) = warning {
                    result.push_str("\n\n");
                    result.push_str(&warning);
                }
                Ok((result, inverse))
            }
            Self::Edit {
                file,
                text: None,
                undo: true,
            } => {
                files::remove_created(root, &file)?;
                Ok((format!("Removed the new file {}", file.path), None))
            }
            _ => Err("Unsupported edit.".into()),
        }
    }
}

pub(super) struct Running {
    pub kind: Kind,
    pub summary: &'static str,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct State {
    pub form: Form,
    pub review: Option<Plan>,
    pub running: Option<Running>,
    pub result: Option<(Status, String)>,
    pub undo: Undo,
}
