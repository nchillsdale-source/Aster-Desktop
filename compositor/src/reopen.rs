// SPDX-License-Identifier: GPL-3.0-only
//! A small per-profile list of recently closed windows, most recent first.
//! A live instance claims a slot so opening another window of the same app
//! never reuses that slot until the first window closes again.
use super::protocol::{valid_id, Zone, UNIT};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 128;
const PER_APP: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Saved {
    pub app: String,
    pub output: String,
    pub rect: [i32; 4],
    pub maximized: bool,
    pub snapped: Option<Zone>,
    // Older records carry a pre-snap size in rect. Only a deliberate
    // edge resize makes that rectangle authoritative over the preset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adjusted: bool,
    // Local to this compositor. App titles, file names and PIDs are never keys.
    #[serde(skip)]
    pub instance: Option<u64>,
}

impl Saved {
    fn valid(&self) -> bool {
        let [x, y, w, h] = self.rect;
        valid_id(&self.app)
            && !self.app.contains('/')
            && valid_id(&self.output)
            // The existing non-directional zone plus an explicit rectangle
            // identifies a freeform snap. Older readers can skip this one
            // entry while keeping every other saved window.
            && (self.snapped != Some(Zone::Center) || self.adjusted)
            && (!self.adjusted || self.snapped.is_some())
            && (0..UNIT).contains(&x)
            && (0..UNIT).contains(&y)
            && (1..=UNIT - x).contains(&w)
            && (1..=UNIT - y).contains(&h)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct History(Vec<Saved>);

impl History {
    pub fn validated(mut self) -> Self {
        // Apply the same per-app and total limits to files from disk as
        // to live closes, preserving the most recent valid records.
        let mut counts = std::collections::HashMap::new();
        self.0.retain(|slot| {
            if !slot.valid() {
                return false;
            }
            let count = counts.entry(slot.app.clone()).or_insert(0);
            *count += 1;
            *count <= PER_APP
        });
        self.0.truncate(LIMIT);
        self
    }

    pub fn claim(&mut self, app: &str, instance: u64) -> Option<Saved> {
        let slot = self
            .0
            .iter_mut()
            .find(|s| s.app == app && s.instance.is_none())?;
        slot.instance = Some(instance);
        Some(slot.clone())
    }

    /// Preserve a normal placement if a window is closed in a different
    /// presentation mode, for example a fullscreen video.
    pub fn release(&mut self, instance: u64) {
        if let Some(slot) = self.0.iter_mut().find(|s| s.instance == Some(instance)) {
            slot.instance = None;
        }
    }

    pub fn closed(&mut self, instance: u64, mut saved: Saved) -> bool {
        saved.instance = None;
        if !saved.valid() {
            self.release(instance);
            return false;
        }
        if let Some(first) = self.0.first_mut().filter(|s| s.instance == Some(instance)) {
            first.instance = None;
            if *first == saved {
                return false;
            }
            first.instance = Some(instance);
        }
        let mut count = 0;
        self.0.retain(|s| {
            if s.instance == Some(instance) || s == &saved {
                return false;
            }
            if s.app == saved.app {
                count += 1;
                return count < PER_APP;
            }
            true
        });
        self.0.insert(0, saved);
        self.0.truncate(LIMIT);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(app: &str, x: i32) -> Saved {
        Saved {
            app: app.to_owned(),
            output: "DP-1".into(),
            rect: [x, 1100, 5400, 6500],
            maximized: false,
            snapped: None,
            adjusted: false,
            instance: None,
        }
    }

    #[test]
    fn closing_a_reopened_window_replaces_its_slot() {
        let mut h = History::default();
        assert!(h.closed(7, example("editor", 300)));
        assert_eq!(h.claim("editor", 8).unwrap().rect[0], 300);
        assert!(h.claim("editor", 9).is_none());
        assert!(h.closed(8, example("editor", 900)));
        assert_eq!(h.claim("editor", 10).unwrap().rect[0], 900);
        assert!(h.claim("editor", 11).is_none());
        assert!(!h.closed(10, example("editor", 900)));
        assert!(h.claim("editor", 12).is_some());
    }

    #[test]
    fn multi_window_reopen_uses_distinct_recent_slots_and_forgets_live_ids() {
        let mut h = History::default();
        h.closed(1, example("editor", 500));
        h.closed(2, example("editor", 900));
        assert_eq!(h.claim("editor", 3).unwrap().rect[0], 900);
        assert_eq!(h.claim("editor", 4).unwrap().rect[0], 500);
        h.release(3);
        assert_eq!(h.claim("editor", 5).unwrap().rect[0], 900);
        let json = serde_json::to_string(&h).unwrap();
        assert!(!json.contains("instance"));
        let mut new: History = serde_json::from_str(&json).unwrap();
        assert!(new.claim("other", 1).is_none());
        assert!(new.claim("editor", 1).is_some());
        assert!(new.claim("editor", 2).is_some());
    }

    #[test]
    fn older_snaps_use_the_preset_and_adjusted_snaps_round_trip() {
        let mut old = example("editor", 300);
        old.snapped = Some(Zone::Right);
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("adjusted"));
        assert_eq!(serde_json::from_str::<Saved>(&text).unwrap(), old);
        let mut custom = old;
        custom.adjusted = true;
        custom.rect = [7300, 60, 2660, 9880];
        let json = serde_json::to_string(&custom).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&json).unwrap(), custom);
        assert!(custom.valid());
        custom.snapped = Some(Zone::Center);
        let json = serde_json::to_string(&custom).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&json).unwrap(), custom);
        assert!(custom.valid());
        custom.adjusted = false;
        assert!(!custom.valid());
        custom.adjusted = true;
        custom.snapped = None;
        assert!(!custom.valid());
    }

    #[test]
    fn rejects_bad_positions_and_bounds_history() {
        let mut bad = example("editor", 0);
        bad.rect[3] = i32::MAX;
        let mut h = History(vec![bad, example("", 1), example("editor", -2)]).validated();
        assert!(h.0.is_empty());
        let file = History((0..24).map(|x| example("browser", x)).collect()).validated();
        assert_eq!(file.0.len(), PER_APP);
        assert_eq!(file.0[0].rect[0], 0);
        assert!(!h.closed(1, example("/private/path", 5)));
        for i in 0..18 {
            h.closed(i, example("editor", i as i32));
        }
        assert_eq!(h.0.len(), PER_APP);
        for i in 0..160 {
            h.closed(i, example(&format!("app{i}"), 0));
        }
        assert_eq!(h.0.len(), LIMIT);
        assert_eq!(h.0[0].app, "app159");
    }
}
