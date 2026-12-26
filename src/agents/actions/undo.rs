//! A short list of inverse plans, never a directory of backups. Capture
//! at most two 16 KiB text buffers for each of four distinct files. Plans
//! are dropped with the workspace or on any change to project permissions.
use super::{Plan, Snapshot};
use std::collections::VecDeque;

const LIMIT: usize = 4;

struct Revision {
    id: u64,
    installed: Snapshot,
    previous: Option<String>,
}

#[derive(Default)]
pub(in crate::agents) struct Undo {
    revisions: VecDeque<Revision>,
    next: u64,
    epoch: u64,
}

impl Undo {
    pub fn entries(&self) -> impl Iterator<Item = (u64, &str)> {
        self.revisions
            .iter()
            .map(|r| (r.id, r.installed.path.as_str()))
    }

    /// Capture this token at approval, never at completion. Clearing undo
    /// while a file worker runs must also discard its eventual inverse.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.revisions.clear();
    }

    /// A successful write replaces any older inverse for that exact path.
    /// A successful undo consumes it. Only a regular edit can supply the
    /// new inverse, and only while the original retention choice holds.
    pub(super) fn committed(&mut self, path: &str, inverse: Option<Plan>, epoch: Option<u64>) {
        self.revisions.retain(|r| r.installed.path != path);
        if epoch != Some(self.epoch) {
            return;
        }
        if let Some(Plan::Edit {
            file,
            text,
            undo: true,
        }) = inverse
        {
            debug_assert_eq!(file.path, path);
            self.next = self.next.wrapping_add(1);
            self.revisions.push_front(Revision {
                id: self.next,
                installed: file,
                previous: text,
            });
            self.revisions.truncate(LIMIT);
        }
    }

    /// The ID belongs to the exact snapshot, never a row position. A
    /// delayed click cannot silently pick a replacement or a newer file.
    pub(super) fn plan(&self, id: u64) -> Option<Plan> {
        self.revisions
            .iter()
            .find(|r| r.id == id)
            .map(|r| Plan::Edit {
                file: r.installed.clone(),
                text: r.previous.clone(),
                undo: true,
            })
    }
}
