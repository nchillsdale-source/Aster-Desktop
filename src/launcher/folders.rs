//! Start folders are a view of the visible GIO catalog. Never create files,
//! move launchers, or infer an app's purpose from an executable or a name.

use super::{catalog::App, Preferences};
use crate::locale::tr;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum GroupBy {
    Category,
    Initial,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum View {
    All,
    Favorites,
    Folders(GroupBy),
}

impl View {
    pub const VIEWS: [Self; 4] = [
        Self::All,
        Self::Favorites,
        Self::Folders(GroupBy::Category),
        Self::Folders(GroupBy::Initial),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Apps",
            Self::Favorites => "Favorites",
            Self::Folders(GroupBy::Category) => "Categories",
            Self::Folders(GroupBy::Initial) => "A–Z",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::All => tr("Show all apps in alphabetical order."),
            Self::Favorites => tr("Show the apps you starred in this workspace."),
            Self::Folders(GroupBy::Category) => {
                tr("Group apps by type. Apps without a recognized type appear in Other.")
            }
            Self::Folders(GroupBy::Initial) => {
                tr("Group apps by first letter. Numbers and symbols appear under #.")
            }
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::All => tr("All Apps (Ctrl+1)"),
            Self::Favorites => tr("Favorites (Ctrl+2)"),
            Self::Folders(GroupBy::Category) => tr("Browse folders by app type (Ctrl+3)"),
            Self::Folders(GroupBy::Initial) => tr("Browse by first letter (Ctrl+4)"),
        }
    }
}

impl Preferences {
    // Retain existing Favorites defaults without migrating or rewriting user files.
    pub(super) fn opening_view(&self) -> View {
        if self.open_favorites {
            View::Favorites
        } else {
            self.group_by.map_or(View::All, View::Folders)
        }
    }

    pub(super) fn set_opening_view(&mut self, view: View) {
        self.open_favorites = view == View::Favorites;
        self.group_by = match view {
            View::Folders(by) => Some(by),
            _ => None,
        };
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Category {
    Development,
    Games,
    Graphics,
    Health,
    Internet,
    Learning,
    Media,
    Office,
    Settings,
    System,
    Utilities,
    Other,
}

impl Category {
    /// Prefer the first recognized freedesktop main category in the entry.
    /// An app can declare several, but each appears once in the index.
    pub fn from_tags(tags: &str) -> Self {
        for tag in tags.split(';') {
            return match tag.trim() {
                "Development" => Self::Development,
                "Game" => Self::Games,
                "Graphics" => Self::Graphics,
                "HealthFitness" => Self::Health,
                "Network" => Self::Internet,
                "Education" | "Science" => Self::Learning,
                "AudioVideo" | "Audio" | "Video" => Self::Media,
                "Office" => Self::Office,
                "Settings" => Self::Settings,
                "System" => Self::System,
                "Utility" => Self::Utilities,
                _ => continue,
            };
        }
        Self::Other
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Development => "aster-terminal",
            Self::Games => "aster-gaming",
            Self::Graphics => "aster-theme",
            Self::Health => "aster-accessibility",
            Self::Internet => "aster-language",
            Self::Learning => "aster-user-guide",
            Self::Media => "aster-headphones",
            Self::Office => "aster-clipboard",
            Self::Settings => "aster-settings",
            Self::System => "aster-computer",
            Self::Utilities => "aster-tools",
            Self::Other => "aster-projects",
        }
    }

    fn label(self) -> &'static str {
        tr(match self {
            Self::Development => "Development",
            Self::Games => "Games",
            Self::Graphics => "Graphics",
            Self::Health => "Health",
            Self::Internet => "Internet",
            Self::Learning => "Learning",
            Self::Media => "Media",
            Self::Office => "Office",
            Self::Settings => "Settings",
            Self::System => "System",
            Self::Utilities => "Utilities",
            Self::Other => "Other",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Folder {
    Category(Category),
    Initial(char),
}

impl Folder {
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Category(category) => Cow::Borrowed(category.label()),
            Self::Initial(initial) => Cow::Owned(initial.to_string()),
        }
    }

    pub fn contains(self, app: &App) -> bool {
        match self {
            Self::Category(category) => app.category == category,
            Self::Initial(initial) => app.initial == initial,
        }
    }
}

/// Use the same normalized display name as search. Preserve non-Latin
/// letters and put digits, symbols and empty names in one catch-all.
pub(super) fn initial(folded: &str) -> char {
    folded
        .trim_start()
        .chars()
        .next()
        .filter(|c| c.is_alphabetic())
        .and_then(|c| c.to_uppercase().next())
        .unwrap_or('#')
}

impl GroupBy {
    pub fn index(self, apps: &[App]) -> Vec<(Folder, usize)> {
        counted(apps.iter().map(|app| match self {
            Self::Category => Folder::Category(app.category),
            Self::Initial => Folder::Initial(app.initial),
        }))
    }
}

fn counted(keys: impl Iterator<Item = Folder>) -> Vec<(Folder, usize)> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key).or_default() += 1;
    }
    let mut folders: Vec<_> = counts.into_iter().collect();
    folders.sort_by_cached_key(|(key, _)| {
        (
            matches!(
                key,
                Folder::Category(Category::Other) | Folder::Initial('#')
            ),
            glib::CollationKey::from(key.label().as_ref()),
        )
    });
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_folders_use_complete_tags_and_count_each_visible_app_once() {
        let keys = [
            "X-Test;Game;Utility;",
            "Game;Game",
            "Utility;Game;",
            "Games;NotAGame;",
            "game",
            "X-Game",
            "",
        ]
        .into_iter()
        .map(|tags| Folder::Category(Category::from_tags(tags)));
        let counts = counted(keys);
        assert_eq!(counts.len(), 3);
        assert!(counts.contains(&(Folder::Category(Category::Games), 2)));
        assert!(counts.contains(&(Folder::Category(Category::Utilities), 1)));
        assert_eq!(counts.last(), Some(&(Folder::Category(Category::Other), 4)));
        assert!(counted(std::iter::empty()).is_empty());
    }

    #[test]
    fn initials_keep_unicode_letters_and_group_symbols_last() {
        let names = ["éclair", "  E\u{301}cole", "東京", "ßeta", "45", "", "☕"];
        let keys = names
            .iter()
            .map(|name| Folder::Initial(initial(&crate::launcher::fold(name))));
        let counts = counted(keys);
        assert_eq!(counts.len(), 4);
        assert!(counts.contains(&(Folder::Initial('É'), 2)));
        assert!(counts.contains(&(Folder::Initial('東'), 1)));
        assert!(counts.contains(&(Folder::Initial('S'), 1)));
        assert_eq!(counts.last(), Some(&(Folder::Initial('#'), 3)));
    }

    #[test]
    fn preferences_round_trip_and_keep_legacy_favorites_and_pins() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"open_favorites":true,"favorites":["app"],"pins":["app"]}"#)
                .unwrap();
        assert_eq!(prefs.opening_view(), View::Favorites);
        for view in View::VIEWS {
            prefs.set_opening_view(view);
            let saved = serde_json::to_value(&prefs).unwrap();
            assert_eq!(
                saved.get("group_by").is_some(),
                matches!(view, View::Folders(_))
            );
            prefs = serde_json::from_value(saved).unwrap();
            assert_eq!(prefs.opening_view(), view);
        }
        prefs.reset();
        assert_eq!(prefs.opening_view(), View::All);
        assert!(prefs.favorites.contains("app"));
        assert_eq!(prefs.pins, ["app"]);
    }
}
