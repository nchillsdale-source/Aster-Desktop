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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    #[default]
    Default,
    Regular,
    Bold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HideAnimation {
    #[default]
    Slide,
    Fade,
    SlideFade,
    Instant,
}

// A font family is a single quoted CSS value. Reject control characters,
// delimiters and escaped quotes from hand-edited profiles or font metadata.
pub(super) fn family_name(family: &str) -> bool {
    !family.is_empty()
        && family.len() <= 128
        && family.trim() == family
        && !family.contains(['"', '\\', ';', '{', '}'])
        && !family.chars().any(char::is_control)
}

/// Remember a separate appearance for each preset. Switching to the Dock
/// and back should restore the taskbar exactly as its owner left it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub align: Align,
    pub height: i32,
    pub size: i32,
    pub spacing: i32,
    pub opacity: i32,
    pub labels: bool,
    pub zoom: bool,
    pub wave: bool,
    pub wave_size: i32,
    pub gap: i32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font_family: String,
    pub font_size: i32,
    pub font_weight: Weight,
    pub hide_animation: HideAnimation,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            align: Align::Left,
            height: 57,
            size: 19,
            spacing: 3,
            opacity: 100,
            labels: true,
            zoom: false,
            wave: false,
            wave_size: 185,
            gap: 0,
            font_family: String::new(),
            font_size: 13,
            font_weight: Weight::Default,
            hide_animation: HideAnimation::Slide,
        }
    }
}

impl Look {
    fn dock() -> Self {
        Self {
            align: Align::Center,
            height: 65,
            size: 31,
            spacing: 4,
            opacity: 92,
            labels: false,
            zoom: true,
            gap: 12,
            ..Self::default()
        }
    }

    // Old profiles lack the new size controls. A layout restore may also
    // leave only the local font family. Fill both from Dock defaults.
    fn read_dock<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut fields = serde_json::Map::deserialize(input)?;
        if let serde_json::Value::Object(defaults) =
            serde_json::to_value(Self::dock()).map_err(D::Error::custom)?
        {
            for (name, value) in defaults {
                fields.entry(name).or_insert(value);
            }
        }
        serde_json::from_value(serde_json::Value::Object(fields)).map_err(D::Error::custom)
    }

    fn normalize(&mut self) {
        self.height = self.height.clamp(40, 112);
        self.font_size = self.font_size.clamp(11, 22);
        if !family_name(&self.font_family) {
            self.font_family.clear();
        }
        self.size = self.size.clamp(16, 40);
        self.wave_size = self.wave_size.clamp(140, 220);
        self.spacing = self.spacing.clamp(0, 12);
        self.opacity = self.opacity.clamp(35, 100);
        self.gap = self.gap.clamp(0, 30);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dock: bool,
    pub bar_style: Look,
    #[serde(deserialize_with = "Look::read_dock")]
    pub dock_style: Look,
    pub top: bool,
    pub visibility: Visibility,
    pub hide_ms: i32,
    pub reveal_ms: i32,
    pub hit_area: i32,
    pub group: bool,
    // A local opt-in to reading a transient, in-memory thumbnail. Do
    // not import this permission from a portable layout backup.
    pub live_previews: bool,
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
    pub tray_settings: bool,
    pub indicators: bool,
    pub system: bool,
    pub status: bool,
    pub session: bool,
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
            group: true,
            live_previews: false,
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
            tray_settings: true,
            indicators: true,
            system: true,
            status: true,
            session: true,
            clock: true,
            date: true,
            hours24: false,
        }
    }
}

// Older profiles used one button for both panels. Honor its visibility
// until the user chooses two independent settings for the first time.
#[derive(Default, Deserialize)]
struct Profile {
    system: Option<bool>,
    animate: Option<bool>,
    #[serde(flatten)]
    settings: Settings,
}

impl Profile {
    fn preferences(mut self) -> Settings {
        self.settings.system = self.system.unwrap_or(self.settings.status);
        // The former Slide Animation switch applied to both layouts.
        // Migrate it once, keeping an explicit opt-out on either layout.
        if self.animate == Some(false) {
            self.settings.bar_style.hide_animation = HideAnimation::Instant;
            self.settings.dock_style.hide_animation = HideAnimation::Instant;
        }
        self.settings.normalized()
    }
}

impl Settings {
    pub(super) fn load() -> Self {
        crate::config::load::<Profile>("taskbar").preferences()
    }

    pub(super) fn wave(&self) -> bool {
        self.dock && self.dock_style.zoom && self.dock_style.wave
    }

    pub fn look(&mut self) -> &mut Look {
        if self.dock {
            &mut self.dock_style
        } else {
            &mut self.bar_style
        }
    }

    pub fn style(&self) -> &Look {
        if self.dock {
            &self.dock_style
        } else {
            &self.bar_style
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

    /// Don't measure panel geometry or scan windows if the answer is
    /// already determined by the keyboard, a menu or the pointer.
    pub fn show(self, hovering: bool, menu: bool, covered: impl FnOnce() -> bool) -> bool {
        menu || hovering || self == Self::Always || (self != Self::Auto && !covered())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_animation_migrates_the_switch_and_remembers_both_layouts() {
        use HideAnimation::*;
        let read = |json: &str| serde_json::from_str::<Profile>(json).unwrap().preferences();
        for (json, expected) in [
            ("{}", Slide),
            (r#"{"animate":true}"#, Slide),
            (r#"{"animate":false}"#, Instant),
        ] {
            let mut prefs = read(json);
            assert_eq!(prefs.style().hide_animation, expected);
            prefs.look().hide_animation = SlideFade;
            prefs.dock = true;
            assert_eq!(prefs.style().hide_animation, expected);
            prefs.look().hide_animation = Fade;
            let json = serde_json::to_string(&prefs).unwrap();
            assert!(!json.contains("\"animate\""));
            assert_eq!(read(&json), prefs);
        }
    }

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
            assert!(mode.show(true, false, || panic!("pointer holds panel open")));
            assert!(mode.show(false, true, || panic!("menu holds panel open")));
            assert!(!mode.show(false, false, || true));
        }
        assert!(Visibility::Always.show(false, false, || panic!("fixed panel")));
        assert!(!Visibility::Auto.show(false, false, || panic!("auto-hide")));
        assert!(Visibility::Dodge.show(false, false, || false));
    }

    #[test]
    fn dock_wave_is_opt_in_and_preserved_when_switching_layouts() {
        let load = |raw: &str| serde_json::from_str::<Profile>(raw).unwrap().preferences();
        let legacy = load(r#"{"dock":true,"dock_style":{"zoom":true}}"#);
        assert!(legacy.style().zoom && !legacy.wave());
        assert_eq!(legacy.style().wave_size, 185);
        let mut prefs = load(r#"{"dock":true,"dock_style":{"wave":true,"wave_size":500}}"#);
        assert!(prefs.wave());
        assert_eq!(prefs.style().wave_size, 220);
        prefs.dock = false;
        assert!(!prefs.wave());
        let mut restored = load(&serde_json::to_string(&prefs).unwrap());
        restored.dock = true;
        assert!(restored.wave());
        assert_eq!(restored.style().wave_size, 220);
        let off = load(r#"{"dock":true,"dock_style":{"zoom":false,"wave":true,"wave_size":20}}"#);
        assert!(!off.wave());
        assert_eq!(off.style().wave_size, 140);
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

    #[test]
    fn a_hidden_combined_button_stays_hidden_until_individually_changed() {
        let load = |raw| serde_json::from_str::<Profile>(raw).unwrap().preferences();
        assert_eq!(load("{}"), Settings::default());
        let legacy = load(r#"{"status":false}"#);
        assert!(!legacy.status && !legacy.system);
        assert!(legacy.tray_settings && legacy.indicators && legacy.session);
        let monitor = load(r#"{"status":false,"system":true}"#);
        assert!(!monitor.status && monitor.system);
        let inbox = load(r#"{"status":true,"system":false}"#);
        assert!(inbox.status && !inbox.system);
        assert_eq!(load(&serde_json::to_string(&inbox).unwrap()), inbox);
    }

    #[test]
    fn separate_heights_and_fonts_normalize_and_round_trip() {
        let dock = serde_json::from_str::<Profile>(
            r#"{"dock":true,"dock_style":{"font_family":"Noto Sans"}}"#,
        )
        .unwrap()
        .preferences();
        assert_eq!(
            dock.style(),
            &Look {
                font_family: "Noto Sans".to_owned(),
                ..Look::dock()
            }
        );
        let mut p = serde_json::from_str::<Profile>(
            r#"{"bar_style":{"height":1,"font_family":"Noto Sans","font_size":8,"font_weight":"bold"},
                "dock_style":{"height":300,"font_family":"Atkinson Hyperlegible","font_size":99,"font_weight":"regular"},
                "indicators":false,"session":false,"tray_settings":false}"#,
        ).unwrap().preferences();
        assert_eq!((p.style().height, p.style().font_size), (40, 11));
        assert_eq!(p.style().font_family, "Noto Sans");
        assert_eq!(p.style().font_weight, Weight::Bold);
        p.dock = true;
        assert_eq!((p.style().height, p.style().font_size), (112, 22));
        assert_eq!(p.style().font_family, "Atkinson Hyperlegible");
        assert_eq!(p.style().font_weight, Weight::Regular);
        p.look().height = 76;
        assert_eq!(p.bar_style.height, 40);
        assert!(!p.indicators && !p.tray_settings && !p.session);
        let saved = serde_json::to_vec(&p).unwrap();
        assert_eq!(
            serde_json::from_slice::<Profile>(&saved)
                .unwrap()
                .preferences(),
            p
        );
    }

    #[test]
    fn hand_edited_font_names_cannot_inject_panel_styles() {
        assert!(family_name("游ゴシック"));
        assert!(family_name("B612 Mono"));
        for name in [
            "",
            " x",
            "a\nb",
            "bad\0font",
            "a\\b",
            "Name\"; color: red;",
            "a}",
            &"a".repeat(129),
        ] {
            assert!(!family_name(name));
            let mut p = Settings::default();
            p.look().font_family = name.to_owned();
            assert!(p.normalized().style().font_family.is_empty());
        }
    }
}
