//! The portable format is a projection of the profile. The same rules
//! validate export, import, staging and rollback. A new preference does
//! not become transferable until it has an explicit rule here.
use super::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Group {
    Taskbar,
    Menu,
    Terminal,
    Wallpaper,
    Windows,
    Effects,
    Switching,
    Appearance,
    Mouse,
    Accessibility,
    Language,
    Lumen,
    Canvas,
    Transfers,
    LockScreen,
}

pub(super) const GROUPS: [Group; 15] = [
    Group::Taskbar,
    Group::Menu,
    Group::Terminal,
    Group::Wallpaper,
    Group::Windows,
    Group::Effects,
    Group::Switching,
    Group::Appearance,
    Group::Mouse,
    Group::Accessibility,
    Group::Language,
    Group::Lumen,
    Group::Canvas,
    Group::Transfers,
    Group::LockScreen,
];

impl Group {
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Taskbar => (
                "Taskbar & Dock",
                "Layout, visibility, both styles and built-in buttons",
            ),
            Self::Menu => (
                "Home Start Menu",
                "Accent, layout, search position and opening behavior",
            ),
            Self::Terminal => ("Terminal", "Drawer size, position, font size and opacity"),
            Self::Wallpaper => (
                "Home Wallpaper Playback",
                "Fit, motion, sampling limit and pause state",
            ),
            Self::Accessibility => (
                "Accessibility",
                "Text size, high contrast and reduced motion",
            ),
            Self::Language => (
                "Language and Dates",
                "Interface language, date order and start of week",
            ),
            Self::Mouse => (
                "Mouse",
                "Speed, acceleration, smoothing, buttons and scrolling",
            ),
            Self::Switching => ("Switching", "Workspace animations and the Alt+Tab switcher"),
            Self::Appearance => (
                "Theme Studio",
                "Current colors, glass and window decorations",
            ),
            Self::Effects => (
                "Desktop Effects",
                "Window motion, drag opacity and animation styles",
            ),
            Self::LockScreen => (
                "Lock Screen Keyboard",
                "Show the keyboard layout while unlocking",
            ),
            Self::Lumen => ("Lumen File Views", "Layout, icon sizes and spacing"),
            Self::Canvas => ("Aster Canvas", "Zoom, window labels and motion"),
            Self::Transfers => (
                "Transfer Manager",
                "Queue, bandwidth and verification preferences",
            ),
            Self::Windows => (
                "Tool Windows",
                "Size, position, snapping and maximized state",
            ),
        }
    }

    /// These constants are the only paths ever used for profile access.
    /// A backup cannot add a document name, project ID or relative path.
    pub fn files(self) -> &'static [&'static str] {
        match self {
            Self::Taskbar => &["taskbar"],
            Self::Menu => &["launcher"],
            Self::Terminal => &["terminal", "terminal-appearance"],
            Self::Wallpaper => &["wallpaper"],
            Self::Accessibility => &["accessibility"],
            Self::Language => &["language"],
            Self::Effects => &["desktop-effects"],
            Self::Switching => &["switching-effects", "alt-tab"],
            Self::Appearance => &["appearance"],
            Self::Mouse => &["mouse"],
            Self::Lumen => &["lumen-views"],
            Self::Canvas => &["canvas"],
            Self::Transfers => &["lumen-transfers"],
            Self::LockScreen => &["lock-screen"],
            Self::Windows => &[
                "agents-window",
                "settings-window",
                "projects-window",
                "access-window",
                "guide-window",
                "mcp-window",
                "assistant-window",
                "taskbar-window",
                "widgets-window",
                "start-window",
            ],
        }
    }
}

enum Kind {
    Switch,
    Range(i64, i64),
    Word(&'static [&'static str]),
    Sampling,
    Position,
    CurrentDesign,
    FileViews,
}
use Kind::*;

impl Kind {
    fn allows(&self, v: &Value) -> bool {
        match self {
            Switch => v.is_boolean(),
            CurrentDesign => crate::appearance::valid_backup(v),
            Range(low, high) => v.as_i64().is_some_and(|n| (*low..=*high).contains(&n)),
            Word(choices) => v.as_str().is_some_and(|s| choices.contains(&s)),
            Sampling => matches!(v.as_u64(), Some(0 | 12 | 20 | 30 | 60)),
            Position => v
                .as_array()
                .is_some_and(|xy| xy.len() == 2 && xy.iter().all(|n| Range(0, 65535).allows(n))),
            // Keep each nested profile just as strict as the top-level
            // projection. Never allow paths or thumbnail preferences here.
            FileViews => v.as_array().is_some_and(|profiles| {
                profiles.len() == VIEW_MODES.len()
                    && profiles.iter().all(|p| {
                        p.as_object().is_some_and(|o| {
                            o.len() == 2
                                && Range(0, 3).allows(&p["size"])
                                && Word(&["tight", "normal", "roomy"]).allows(&p["spacing"])
                        })
                    })
            }),
        }
    }
}

type Rules = &'static [(&'static str, Kind)];
// Stored in the order used by lumen::views::Options. This is its own
// optional group to keep older Tool Windows backups valid.
pub(super) const VIEW_MODES: &[&str] = &["details", "icons", "compact", "tiles", "gallery"];
const LUMEN: Rules = &[("mode", Word(VIEW_MODES)), ("profiles", FileViews)];
const ALIGN: &[&str] = &["left", "center", "right"];
const BAR: Rules = &[
    ("dock", Switch),
    ("top", Switch),
    (
        "visibility",
        Word(&["always", "auto", "dodge", "dodge_active", "maximized"]),
    ),
    ("hide_ms", Range(0, 2000)),
    ("reveal_ms", Range(0, 600)),
    ("hit_area", Range(2, 14)),
    ("bar_style.align", Word(ALIGN)),
    ("bar_style.size", Range(16, 40)),
    ("bar_style.spacing", Range(0, 12)),
    ("bar_style.opacity", Range(35, 100)),
    ("bar_style.labels", Switch),
    ("bar_style.zoom", Switch),
    ("bar_style.gap", Range(0, 30)),
    ("dock_style.align", Word(ALIGN)),
    ("dock_style.size", Range(16, 40)),
    ("dock_style.spacing", Range(0, 12)),
    ("dock_style.opacity", Range(35, 100)),
    ("dock_style.labels", Switch),
    ("dock_style.zoom", Switch),
    ("dock_style.gap", Range(0, 30)),
    ("animate", Switch),
    ("group", Switch),
    ("search", Switch),
    ("projects", Switch),
    ("agents", Switch),
    ("terminal", Switch),
    ("assistant", Switch),
    ("widgets", Switch),
    ("files", Switch),
    ("keyboard", Switch),
    ("clipboard", Switch),
    ("trash", Switch),
    ("status", Switch),
    ("clock", Switch),
    ("date", Switch),
    ("hours24", Switch),
];
// Only portable typography and built-in choices cross machines. As with
// the terminal, installed family names and per-app identifiers stay local.
const WEIGHTS: &[&str] = &["default", "regular", "bold"];
const BAR_APPEARANCE: Rules = &[
    ("bar_style.height", Range(40, 112)),
    ("bar_style.font_size", Range(11, 22)),
    ("bar_style.font_weight", Word(WEIGHTS)),
    ("dock_style.height", Range(40, 112)),
    ("dock_style.font_size", Range(11, 22)),
    ("dock_style.font_weight", Word(WEIGHTS)),
    ("system", Switch),
    ("tray_settings", Switch),
    ("session", Switch),
    ("indicators", Switch),
];
const HIDE_ANIMATIONS: &[&str] = &["slide", "fade", "slide_fade", "instant"];
const BAR_EFFECTS: Rules = &[
    ("bar_style.hide_animation", Word(HIDE_ANIMATIONS)),
    ("dock_style.hide_animation", Word(HIDE_ANIMATIONS)),
    ("dock_style.wave", Switch),
    ("dock_style.wave_size", Range(140, 220)),
];
const MENU: Rules = &[
    ("grid", Switch),
    ("compact", Switch),
    ("accent", Word(&["apricot", "sky", "mint", "lilac"])),
    ("search_bottom", Switch),
    ("open_favorites", Switch),
    ("keep_open", Switch),
];
const MENU_GROUP: Rules = &[("group_by", Word(&["category", "initial"]))];
const TERMINAL: Rules = &[
    ("width", Range(25, 100)),
    ("height", Range(20, 100)),
    ("horizontal", Range(0, 100)),
    ("vertical", Range(0, 100)),
];
const TEXT: Rules = &[("font_size", Range(6, 36)), ("opacity", Range(0, 100))];
const PLAYBACK: Rules = &[
    ("playback.fit", Word(&["cover", "contain", "stretch"])),
    ("playback.paused", Switch),
    ("playback.smooth", Switch),
    ("playback.fps", Sampling),
];
// Keep language and accessibility separate so a shared profile can
// carry a layout without changing how another user reads the interface.
const ACCESSIBILITY: Rules = &[
    ("size", Word(&["standard", "large", "larger"])),
    ("contrast", Switch),
    ("reduce_motion", Switch),
];
const LANGUAGE: Rules = &[
    ("language", Word(&["english", "spanish"])),
    (
        "date",
        Word(&["automatic", "month_first", "day_first", "iso"]),
    ),
    ("week", Word(&["automatic", "sunday", "monday"])),
];
const FRAME: Rules = &[
    ("width", Range(0, 65535)),
    ("height", Range(0, 65535)),
    ("expanded", Switch),
    ("position", Position),
    ("snapped", Word(&["Left", "Right"])),
];

// A separate group keeps old Tool Windows backups importable. A partial
// effects block cannot silently change another user's motion preferences.
const EFFECTS: Rules = &[
    ("enabled", Switch),
    ("wobble", Switch),
    ("strength", Range(1, 100)),
    ("damping", Range(1, 100)),
    ("opacity", Range(35, 100)),
    ("minimize", Word(&["off", "zoom", "fade", "slide"])),
    ("maximize", Word(&["off", "zoom", "fade", "spring"])),
    ("duration_ms", Range(80, 500)),
];

// Keep personal device names, window history and app IDs out of the
// portable profile. A mouse backup has only the six visible choices.
const MOUSE: Rules = &[
    ("speed", Range(-100, 100)),
    ("acceleration", Switch),
    ("smoothing", Range(0, 100)),
    ("swap_buttons", Switch),
    ("natural_scroll", Switch),
    ("scroll_speed", Range(25, 300)),
];

fn rules(file: &str) -> impl Iterator<Item = &'static (&'static str, Kind)> {
    let base: Rules = match file {
        "taskbar" => BAR,
        "launcher" => MENU,
        "terminal" => TERMINAL,
        "terminal-appearance" => TEXT,
        "wallpaper" => PLAYBACK,
        "accessibility" => ACCESSIBILITY,
        "desktop-effects" => EFFECTS,
        // Separate optional groups keep all older version 1 files valid.
        "switching-effects" => &[
            ("workspace", Word(&["off", "fade", "slide", "zoom"])),
            ("alt_tab", Word(&["off", "fade", "slide", "zoom"])),
            ("duration_ms", Range(80, 500)),
        ],
        // Live window contents are a local privacy preference. Export
        // only the style and preserve any local opt-out on restore.
        "alt-tab" => &[("carousel", Switch)],
        "appearance" => &[("current", CurrentDesign)],
        "mouse" => MOUSE,
        "lumen-views" => LUMEN,
        // History, recovery, notifications and browser grants belong to
        // this machine. Merging only these three fields preserves local
        // decisions, even on a full restore, automatic rollback or undo.
        "lumen-transfers" => &[
            ("concurrency", Range(1, 4)),
            ("limit_mib", Range(0, 10240)),
            ("verify", Switch),
        ],
        "canvas" => &[
            ("zoom", Range(60, 160)),
            ("titles", Switch),
            ("minimized", Switch),
            ("motion", Switch),
        ],
        // A lock picture is private and device authentication is never portable.
        "lock-screen" => &[("show_layout", Switch)],
        "language" => LANGUAGE,
        f if Group::Windows.files().contains(&f) => FRAME,
        _ => &[],
    };
    base.iter()
        .chain(match file {
            "taskbar" => BAR_APPEARANCE,
            "launcher" => MENU_GROUP,
            _ => &[],
        })
        .chain(if file == "taskbar" { BAR_EFFECTS } else { &[] })
}

pub(super) type Fields = BTreeMap<String, Value>;

/// Earlier v1 files have the original taskbar and launcher schemas. Only
/// migrate exact shapes, including in pending transactions and undo
/// snapshots. Any partial set of new fields still fails validation.
fn read_settings<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<BTreeMap<String, Fields>, D::Error> {
    let mut settings = BTreeMap::<String, Fields>::deserialize(input)?;
    // Before Alpha 8 the complete Switching group had just one document.
    // A migrated snapshot requests the installation default. Do not repair
    // a truncated newer preference or accept an incomplete old document.
    if !settings.contains_key("canvas")
        && !settings.contains_key("lumen-transfers")
        && settings.get("switching-effects").is_some_and(|fields| {
            fields.len() == rules("switching-effects").count()
                && rules("switching-effects").all(|(key, _)| fields.contains_key(*key))
        })
    {
        settings
            .entry("alt-tab".to_owned())
            .or_insert_with(|| Fields::from([("carousel".to_owned(), Value::Null)]));
    }
    for (file, original, previous, added) in [
        ("taskbar", BAR, &[][..], BAR_APPEARANCE),
        ("taskbar", BAR, BAR_APPEARANCE, BAR_EFFECTS),
        ("launcher", MENU, &[][..], MENU_GROUP),
    ] {
        let Some(fields) = settings.get_mut(file) else {
            continue;
        };
        if fields.len() == original.len() + previous.len()
            && original
                .iter()
                .chain(previous)
                .all(|(key, _)| fields.contains_key(*key))
        {
            for (key, _) in added {
                fields.insert((*key).to_owned(), Value::Null);
            }
        }
    }
    Ok(settings)
}

/// A null field in the portable document means "use the application's
/// default". It represents an absent profile key, never an arbitrary value
/// to feed a non-optional field in the feature's serde implementation.
pub(super) fn project(file: &str, doc: &Value) -> Result<Fields> {
    let invalid =
        || format!("Check the saved {file} preferences. They contain an invalid setting.");
    let root = doc.as_object().ok_or_else(invalid)?;
    // A malformed local policy puts its feature into a privacy fallback.
    // Refuse an unrelated restore instead of repairing or replacing it.
    let local: &[&str] = match file {
        "alt-tab" => &["live_previews"],
        "lumen-transfers" => &["history", "notify", "recovery"],
        _ => &[],
    };
    if local
        .iter()
        .any(|key| root.get(*key).is_some_and(|v| !v.is_boolean()))
    {
        return Err(invalid());
    }
    let mut fields = Fields::new();
    for &(key, ref rule) in rules(file) {
        let value = if let Some((section, name)) = key.split_once('.') {
            match root.get(section) {
                Some(v) => v.as_object().ok_or_else(invalid)?.get(name),
                None => None,
            }
        } else {
            root.get(key)
        };
        if let Some(v) = value {
            let optional = matches!(key, "position" | "snapped");
            if !rule.allows(v) && !(optional && v.is_null()) {
                return Err(invalid());
            }
        }
        fields.insert(key.to_owned(), value.cloned().unwrap_or(Value::Null));
    }
    Ok(fields)
}

/// Merge into the latest profile object. Even within a selected section
/// the backup cannot read or replace pins, project paths or imported art.
/// The caller has already validated the source and projected this object.
pub(super) fn merge(file: &str, doc: &mut Value, fields: &Fields) {
    for &(path, _) in rules(file) {
        let value = &fields[path];
        let (parent, name) = match path.split_once('.') {
            Some((section, key)) => {
                if value.is_null() && doc.get(section).is_none() {
                    continue;
                }
                (&mut doc[section], key)
            }
            None => (&mut *doc, path),
        };
        if value.is_null() {
            if let Some(object) = parent.as_object_mut() {
                object.remove(name);
                // Restore absent sections exactly. Keep sections containing
                // local values such as an installed panel font family.
                if object.is_empty() {
                    if let Some((section, _)) = path.split_once('.') {
                        doc.as_object_mut().unwrap().remove(section);
                    }
                }
            }
        } else {
            parent[name] = value.clone();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    format: String,
    version: u8,
    pub exported_at: i64,
    #[serde(deserialize_with = "read_settings")]
    pub settings: BTreeMap<String, Fields>,
}

impl Snapshot {
    pub fn empty() -> Self {
        Self {
            format: "aster-settings".into(),
            version: 1,
            exported_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
            settings: BTreeMap::new(),
        }
    }

    pub fn groups(&self) -> Vec<Group> {
        GROUPS
            .into_iter()
            .filter(|g| {
                g.files()
                    .iter()
                    .any(|file| self.settings.contains_key(*file))
            })
            .collect()
    }

    pub fn selected(&self, groups: &[Group]) -> Result<Self> {
        let mut result = self.clone();
        result
            .settings
            .retain(|name, _| groups.iter().any(|g| g.files().contains(&name.as_str())));
        result.validate()?;
        Ok(result)
    }

    /// Reject unknown keys, partial groups and extra files. All filenames
    /// and allowed strings are fixed by version 1. A truncated document
    /// therefore cannot silently reset a missing field in a selected group.
    pub fn validate(&self) -> Result<()> {
        if self.format != "aster-settings"
            || self.version != 1
            || !(0..=253_402_300_799).contains(&self.exported_at)
        {
            return Err("Choose an Aster settings backup in version 1 format.".into());
        }
        if self.settings.is_empty() {
            return Err("Select at least one group of settings.".into());
        }
        let invalid = "The backup has unknown, incomplete or invalid settings.";
        let mut count = 0;
        for group in self.groups() {
            for &file in group.files() {
                count += 1;
                let fields = self.settings.get(file).ok_or(invalid)?;
                if rules(file).count() != fields.len() {
                    return Err(invalid.into());
                }
                for (key, rule) in rules(file) {
                    let value = fields.get(*key).ok_or(invalid)?;
                    if !value.is_null() && !rule.allows(value) {
                        return Err(invalid.into());
                    }
                }
            }
        }
        if count != self.settings.len() {
            return Err(invalid.into());
        }
        Ok(())
    }
}

#[test]
fn switching_upgrades_only_complete_legacy_snapshots() {
    let mut old = Snapshot::empty();
    let legacy = serde_json::to_value(crate::effects::Switching::default()).unwrap();
    old.settings.insert(
        "switching-effects".into(),
        project("switching-effects", &legacy).unwrap(),
    );
    let read = |snapshot: &Snapshot| {
        serde_json::from_value::<Snapshot>(serde_json::to_value(snapshot).unwrap()).unwrap()
    };
    let mut current = read(&old);
    current.validate().unwrap();
    assert_eq!(current.settings["alt-tab"]["carousel"], Value::Null);
    current.settings.get_mut("alt-tab").unwrap().clear();
    assert!(read(&current).validate().is_err());
    for value in [
        Value::Bool(true),
        Value::Bool(false),
        Value::String("force".into()),
    ] {
        current
            .settings
            .get_mut("alt-tab")
            .unwrap()
            .insert("carousel".into(), value.clone());
        assert_eq!(read(&current).validate().is_ok(), value.is_boolean());
    }
    old.settings
        .get_mut("switching-effects")
        .unwrap()
        .remove("workspace");
    assert!(read(&old).validate().is_err());
}

#[test]
fn carousel_backup_and_undo_restore_only_the_preference() {
    use super::{
        files,
        recovery::{self, Plan},
    };
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let save = |root: &std::path::Path, key: &str, value: &str| {
        crate::config::write(
            &root.join(format!("{key}.json")),
            &serde_json::from_str::<Value>(value).unwrap(),
        )
        .unwrap()
    };
    save(
        source.path(),
        "alt-tab",
        r#"{"carousel":false,"live_previews":true,"private":"ignored"}"#,
    );
    save(source.path(), "switching-effects", r#"{"alt_tab":"slide"}"#);
    save(
        target.path(),
        "alt-tab",
        r#"{"carousel":true,"live_previews":false}"#,
    );
    let backup = recovery::collect(source.path(), &[Group::Switching]).unwrap();
    assert!(!serde_json::to_string(&backup).unwrap().contains("private"));
    assert!(!backup.settings["alt-tab"].contains_key("live_previews"));
    Plan::queue(target.path(), backup).unwrap();
    recovery::start(target.path()).unwrap();
    let read = |name| files::preferences(target.path(), name).unwrap();
    assert_eq!(read("alt-tab")["carousel"], false);
    assert_eq!(read("alt-tab")["live_previews"], false);
    assert_eq!(read("switching-effects")["alt_tab"], "slide");
    let undo = Plan::load(target.path()).unwrap().undo.unwrap();
    Plan::queue(target.path(), undo).unwrap();
    recovery::start(target.path()).unwrap();
    assert_eq!(read("alt-tab")["carousel"], true);
    assert_eq!(read("alt-tab")["live_previews"], false);
    assert!(read("switching-effects").get("alt_tab").is_none());
}
