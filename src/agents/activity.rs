//! The activity list is deliberately separate from saved conversations.
//! Its entries accept only fixed program labels. They never own a prompt,
//! model reply, file path, command line, network address or error message.
use super::{actions::Plan, Center, Project, Screen, Status};
use crate::config;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};

const LIMIT: usize = 32;
const KEY: &str = "agent-activity";

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Preferences {
    pub record: bool,
    pub undo: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Retention {
    Approvals,
    Copies,
}

impl Preferences {
    pub fn enabled(self, kind: Retention) -> bool {
        match kind {
            Retention::Approvals => self.record,
            Retention::Copies => self.undo,
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            record: true,
            undo: true,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Origin {
    Task(u64),
    Project,
    Desktop,
}

pub(super) struct Entry {
    pub origin: Origin,
    pub source: &'static str,
    pub summary: &'static str,
    pub status: Status,
    pub approved: Option<glib::DateTime>,
}

#[derive(Default)]
pub(super) struct Journal {
    pub prefs: Preferences,
    pub entries: VecDeque<Entry>,
}

impl Journal {
    pub fn record(
        &mut self,
        origin: Origin,
        source: &'static str,
        summary: &'static str,
        status: Status,
    ) {
        if self.prefs.record {
            self.entries.push_front(Entry {
                origin,
                source,
                summary,
                status,
                approved: glib::DateTime::now_local().ok(),
            });
            self.entries.truncate(LIMIT);
        }
    }

    /// Never recreate an entry cleared or evicted while a task was running.
    /// Only one approved project action can run at a time. Model tasks
    /// have stable IDs since several can be queued in the same workspace.
    pub fn update(&mut self, origin: Origin, status: Status) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.origin == origin && e.status.pending())
        {
            entry.status = status;
        }
    }
}

impl Center {
    /// A single bridge approval need not create an editor, restore model
    /// history or start discovery. The Desk shares this journal on demand.
    pub(super) fn journal(&self, id: u64) -> Rc<RefCell<Journal>> {
        self.journals
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                Rc::new(RefCell::new(Journal {
                    prefs: config::load_for(id, KEY),
                    ..Journal::default()
                }))
            })
            .clone()
    }

    pub(crate) fn record_approval(
        &self,
        id: u64,
        source: &'static str,
        summary: &'static str,
        succeeded: bool,
    ) {
        let status = if succeeded {
            Status::Completed
        } else {
            Status::Failed
        };
        self.journal(id)
            .borrow_mut()
            .record(Origin::Desktop, source, summary, status);
        if let Some(desk) = self.get(id) {
            desk.refresh_activity();
        }
    }

    pub(crate) fn open_activity(self: &Rc<Self>, project: &Project) {
        self.desk(project).go(Screen::Activity);
    }

    /// Only these two switches reach disk. A failed save must neither
    /// start collecting data nor silently discard the user's undo copies.
    pub(super) fn retain_activity(
        &self,
        id: u64,
        kind: Retention,
        enabled: bool,
    ) -> std::io::Result<()> {
        let journal = self.journal(id);
        let mut prefs = journal.borrow().prefs;
        match kind {
            Retention::Approvals => prefs.record = enabled,
            Retention::Copies => prefs.undo = enabled,
        }
        config::save_for(id, KEY, &prefs)?;
        journal.borrow_mut().prefs = prefs;
        if !enabled {
            self.erase_activity(id, kind);
        } else if let Some(desk) = self.get(id) {
            desk.refresh_activity();
        }
        Ok(())
    }

    pub(super) fn erase_activity(&self, id: u64, kind: Retention) {
        if kind == Retention::Approvals {
            self.journal(id).borrow_mut().entries.clear();
        }
        let Some(desk) = self.get(id) else { return };
        if kind == Retention::Copies {
            let mut state = desk.actions.borrow_mut();
            state.undo.clear();
            if matches!(state.review, Some(Plan::Edit { undo: true, .. })) {
                state.review.take();
            }
            drop(state);
            if desk.screen.get() == Screen::Actions {
                desk.render();
            }
        }
        desk.refresh_activity();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_updates_target_the_exact_approval_and_cannot_revive_a_cleared_record() {
        let mut journal = Journal::default();
        for id in 1..=2 {
            journal.record(Origin::Task(id), "Ollama", "Reviewer", Status::Queued);
        }
        journal.update(Origin::Task(1), Status::Running);
        journal.update(Origin::Task(2), Status::Stopped);
        journal.update(Origin::Task(2), Status::Completed);
        assert_eq!(journal.entries[0].status, Status::Stopped);
        assert_eq!(journal.entries[1].status, Status::Running);
        journal.entries.clear();
        journal.update(Origin::Task(1), Status::Completed);
        assert!(journal.entries.is_empty());
        journal.prefs.record = false;
        journal.record(
            Origin::Desktop,
            "Local MCP",
            "Open Settings",
            Status::Completed,
        );
        assert!(journal.entries.is_empty());
    }

    #[test]
    fn only_two_preferences_serialize_and_the_session_list_is_bounded() {
        let mut journal = Journal::default();
        for id in 0..=LIMIT as u64 {
            journal.record(Origin::Task(id), "Ollama", "Planner", Status::Completed);
        }
        assert_eq!(journal.entries.len(), LIMIT);
        assert!(journal.entries.front().unwrap().origin == Origin::Task(LIMIT as u64));
        assert!(journal.entries.back().unwrap().origin == Origin::Task(1));
        journal.prefs.undo = false;
        assert_eq!(
            serde_json::to_value(journal.prefs).unwrap(),
            serde_json::json!({"record":true,"undo":false}),
        );
    }

    #[test]
    fn desktop_approvals_stay_with_their_project_without_opening_a_desk() {
        let center = Center::new(std::rc::Weak::new());
        // Seed both profiles directly so this test never reads a user profile.
        for id in [1, 2] {
            center.journals.borrow_mut().insert(id, Rc::default());
        }
        center.record_approval(1, "Assistant", "Switch Workspaces", true);
        center.record_approval(2, "Local MCP", "Open Settings", false);
        assert_eq!(
            center.journal(1).borrow().entries[0].status,
            Status::Completed
        );
        assert_eq!(center.journal(2).borrow().entries[0].status, Status::Failed);
        center.erase_activity(1, Retention::Approvals);
        assert!(center.journal(1).borrow().entries.is_empty());
        assert_eq!(center.journal(2).borrow().entries.len(), 1);
        assert!(center.desks.borrow().is_empty());
        center.forget(2);
        assert!(!center.journals.borrow().contains_key(&2));
    }
}
