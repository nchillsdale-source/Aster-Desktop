//! Translate CSS playback direction into SMIL key times and values. Reverse
//! both the sample order and the easing curves on a backward pass.
//!
//! One alternating cycle spans two CSS passes. Adjust duration and repeat
//! count together so an odd number of passes stops at the correct endpoint.

use super::{
    rules::{Props, Style},
    syntax::{identifier, number, split},
    Result,
};

const NAME: &str = "animation-name";
const DURATION: &str = "animation-duration";
const DELAY: &str = "animation-delay";
const COUNT: &str = "animation-iteration-count";
const EASE: &str = "animation-timing-function";
const DIRECTION: &str = "animation-direction";
const FILL: &str = "animation-fill-mode";
const PLAY: &str = "animation-play-state";

fn seconds(text: &str) -> Result<f64> {
    if let Some(ms) = text.strip_suffix("ms") {
        Ok(number(ms)? / 1000.)
    } else if let Some(s) = text.strip_suffix('s') {
        number(s)
    } else {
        Err("Use seconds (2s) or milliseconds (500ms) for CSS animation times".into())
    }
}

/// Normalize shorthand into longhands *before* resolving specificity. A later
/// shorthand resets every omitted component to its CSS initial value.
pub(super) fn declare(props: &mut Props, key: &str, value: &str) -> Result<()> {
    if key != "animation" {
        if !matches!(
            key,
            NAME | DURATION | DELAY | COUNT | EASE | DIRECTION | FILL | PLAY
        ) {
            return Err("Unsupported CSS animation setting".into());
        }
        props.insert(key.to_owned(), value.to_owned());
        return Ok(());
    }

    let mut parts = std::collections::BTreeMap::new();
    for token in split(value, ' ')? {
        let key = match token {
            "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out" => EASE,
            "normal" | "reverse" | "alternate" | "alternate-reverse" => DIRECTION,
            "backwards" | "forwards" | "both" | "none" => FILL,
            "paused" | "running" => PLAY,
            _ if token.starts_with("cubic-bezier(") => EASE,
            _ if seconds(token).is_ok() => {
                if parts.contains_key(DURATION) {
                    DELAY
                } else {
                    DURATION
                }
            }
            _ if token == "infinite" || number(token).is_ok() => COUNT,
            _ if identifier(token) => NAME,
            _ => {
                return Err(
                    "Unsupported CSS timing. Try animation: pulse 2s linear infinite".into(),
                )
            }
        };
        if parts.insert(key, token).is_some() {
            return Err("Repeated setting in CSS animation shorthand".into());
        }
    }
    for (key, default) in [
        (NAME, "none"),
        (DURATION, "0s"),
        (DELAY, "0s"),
        (COUNT, "1"),
        (EASE, "ease"),
        (DIRECTION, "normal"),
        (FILL, "none"),
        (PLAY, "running"),
    ] {
        props.insert(
            key.to_owned(),
            parts.get(key).copied().unwrap_or(default).to_owned(),
        );
    }
    Ok(())
}

#[derive(Debug)]
pub(super) struct Timing {
    pub delay: f64,
    pub backwards: bool,
    reverse: bool,
    alternate: bool,
    duration: f64,
    repeats: Option<f64>,
    freeze: bool,
    curve: Option<[f64; 4]>,
}

impl Timing {
    pub fn read<'a>(style: &Style<'a>) -> Result<Option<(&'a str, Self)>> {
        let get = |key: &str| style.get(key).copied();
        let Some(name) = get(NAME).filter(|name| *name != "none") else {
            return Ok(None);
        };
        let duration = seconds(get(DURATION).unwrap_or("0s"))?;
        if duration <= 0. {
            return Err("Give the CSS animation a positive duration, for example 2s".into());
        }
        let delay = seconds(get(DELAY).unwrap_or("0s"))?;
        let repeats = match get(COUNT).unwrap_or("1") {
            "infinite" => None,
            s => {
                let n = number(s)?;
                if n <= 0. {
                    return Err("Use a positive CSS repeat count or infinite".into());
                }
                Some(n)
            }
        };
        let (alternate, reverse) = match get(DIRECTION).unwrap_or("normal") {
            "normal" => (false, false),
            "reverse" => (false, true),
            "alternate" => (true, false),
            "alternate-reverse" => (true, true),
            _ => return Err("Unsupported CSS animation direction".into()),
        };
        let (backwards, freeze) = match get(FILL).unwrap_or("none") {
            "none" => (false, false),
            "forwards" => (false, true),
            "backwards" => (true, false),
            "both" => (true, true),
            _ => return Err("Unsupported CSS animation fill mode".into()),
        };
        if get(PLAY).unwrap_or("running") != "running" {
            return Err("Set CSS animation-play-state to running".into());
        }
        let curve = match get(EASE).unwrap_or("ease") {
            "linear" => None,
            "ease" => Some([0.25, 0.1, 0.25, 1.]),
            "ease-in" => Some([0.42, 0., 1., 1.]),
            "ease-out" => Some([0., 0., 0.58, 1.]),
            "ease-in-out" => Some([0.42, 0., 0.58, 1.]),
            s => {
                let args = s
                    .strip_prefix("cubic-bezier(")
                    .and_then(|s| s.strip_suffix(')'))
                    .ok_or(
                        "Use linear, ease, ease-in, ease-out, ease-in-out or cubic-bezier timing",
                    )?;
                let values = args.split(',').map(number).collect::<Result<Vec<_>>>()?;
                if values.len() != 4 || !values.iter().all(|v| (0.0..=1.).contains(v)) {
                    return Err("Use four cubic-bezier coordinates between 0 and 1".into());
                }
                Some([values[0], values[1], values[2], values[3]])
            }
        };
        Ok(Some((
            name,
            Self {
                delay,
                backwards,
                reverse,
                alternate,
                duration,
                repeats,
                freeze,
                curve,
            },
        )))
    }

    /// Return shared SMIL attributes and arrange the values to match the
    /// transformed key times. A fractional repeat preserves odd pass counts.
    pub fn arrange(&self, times: &mut Vec<f64>, values: &mut Vec<String>) -> Result<String> {
        if times.len() > 256 || (self.alternate && times.len() > 128) {
            return Err("Use at most 256 keyframes or 128 alternating keyframes".into());
        }
        if self.reverse {
            times.reverse();
            for time in times.iter_mut() {
                *time = 1. - *time;
            }
            values.reverse();
        }
        let segments = times.len() - 1;
        let passes = if self.alternate {
            for time in times.iter_mut() {
                *time *= 0.5;
            }
            for i in (0..segments).rev() {
                times.push(1. - times[i]);
                values.push(values[i].clone());
            }
            2.
        } else {
            1.
        };
        let keys = times
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(";");
        let count = self
            .repeats
            .map(|n| (n / passes).to_string())
            .unwrap_or_else(|| "indefinite".into());
        let fill = if self.freeze { "freeze" } else { "remove" };
        let mut attrs = format!(
            r#"dur="{}s" begin="{}s" repeatCount="{count}" fill="{fill}" keyTimes="{keys}""#,
            self.duration * passes,
            self.delay
        );
        if let Some([x1, y1, x2, y2]) = self.curve {
            let forward = format!("{x1} {y1} {x2} {y2}");
            let reverse = format!("{} {} {} {}", 1. - x2, 1. - y2, 1. - x1, 1. - y1);
            let splines = (0..times.len() - 1)
                .map(|i| {
                    if (i >= segments) ^ self.reverse {
                        reverse.as_str()
                    } else {
                        forward.as_str()
                    }
                })
                .collect::<Vec<_>>()
                .join(";");
            attrs.push_str(&format!(r#" calcMode="spline" keySplines="{splines}""#));
        }
        Ok(attrs)
    }
}
