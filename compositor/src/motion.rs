// SPDX-License-Identifier: GPL-3.0-only
//! Animation policy and motion math shared verbatim by the GTK shell and
//! aster-comp. Keep this file free of widget, Wayland and GPU types. A pixel
//! here always means a logical pixel, even on mixed-scale displays.

use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Minimize {
    Off,
    Zoom,
    Fade,
    Slide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maximize {
    Off,
    Zoom,
    Fade,
    Spring,
}

/// The effective style for one trip between a window and its task icon.
/// This is derived at runtime, never stored as another preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStyle {
    Off,
    Zoom,
    Fade,
    Slide,
    Spring,
}

#[derive(Clone, Copy, Debug)]
pub struct TaskFrame {
    travel: f64,
    scale: f64,
    pub alpha: f64,
}

impl TaskFrame {
    /// Move the center along the path, allowing the size alone to bounce.
    /// Extrapolating the path can throw a narrow snap past the far edge
    /// of an ultrawide display when its icon is on the opposite side.
    pub fn axis(self, icon: (i32, i32), window: (i32, i32)) -> (i32, i32) {
        let delta = f64::from(window.1) - f64::from(icon.1);
        let size = f64::from(icon.1) + delta * self.scale;
        let origin = f64::from(icon.0)
            + (f64::from(window.0) - f64::from(icon.0)) * self.travel
            + delta * (self.travel - self.scale) * 0.5;
        (origin.round() as i32, (size.round() as i32).max(1))
    }
}

impl TaskStyle {
    /// Both layouts supply eased visibility, from hidden (0) to visible (1).
    pub fn sample(self, visible: f64) -> TaskFrame {
        let visible = visible.clamp(0., 1.);
        let (travel, scale, alpha) = match self {
            Self::Off | Self::Fade => (1., 1., visible),
            Self::Slide => (visible, visible, visible),
            Self::Zoom => (visible, visible, (visible * 2.).min(1.)),
            Self::Spring => (spring_travel(visible), spring_ease(visible), 1.),
        };
        TaskFrame {
            travel,
            scale,
            alpha,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub enabled: bool,
    pub wobble: bool,
    pub strength: u8,
    pub damping: u8,
    pub opacity: u8,
    pub minimize: Minimize,
    pub maximize: Maximize,
    pub duration_ms: u16,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            enabled: true,
            wobble: true,
            strength: 38,
            damping: 62,
            opacity: 92,
            minimize: Minimize::Zoom,
            maximize: Maximize::Zoom,
            duration_ms: 200,
        }
    }
}

impl Effects {
    /// Minimize controls hiding. Maximize controls bringing a window back,
    /// including when the window returns to a custom snapped size.
    pub fn task_style(self, restoring: bool) -> TaskStyle {
        if restoring {
            match self.maximize {
                Maximize::Off => TaskStyle::Off,
                Maximize::Zoom => TaskStyle::Zoom,
                Maximize::Fade => TaskStyle::Fade,
                Maximize::Spring => TaskStyle::Spring,
            }
        } else {
            match self.minimize {
                Minimize::Off => TaskStyle::Off,
                Minimize::Zoom => TaskStyle::Zoom,
                Minimize::Fade => TaskStyle::Fade,
                Minimize::Slide => TaskStyle::Slide,
            }
        }
    }

    pub fn valid(self) -> bool {
        (1..=100).contains(&self.strength)
            && (1..=100).contains(&self.damping)
            && (35..=100).contains(&self.opacity)
            && (80..=500).contains(&self.duration_ms)
    }

    /// Never persist the policy override. Re-enabling motion should bring
    /// back every individual choice, including an explicitly disabled style.
    pub fn effective(mut self, reduce_motion: bool) -> Self {
        if !self.enabled || reduce_motion {
            self.wobble = false;
            self.minimize = Minimize::Off;
            self.maximize = Maximize::Off;
        }
        if !self.enabled {
            self.opacity = 100;
        }
        self
    }
}

pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn spring_travel(t: f64) -> f64 {
    1. - (1. - 2. * t.clamp(0., 0.5)).powi(2)
}

/// Settle after a 5% overshoot and a smaller rebound. The inward movement
/// stays visible even when the output clips the first peak on maximize.
/// Velocity is zero at both turning points and at the final client bounds.
pub fn spring_ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    if t < 0.5 {
        1.05 * spring_travel(t)
    } else if t < 0.75 {
        1.05 - 0.08 * ease((t - 0.5) * 4.)
    } else {
        0.97 + 0.03 * ease((t - 0.75) * 4.)
    }
}

/// A small utility restored from a very large maximized area should
/// never collapse to a sliver. Cap the overshoot at 10% of its final size.
pub fn resize_spring(t: f64, from: (i32, i32), to: (i32, i32)) -> f64 {
    let mut amplitude = 1.0_f64;
    for (start, end) in [(from.0, to.0), (from.1, to.1)] {
        if start > end {
            amplitude =
                amplitude.min(2. * f64::from(end.max(0)) / (f64::from(start) - f64::from(end)));
        }
    }
    let travel = spring_travel(t);
    travel + (spring_ease(t) - travel) * amplitude
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Spring {
    previous: Option<(Instant, (f64, f64))>,
    lag: (f64, f64),
    velocity: (f64, f64),
}

impl Spring {
    /// Never keep a frame clock alive for imperceptible subpixel motion.
    pub fn active(&self) -> bool {
        self.lag != (0.0, 0.0) || self.velocity != (0.0, 0.0)
    }

    /// The grab point follows the pointer exactly. This spring represents
    /// only the free edge of the window. Sample it at presentation times or
    /// at input events. A stationary pointer will let it settle on its own.
    pub fn step(&mut self, now: Instant, pointer: (f64, f64), prefs: Effects) -> (f64, f64) {
        if !prefs.wobble || !prefs.enabled || !pointer.0.is_finite() || !pointer.1.is_finite() {
            *self = Self::default();
            return self.lag;
        }
        let Some((last, old)) = self.previous.replace((now, pointer)) else {
            return self.lag;
        };
        let seconds = now.saturating_duration_since(last).as_secs_f64();
        if seconds > 0.25 {
            // A suspended session or a single long-held click is not a fling.
            self.lag = (0.0, 0.0);
            self.velocity = (0.0, 0.0);
        }
        let dx = pointer.0 - old.0;
        let dy = pointer.1 - old.1;
        if dx == 0.0 && dy == 0.0 && !self.active() {
            return self.lag;
        }

        // Exact underdamped oscillator over two half-steps. Center the
        // pointer displacement in the interval, so a 120 Hz drag has the
        // same apparent weight as a 60 Hz drag. No Euler instability on a
        // dropped frame, no simulation thread and no per-frame allocation.
        const RATE: f64 = 24.0;
        let decay = RATE * (0.28 + 0.0066 * f64::from(prefs.damping.min(100)));
        let frequency = (RATE * RATE - decay * decay).sqrt();
        let dt = if seconds > 0.25 { 0.0 } else { seconds * 0.5 };
        let attenuation = (-decay * dt).exp();
        let (sin, cos) = (frequency * dt).sin_cos();
        let a = attenuation * cos;
        let b = attenuation * sin / frequency;
        let advance = |x: f64, v: f64| {
            (
                a * x + b * (v + decay * x),
                a * v - b * (decay * v + RATE * RATE * x),
            )
        };
        let gain = f64::from(prefs.strength) * 0.0082;
        let axis = |lag: f64, speed: f64, delta: f64| {
            let (lag, speed) = advance(lag, speed);
            advance((lag - gain * delta).clamp(-48.0, 48.0), speed)
        };
        let (x, vx) = axis(self.lag.0, self.velocity.0, dx);
        let (y, vy) = axis(self.lag.1, self.velocity.1, dy);
        let length = x.hypot(y);
        if length < 0.15 && vx.hypot(vy) < 3.0 {
            self.lag = (0.0, 0.0);
            self.velocity = (0.0, 0.0);
        } else {
            let limit = 48.0 / length.max(48.0);
            self.lag = (x * limit, y * limit);
            self.velocity = (vx, vy);
        }
        self.lag
    }
}
