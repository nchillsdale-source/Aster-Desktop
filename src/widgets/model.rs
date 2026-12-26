//! Separate a widget's portable recipe from its placement on the desktop.
//! A template can share the recipe as plain JSON. Each placed card adds
//! its own `Spot` so two copies can occupy different parts of the canvas.
//!
//! Store free positions as fractions of the distance the card can travel
//! after subtracting its size. Convert to pixels only for the current layout.

use crate::landscape::Wallpaper;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Clock,
    Monitor,
    GitOverview,
    AgentQueue,
    FileChanges,
    Note,
    #[default]
    Custom,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Monitor => "System Monitor",
            Self::GitOverview => "Git Overview",
            Self::AgentQueue => "Agent Queue",
            Self::FileChanges => "File Changes",
            Self::Note => "Quick Note",
            Self::Custom => "My Widget",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Clock => "preferences-system-time-symbolic",
            Self::Monitor => "computer-symbolic",
            Self::GitOverview => "folder-symbolic",
            Self::AgentQueue => "system-run-symbolic",
            Self::FileChanges => "document-open-recent-symbolic",
            Self::Note => "document-edit-symbolic",
            Self::Custom => super::ICON,
        }
    }

    pub fn unique(self) -> bool {
        matches!(
            self,
            Self::AgentQueue | Self::FileChanges | Self::GitOverview
        )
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
    /// Older cards and assistant-reviewed additions keep manual refresh.
    /// A saved preference never overrides the current project's grant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live_git: bool,
}

impl Recipe {
    /// Earlier profiles saved built-in names as strings. Recognize only
    /// the previous default for this exact kind. A user's own capitalization
    /// or a different card named after another widget stays as entered.
    pub fn display_title(&self) -> &str {
        match (self.kind, self.title.as_str()) {
            (Kind::Monitor, "System monitor")
            | (Kind::GitOverview, "Git overview")
            | (Kind::AgentQueue, "Agent queue")
            | (Kind::FileChanges, "File changes")
            | (Kind::Note, "Quick note")
            | (Kind::Custom, "My widget") => self.kind.name(),
            (_, name) => name,
        }
    }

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
            live_git: false,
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
            Kind::Note | Kind::Custom | Kind::AgentQueue => 155,
            Kind::GitOverview => 160,
            Kind::FileChanges => 188,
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
    // A minimized editor can outlive a removal, even of an identical card.
    // Give each installed recipe a session-local identity. Moving a card,
    // typing a note or toggling Live leaves its editor valid.
    #[serde(skip)]
    pub version: Rc<()>,
}

impl Card {
    pub fn new(recipe: Recipe, spot: Spot) -> Self {
        Self {
            recipe,
            spot,
            version: Rc::default(),
        }
    }

    /// Only the custom editor owns a text field. Other bodies and the Git
    /// switch remain editable on the desktop while the form is minimized.
    pub fn edit(&mut self, mut draft: Recipe) {
        if self.recipe.kind != Kind::Custom {
            draft.text = std::mem::take(&mut self.recipe.text);
        }
        draft.live_git = self.recipe.live_git;
        self.recipe = draft;
        self.version = Rc::default();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Desktop {
    pub wallpaper: Wallpaper,
    pub widgets: Vec<Card>,
    pub locked: bool,
}

impl Desktop {
    pub fn locate(&self, version: &Rc<()>) -> Option<usize> {
        self.widgets
            .iter()
            .position(|card| Rc::ptr_eq(&card.version, version))
    }
}

impl Default for Desktop {
    fn default() -> Self {
        let mut widgets = Vec::new();
        for (kind, spot) in [
            (Kind::Clock, Spot::Clock),
            (Kind::Monitor, Spot::Monitor),
            (Kind::Note, Spot::Note),
        ] {
            widgets.push(Card::new(Recipe::new(kind), spot));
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
    fn old_widget_headings_follow_the_preset_without_rewriting_custom_titles() {
        let mut card = Recipe::new(Kind::Note);
        card.title = "Quick note".into();
        assert_eq!(card.display_title(), "Quick Note");
        assert_eq!(card.title, "Quick note");
        for name in ["System monitor", "Quick NOTE", "My iOS to-do list"] {
            card.title = name.into();
            assert_eq!(card.display_title(), name);
        }
        card.kind = Kind::Monitor;
        card.title = "System monitor".into();
        assert_eq!(card.display_title(), "System Monitor");
    }

    #[test]
    fn installed_cards_keep_identity_across_index_shifts_and_protect_live_fields() {
        let mut desktop = Desktop::default();
        let note = desktop.widgets[2].version.clone();
        let mut draft = desktop.widgets[2].recipe.clone();
        draft.tint = Tint::Lilac;
        desktop.widgets[2].recipe.text = "Newer text".into();
        desktop.widgets.remove(0);
        desktop
            .widgets
            .push(Card::new(Recipe::new(Kind::Note), Spot::Note));
        assert_eq!(desktop.locate(&note), Some(1));
        desktop.widgets[1].edit(draft);
        assert_eq!(desktop.widgets[1].recipe.text, "Newer text");
        assert_eq!(desktop.widgets[1].recipe.tint, Tint::Lilac);
        assert!(desktop.widgets[2].recipe.text.is_empty());
        assert_eq!(desktop.locate(&note), None, "a competing edit is stale");
        let git = &mut desktop.widgets[0];
        *git = Card::new(Recipe::new(Kind::GitOverview), Spot::Monitor);
        git.recipe.live_git = true;
        let draft = git.recipe.clone();
        git.recipe.live_git = false;
        git.edit(draft);
        assert!(!git.recipe.live_git, "the editor cannot turn Live back on");
        let json = serde_json::to_string(&desktop).unwrap();
        assert!(!json.contains("version"));
        let restored: Desktop = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.locate(&desktop.widgets[1].version), None);
        assert_eq!(restored.locate(&restored.widgets[2].version), Some(2));
    }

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
        desktop.widgets.push(Card::new(recipe, spot));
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
