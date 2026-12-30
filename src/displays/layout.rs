//! Pure display geometry shared by the diagram and the independent preview
//! guard. Only choices travel back to the guard. It validates them against
//! its own current list of outputs and modes, including the layout serial.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Scope {
    Virtual,
    Login,
}

/// The selected policy, not an instantaneous measurement of the scanout.
/// In particular, Automatic and On must survive a rollback as distinct values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum AdaptiveSync {
    Off,
    Automatic,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum SyncSupport {
    #[default]
    Unknown,
    Unsupported,
    RequiresModeset,
    Supported,
}

impl SyncSupport {
    pub fn policies(self) -> &'static [AdaptiveSync] {
        use AdaptiveSync::*;
        match self {
            Self::Supported => &[Off, Automatic, On],
            Self::RequiresModeset => &[Off, On],
            Self::Unknown | Self::Unsupported => &[],
        }
    }
}

/// A refresh of zero means the compositor has no precise figure. Keep mHz
/// throughout so that, for instance, 59.94 and 60 Hz are different choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct Mode {
    pub w: i32,
    pub h: i32,
    pub mhz: i32,
}

impl Mode {
    pub fn resolution(self) -> String {
        format!("{} × {}", self.w, self.h)
    }

    pub fn rate(self) -> String {
        if self.mhz <= 0 {
            return "Automatic".into();
        }
        let hz = format!("{:.3}", f64::from(self.mhz) / 1000.);
        format!("{} Hz", hz.trim_end_matches('0').trim_end_matches('.'))
    }

    pub fn valid(self) -> bool {
        (1..=65535).contains(&self.w) && (1..=65535).contains(&self.h) && self.mhz >= 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Choice {
    pub on: bool,
    pub mode: Mode,
    pub x: i32,
    pub y: i32,
    /// COSMIC's precise scale_1000 value, e.g. 1250 for 125%.
    pub scale: i32,
    /// wl_output.transform including the optional reflection bit.
    pub transform: u32,
    /// Missing on disabled connectors and older protocol versions. None
    /// means omit the setting entirely, never infer a fixed refresh rate.
    pub sync: Option<AdaptiveSync>,
}

impl Choice {
    /// Compare a snapshot to a request. Enabling a previously disabled
    /// connector reveals its policy for the first time. Accept that value
    /// only when the request omitted it, never when a policy was specified.
    pub fn matches(self, requested: Self) -> bool {
        (!self.on && !requested.on)
            || self
                == Self {
                    sync: requested.sync.or(self.sync),
                    ..requested
                }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Output {
    /// Local connection identity. A cable replug must not inherit a pending
    /// change just because the new monitor is also called DP-1.
    pub id: u64,
    pub name: String,
    pub model: String,
    pub modes: Vec<Mode>,
    pub preferred: Option<Mode>,
    pub mirrored: bool,
    pub sync_support: SyncSupport,
    pub current: Choice,
}

impl Output {
    /// Require both a known, restorable starting policy and a supported
    /// destination. Unsupported VRR must not block ordinary mode changes.
    pub fn sync_options(&self) -> &'static [AdaptiveSync] {
        let options = self.sync_support.policies();
        if self.current.on && self.current.sync.is_some_and(|p| options.contains(&p)) {
            options
        } else {
            &[]
        }
    }

    pub fn validate_sync(&self, next: Choice) -> Check {
        if next.sync == self.current.sync
            || (next.on && next.sync.is_some_and(|p| self.sync_options().contains(&p)))
        {
            Ok(())
        } else {
            Err("Choose an Adaptive Sync setting supported by this display.")
        }
    }

    pub fn can_restore_sync(&self, previous: Choice) -> bool {
        // Disabled outputs retain their policy inside the compositor.
        !self.current.on || !previous.on || self.validate_sync(previous).is_ok()
    }

    pub fn logical(&self, value: Choice) -> (i32, i32) {
        let scaled = |n| (f64::from(n) * 1000. / f64::from(value.scale.max(1))).round() as i32;
        let (w, h) = (scaled(value.mode.w), scaled(value.mode.h));
        if value.transform & 1 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Layout {
    pub serial: u32,
    pub outputs: Vec<Output>,
}

pub(super) type Check = Result<(), &'static str>;

impl Layout {
    pub fn choices(&self) -> Vec<Choice> {
        self.outputs.iter().map(|o| o.current).collect()
    }

    pub fn matches(&self, choices: &[Choice]) -> bool {
        self.outputs.len() == choices.len()
            && self
                .outputs
                .iter()
                .zip(choices)
                .all(|(o, c)| o.current.matches(*c))
    }

    pub fn same_heads(&self, other: &Layout) -> bool {
        self.outputs
            .iter()
            .map(|o| o.id)
            .eq(other.outputs.iter().map(|o| o.id))
    }

    /// No changes until the panel can describe *and reverse* the old setup.
    /// WLR alone cannot describe which output a COSMIC mirror follows.
    pub fn editable(&self, scope: Scope) -> Check {
        if self.outputs.is_empty() || !self.outputs.iter().any(|o| o.current.on) {
            return Err("Waiting for an active display.");
        }
        if scope == Scope::Virtual
            && !matches!(self.outputs.as_slice(), [o]
            if o.name == "WINIT-0" && o.current.on)
        {
            return Err("Scaling is available only for a single nested Aster window.");
        }
        if scope == Scope::Login && self.outputs.iter().any(|o| o.name.starts_with("WINIT-")) {
            return Err("A virtual window cannot act as a login display.");
        }
        if self.outputs.iter().any(|o| o.current.on && o.mirrored) {
            return Err(
                "Mirroring is active. Switch to extended displays before editing this layout.",
            );
        }
        if self.outputs.iter().any(|o| {
            let c = o.current;
            c.on && (c.transform > 7
                || !c.mode.valid()
                || !o.modes.contains(&c.mode)
                || !(500..=8000).contains(&c.scale)
                || !(0..=1_000_000).contains(&c.x)
                || !(0..=1_000_000).contains(&c.y))
        }) {
            return Err("Aster did not report a restorable layout. No changes are available.");
        }
        Ok(())
    }

    pub fn validate(&self, scope: Scope, values: &[Choice]) -> Check {
        self.editable(scope)?;
        if values.len() != self.outputs.len() {
            return Err("The displays changed. Review the new layout.");
        }
        if scope == Scope::Virtual {
            let old = self.outputs[0].current;
            if values[0]
                != (Choice {
                    scale: values[0].scale,
                    ..old
                })
            {
                return Err("Only the virtual display scale can change here.");
            }
        }
        for (output, &value) in self.outputs.iter().zip(values) {
            output.validate_sync(value)?;
            if !value.on {
                continue;
            }
            if value.transform > 7 || value.transform & 4 != output.current.transform & 4 {
                return Err("Choose a supported rotation.");
            }
            if !output.modes.contains(&value.mode) || !value.mode.valid() {
                return Err("Select a resolution and refresh rate offered by this display.");
            }
            if !(1000..=4000).contains(&value.scale) && value.scale != output.current.scale {
                return Err("Choose a scale from 100% to 400%.");
            }
            if !(0..=1_000_000).contains(&value.x) || !(0..=1_000_000).contains(&value.y) {
                return Err("Arrange the displays closer together.");
            }
        }
        self.check_geometry(values)
    }

    /// Shared by new drafts and partial restores. A monitor can have a
    /// valid mode and position in isolation but strand its neighbour once
    /// combined with the new dimensions of another display.
    fn check_geometry(&self, values: &[Choice]) -> Check {
        let rectangles: Vec<_> = self
            .outputs
            .iter()
            .zip(values)
            .filter(|(_, value)| value.on)
            .map(|(output, &value)| {
                let (w, h) = output.logical(value);
                (value.x, value.y, value.x + w, value.y + h)
            })
            .collect();
        if rectangles.is_empty() {
            return Err("Keep at least one display enabled.");
        }
        if !rectangles
            .iter()
            .any(|&(x, y, r, b)| r - x >= 700 && b - y >= 480)
        {
            return Err(
                "Keep one display at least 700 × 480 logical pixels so Settings stays usable.",
            );
        }

        // A connected chain of shared edges keeps the pointer able to reach
        // every monitor. Merely touching at a corner is not enough.
        let mut reached = vec![false; rectangles.len()];
        reached[0] = true;
        let mut queue = vec![0];
        while let Some(i) = queue.pop() {
            let (x, y, r, b) = rectangles[i];
            for (j, &(x2, y2, r2, b2)) in rectangles.iter().enumerate() {
                if i == j {
                    continue;
                }
                let width = r.min(r2) - x.max(x2);
                let height = b.min(b2) - y.max(y2);
                if width > 0 && height > 0 {
                    return Err("Displays overlap. Move them apart or align them in a row.");
                }
                if !reached[j] && ((width == 0 && height > 0) || (height == 0 && width > 0)) {
                    reached[j] = true;
                    queue.push(j);
                }
            }
        }
        if reached.contains(&false) {
            return Err("Join the display edges so the pointer can reach every screen.");
        }
        Ok(())
    }

    /// Restore surviving outputs by connection identity only. Preserve new
    /// displays and external changes. A winit resize replaces the mode even
    /// during a preview, so in that case undo just our virtual scale.
    pub fn rollback(&self, scope: Scope, old: &Self, trial: &Self) -> Option<Vec<Choice>> {
        let mut result = self.choices();
        for (output, value) in self.outputs.iter().zip(&mut result) {
            let Some(before) = old.outputs.iter().find(|o| o.id == output.id) else {
                continue;
            };
            let Some(applied) = trial.outputs.iter().find(|o| o.id == output.id) else {
                continue;
            };
            if scope == Scope::Virtual {
                if value.scale == applied.current.scale {
                    value.scale = before.current.scale;
                }
            } else if !before.current.on || output.modes.contains(&before.current.mode) {
                // A mode change can force an unchanged policy Off. Require
                // positive evidence the old policy is no longer offered.
                // with_available_sync restores the mode first in this case.
                let forced_off = before.current.on
                    && applied.current.on
                    && before.current.mode != applied.current.mode
                    && before.current.sync.is_some()
                    && before.current.sync == applied.current.sync
                    && value.sync == Some(AdaptiveSync::Off)
                    && output.sync_support != SyncSupport::Unknown
                    && !output.can_restore_sync(before.current);
                // A combined rate + VRR request can also come back with only
                // the rate applied. Still require every other field to match.
                let expected = if value.sync == before.current.sync || forced_off {
                    Choice {
                        sync: value.sync,
                        ..applied.current
                    }
                } else {
                    applied.current
                };
                // Conversely, only the requested policy may have taken
                // effect. Undo it only if every other field is still at
                // its original value on the same active connector.
                let policy_only = before.current.on
                    && applied.current.on
                    && applied.current.sync.is_some()
                    && *value
                        == Choice {
                            sync: applied.current.sync,
                            ..before.current
                        };
                if value.matches(expected) || policy_only {
                    *value = before.current;
                }
            }
        }
        if !result.iter().any(|v| v.on) || self.matches(&result) {
            return None;
        }
        // Restoring all original heads is always permitted, even when
        // their existing layout predates our minimum-size rule. Following
        // a hotplug or concurrent edit, never submit an unsafe mixture of
        // old and new positions or move an unrelated head to make it fit.
        if scope == Scope::Login
            && !(self.same_heads(old) && old.matches(&result))
            && self.check_geometry(&result).is_err()
        {
            return None;
        }
        Some(result)
    }

    /// A mode switch can temporarily make the old policy unavailable.
    /// Recover the previous geometry and Hz first in that case. Never send
    /// a policy the driver currently says it cannot restore.
    pub fn with_available_sync(&self, target: &[Choice]) -> Vec<Choice> {
        self.outputs
            .iter()
            .zip(target)
            .map(|(output, &choice)| {
                if output.can_restore_sync(choice) {
                    choice
                } else {
                    Choice {
                        sync: output.current.sync,
                        ..choice
                    }
                }
            })
            .collect()
    }

    pub fn arrange(&self, values: &mut [Choice], vertical: bool) {
        let mut offset = 0;
        for (o, v) in self.outputs.iter().zip(values).filter(|(_, v)| v.on) {
            let (w, h) = o.logical(*v);
            (v.x, v.y) = if vertical { (0, offset) } else { (offset, 0) };
            offset += if vertical { h } else { w };
        }
    }

    pub fn toggle(&self, values: &mut [Choice], index: usize, enabled: bool) {
        if enabled {
            // Add the new screen alongside the rightmost neighbour. Keep
            // an existing stacked or staggered arrangement where possible.
            let right = self
                .outputs
                .iter()
                .zip(values.iter())
                .filter(|(_, v)| v.on)
                .map(|(o, v)| (v.x + o.logical(*v).0, v.y))
                .max()
                .unwrap_or_default();
            (values[index].x, values[index].y) = right;
        }
        if !enabled {
            // Disabling a head sends no policy request. Discard a pending
            // edit so toggling the draft back on reflects the live setting.
            values[index].sync = self.outputs[index].current.sync;
        }
        values[index].on = enabled;
        normalize(values);
        if !enabled && self.validate(Scope::Login, values).is_err() {
            // Removing the middle of a chain would strand a neighbour.
            self.arrange(values, false);
        }
    }

    pub fn adapt(&self, values: &mut [Choice], index: usize, before: Choice) {
        let now = values[index];
        if !before.on || !now.on {
            return;
        }
        let output = &self.outputs[index];
        let (w, h) = output.logical(before);
        let (nw, nh) = output.logical(now);
        if (w, h) == (nw, nh) {
            return;
        }
        for v in values.iter_mut().filter(|v| v.on) {
            if v.x >= before.x + w {
                v.x += nw - w;
            }
            if v.y >= before.y + h {
                v.y += nh - h;
            }
        }
    }
}

/// The compositor uses unsigned positions. Rebase the entire layout when a
/// display moves above or to the left of what used to be the first one.
pub(super) fn normalize(values: &mut [Choice]) {
    let min = |f: fn(&Choice) -> i32| values.iter().filter(|v| v.on).map(f).min().unwrap_or(0);
    let (x, y) = (min(|v| v.x), min(|v| v.y));
    for value in values.iter_mut().filter(|v| v.on) {
        value.x -= x;
        value.y -= y;
    }
}
