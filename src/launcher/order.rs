//! Persist a single order for Aster tools and user-pinned applications.
//! Use typed identifiers. A display name, an app ID and a built-in command
//! may have identical text without referring to the same shortcut.
use super::{Launcher, Preferences};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Shortcut {
    Tool(String),
    App(String),
}

impl Preferences {
    /// Old profiles know only their pin order. New built-in tools should be
    /// available after an upgrade without moving existing shortcuts. Keep
    /// disabled tools in the sequence so switching one back on restores it.
    fn sequence(&self, tools: &[&str]) -> Vec<Shortcut> {
        let defaults = tools
            .iter()
            .map(|tool| Shortcut::Tool((*tool).into()))
            .chain(self.pins.iter().cloned().map(Shortcut::App))
            .collect::<Vec<_>>();
        if self.shortcuts.is_empty() {
            return defaults;
        }
        let mut available = defaults.iter().collect::<HashSet<_>>();
        let mut order = self
            .shortcuts
            .iter()
            .filter(|k| available.remove(k))
            .cloned()
            .collect::<Vec<_>>();
        order.extend(defaults.iter().filter(|k| available.contains(k)).cloned());
        order
    }

    fn reorder(&mut self, sequence: Vec<Shortcut>) {
        self.pins = sequence
            .iter()
            .filter_map(|entry| match entry {
                Shortcut::App(id) => Some(id.clone()),
                Shortcut::Tool(_) => None,
            })
            .collect();
        self.shortcuts = sequence;
    }
}

impl Launcher {
    pub(crate) fn shortcuts(&self, tools: &[&str]) -> Vec<Shortcut> {
        self.prefs.borrow().sequence(tools)
    }

    pub(crate) fn move_shortcut(
        &self,
        tools: &[&str],
        source: &Shortcut,
        target: &Shortcut,
    ) -> bool {
        let mut order = self.shortcuts(tools);
        if !crate::ui::reorder::relocate(&mut order, source, target) {
            return true;
        }
        self.edit(|prefs| prefs.reorder(order));
        self.changes.notify(super::Change::Shortcuts);
        !self.prefs.borrow().unsaved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_order_is_round_trippable_and_preserves_pin_actions() {
        use Shortcut::*;
        let mut prefs: Preferences = serde_json::from_str(r#"{"pins":["one","two"]}"#).unwrap();
        let tools = ["start", "terminal"];
        let mut list = prefs.sequence(&tools);
        assert!(crate::ui::reorder::relocate(
            &mut list,
            &App("two".into()),
            &Tool("terminal".into())
        ));
        prefs.reorder(list.clone());
        assert_eq!(prefs.pins, ["two", "one"]);
        prefs.reset();
        let serialized = serde_json::to_string(&prefs).unwrap();
        let mut reloaded: Preferences = serde_json::from_str(&serialized).unwrap();
        assert_eq!(reloaded.sequence(&tools), list);
        reloaded.pins.reverse();
        reloaded.clean_pins(); // Old profiles may have reordered just the pins.
        assert_eq!(reloaded.sequence(&tools)[1], App("one".into()));
        reloaded.pins.remove(0);
        reloaded.shortcuts.push(Tool("stale".into()));
        reloaded.shortcuts.push(Tool("terminal".into()));
        assert_eq!(
            reloaded.sequence(&["start", "terminal", "files"]),
            vec![
                Tool("start".into()),
                Tool("terminal".into()),
                App("two".into()),
                Tool("files".into())
            ]
        );
    }
}
