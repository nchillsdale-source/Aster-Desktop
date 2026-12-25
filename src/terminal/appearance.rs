//! Appearance has its own file so older installations keep their layout and
//! a malformed font preference cannot discard a working drawer position.

use super::Inner;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};

pub(super) const DEFAULT_FAMILY: &str = "Monospace";
pub(super) const FONT_SIZES: std::ops::RangeInclusive<u8> = 6..=36;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Appearance {
    pub(super) font_family: String,
    pub(super) font_size: u8,
    pub(super) opacity: u8,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            font_family: DEFAULT_FAMILY.into(),
            font_size: 11,
            opacity: 100,
        }
    }
}

impl Appearance {
    pub(super) fn normalized(mut self) -> Self {
        self.font_size = self.font_size.clamp(*FONT_SIZES.start(), *FONT_SIZES.end());
        self.opacity = self.opacity.min(100);
        // Reject embedded NULs before sending hand-edited strings to GTK.
        let family = self.font_family.trim();
        self.font_family =
            if family.is_empty() || family.len() > 256 || family.contains(char::is_control) {
                DEFAULT_FAMILY.into()
            } else {
                family.to_owned()
            };
        self
    }

    pub(super) fn font(&self) -> pango::FontDescription {
        // Pango accepts family and point size separately. This also handles
        // family names ending in digits without interpreting them as a size.
        let mut font = pango::FontDescription::new();
        font.set_family(&self.font_family);
        font.set_size(i32::from(self.font_size) * pango::SCALE);
        font
    }

    pub(super) fn paint_background(&self, provider: &gtk::CssProvider) {
        // Only the notebook gets this provider. Its single, rounded fill
        // shows through every tab and leaves glyphs and controls opaque.
        // Keep RGB aligned with the VTE palette (#151820). No user-provided
        // strings ever reach the CSS parser.
        let alpha = f64::from(self.opacity) / 100.0;
        let css =
            format!("notebook.terminal-drawer {{ background-color: rgba(21,24,32,{alpha}); }}");
        provider
            .load_from_data(css.as_bytes())
            .expect("valid numeric opacity");
    }
}

impl Inner {
    pub(super) fn preview(&self, edit: impl FnOnce(&mut Appearance)) {
        let mut next = self.appearance.borrow().clone();
        edit(&mut next);
        let old = self.appearance.replace(next.clone());
        if old.opacity != next.opacity {
            next.paint_background(&self.background);
        }
        // Dragging opacity must not repeatedly reflow the scrollback. Font
        // changes apply to hidden tabs too, with no need to respawn a shell.
        if old.font_size != next.font_size || old.font_family != next.font_family {
            let font = next.font();
            let current = self.tabs.borrow();
            let parked = self.parked.borrow();
            for tab in current
                .iter()
                .chain(parked.values().flat_map(|session| &session.tabs))
            {
                tab.shell.set_font(&font);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_or_unusable_preferences_keep_other_choices() {
        let values: Appearance =
            serde_json::from_str(r#"{"font_family":"bad\u0000name","opacity":32}"#).unwrap();
        assert_eq!(
            values.normalized(),
            Appearance {
                opacity: 32,
                ..Appearance::default()
            }
        );
        let values: Appearance =
            serde_json::from_str(r#"{"font_family":"  Hack  ","font_size":0,"opacity":150}"#)
                .unwrap();
        let fixed = values.normalized();
        assert_eq!(fixed.font_family, "Hack");
        assert_eq!(fixed.font_size, 6);
        assert_eq!(fixed.opacity, 100);
        assert_eq!(
            serde_json::from_str::<Appearance>(&serde_json::to_string(&fixed).unwrap()).unwrap(),
            fixed
        );
    }

    #[test]
    fn transparent_and_large_fonts_are_independent() {
        let values = Appearance {
            font_family: "Mono 2".into(),
            font_size: 255,
            opacity: 0,
        }
        .normalized();
        assert_eq!(values.opacity, 0);
        let font = values.font();
        assert_eq!(font.family().as_deref(), Some("Mono 2"));
        assert_eq!(font.size(), 36 * pango::SCALE);
    }
}
