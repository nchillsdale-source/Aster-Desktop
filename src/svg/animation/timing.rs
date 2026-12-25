//! Map elapsed document time to a SMIL keyframe interval in two steps.
//! `Clock` applies the start, repeat and fill rules. `Segments` locates the
//! surrounding values and applies the track's easing or discrete step.
//!
//! Keep these calculations separate so a track can freeze partway through a
//! repeat without changing how its keyframes interpolate.

use super::{checked, entries, Value, MAX_NUMBER};
use roxmltree::Node;

pub(super) struct Clock {
    begin: f64,
    duration: f64,
    end: f64,
    freeze: bool,
}

impl Clock {
    pub(super) fn parse(node: Node<'_, '_>) -> Result<Self, String> {
        let begin = seconds(node.attribute("begin").unwrap_or("0"))?;
        let duration = span(node.attribute("dur").unwrap_or("indefinite"))?;
        let repeat_duration = node.attribute("repeatDur").map(span).transpose()?;
        let count = match node.attribute("repeatCount") {
            Some("indefinite") => f64::INFINITY,
            Some(value) => positive(finite(value)?)?,
            // repeatDur alone can run for more than a single iteration.
            None if repeat_duration.is_some() => f64::INFINITY,
            None => 1.0,
        };
        let active = (duration * count).min(repeat_duration.unwrap_or(f64::INFINITY));
        let end = match node.attribute("end") {
            None | Some("indefinite") => begin + active,
            Some(value) => seconds(value)?.min(begin + active),
        };
        if end <= begin || node.attribute("min").is_some() || node.attribute("max").is_some() {
            return Err("Invalid or unsupported SVG duration bounds".into());
        }
        let freeze = match node.attribute("fill").unwrap_or("remove") {
            "remove" => false,
            "freeze" => true,
            _ => return Err("Animation fill must be remove or freeze".into()),
        };
        Ok(Self {
            begin,
            duration,
            end,
            freeze,
        })
    }

    pub(super) fn settles_at(&self, constant: bool) -> f64 {
        // A permanent, constant effect only needs a frame at its start.
        // A temporary one still needs a frame when it disappears.
        if (constant || self.duration.is_infinite()) && (self.freeze || self.end.is_infinite()) {
            self.begin
        } else {
            self.end
        }
    }

    pub(super) fn progress(&self, seconds: f64) -> Option<f64> {
        let ended = super::reached(seconds, self.end);
        if !seconds.is_finite() || seconds < self.begin || (ended && !self.freeze) {
            return None;
        }
        if self.duration.is_infinite() {
            return Some(0.0);
        }
        let sample = if ended { self.end } else { seconds };
        let turns = (sample - self.begin) / self.duration;
        if !turns.is_finite() {
            return None;
        }
        // A whole iteration ends at 100% if frozen. The same boundary
        // inside an active repeat starts the next iteration at 0%.
        let whole = (turns - turns.round()).abs() <= 4.0 * f64::EPSILON * turns.abs();
        if whole {
            Some(if ended { 1.0 } else { 0.0 })
        } else {
            Some(turns.fract())
        }
    }
}

fn span(value: &str) -> Result<f64, String> {
    if value.trim() == "indefinite" {
        Ok(f64::INFINITY)
    } else {
        positive(seconds(value)?)
    }
}

fn positive(value: f64) -> Result<f64, String> {
    if (1e-9..=MAX_NUMBER).contains(&value) {
        Ok(value)
    } else {
        Err("Animation duration or repeat count is out of range".into())
    }
}

fn finite(value: &str) -> Result<f64, String> {
    checked(value)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= MAX_NUMBER)
        .ok_or_else(|| "Expected a finite animation number".into())
}

/// Event-, access-key- and script-driven start times do not belong to the
/// wallpaper timeline. Only ordinary offsets and SMIL clock values work.
fn seconds(input: &str) -> Result<f64, String> {
    let input = checked(input)?;
    let sign = if input.starts_with('-') { -1.0 } else { 1.0 };
    let input = input.strip_prefix(['-', '+']).unwrap_or(input).trim_start();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let decimal = |s: &str| {
        if s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            finite(s)
        } else {
            Err("Expected a clock offset, such as 250ms or 1.5s".into())
        }
    };
    let amount = if let Some((prefix, sec)) = input.rsplit_once(':') {
        let (hours, minutes) = match prefix.split_once(':') {
            Some((h, m)) if digits(h) => (finite(h)?, m),
            _ => (0.0, prefix),
        };
        if !digits(minutes) || minutes.len() != 2 || sec.split('.').next().unwrap_or("").len() != 2
        {
            return Err("Expected [hours:]mm:ss in animation time".into());
        }
        let m = finite(minutes)?;
        let s = decimal(sec)?;
        if m >= 60.0 || s >= 60.0 {
            return Err("Clock minutes or seconds exceed 59".into());
        }
        hours * 3600.0 + m * 60.0 + s
    } else {
        let (number, scale) = [("ms", 0.001), ("min", 60.0), ("h", 3600.0), ("s", 1.0)]
            .into_iter()
            .find_map(|(unit, scale)| input.strip_suffix(unit).map(|v| (v, scale)))
            .unwrap_or((input, 1.0));
        decimal(number)? * scale
    };
    if amount > MAX_NUMBER {
        return Err("Animation time is out of range".into());
    }
    Ok(amount * sign)
}

pub(super) struct Segments {
    times: Vec<f64>,
    discrete: bool,
    splines: Vec<[f64; 4]>,
}

impl Segments {
    pub(super) fn parse(node: Node<'_, '_>, values: &[Value]) -> Result<Self, String> {
        let mode = node.attribute("calcMode").unwrap_or("linear");
        if !matches!(mode, "discrete" | "linear" | "paced" | "spline") {
            return Err("Unknown SMIL calculation mode".into());
        }
        // SVG strings, e.g. visibility, have no intermediate numeric value.
        let discrete = mode == "discrete" || values.iter().any(|v| matches!(v, Value::Keyword(_)));
        let count = values.len();
        let mut times = vec![0.0];
        if !discrete {
            let mut distance = 0.0;
            for pair in values.windows(2) {
                distance += pair[0].distance(&pair[1])?;
                times.push(distance);
            }
            if mode == "paced" && distance > 0.0 {
                for time in &mut times {
                    *time /= distance;
                }
                return Ok(Self {
                    times,
                    discrete,
                    splines: Vec::new(),
                });
            }
        }
        if let Some(input) = node.attribute("keyTimes").filter(|_| mode != "paced") {
            times = entries(input)?
                .into_iter()
                .map(finite)
                .collect::<Result<_, _>>()?;
            if times.len() != count
                || times[0] != 0.0
                || times
                    .windows(2)
                    .any(|pair| pair[0] > pair[1] || pair[1] > 1.0)
                || (!discrete && count > 1 && times[count - 1] != 1.0)
            {
                return Err("keyTimes must match the values and increase from 0 to 1".into());
            }
        } else {
            // A discrete sequence holds all n values for equal intervals.
            // Continuous interpolation connects them with n-1 intervals.
            let denominator = if discrete { count } else { (count - 1).max(1) } as f64;
            times = (0..count).map(|n| n as f64 / denominator).collect();
        }
        let mut splines = Vec::new();
        if mode == "spline" && !discrete {
            let input = node
                .attribute("keySplines")
                .ok_or("Missing keySplines for spline animation")?;
            for piece in entries(input)? {
                let mut parts = piece
                    .split(|c: char| c.is_ascii_whitespace() || c == ',')
                    .filter(|s| !s.is_empty());
                let mut curve = [0.0; 4];
                for coordinate in &mut curve {
                    *coordinate = finite(parts.next().ok_or("Missing keySpline coordinate")?)?;
                    if !(0.0..=1.0).contains(coordinate) {
                        return Err("keySpline coordinates must be in 0..1".into());
                    }
                }
                if parts.next().is_some() {
                    return Err("Each keySpline requires exactly four coordinates".into());
                }
                splines.push(curve);
            }
            if splines.len() + 1 != count {
                return Err("Use one keySpline per interval".into());
            }
        }
        Ok(Self {
            times,
            discrete,
            splines,
        })
    }

    pub(super) fn position(&self, progress: f64) -> (usize, f64) {
        // Equal keyTimes express a jump. Selecting the last key at this time
        // also avoids division by zero on a zero-length segment.
        let index = self
            .times
            .partition_point(|t| *t <= progress)
            .saturating_sub(1);
        if self.discrete || index + 1 == self.times.len() {
            return (index, 0.0);
        }
        let start = self.times[index];
        let t = (progress - start) / (self.times[index + 1] - start);
        let blend = self.splines.get(index).map_or(t, |curve| ease(t, *curve));
        (index, blend)
    }
}

fn ease(time: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    if time == 0.0 || time == 1.0 || (x1 == y1 && x2 == y2) {
        return time;
    }
    // A cubic Bezier parameter is not elapsed time. Invert its monotone x
    // coordinate first, then read the y coordinate. Bisection also handles
    // curves with flat tangents, with fixed work per sample.
    let cubic = |t: f64, a, b| {
        let s = 1.0 - t;
        t * (3.0 * s * s * a + 3.0 * s * t * b + t * t)
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..25 {
        let t = (low + high) * 0.5;
        if cubic(t, x1, x2) < time {
            low = t;
        } else {
            high = t;
        }
    }
    cubic((low + high) * 0.5, y1, y2)
}
