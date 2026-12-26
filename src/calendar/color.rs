//! Small, bounded color values for calendar entries. Keep them independent
//! of GTK so saved calendars and grid grouping can be tested headlessly.
use super::model::Kind;
use crate::locale::tr;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Always store an opaque sRGB color as #RRGGBB. Raw text from the user or
/// calendar file is never interpreted as CSS or markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(super) struct Color(pub u8, pub u8, pub u8);

pub(super) const PALETTE: [(&str, Color); 7] = [
    ("Sky", Color(154, 191, 249)),
    ("Iris", Color(192, 159, 255)),
    ("Rose", Color(255, 138, 174)),
    ("Coral", Color(255, 139, 109)),
    ("Sun", Color(248, 209, 101)),
    ("Leaf", Color(146, 222, 134)),
    ("Lagoon", Color(81, 216, 221)),
];

impl Default for Color {
    fn default() -> Self {
        PALETTE[0].1
    }
}

impl Color {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn label(self) -> String {
        PALETTE
            .iter()
            .find(|(_, shade)| *shade == self)
            .map_or_else(|| self.hex(), |(name, _)| tr(name).to_string())
    }
}

impl FromStr for Color {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        const ERROR: &str = "Choose a swatch or enter a color such as #9ABFF9.";
        let hex = value.strip_prefix('#').unwrap_or(value);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ERROR);
        }
        let [_, r, g, b] = u32::from_str_radix(hex, 16)
            .map_err(|_| ERROR)?
            .to_be_bytes();
        Ok(Self(r, g, b))
    }
}

impl TryFrom<String> for Color {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        color.hex()
    }
}

/// One dot per distinct color, in creation order. Bound the paint cost and
/// space used even if thousands of recurring events share the same day.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct Marks {
    events: [Color; 4],
    used: u8,
    pub count: u16,
    pub more: bool,
    pub alarm: bool,
    pub task: bool,
}

impl Marks {
    pub fn colors(&self) -> &[Color] {
        &self.events[..usize::from(self.used)]
    }

    pub fn add(&mut self, kind: Kind, color: Color) {
        match kind {
            Kind::Alarm => self.alarm = true,
            Kind::Task => self.task = true,
            Kind::Event => {
                self.count += 1;
                if self.more || self.colors().contains(&color) {
                    return;
                }
                if let Some(slot) = self.events.get_mut(usize::from(self.used)) {
                    *slot = color;
                    self.used += 1;
                } else {
                    self.more = true;
                }
            }
        }
    }

    pub fn hint(&self) -> String {
        let mut text = String::new();
        if self.count > 0 {
            let noun = tr(if self.count == 1 { "event" } else { "events" });
            let names = self
                .colors()
                .iter()
                .map(|c| c.label())
                .collect::<Vec<_>>()
                .join(", ");
            let more = if self.more { tr(", more") } else { "" };
            text.push_str(&format!(" · {} {noun} ({names}{more})", self.count));
        }
        if self.alarm {
            text.push_str(" · ");
            text.push_str(tr("Alarm"));
        }
        if self.task {
            text.push_str(" · ");
            text.push_str(tr("Task"));
        }
        text
    }
}
