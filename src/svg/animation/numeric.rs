//! Split numeric SVG geometry into a validated shape and a flat vector of
//! components. Preserve separators in the shape so compact input like
//! `M10-5` still has two coordinates when the second value becomes positive.
//!
//! Each marker consumes exactly one component. Ordinary numbers use `@`.
//! Arc flags use `!` because the renderer must emit a Boolean for those
//! positions even between keyframes.

use super::{MAX_COMPONENTS, MAX_NUMBER};
use std::fmt::Write;

#[derive(Clone, Default)]
pub(super) struct Numbers {
    pub(super) shape: String,
    pub(super) data: Vec<f64>,
}

impl Numbers {
    pub(super) fn parse(attribute: &str, kind: Option<&str>, input: &str) -> Result<Self, String> {
        if !input.is_ascii() {
            return Err("Expected an SVG number".into());
        }
        match attribute {
            "transform" | "gradientTransform" => return Self::transform(kind, input),
            "d" => return Self::path(input),
            "points" | "viewBox" | "stroke-dasharray" | "stroke-dashoffset" | "opacity"
            | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "offset" | "x" | "y" | "x1"
            | "x2" | "y1" | "y2" | "cx" | "cy" | "r" | "rx" | "ry" | "fx" | "fy" | "fr"
            | "width" | "height" | "stroke-width" | "font-size" | "letter-spacing" => (),
            _ => return Err("Unsupported numeric animation attribute".into()),
        }
        let ratio = matches!(
            attribute,
            "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "offset"
        );
        let lengths = !matches!(attribute, "points" | "viewBox");
        let mut result = Self::default();
        let mut rest = input;
        loop {
            let mut value = number(&mut rest)?;
            let mut unit = "";
            if lengths {
                for suffix in ["%", "px", "em", "ex", "rem", "pt", "pc", "in", "cm", "mm"] {
                    if let Some(tail) = rest.strip_prefix(suffix) {
                        unit = suffix;
                        rest = tail;
                        break;
                    }
                }
            }
            if ratio && !unit.is_empty() {
                if unit != "%" {
                    return Err("Expected a unitless number or percentage".into());
                }
                value /= 100.0;
                unit = "";
            }
            if !result.data.is_empty() {
                result.shape.push(' ');
            }
            result.push(value, false)?;
            result.shape.push_str(unit);
            if rest.trim_start().is_empty() {
                break;
            }
            rest = separator(rest)?;
        }
        let count = result.data.len();
        let valid = match attribute {
            "points" => count.is_multiple_of(2),
            "viewBox" => count == 4 && result.data[2] > 0.0 && result.data[3] > 0.0,
            "stroke-dasharray" => result.data.iter().all(|n| *n >= 0.0),
            _ => count == 1,
        };
        if !valid {
            return Err("Invalid number of SVG coordinates or dimensions".into());
        }
        Ok(result)
    }

    fn push(&mut self, number: f64, flag: bool) -> Result<(), String> {
        if self.data.len() >= MAX_COMPONENTS {
            return Err("Too many components in an animation value".into());
        }
        self.data.push(number);
        self.shape.push(if flag { '!' } else { '@' });
        Ok(())
    }

    fn path(mut input: &str) -> Result<Self, String> {
        if !input.starts_with(['m', 'M']) {
            return Err("An animated path must start with a move command".into());
        }
        let mut path = Self::default();
        while !input.is_empty() {
            let mut command = input.as_bytes()[0] as char;
            let op = command.to_ascii_uppercase();
            let count = match op {
                'M' | 'L' | 'T' => 2,
                'H' | 'V' => 1,
                'S' | 'Q' => 4,
                'C' => 6,
                'A' => 7,
                'Z' => 0,
                _ => return Err("Unknown SVG path command".into()),
            };
            input = input[1..].trim_start();
            loop {
                path.shape.push(command);
                for i in 0..count {
                    if i > 0 {
                        path.shape.push(' ');
                        // Two arc flags and the following coordinate may be
                        // adjacent, as in A10 10 0 0110 10.
                        input = if op == 'A' && matches!(i, 4 | 5) {
                            optional_comma(input)
                        } else {
                            separator(input)?
                        };
                    }
                    let flag = op == 'A' && matches!(i, 3 | 4);
                    let value = if flag {
                        let value = match input.as_bytes().first() {
                            Some(b'0') => 0.0,
                            Some(b'1') => 1.0,
                            _ => return Err("Arc flags must be 0 or 1".into()),
                        };
                        input = &input[1..];
                        value
                    } else {
                        number(&mut input)?
                    };
                    if op == 'A' && i < 2 && value < 0.0 {
                        return Err("An arc radius cannot be negative".into());
                    }
                    path.push(value, flag)?;
                }
                let next = input.trim_start();
                if count == 0 || next.is_empty() || next.as_bytes()[0].is_ascii_alphabetic() {
                    input = next;
                    break;
                }
                input = separator(input)?;
                // Extra points after M/m are implicit line commands.
                command = match command {
                    'M' => 'L',
                    'm' => 'l',
                    other => other,
                };
            }
        }
        Ok(path)
    }

    fn transform(kind: Option<&str>, mut input: &str) -> Result<Self, String> {
        let mut result = Self::default();
        if let Some(kind) = kind {
            if kind == "matrix" {
                return Err("Use animate for an explicit matrix".into());
            }
            result.function(kind, input)?;
        } else {
            while !input.is_empty() {
                let (name, rest) = input.split_once('(').ok_or("Missing transform arguments")?;
                let (args, tail) = rest.split_once(')').ok_or("Unclosed SVG transform")?;
                result.function(name.trim(), args.trim())?;
                input = optional_comma(tail);
                if input.is_empty() && tail.trim_end().ends_with(',') {
                    return Err("Trailing transform separator".into());
                }
            }
        }
        Ok(result)
    }

    fn function(&mut self, name: &str, mut args: &str) -> Result<(), String> {
        let allowed: &[usize] = match name {
            "translate" | "scale" => &[1, 2],
            "rotate" => &[1, 3],
            "skewX" | "skewY" => &[1],
            "matrix" => &[6],
            _ => return Err("Unsupported SVG transform".into()),
        };
        if !self.shape.is_empty() {
            self.shape.push(' ');
        }
        self.shape.push_str(name);
        self.shape.push('(');
        let start = self.data.len();
        loop {
            self.push(number(&mut args)?, false)?;
            if args.trim_start().is_empty() {
                break;
            }
            args = separator(args)?;
            self.shape.push(' ');
        }
        if !allowed.contains(&(self.data.len() - start)) {
            return Err(format!("Invalid argument count for {name}"));
        }
        self.shape.push(')');
        Ok(())
    }

    /// Build a neutral transform without discarding a specified rotate center.
    pub(super) fn identity(&self) -> Result<Self, String> {
        let mut neutral = self.clone();
        let mut values = neutral.data.as_mut_slice();
        for part in self.shape.split_terminator(')') {
            let (name, args) = part.trim().split_once('(').ok_or("Expected a transform")?;
            let count = args.matches('@').count();
            let (current, next) = values.split_at_mut(count);
            match name {
                "matrix" => current.copy_from_slice(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
                "scale" => current.fill(1.0),
                "rotate" => current[0] = 0.0,
                _ => current.fill(0.0),
            }
            values = next;
        }
        Ok(neutral)
    }

    pub(super) fn adopt_unit(&mut self, target: &Self) {
        if self.data == [0.0] && self.shape == "@" && target.data.len() == 1 {
            self.shape.clone_from(&target.shape);
        }
    }

    pub(super) fn add(&mut self, other: &Self) -> Result<(), String> {
        if self.shape != other.shape || self.shape.contains('!') {
            return Err("Cannot add incompatible SVG values".into());
        }
        for (value, offset) in self.data.iter_mut().zip(&other.data) {
            *value += offset;
            if value.abs() > MAX_NUMBER {
                return Err("Animated sum is out of range".into());
            }
        }
        Ok(())
    }

    pub(super) fn interpolate<'a>(
        &'a self,
        next: &'a Self,
        fraction: f64,
    ) -> impl Iterator<Item = f64> + 'a {
        self.data
            .iter()
            .zip(&next.data)
            .map(move |(from, to)| from + (to - from) * fraction)
    }

    pub(super) fn render(&self, next: &Self, fraction: f64, output: &mut String) {
        let mut values = self.interpolate(next, fraction);
        for ch in self.shape.chars() {
            if !matches!(ch, '@' | '!') {
                output.push(ch);
                continue;
            }
            // Each marker was created together with exactly one component.
            let value = values.next().expect("validated numeric template");
            if ch == '!' {
                // SVG interpolates arc flags as booleans, treating any
                // nonzero intermediate value as true.
                output.push(if value == 0.0 { '0' } else { '1' });
            } else {
                decimal(value, output);
            }
        }
    }
}

pub(super) fn rounded(value: f64) -> f64 {
    (value * 1e8).round() / 1e8
}

pub(super) fn decimal(value: f64, output: &mut String) {
    // Bound the decimal expansion of tiny values and avoid -0 in path data.
    let rounded = rounded(value);
    if rounded == 0.0 {
        output.push('0');
    } else {
        let _ = write!(output, "{rounded}");
    }
}

fn optional_comma(input: &str) -> &str {
    let input = input.trim_start();
    input.strip_prefix(',').unwrap_or(input).trim_start()
}

fn separator(input: &str) -> Result<&str, String> {
    let next = optional_comma(input);
    if next.len() == input.len() && !input.starts_with(['+', '-', '.']) {
        return Err("Expected another coordinate or a separator".into());
    }
    Ok(next)
}

/// Consume one SVG number without allocating. An exponent requires at
/// least one digit, so a length such as 1em leaves the em unit intact.
fn number(input: &mut &str) -> Result<f64, String> {
    let bytes = input.as_bytes();
    let mut end = usize::from(input.starts_with(['+', '-']));
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            end = exponent;
            while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
        }
    }
    let value = input[..end]
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && n.abs() <= MAX_NUMBER)
        .ok_or("Expected a finite SVG number within range")?;
    *input = &input[end..];
    Ok(value)
}
