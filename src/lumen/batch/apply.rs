//! Recheck the complete plan before writing. Keep a descriptor for each
//! affected folder through the last rollback. A changed ancestor must not
//! redirect a rename or send a rollback to a different directory.
use super::{
    super::operations::{rename_exclusive, Stamp},
    plan::{Change, CHANGED, EXISTS},
};
use gio::prelude::*;
use std::{
    collections::HashMap,
    fs::{self, File},
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};

const STOPPED: &str = "Rename cancelled";
const CANNOT_RENAME: &str = "Could not rename this item.";
const UNSUPPORTED: &str = "This location does not support safe renaming.";

#[derive(Default)]
pub(super) struct Outcome {
    pub moved: Vec<(PathBuf, PathBuf)>,
    pub problem: Option<(PathBuf, &'static str)>,
    pub unresolved: Vec<(PathBuf, PathBuf)>,
}

struct Step {
    change: Change,
    from: PathBuf,
    to: PathBuf,
    after: Option<Stamp>,
}

fn stamp(path: &Path) -> Option<Stamp> {
    fs::symlink_metadata(path).ok().map(|m| Stamp::new(&m))
}

impl Step {
    fn pin(change: Change, folders: &mut HashMap<PathBuf, File>) -> Result<Self, &'static str> {
        let parent = change.from.parent().ok_or(CHANGED)?;
        if change.to.parent() != Some(parent) {
            return Err(CHANGED);
        }
        let folder = match folders.entry(parent.to_owned()) {
            std::collections::hash_map::Entry::Occupied(folder) => folder.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let file = File::options()
                    .read(true)
                    .custom_flags(libc::O_PATH | libc::O_NOFOLLOW | libc::O_DIRECTORY)
                    .open(parent)
                    .map_err(|_| CHANGED)?;
                slot.insert(file)
            }
        };
        if Stamp::new(&folder.metadata().map_err(|_| CHANGED)?).id != change.parent.id {
            return Err(CHANGED);
        }
        let pinned = PathBuf::from(format!("/proc/self/fd/{}", folder.as_raw_fd()));
        let from = pinned.join(change.from.file_name().ok_or(CHANGED)?);
        let to = pinned.join(change.to.file_name().ok_or(CHANGED)?);
        if stamp(&from) != Some(change.stamp) {
            return Err(CHANGED);
        }
        match fs::symlink_metadata(&to) {
            Ok(_) => return Err(EXISTS),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(CANNOT_RENAME),
        }
        Ok(Self {
            change,
            from,
            to,
            after: None,
        })
    }

    fn rename(&mut self) -> Result<(), &'static str> {
        let parent = self.change.from.parent().ok_or(CHANGED)?;
        if !self.change.parent.same_directory(parent)
            || stamp(&self.from) != Some(self.change.stamp)
        {
            return Err(CHANGED);
        }
        rename_exclusive(&self.from, &self.to).map_err(|err| match err.kind() {
            io::ErrorKind::AlreadyExists => EXISTS,
            io::ErrorKind::Unsupported => UNSUPPORTED,
            _ => CANNOT_RENAME,
        })?;
        // An intervening replacement must never be brought back as though
        // it were our own item. Record post-rename ctime for recovery.
        self.after = stamp(&self.to).filter(|s| s.id == self.change.stamp.id);
        Ok(())
    }

    fn undo(&self) -> bool {
        self.after.is_some()
            && stamp(&self.to) == self.after
            && rename_exclusive(&self.to, &self.from).is_ok()
    }
}

pub(super) fn apply(changes: Vec<Change>, cancel: &gio::Cancellable) -> Outcome {
    execute(changes, || cancel.is_cancelled())
}

pub(super) fn execute(changes: Vec<Change>, mut stopped: impl FnMut() -> bool) -> Outcome {
    let mut outcome = Outcome::default();
    let mut folders = HashMap::new();
    let mut steps = Vec::with_capacity(changes.len());
    for change in changes {
        let path = change.from.clone();
        match if stopped() {
            Err(STOPPED)
        } else {
            Step::pin(change, &mut folders)
        } {
            Ok(step) => steps.push(step),
            Err(error) => {
                outcome.problem = Some((path, error));
                return outcome;
            }
        }
    }
    let mut done = 0;
    for step in &mut steps {
        let result = if stopped() {
            Err(STOPPED)
        } else {
            step.rename()
        };
        if let Err(error) = result {
            outcome.problem = Some((step.change.from.clone(), error));
            break;
        }
        done += 1;
        if step.after.is_none() {
            outcome.problem = Some((step.change.to.clone(), CHANGED));
            break;
        }
    }
    if outcome.problem.is_none() {
        outcome.moved = steps
            .into_iter()
            .map(|s| (s.change.from, s.change.to))
            .collect();
    } else {
        // Ignore cancellation during cleanup. A late conflict at an old
        // name is reported to the user, never replaced or removed.
        for step in steps.into_iter().take(done).rev() {
            if !step.undo() {
                if step.after.is_some() && stamp(&step.change.to) == step.after {
                    outcome
                        .moved
                        .push((step.change.from.clone(), step.change.to.clone()));
                }
                outcome.unresolved.push((step.change.from, step.change.to));
            }
        }
    }
    outcome
}
