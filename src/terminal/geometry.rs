//! Fit the drawer to the available host area before positioning it.
//! Width and height are percentages of that area. Each position is a
//! percentage of the space left on its axis, so 100% keeps the drawer
//! flush with the right or bottom edge after a resize.
//!
//! The host dimensions take precedence over the usual minimum size to
//! keep the drawer controls reachable in a small window.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Geometry {
    pub(super) width: u8,
    pub(super) height: u8,
    pub(super) horizontal: u8,
    pub(super) vertical: u8,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            width: 78,
            height: 50,
            horizontal: 50,
            vertical: 0,
        }
    }
}

impl Geometry {
    pub(super) fn normalized(mut self) -> Self {
        self.width = self.width.clamp(25, 100);
        self.height = self.height.clamp(20, 100);
        self.horizontal = self.horizontal.min(100);
        self.vertical = self.vertical.min(100);
        self
    }

    pub(super) fn rectangle(self, width: i32, height: i32) -> gdk::Rectangle {
        // A very small host wins over the minimum. Otherwise the close and
        // layout buttons could end up outside the prototype after a resize.
        let w = (width * i32::from(self.width) / 100).max(360).min(width);
        let h = (height * i32::from(self.height) / 100).max(160).min(height);
        let x = (width - w) * i32::from(self.horizontal) / 100;
        let y = (height - h) * i32::from(self.vertical) / 100;
        gdk::Rectangle::new(x, y, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_by_default_and_pinned_to_edges_when_requested() {
        let default = Geometry::default();
        assert_eq!(
            default.rectangle(1000, 800),
            gdk::Rectangle::new(110, 0, 780, 400)
        );
        let bottom = Geometry {
            horizontal: 100,
            vertical: 100,
            ..default
        };
        assert_eq!(
            bottom.rectangle(1000, 800),
            gdk::Rectangle::new(220, 400, 780, 400)
        );
        assert_eq!(
            bottom.rectangle(320, 120),
            gdk::Rectangle::new(0, 0, 320, 120)
        );
    }

    #[test]
    fn partial_settings_and_edited_percentages_are_safe() {
        let partial: Geometry = serde_json::from_str(r#"{"width":0,"vertical":255}"#).unwrap();
        let fixed = partial.normalized();
        assert_eq!(
            fixed,
            Geometry {
                width: 25,
                vertical: 100,
                ..Geometry::default()
            }
        );
        let json = serde_json::to_string(&fixed).unwrap();
        assert_eq!(serde_json::from_str::<Geometry>(&json).unwrap(), fixed);
    }
}
