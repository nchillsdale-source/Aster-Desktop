// SPDX-License-Identifier: GPL-3.0-only
//! Wire types shared by aster-comp and the desktop. Use app IDs and output
//! connectors, never window titles, process command lines or file names.
//! Payloads are a single bounded JSON datagram. There are no path, launch,
//! arbitrary input, session unlock or generic execution operations here.
use super::{effects::Effects, mouse::Mouse};
use serde::{Deserialize, Serialize};

pub const PACKET_BYTES: usize = 32768;
pub const MAX_WINDOWS: usize = 32;
pub const MAX_RULES: usize = 24;
pub const UNIT: i32 = 10_000;

pub fn valid_id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 160 && !s.chars().any(char::is_control)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub app: String,
    pub zone: Zone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub snap: bool,
    #[serde(default = "remember_by_default")]
    pub remember: bool,
    pub rules: Vec<Rule>,
}

fn remember_by_default() -> bool {
    true
}

impl Default for Options {
    fn default() -> Self {
        Self {
            snap: true,
            remember: true,
            rules: Vec::new(),
        }
    }
}

impl Options {
    pub fn valid(&self) -> bool {
        self.rules.len() <= MAX_RULES
            && self.rules.iter().enumerate().all(|(index, rule)| {
                valid_id(&rule.app)
                    && !self.rules[..index]
                        .iter()
                        .any(|other| other.app == rule.app)
            })
    }
}

/// The ordinal counts normal windows of the same application in mapping
/// order on this output. Focus changes cannot swap two saved editor panes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub app: String,
    pub output: String,
    pub ordinal: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub key: Key,
    /// Left, top, width and height in ten-thousandths of the usable output.
    /// Fractional scale or a new panel height must not strand a title bar.
    pub rect: [i32; 4],
}

impl Slot {
    pub fn valid(&self) -> bool {
        let [x, y, w, h] = self.rect;
        valid_id(&self.key.app)
            && valid_id(&self.key.output)
            && usize::from(self.key.ordinal) < MAX_WINDOWS
            && (0..UNIT).contains(&x)
            && (0..UNIT).contains(&y)
            && (1..=UNIT - x).contains(&w)
            && (1..=UNIT - y).contains(&h)
    }
}

pub fn valid_layout(slots: &[Slot]) -> bool {
    !slots.is_empty()
        && slots.len() <= MAX_WINDOWS
        && slots
            .iter()
            .enumerate()
            .all(|(i, slot)| slot.valid() && !slots[..i].iter().any(|other| other.key == slot.key))
}

/// A live selection has a compositor-local instance number. A saved slot
/// deliberately omits it because a new session assigns different numbers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveSlot {
    pub instance: u64,
    pub slot: Slot,
}

/// Reusable regions share the layout coordinate system. Requiring at
/// least five percent on each axis keeps every region easy to target.
pub const MAX_ZONES: usize = 9;
pub const MIN_ZONE: i32 = UNIT / 20;
pub type Region = [i32; 4];

pub fn valid_zones(zones: &[Region]) -> bool {
    zones.len() <= MAX_ZONES
        && zones.iter().enumerate().all(|(i, &[x, y, w, h])| {
            (0..UNIT).contains(&x)
                && (0..UNIT).contains(&y)
                && (MIN_ZONE..=UNIT - x).contains(&w)
                && (MIN_ZONE..=UNIT - y).contains(&h)
                && !zones[..i].contains(&[x, y, w, h])
        })
}

/// Only compositor-local instances can be linked or pinned. A tab
/// switch or a closed/reopened window invalidates an old selection.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowInfo {
    pub instance: u64,
    pub app: String,
    pub output: String,
    pub group: u64,
    pub tabs: u16,
    pub pin: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Tool {
    List,
    Zones(Vec<Region>),
    Snap(u64, Region),
    SnapFocused(u8),
    Link(u64, u64),
    Unlink(u64),
    AddTab(u64, u64),
    Separate(u64),
    Pin(u64, u8),
    TogglePin,
    NextTab,
    PreviousTab,
    Undo,
}

/// The trusted shell sets one coherent snapshot. The window frame
/// applies to Aster-owned decoration styles. The blur strength applies
/// only to clients that explicitly requested the Wayland effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub blur: Option<u8>,
    pub radius: u8,
    pub shadow: Option<u8>,
}

impl Appearance {
    pub fn valid(self) -> bool {
        self.radius <= 20
            && self.blur.is_none_or(|v| v <= 14)
            && self.shadow.is_none_or(|v| v <= 80)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Configure(Options),
    Effects(Effects),
    Appearance(Appearance),
    Mouse(Mouse),
    WindowRenderer,
    /// Dedicated capability query. Older peers cannot confirm acceleration.
    DesktopAcceleration,
    FrameProbe {
        id: u64,
        finish: bool,
    },
    /// An independent, short-lived presentation counter for one connector.
    /// None releases the overlay immediately, even during a display change.
    DisplayProbe(Option<String>),
    Inventory,
    Place(u64, Key, Zone),
    Restore(Vec<Slot>),
    Manage(Tool),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Configured,
    Mouse {
        connected: bool,
        complete: bool,
    },
    WindowRenderer(WindowRenderer),
    DesktopAcceleration(DesktopAcceleration),
    Frames(FrameStats),
    DisplayTiming(DisplayTiming),
    Windows(Vec<LiveSlot>),
    Roster {
        windows: Vec<WindowInfo>,
        undo: bool,
    },
    Moved(usize),
    Pinned(bool),
    // The overlay may need to stop polling even if a different locker
    // bypassed the normal shell action. No frame data accompanies this.
    DisplayLocked,
    Unavailable,
}

/// Aggregate work on presented frames only. No window identities, pixels,
/// keyboard events, or application content cross this boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameStats {
    pub frames: u32,
    pub over_budget: u32,
    pub longest_us: u32,
    pub adaptive: u32,
}

/// Presentation pace includes the visible gap between frames. Diagnostics
/// reports drawing work separately, excluding intentional refresh waits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayTiming {
    pub frames: u32,
    pub elapsed_us: u32,
    pub average_us: u32,
    pub longest_us: u32,
}

/// This is a read-only snapshot of the compositor, distinct from the
/// wallpaper's GTK context. A DRM primary node is a device selection,
/// not a promise about every frame or every output on hybrid systems.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum WindowRenderer {
    OpenGlEs(String),
    PrimaryDrmNode(String),
    Software,
}

/// A positive answer requires hardware rendering on the primary device and
/// every active output. The shell must also verify its own GL context.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DesktopAcceleration {
    HardwareDrmNode(String),
    Software,
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    #[test]
    fn appearance_channel_limits_optional_render_values() {
        let mut style = Appearance {
            blur: None,
            radius: 12,
            shadow: None,
        };
        for n in [0, 14, 15, 20, 21, 80, 81, 255] {
            style.blur = Some(n);
            assert_eq!(style.valid(), n <= 14);
            style.blur = None;
            style.radius = n;
            assert_eq!(style.valid(), n <= 20);
            style.radius = 12;
            style.shadow = Some(n);
            assert_eq!(style.valid(), n <= 80);
            style.shadow = None;
        }
        let packet = serde_json::to_vec(&Request::Appearance(style)).unwrap();
        assert!(packet.len() < PACKET_BYTES);
        assert!(
            matches!(serde_json::from_slice::<Request>(&packet),Ok(Request::Appearance(value)) if value==style)
        );
        assert!(
            serde_json::from_str::<Request>(r#"{"appearance":{"radius":5,"other":0}}"#).is_err()
        );
    }
}
