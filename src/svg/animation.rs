//! Compile SMIL attributes into tracks the wallpaper player can sample at
//! any document time. A track owns its timing and parsed values. The scene
//! owns the XML target that receives the sampled text.
//!
//! Sampling needs no mutable DOM or previous frame. The desktop can skip
//! hidden frames and resume at the current time without replaying them.

mod color;
mod numeric;
mod timing;

use super::affine;
use cairo::Matrix;
use numeric::Numbers;
use roxmltree::Node;
use timing::{Clock, Segments};

const MAX_FRAMES: usize = 256;
const MAX_VALUE_BYTES: usize = 8192;
const MAX_COMPONENTS: usize = 4096;
const MAX_NUMBER: f64 = 1_000_000_000.0;

pub(super) struct Track {
    clock: Clock,
    frames: Vec<Value>,
    segments: Segments,
    // The transform list is composed in SVG order. Appending the animated
    // part preserves the shape's original translation, scale or rotation.
    prefix: String,
}

/// Parse the fixed part of a layer once with the same grammar as SMIL.
pub(super) fn base_transform(input: &str) -> Option<Matrix> {
    let input = input.trim();
    if input.is_empty() || input == "none" {
        return Some(Matrix::identity());
    }
    let numbers = Numbers::parse("transform", None, input).ok()?;
    affine::compose(Matrix::identity(), &numbers.shape, numbers.data.into_iter())
}

impl Track {
    fn interval(&self, seconds: f64) -> Option<(&Value, &Value, f64)> {
        let progress = self.clock.progress(seconds)?;
        let (left, blend) = self.segments.position(progress);
        let from = &self.frames[left];
        // Discrete samples may have a different shape or component count
        // from their neighbors. Only interpolate continuous intervals.
        let to = if blend == 0. {
            from
        } else {
            &self.frames[left + 1]
        };
        Some((from, to, blend))
    }

    /// Cached layers use the numeric track directly. Keep the vector
    /// renderer's decimal precision without formatting or parsing text
    /// on every display refresh.
    pub(super) fn matrix_at(&self, seconds: f64, base: Matrix) -> Option<Matrix> {
        let (Value::Numbers(a), Value::Numbers(b), blend) = self.interval(seconds)? else {
            return None;
        };
        let initial = if self.prefix.is_empty() {
            Matrix::identity()
        } else {
            base
        };
        affine::compose(
            initial,
            &a.shape,
            a.interpolate(b, blend).map(numeric::rounded),
        )
    }

    pub(super) fn opacity_at(&self, seconds: f64) -> Option<f64> {
        let (Value::Numbers(a), Value::Numbers(b), blend) = self.interval(seconds)? else {
            return None;
        };
        a.interpolate(b, blend).next().map(numeric::rounded)
    }

    pub(super) fn at(&self, seconds: f64) -> Option<String> {
        let (from, to, blend) = self.interval(seconds)?;
        let mut output = self.prefix.clone();
        from.render(to, blend, &mut output);
        Some(output)
    }

    pub(super) fn settles_at(&self) -> f64 {
        self.clock.settles_at(self.frames.len() == 1)
    }
}

/// Three 100ms repeats can end one ULP beyond 0.3s. The renderer and
/// scheduler must agree about this boundary or a final change can be lost.
pub(super) fn reached(seconds: f64, end: f64) -> bool {
    seconds >= end || (end.is_finite() && (end - seconds).abs() <= 4.0 * f64::EPSILON * end.abs())
}

/// Parse only the supported declarative subset. In particular nothing
/// received here can cause a delayed load of an external image or script.
/// The document scanner separately validates the element and its target.
pub(super) fn sample(
    node: Node<'_, '_>,
    attribute: &str,
    base: Option<&str>,
) -> Result<Track, String> {
    let name = node.tag_name().name();
    let transform = matches!(attribute, "transform" | "gradientTransform");
    let kind = match name {
        "animateTransform" if transform => {
            Some(node.attribute("type").ok_or("Missing transform type")?)
        }
        "animate" | "set" => None,
        _ => return Err(format!("Unsupported {name} target")),
    };
    if node
        .attribute("attributeName")
        .is_some_and(|value| value != attribute)
        || node.attributes().any(|a| {
            // href (including xlink:href) can name a target already
            // resolved by the document scanner. It cannot change a URL.
            (a.name() == "href" && !local_fragment(a.value()))
                || a.name().starts_with("on")
                || a.value().chars().any(invalid_control)
        })
    {
        return Err("Unsafe animation target or event handler".into());
    }
    if node.attribute("accumulate").is_some_and(|v| v != "none") {
        return Err("Accumulating values across repeats is unsupported".into());
    }
    let additive = match node.attribute("additive").unwrap_or("replace") {
        "sum" if name != "set" => true,
        "replace" => false,
        _ => return Err("Invalid additive animation".into()),
    };
    let target = Target { attribute, kind };
    let clock = Clock::parse(node)?;
    let mut prefix = String::new();
    let mut frames = if name == "set" {
        vec![target.parse(node.attribute("to").ok_or("A set requires a to value")?)?]
    } else if let Some(values) = node.attribute("values") {
        // In SMIL a values list takes precedence over from, to and by.
        entries(values)?
            .into_iter()
            .map(|v| target.parse(v))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        let from = node
            .attribute("from")
            .map(|v| target.parse(v))
            .transpose()?;
        let to = node.attribute("to");
        let by = node.attribute("by");
        let mut end = target.parse(to.or(by).ok_or("An animation needs values, to or by")?)?;
        let start = match from {
            Some(v) => v,
            // A transform specified only by an offset is relative to the
            // original transform list. Its neutral sample is the identity.
            None if transform && (to.is_none() || additive) => end.identity()?,
            None => target.underlying(base, &end)?,
        };
        if to.is_none() && !(transform && node.attribute("from").is_none()) {
            end.add(&start)?;
        }
        vec![start, end]
    };

    let explicit_start = node.attribute("values").is_some() || node.attribute("from").is_some();
    let by_only = !explicit_start && node.attribute("to").is_none();
    if transform && (additive || by_only) {
        if let Some(base) = base.filter(|value| !value.trim().is_empty() && value.trim() != "none")
        {
            // Validate the original list before including it in replacements.
            Numbers::parse(attribute, None, checked(base)?)?;
            prefix.push_str(base.trim());
            prefix.push(' ');
        }
    } else if additive && explicit_start {
        let underlying = target.underlying(base, &frames[0])?;
        for frame in &mut frames {
            frame.add(&underlying)?;
        }
    }

    let segments = Segments::parse(node, &frames)?;
    Ok(Track {
        clock,
        frames,
        segments,
        prefix,
    })
}

/// Accept a single optional trailing separator, but never silently shift
/// keyframes around an empty entry. Limit allocation before collecting.
fn entries(input: &str) -> Result<Vec<&str>, String> {
    let input = input.trim();
    let input = input.strip_suffix(';').unwrap_or(input);
    let mut result = Vec::new();
    for entry in input.split(';') {
        if result.len() >= MAX_FRAMES {
            return Err("An SVG animation has more than 256 keyframes".into());
        }
        result.push(checked(entry)?);
    }
    Ok(result)
}

fn local_fragment(input: &str) -> bool {
    input
        .strip_prefix('#')
        .is_some_and(|id| !id.is_empty() && !id.chars().any(|c| c.is_whitespace() || c == '#'))
}

// XML preserves character references such as &#10; even in attributes.
// They are legal separators between path points and keyframe values.
fn invalid_control(ch: char) -> bool {
    ch.is_control() && !matches!(ch, '\t' | '\n' | '\r')
}

fn checked(input: &str) -> Result<&str, String> {
    if input.len() > MAX_VALUE_BYTES || input.chars().any(invalid_control) {
        return Err("Oversized animation value or control character".into());
    }
    let input = input.trim();
    if input.is_empty() {
        return Err("Empty animation value".into());
    }
    Ok(input)
}

struct Target<'a> {
    attribute: &'a str,
    kind: Option<&'a str>,
}

impl Target<'_> {
    fn parse(&self, input: &str) -> Result<Value, String> {
        let input = checked(input)?;
        // Text values are a fixed vocabulary. Never fall back to embedding
        // an arbitrary CSS string when numeric or color parsing fails.
        let keyword = match self.attribute {
            "visibility" => matches!(input, "visible" | "hidden" | "collapse" | "inherit"),
            "display" => matches!(
                input,
                "inline" | "block" | "inline-block" | "none" | "inherit"
            ),
            "fill" | "stroke" => matches!(input, "none" | "currentColor" | "inherit"),
            "color" | "stop-color" => matches!(input, "currentColor" | "inherit"),
            "stroke-dasharray" => input == "none",
            "letter-spacing" => input == "normal",
            _ => false,
        };
        if keyword {
            return Ok(Value::Keyword(input.to_owned()));
        }
        match self.attribute {
            "fill" | "stroke" | "color" | "stop-color" => color::parse(input).map(Value::Color),
            _ => Numbers::parse(self.attribute, self.kind, input).map(Value::Numbers),
        }
    }

    fn underlying(&self, base: Option<&str>, end: &Value) -> Result<Value, String> {
        if matches!(self.attribute, "transform" | "gradientTransform") {
            return match base.map(str::trim) {
                None | Some("none") => end.identity(),
                Some(value) => {
                    Numbers::parse(self.attribute, None, checked(value)?).map(Value::Numbers)
                }
            };
        }
        let value = match (base, self.attribute) {
            (Some(value), _) => value,
            (_, "fill" | "color" | "stop-color") => "black",
            (_, "stroke" | "stroke-dasharray") => "none",
            (_, "visibility") => "visible",
            (_, "display") => "inline",
            (
                _,
                "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "stroke-width",
            ) => "1",
            (_, "font-size") => "16",
            (_, "d" | "points" | "viewBox") => {
                return Err("This animation needs an explicit starting value".into())
            }
            _ => "0",
        };
        let mut start = self.parse(value)?;
        if let (Value::Numbers(start), Value::Numbers(end)) = (&mut start, end) {
            start.adopt_unit(end);
        }
        Ok(start)
    }
}

enum Value {
    Numbers(Numbers),
    Color([f64; 4]),
    Keyword(String),
}

impl Value {
    fn identity(&self) -> Result<Self, String> {
        match self {
            Self::Numbers(value) => Ok(Self::Numbers(value.identity()?)),
            _ => Err("Expected a numeric transform".into()),
        }
    }

    fn add(&mut self, other: &Self) -> Result<(), String> {
        match (self, other) {
            (Self::Numbers(a), Self::Numbers(b)) => a.add(b),
            (Self::Color(a), Self::Color(b)) => {
                for (channel, offset) in a.iter_mut().zip(b) {
                    *channel = (*channel + offset).clamp(0.0, 255.0);
                }
                Ok(())
            }
            _ => Err("Cannot add these animation values".into()),
        }
    }

    fn distance(&self, other: &Self) -> Result<f64, String> {
        let (a, b) = match (self, other) {
            (Self::Numbers(a), Self::Numbers(b)) if a.shape == b.shape => {
                (a.data.as_slice(), b.data.as_slice())
            }
            (Self::Color(a), Self::Color(b)) => (a.as_slice(), b.as_slice()),
            _ => {
                return Err(
                    "Animated values need matching units, transforms or path commands".into(),
                )
            }
        };
        Ok(a.iter()
            .zip(b)
            .map(|(a, b)| (b - a).powi(2))
            .sum::<f64>()
            .sqrt())
    }

    fn render(&self, next: &Self, fraction: f64, output: &mut String) {
        match self {
            Self::Keyword(word) => output.push_str(word),
            Self::Numbers(a) => {
                let b = match next {
                    Self::Numbers(b) => b,
                    _ => a,
                };
                a.render(b, fraction, output);
            }
            Self::Color(a) => {
                let b = match next {
                    Self::Color(b) => b,
                    _ => a,
                };
                color::render(a, b, fraction, output);
            }
        }
    }
}

#[cfg(test)]
mod tests;
