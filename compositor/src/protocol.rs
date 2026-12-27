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

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Configure(Options),
    Effects(Effects),
    Mouse(Mouse),
    WindowRenderer,
    Inventory,
    Place(u64, Key, Zone),
    Restore(Vec<Slot>),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Configured,
    Mouse { connected: bool, complete: bool },
    WindowRenderer(WindowRenderer),
    Windows(Vec<LiveSlot>),
    Moved(usize),
    Unavailable,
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
