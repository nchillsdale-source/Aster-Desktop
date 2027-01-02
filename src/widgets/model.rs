//! Separate a widget's portable recipe from its placement on the desktop.
//! A template can share the recipe as plain JSON. Each placed card adds
//! its own `Spot` so two copies can occupy different parts of the canvas.
//!
//! Store free positions as fractions of the distance the card can travel
//! after subtracting its size. Convert to pixels only for the current layout.

use super::grid::Grid;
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
    Checklist,
    FocusTimer,
    Converter,
    Calculator,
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
            Self::Checklist => "Checklist",
            Self::FocusTimer => "Focus Timer",
            Self::Converter => "Unit Converter",
            Self::Calculator => "Calculator",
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
            Self::Checklist => "aster-checklist",
            Self::FocusTimer => "aster-focus-timer",
            Self::Converter => "aster-unit-converter",
            Self::Calculator => "aster-calculator",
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
    #[serde(default, skip_serializing_if = "is_default")]
    pub durations: super::focus::Durations,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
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
            | (Kind::Custom, "My widget") => crate::locale::tr(self.kind.name()),
            (_, name) if name == self.kind.name() || name.chars().any(crate::text::invisible) => {
                crate::locale::tr(self.kind.name())
            }
            (_, name) => name,
        }
    }

    /// GTK strings cannot contain NUL. Display otherwise intact notes
    /// from hand-edited profiles without modifying their stored contents.
    pub fn display_text(&self) -> std::borrow::Cow<'_, str> {
        if self.text.contains('\0') {
            self.text.replace('\0', "�").into()
        } else {
            self.text.as_str().into()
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
            tint: match kind {
                Kind::Note | Kind::FocusTimer => Tint::Peach,
                Kind::Checklist => Tint::Mint,
                Kind::Converter => Tint::Lilac,
                _ => Tint::Sky,
            },
            size: Size::Medium,
            twenty_four_hour: false,
            live_git: false,
            durations: super::focus::Durations::default(),
        }
    }

    pub fn width(&self) -> i32 {
        if self.kind == Kind::Calculator {
            return match self.size {
                Size::Small => 296,
                Size::Medium => 354,
                Size::Large => 428,
            };
        }
        match self.size {
            Size::Small => 246,
            Size::Medium => 288,
            Size::Large => 354,
        }
    }

    pub fn height(&self) -> i32 {
        let normal = match self.kind {
            Kind::Clock => 130,
            Kind::Checklist => 320,
            Kind::FocusTimer => 218,
            Kind::Converter => 296,
            Kind::Calculator => {
                return match self.size {
                    Size::Small => 420,
                    Size::Medium => 466,
                    Size::Large => 510,
                }
            }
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
    Free {
        x: f64,
        y: f64,
        // Keep the spacing used to place this card. GTK can measure an
        // added card taller than its preset once the font is available.
        // Later changes to the workspace grid must never move this card.
        #[serde(default, skip_serializing_if = "is_default")]
        grid: Grid,
    },
}

impl Spot {
    pub fn pixels(self, space: (i32, i32), size: (i32, i32)) -> (i32, i32) {
        let travel = ((space.0 - size.0).max(0), (space.1 - size.1).max(0));
        let gap = (space.0 / 33).clamp(20, 54);
        let (x, y) = match self {
            Self::Clock => (gap + 8, gap + 3),
            Self::Monitor => (travel.0 - gap, gap),
            Self::Note => (travel.0 - gap, gap + 181),
            Self::Free { x, y, grid } => {
                let point = (
                    (x * travel.0 as f64).round() as i32,
                    (y * travel.1 as f64).round() as i32,
                );
                return grid.target(point, size, space);
            }
        };
        (x.clamp(0, travel.0), y.clamp(0, travel.1))
    }

    pub fn at(pixels: (i32, i32), space: (i32, i32), size: (i32, i32), grid: Grid) -> Self {
        let fraction = |pixel: i32, entire: i32, item: i32| {
            (pixel as f64 / (entire - item).max(1) as f64).clamp(0., 1.)
        };
        Self::Free {
            x: fraction(pixels.0, space.0, size.0),
            y: fraction(pixels.1, space.1, size.1),
            // An exact off-grid fit must stay there after a reload.
            grid: if grid.enabled && grid.target(pixels, size, space) == pixels {
                grid
            } else {
                Grid::default()
            },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Card {
    #[serde(flatten)]
    pub recipe: Recipe,
    pub spot: Spot,
    // Personal data belongs only to this installed card, never to a
    // portable recipe or a potentially stale draft of the appearance.
    #[serde(default, skip_serializing_if = "is_default")]
    pub checklist: super::checklist::List,
    #[serde(default, skip_serializing_if = "is_default")]
    pub timer: super::focus::Session,
    #[serde(default, skip_serializing_if = "is_default")]
    pub conversion: super::converter::Pair,
    #[serde(default, skip_serializing_if = "is_default")]
    pub calculator: super::calculator::State,
    // A minimized editor can outlive a removal, even of an identical card.
    // Give each installed recipe a session-local identity. Moving a card,
    // typing a note or toggling Live leaves its editor valid.
    #[serde(skip)]
    pub version: Rc<()>,
    // The current theme and font may need more room than a preset. Keep
    // those temporary measurements out of saved positions and exports.
    #[serde(skip)]
    pub measured: std::cell::Cell<(i32, i32)>,
}

impl Card {
    pub fn new(recipe: Recipe, spot: Spot) -> Self {
        Self {
            recipe,
            spot,
            checklist: Default::default(),
            timer: Default::default(),
            conversion: Default::default(),
            calculator: Default::default(),
            version: Rc::default(),
            measured: Default::default(),
        }
    }

    pub fn size(&self) -> (i32, i32) {
        let (w, h) = self.measured.get();
        // A keypad can shrink below its preset when the panel takes
        // space. Dragging and collision checks need its actual height.
        let height = if self.recipe.kind == Kind::Calculator && h > 1 {
            h
        } else {
            self.recipe.height().max(h)
        };
        (self.recipe.width().max(w), height)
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
        self.measured.set((0, 0));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Desktop {
    pub wallpaper: Wallpaper,
    pub widgets: Vec<Card>,
    pub locked: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub grid: Grid,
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
            grid: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_native_widget_text_has_a_safe_display_without_rewriting_the_note() {
        let mut recipe = Recipe::new(Kind::Note);
        recipe.title = "Unsafe\0title".into();
        recipe.text = "摘要\nمرحبا\t👩\u{200d}💻\0abc".into();
        let saved = serde_json::to_vec(&recipe).unwrap();
        assert_eq!(recipe.display_title(), "Quick Note");
        assert_eq!(recipe.display_text(), "摘要\nمرحبا\t👩\u{200d}💻�abc");
        assert_eq!(serde_json::to_vec(&recipe).unwrap(), saved);
    }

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
    fn utility_data_round_trips_on_the_installed_card_only() {
        let previous = serde_json::json!({
            "widgets": [{"kind":"note","title":"My note","text":"old text","spot":"note"}]
        });
        let desktop: Desktop = serde_json::from_value(previous).unwrap();
        assert_eq!(desktop.widgets.len(), 1);
        assert_eq!(desktop.widgets[0].recipe.text, "old text");
        let note = serde_json::to_value(&desktop.widgets[0]).unwrap();
        for key in [
            "checklist",
            "timer",
            "durations",
            "calculator",
            "conversion",
        ] {
            assert!(note.get(key).is_none(), "unrelated data in old note: {key}");
        }
        assert_eq!(Desktop::default().widgets.len(), 3);

        for (kind, key, value) in [
            (
                Kind::Checklist,
                "checklist",
                serde_json::json!({
                    "items":[{"text":"One personal task", "done":true}], "draft":"Another task"
                }),
            ),
            (
                Kind::Converter,
                "conversion",
                serde_json::json!({
                    "group":"temperature", "from":"°C", "to":"°F", "amount":"22"
                }),
            ),
            (
                Kind::FocusTimer,
                "timer",
                serde_json::json!({
                    "rest":false, "mode":{"paused":{"remaining": 41400,"total":120000}}
                }),
            ),
            (
                Kind::Calculator,
                "calculator",
                serde_json::json!({
                    "answer":42.0, "memory":7.0, "radians":true,
                    "history":[{"expression":"6*7","result":42.0,"radians":false}]
                }),
            ),
        ] {
            let original = Card::new(Recipe::new(kind), Spot::Clock);
            let mut profile = serde_json::to_value(&original).unwrap();
            profile[key] = value.clone();
            let mut current: Card = serde_json::from_value(profile).unwrap();
            let mut draft = original.recipe;
            draft.size = Size::Large;
            current.edit(draft);
            let restored = serde_json::to_value(&current).unwrap();
            for (name, item) in value.as_object().unwrap() {
                assert_eq!(&restored[key][name], item);
            }
            // Personal values do not become portable templates.
            let template = serde_json::to_value(&current.recipe).unwrap();
            assert!(template.get(key).is_none());
            assert_eq!(template["size"], "large");
        }
    }

    #[test]
    fn dragging_and_resizing_are_bounded() {
        let spot = Spot::at((2050, -50), (1200, 650), (288, 165), Grid::default());
        assert_eq!(spot.pixels((800, 550), (288, 165)), (512, 0));
        assert_eq!(spot.pixels((50, 50), (288, 165)), (0, 0));
        let free = Spot::at((393, 228), (1200, 650), (288, 165), Grid::default());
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
