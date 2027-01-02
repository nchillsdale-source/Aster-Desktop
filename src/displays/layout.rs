//! Pure display geometry shared by the diagram and the independent preview
//! guard. Only choices travel back to the guard. It validates them against
//! its own current list of outputs and modes, including the layout serial.

use super::picture::{self, Picture};
use serde::{Deserialize, Serialize};

pub(super) const IDENTIFY: &str =
    "Aster could not identify each display. Reconnect them and refresh.";

/// The connector doubles as an exact key and a visible label. Never
/// normalize two different hardware names into one editable target.
pub(super) fn valid_connector(name: &str) -> bool {
    !name.is_empty() && name.len() <= 256 && crate::text::external_label(name, 256) == name
}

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
    /// Exact calibration as well as settings. A missing or malformed
    /// extension must never substitute a made-up native profile for it.
    pub picture: Option<Picture>,
}

impl Choice {
    /// Desktop coordinates use logical dimensions after rotation and scale.
    pub fn logical(self) -> (i32, i32) {
        let scaled = |n| (f64::from(n) * 1000. / f64::from(self.scale.max(1))).round() as i32;
        let (w, h) = (scaled(self.mode.w), scaled(self.mode.h));
        if self.transform & 1 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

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
    pub make: String,
    pub model: String,
    pub modes: Vec<Mode>,
    pub preferred: Option<Mode>,
    pub mirrored: bool,
    pub sync_support: SyncSupport,
    pub picture_caps: u32,
    pub recommended_peak: u32,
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

    pub fn supports(&self, capability: u32) -> bool {
        self.picture_caps & capability != 0
            && self
                .current
                .picture
                .is_some_and(|p| p.valid(self.picture_caps))
    }

    pub fn validate_picture(&self, next: Choice) -> Check {
        if next.picture == self.current.picture {
            return Ok(());
        }
        let error = "Choose picture settings supported by this display.";
        let (Some(old), Some(new)) = (self.current.picture, next.picture) else {
            return Err(error);
        };
        if new.paper_white > new.peak {
            return Err("Set HDR peak brightness at least as high as SDR white.");
        }
        // A disabled connector only participates in the shared X11 policy.
        // HDR calibration values remain saved when switching back to SDR.
        if !old.valid(self.picture_caps)
            || !new.valid(self.picture_caps)
            || ((!self.current.on || !next.on)
                && new
                    != (Picture {
                        x11_system: new.x11_system,
                        ..old
                    }))
            || ((new.peak, new.paper_white, new.hdr_calibrated)
                != (old.peak, old.paper_white, old.hdr_calibrated)
                && self.picture_caps & picture::HDR == 0)
        {
            return Err(error);
        }
        Ok(())
    }

    pub fn can_restore_picture(&self, previous: Choice) -> bool {
        // An unchanged picture must still be usable after a modeset.
        // A disabled connector retains its settings without driving it.
        if self.current.on
            && self
                .current
                .picture
                .is_some_and(|p| !p.valid(self.picture_caps))
        {
            return false;
        }
        self.validate_picture(previous).is_ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Layout {
    pub serial: u32,
    pub outputs: Vec<Output>,
}

pub(super) type Check = Result<(), &'static str>;

impl Layout {
    /// Xwayland has one scaling policy for the entire desktop, including
    /// heads which may be re-enabled in the same transaction.
    pub fn x11_policy(&self) -> Option<bool> {
        let policy = self.outputs.first()?.current.picture?.x11_system;
        self.outputs
            .iter()
            .all(|o| {
                o.supports(picture::X11)
                    && o.current.picture.is_some_and(|p| p.x11_system == policy)
            })
            .then_some(policy)
    }

    pub fn set_x11_policy(values: &mut [Choice], policy: bool) {
        for p in values.iter_mut().filter_map(|v| v.picture.as_mut()) {
            p.x11_system = policy;
        }
    }

    pub fn validate_pictures(&self, values: &[Choice]) -> Check {
        let mut changed_x11 = None;
        for (o, &next) in self.outputs.iter().zip(values) {
            o.validate_picture(next)?;
            if let Some((old, new)) = o.current.picture.zip(next.picture) {
                if old.x11_system != new.x11_system {
                    changed_x11 = Some(new.x11_system);
                }
            }
        }
        if let Some(policy) = changed_x11 {
            if self.x11_policy().is_none()
                || !values
                    .iter()
                    .all(|v| v.picture.is_some_and(|p| p.x11_system == policy))
            {
                return Err("Choose one X11 scaling policy for all displays.");
            }
        }
        Ok(())
    }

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
        let mut ports = std::collections::HashSet::new();
        if self
            .outputs
            .iter()
            .any(|o| !valid_connector(&o.name) || !ports.insert(&o.name))
        {
            return Err(IDENTIFY);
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
        self.validate_pictures(values)?;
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
        Self::check_geometry(values)
    }

    /// Shared by drafts, saved profiles and partial restores. A monitor can have a
    /// valid mode and position in isolation but strand its neighbour once
    /// combined with the new dimensions of another display.
    pub(super) fn check_geometry(values: &[Choice]) -> Check {
        let rectangles: Vec<_> = values
            .iter()
            .filter(|value| value.on)
            .map(|value| {
                let (w, h) = value.logical();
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
                // recovery_choices restores the mode first in this case.
                let forced_off = before.current.on
                    && applied.current.on
                    && before.current.mode != applied.current.mode
                    && before.current.sync.is_some()
                    && before.current.sync == applied.current.sync
                    && value.sync == Some(AdaptiveSync::Off)
                    && output.sync_support != SyncSupport::Unknown
                    && !output.can_restore_sync(before.current);
                // A combined mode, VRR and picture request can return a
                // partial result. Only accept each group at its old or sent
                // value. An unrelated later profile must survive rollback.
                let mut observed = *value;
                if observed.picture == before.current.picture {
                    observed.picture = applied.current.picture;
                }
                let expected = if value.sync == before.current.sync || forced_off {
                    Choice {
                        sync: value.sync,
                        ..applied.current
                    }
                } else {
                    applied.current
                };
                let policies_only = before.current.on
                    && applied.current.on
                    && observed
                        == Choice {
                            sync: expected.sync,
                            picture: expected.picture,
                            ..before.current
                        };
                if observed.matches(expected) || policies_only {
                    *value = before.current;
                }
            }
        }
        // Never impose a global X11 setting on an unrelated output. If
        // another head changed independently, keep its picture and the
        // current shared policy while restoring unaffected controls.
        if let Some(current) = self.x11_policy() {
            if !self.same_heads(old)
                || !self.same_heads(trial)
                || trial.x11_policy() != Some(current)
                || self.validate_pictures(&result).is_err()
            {
                Self::set_x11_policy(&mut result, current);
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
            && Self::check_geometry(&result).is_err()
        {
            return None;
        }
        Some(result)
    }

    /// A mode switch can temporarily make the old policy unavailable.
    /// Recover the previous geometry and Hz first in that case. Never send
    /// a policy the driver currently says it cannot restore.
    pub fn recovery_choices(&self, target: &[Choice]) -> Vec<Choice> {
        let mut first = self
            .outputs
            .iter()
            .zip(target)
            .map(|(output, &requested)| {
                let mut choice = requested;
                if !output.can_restore_sync(choice) {
                    choice.sync = output.current.sync;
                }
                if !output.can_restore_picture(choice) {
                    choice.picture = output.current.picture;
                }
                choice
            })
            .collect::<Vec<_>>();
        if self.validate_pictures(&first).is_err() {
            for (choice, output) in first.iter_mut().zip(&self.outputs) {
                choice.picture = output.current.picture;
            }
        }
        first
    }

    pub fn arrange(values: &mut [Choice], vertical: bool) {
        let mut offset = 0;
        for v in values.iter_mut().filter(|v| v.on) {
            let (w, h) = v.logical();
            (v.x, v.y) = if vertical { (0, offset) } else { (offset, 0) };
            offset += if vertical { h } else { w };
        }
    }

    pub fn toggle(&self, values: &mut [Choice], index: usize, enabled: bool) {
        if enabled {
            // Add the new screen alongside the rightmost neighbour. Keep
            // an existing stacked or staggered arrangement where possible.
            let right = values
                .iter()
                .filter(|v| v.on)
                .map(|v| (v.x + v.logical().0, v.y))
                .max()
                .unwrap_or_default();
            (values[index].x, values[index].y) = right;
        }
        if !enabled {
            // Disabling a head sends no policy request. Discard a pending
            // edit so toggling the draft back on reflects the live setting.
            values[index].sync = self.outputs[index].current.sync;
            if let Some((before, draft)) = self.outputs[index]
                .current
                .picture
                .zip(values[index].picture.as_mut())
            {
                *draft = Picture {
                    x11_system: draft.x11_system,
                    ..before
                };
            }
        }
        values[index].on = enabled;
        normalize(values);
        if !enabled && self.validate(Scope::Login, values).is_err() {
            // Removing the middle of a chain would strand a neighbour.
            Self::arrange(values, false);
        }
    }

    pub fn adapt(values: &mut [Choice], index: usize, before: Choice) {
        let now = values[index];
        if !before.on || !now.on {
            return;
        }
        let (w, h) = before.logical();
        let (nw, nh) = now.logical();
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
