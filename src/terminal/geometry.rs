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
    /// The top endpoint already means "pinned" in saved profiles and
    /// backups. Keep one source of truth for both the title and the slider.
    pub(super) fn attached(self) -> bool {
        self.vertical == 0
    }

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

    /// Clamp to the work area in logical pixels. A small snap zone catches
    /// an imprecise drop near the edge, including above a pinned top panel.
    /// Never discard an anchor when an axis has no room for movement.
    pub(super) fn dragged(
        self,
        width: i32,
        height: i32,
        (x, y): (i32, i32),
    ) -> (gdk::Rectangle, Self) {
        let rect = self.rectangle(width, height);
        let dx = width - rect.width();
        let dy = height - rect.height();
        let x = x.clamp(0, dx);
        let y = if y <= 12.min(dy / 3) { 0 } else { y.min(dy) };
        let mut next = self;
        if dx > 0 {
            next.horizontal = ((x * 100 + dx / 2) / dx) as u8;
        }
        if dy > 0 {
            next.vertical = ((y * 100 + dy / 2) / dy).max(i32::from(y > 0)) as u8;
        }
        (gdk::Rectangle::new(x, y, rect.width(), rect.height()), next)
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
    fn drag_preserves_size_snaps_to_top_and_keeps_full_size_anchors() {
        let original = Geometry::default();
        let (rect, detached) = original.dragged(1000, 800, (-40, 204));
        assert!(!detached.attached());
        assert_eq!(rect, gdk::Rectangle::new(0, 204, 780, 400));
        assert_eq!(detached.rectangle(1000, 800), rect);
        let (rect, attached) = detached.dragged(1000, 800, (400, 9));
        assert!(attached.attached());
        assert_eq!(rect, gdk::Rectangle::new(220, 0, 780, 400));
        let (_, unchanged) = detached.dragged(290, 120, (1000, -90));
        assert_eq!(unchanged, detached);
        let (_, bottom) = attached.dragged(1000, 800, (110, 500));
        assert_eq!(bottom.vertical, 100);
        assert_eq!(bottom.horizontal, 50);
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
