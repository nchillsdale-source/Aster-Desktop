//! Preferences and visibility rules are plain data. They can be exercised
//! without a compositor, and don't depend on GTK's animation progress.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    #[default]
    Always,
    Auto,
    Dodge,
    DodgeActive,
    Maximized,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Remember a separate appearance for each preset. Switching to the Dock
/// and back should restore the taskbar exactly as its owner left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub align: Align,
    pub size: i32,
    pub spacing: i32,
    pub opacity: i32,
    pub labels: bool,
    pub zoom: bool,
    pub gap: i32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            align: Align::Left,
            size: 19,
            spacing: 3,
            opacity: 100,
            labels: true,
            zoom: false,
            gap: 0,
        }
    }
}

impl Look {
    fn dock() -> Self {
        Self {
            align: Align::Center,
            size: 31,
            spacing: 4,
            opacity: 92,
            labels: false,
            zoom: true,
            gap: 12,
        }
    }

    fn normalize(&mut self) {
        self.size = self.size.clamp(16, 40);
        self.spacing = self.spacing.clamp(0, 12);
        self.opacity = self.opacity.clamp(35, 100);
        self.gap = self.gap.clamp(0, 30);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dock: bool,
    pub bar_style: Look,
    pub dock_style: Look,
    pub top: bool,
    pub visibility: Visibility,
    pub hide_ms: i32,
    pub reveal_ms: i32,
    pub hit_area: i32,
    pub animate: bool,
    pub group: bool,
    // Local preview preference. Version 1 layout backups never contain
    // launch history and must not change this machine's tracking choice.
    pub preview_apps: bool,
    pub search: bool,
    pub projects: bool,
    pub agents: bool,
    pub terminal: bool,
    pub assistant: bool,
    pub widgets: bool,
    pub files: bool,
    pub keyboard: bool,
    pub clipboard: bool,
    pub trash: bool,
    pub status: bool,
    pub clock: bool,
    pub date: bool,
    pub hours24: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dock: false,
            bar_style: Look::default(),
            dock_style: Look::dock(),
            top: false,
            visibility: Visibility::Always,
            hide_ms: 450,
            reveal_ms: 70,
            hit_area: 4,
            animate: true,
            group: true,
            preview_apps: true,
            search: true,
            projects: true,
            agents: true,
            terminal: true,
            assistant: true,
            widgets: true,
            files: true,
            keyboard: true,
            clipboard: true,
            trash: true,
            status: true,
            clock: true,
            date: true,
            hours24: false,
        }
    }
}

impl Settings {
    pub fn look(&mut self) -> &mut Look {
        if self.dock {
            &mut self.dock_style
        } else {
            &mut self.bar_style
        }
    }

    pub fn style(self) -> Look {
        if self.dock {
            self.dock_style
        } else {
            self.bar_style
        }
    }

    pub fn normalized(mut self) -> Self {
        self.bar_style.normalize();
        self.dock_style.normalize();
        self.hide_ms = self.hide_ms.clamp(0, 2000);
        self.reveal_ms = self.reveal_ms.clamp(0, 600);
        self.hit_area = self.hit_area.clamp(2, 14);
        self
    }
}

pub type Rect = (i32, i32, i32, i32);

/// Geometry always refers to the fully open panel. Using the animated height
/// here would make a covering window appear to leave as the bar slid away,
/// triggering an endless hide/show cycle. Merely touching an edge is fine.
pub fn intersects((x, y, w, h): Rect, (a, b, c, d): Rect) -> bool {
    w > 0
        && h > 0
        && c > 0
        && d > 0
        && x < a.saturating_add(c)
        && a < x.saturating_add(w)
        && y < b.saturating_add(d)
        && b < y.saturating_add(h)
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Cover {
    pub rect: Option<Rect>,
    pub active: bool,
    pub maximized: bool,
    pub minimized: bool,
}

impl Visibility {
    pub fn hides_for(self, panel: Rect, app: Cover) -> bool {
        if app.minimized {
            return false;
        }
        match self {
            Self::Always | Self::Auto => false,
            Self::Maximized => app.maximized,
            Self::Dodge | Self::DodgeActive => {
                (self == Self::Dodge || app.active)
                    && app
                        .rect
                        .map_or(app.maximized, |rect| intersects(panel, rect))
            }
        }
    }

    pub fn show(self, covered: bool, hovering: bool, menu: bool) -> bool {
        menu || hovering || self == Self::Always || (self != Self::Auto && !covered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dodge_uses_panel_bounds_and_ignores_minimized_windows() {
        let dock = (400, 905, 800, 75);
        let mut app = Cover {
            rect: Some((0, 0, 400, 1000)),
            ..Cover::default()
        };
        assert!(!Visibility::Dodge.hides_for(dock, app));
        app.rect = Some((-60, 0, 461, 910));
        assert!(Visibility::Dodge.hides_for(dock, app));
        assert!(!Visibility::DodgeActive.hides_for(dock, app));
        app.active = true;
        assert!(Visibility::DodgeActive.hides_for(dock, app));
        app.minimized = true;
        assert!(!Visibility::Dodge.hides_for(dock, app));
        app = Cover {
            maximized: true,
            ..Cover::default()
        };
        assert!(Visibility::Dodge.hides_for(dock, app));
        assert!(Visibility::Maximized.hides_for(dock, app));
    }

    #[test]
    fn hover_and_open_menus_override_hiding() {
        for mode in [
            Visibility::Auto,
            Visibility::Dodge,
            Visibility::DodgeActive,
            Visibility::Maximized,
        ] {
            assert!(mode.show(true, true, false));
            assert!(mode.show(true, false, true));
            assert!(!mode.show(true, false, false));
        }
        assert!(Visibility::Always.show(true, false, false));
        assert!(!Visibility::Auto.show(false, false, false));
        assert!(Visibility::Dodge.show(false, false, false));
    }

    #[test]
    fn profiles_are_independent_and_hand_edited_limits_are_safe() {
        let mut saved: Settings =
            serde_json::from_str(r#"{"hit_area":0,"hide_ms":9999,"bar_style":{"size":90}}"#)
                .unwrap();
        saved = saved.normalized();
        assert!(
            saved.preview_apps,
            "old profiles show apps opened from Aster"
        );
        assert_eq!(
            (saved.hit_area, saved.hide_ms, saved.style().size),
            (2, 2000, 40)
        );
        saved.dock = true;
        assert!(!saved.style().labels && saved.style().zoom);
        saved.look().size = 28;
        saved.dock = false;
        assert_eq!(saved.style().size, 40);
        let json = serde_json::to_vec(&saved).unwrap();
        assert_eq!(serde_json::from_slice::<Settings>(&json).unwrap(), saved);
    }
}
