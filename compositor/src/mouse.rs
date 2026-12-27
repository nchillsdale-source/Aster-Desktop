// SPDX-License-Identifier: GPL-3.0-only
//! Shared profile and IPC bounds. Aster owns these options only inside its
//! own login. No device paths or device names come from a client.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mouse {
    /// Hundredths of libinput's normalized speed, independent of profile.
    pub speed: i32,
    pub acceleration: bool,
    /// Zero bypasses the motion filter entirely.
    pub smoothing: i32,
    pub swap_buttons: bool,
    pub natural_scroll: bool,
    /// Percent of a wheel step, for both horizontal and vertical scrolling.
    pub scroll_speed: i32,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            speed: 0,
            acceleration: true,
            smoothing: 0,
            swap_buttons: false,
            natural_scroll: false,
            scroll_speed: 100,
        }
    }
}

impl Mouse {
    pub fn valid(self) -> bool {
        (-100..=100).contains(&self.speed)
            && (0..=100).contains(&self.smoothing)
            && (25..=300).contains(&self.scroll_speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_profiles_keep_unmodified_motion_and_standard_buttons() {
        let mouse: Mouse = serde_json::from_str("{}").unwrap();
        assert_eq!(mouse, Mouse::default());
        assert!(mouse.valid() && mouse.acceleration);
        assert_eq!(
            (mouse.speed, mouse.smoothing, mouse.scroll_speed),
            (0, 0, 100)
        );
        assert!(!mouse.swap_buttons && !mouse.natural_scroll);
        assert!(serde_json::from_str::<Mouse>(r#"{"input_path":"abc"}"#).is_err());
    }

    #[test]
    fn reject_invalid_input_before_touching_devices() {
        let mut m = Mouse::default();
        for (speed, smoothing, scroll, valid) in [
            (-100, 0, 25, true),
            (100, 100, 300, true),
            (101, 0, 100, false),
            (-101, 0, 100, false),
            (0, -1, 100, false),
            (0, 101, 100, false),
            (0, 0, 24, false),
            (0, 0, 301, false),
        ] {
            (m.speed, m.smoothing, m.scroll_speed) = (speed, smoothing, scroll);
            assert_eq!(m.valid(), valid);
        }
    }
}
