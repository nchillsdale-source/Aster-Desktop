//! Separate a widget's portable recipe from its placement on the desktop.
//! A template can share the recipe as plain JSON. Each placed card adds
//! its own `Spot` so two copies can occupy different parts of the canvas.
//!
//! Store free positions as fractions of the distance the card can travel
//! after subtracting its size. Convert to pixels only for the current layout.

use crate::landscape::Wallpaper;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Clock,
    Monitor,
    Note,
    #[default]
    Custom,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Monitor => "System monitor",
            Self::Note => "Quick note",
            Self::Custom => "My widget",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Clock => "preferences-system-time-symbolic",
            Self::Monitor => "computer-symbolic",
            Self::Note => "document-edit-symbolic",
            Self::Custom => "view-grid-symbolic",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Tint {
    #[default]
    Peach,
    Mint,
    Sky,
    Lilac,
}

impl Tint {
    pub fn class(self) -> &'static str {
        match self {
            Self::Peach => "peach",
            Self::Mint => "mint",
            Self::Sky => "sky",
            Self::Lilac => "lilac",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Recipe {
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub tint: Tint,
    pub size: Size,
    pub twenty_four_hour: bool,
}

impl Recipe {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            title: kind.name().to_owned(),
            text: if kind == Kind::Custom {
                "Today is {day}\n{date}".into()
            } else {
                String::new()
            },
            tint: if kind == Kind::Note {
                Tint::Peach
            } else {
                Tint::Sky
            },
            size: Size::Medium,
            twenty_four_hour: false,
        }
    }

    pub fn width(&self) -> i32 {
        match self.size {
            Size::Small => 246,
            Size::Medium => 288,
            Size::Large => 354,
        }
    }

    pub fn height(&self) -> i32 {
        let normal = match self.kind {
            Kind::Clock => 130,
            Kind::Note | Kind::Custom => 155,
            Kind::Monitor => 165,
        };
        normal
            + match self.size {
                Size::Small => -20,
                Size::Medium => 0,
                Size::Large => 44,
            }
    }
}

impl Default for Recipe {
    fn default() -> Self {
        Self::new(Kind::Custom)
    }
}

/// Store position relative to the available travel, excluding the widget's own
/// size. A widget parked at the right edge stays there after a window resize.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Spot {
    Clock,
    Monitor,
    Note,
    Free { x: f64, y: f64 },
}

impl Spot {
    pub fn pixels(self, space: (i32, i32), size: (i32, i32)) -> (i32, i32) {
        let travel = ((space.0 - size.0).max(0), (space.1 - size.1).max(0));
        let gap = (space.0 / 33).clamp(20, 54);
        let (x, y) = match self {
            Self::Clock => (gap + 8, gap + 3),
            Self::Monitor => (travel.0 - gap, gap),
            Self::Note => (travel.0 - gap, gap + 181),
            Self::Free { x, y } => (
                (x * travel.0 as f64).round() as i32,
                (y * travel.1 as f64).round() as i32,
            ),
        };
        (x.clamp(0, travel.0), y.clamp(0, travel.1))
    }

    pub fn at(pixels: (i32, i32), space: (i32, i32), size: (i32, i32)) -> Self {
        let fraction = |pixel: i32, entire: i32, item: i32| {
            (pixel as f64 / (entire - item).max(1) as f64).clamp(0., 1.)
        };
        Self::Free {
            x: fraction(pixels.0, space.0, size.0),
            y: fraction(pixels.1, space.1, size.1),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Card {
    #[serde(flatten)]
    pub recipe: Recipe,
    pub spot: Spot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Desktop {
    pub wallpaper: Wallpaper,
    pub widgets: Vec<Card>,
    pub locked: bool,
}

impl Default for Desktop {
    fn default() -> Self {
        let mut widgets = Vec::new();
        for (kind, spot) in [
            (Kind::Clock, Spot::Clock),
            (Kind::Monitor, Spot::Monitor),
            (Kind::Note, Spot::Note),
        ] {
            widgets.push(Card {
                recipe: Recipe::new(kind),
                spot,
            });
        }
        Self {
            wallpaper: Wallpaper::Dusk,
            widgets,
            locked: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_and_resizing_are_bounded() {
        let spot = Spot::at((2050, -50), (1200, 650), (288, 165));
        assert_eq!(spot.pixels((800, 550), (288, 165)), (512, 0));
        assert_eq!(spot.pixels((50, 50), (288, 165)), (0, 0));
        let free = Spot::at((393, 228), (1200, 650), (288, 165));
        assert_eq!(free.pixels((1200, 650), (288, 165)), (393, 228));
    }
    #[test]
    fn defaults_can_be_removed_and_positions_roundtrip() {
        let mut desktop = Desktop::default();
        let recipe = Recipe::default();
        let spot = desktop.place(&recipe, (1280, 690));
        let (x, y) = spot.pixels((1280, 690), (288, 155));
        assert!(x > 330 || y > 175);
        desktop.widgets.push(Card { spot, recipe });
        let saved = serde_json::to_vec(&desktop).unwrap();
        let mut next: Desktop = serde_json::from_slice(&saved).unwrap();
        // JSON decoders can differ by a final floating-point digit. The
        // contract is a stable on-screen pixel position after a restart.
        assert_eq!(next.widgets[3].spot.pixels((1280, 690), (288, 155)), (x, y));
        next.widgets.clear();
        let empty: Desktop = serde_json::from_slice(&serde_json::to_vec(&next).unwrap()).unwrap();
        assert!(empty.widgets.is_empty());
    }
}
