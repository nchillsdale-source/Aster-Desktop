//! Normalize CSS angles, lengths and pivots into SVG user coordinates.
//! The first nonempty transform supplies the function order for every stop,
//! including the identity functions needed to expand `none`.
//!
//! Use `animateTransform` for a compatible single function. Preserve a list
//! for compound transforms so the sampler can interpolate each operation.

use super::{rules::Style, syntax::number, Result};
use roxmltree::Node;

fn length(s: &str) -> Result<f64> {
    number(s.strip_suffix("px").unwrap_or(s))
        .map_err(|_| "Use pixel or unitless SVG lengths for CSS transforms".into())
}

fn angle(s: &str) -> Result<f64> {
    for (unit, factor) in [
        ("turn", 360.),
        ("grad", 0.9),
        ("rad", 180. / std::f64::consts::PI),
        ("deg", 1.),
    ] {
        if let Some(n) = s.strip_suffix(unit) {
            return Ok(number(n)? * factor);
        }
    }
    number(s)
}

fn arguments(s: &str) -> Vec<&str> {
    s.split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .collect()
}

fn bounds(node: Node<'_, '_>, mode: &str) -> Result<[f64; 4]> {
    let attr = |key| length(node.attribute(key).unwrap_or("0"));
    match mode {
        "view-box" | "border-box" => {
            let root = node.document().root_element();
            if let Some(view_box) = root.attribute("viewBox") {
                if let [x, y, w, h] = arguments(view_box).as_slice() {
                    return Ok([number(x)?, number(y)?, number(w)?, number(h)?]);
                }
            }
            if let (Some(w), Some(h)) = (root.attribute("width"), root.attribute("height")) {
                return Ok([0., 0., length(w)?, length(h)?]);
            }
            Err("A relative transform origin needs an SVG viewBox or explicit size".into())
        }
        "fill-box" | "content-box" => match node.tag_name().name() {
            "circle" | "ellipse" => {
                let (rx, ry) = if node.tag_name().name() == "circle" {
                    (attr("r")?, attr("r")?)
                } else {
                    (attr("rx")?, attr("ry")?)
                };
                Ok([attr("cx")? - rx, attr("cy")? - ry, rx * 2., ry * 2.])
            }
            "rect" | "image" => Ok([attr("x")?, attr("y")?, attr("width")?, attr("height")?]),
            _ => {
                Err("Use transform-box: view-box and an explicit origin for a group or path".into())
            }
        },
        _ => Err("Use transform-box: view-box or fill-box for CSS animation".into()),
    }
}

fn origin(node: Node<'_, '_>, style: &Style<'_>) -> Result<(f64, f64)> {
    let Some(text) = style
        .get("transform-origin")
        .copied()
        .or_else(|| node.attribute("transform-origin"))
    else {
        return Ok((0., 0.));
    };
    let (a, b) = match arguments(text).as_slice() {
        [a] if matches!(*a, "top" | "bottom") => ("center", *a),
        [a] => (*a, "center"),
        [a, b] if matches!(*a, "top" | "bottom") || matches!(*b, "left" | "right") => (*b, *a),
        [a, b] => (*a, *b),
        _ => return Err("Set transform-origin to one or two coordinates".into()),
    };
    let mode = style.get("transform-box").copied().unwrap_or("view-box");
    let [x, y, w, h] = if mode == "view-box" && length(a).is_ok() && length(b).is_ok() {
        [0.; 4]
    } else {
        bounds(node, mode)?
    };
    let coordinate = |token: &str, size: f64| -> Result<f64> {
        match token {
            "center" => Ok(size / 2.),
            "left" | "top" => Ok(0.),
            "right" | "bottom" => Ok(size),
            _ if token.ends_with('%') => Ok(number(&token[..token.len() - 1])? * size / 100.),
            _ => length(token),
        }
    };
    Ok((x + coordinate(a, w)?, y + coordinate(b, h)?))
}

struct Function {
    name: &'static str,
    args: String,
    identity: &'static str,
}

fn function(part: &str) -> Result<Function> {
    let (name, values) = part
        .trim()
        .split_once('(')
        .ok_or("Expected a CSS transform function")?;
    let args = arguments(values);
    let (name, args, identity) = match (name, args.as_slice()) {
        ("rotate" | "rotateZ", [a]) => ("rotate", angle(a)?.to_string(), "0"),
        ("skewX", [a]) => ("skewX", angle(a)?.to_string(), "0"),
        ("skewY", [a]) => ("skewY", angle(a)?.to_string(), "0"),
        ("translate" | "translateX", [x]) => ("translate", format!("{} 0", length(x)?), "0 0"),
        ("translateY", [y]) => ("translate", format!("0 {}", length(y)?), "0 0"),
        ("translate", [x, y]) => ("translate", format!("{} {}", length(x)?, length(y)?), "0 0"),
        ("scale", [n]) => ("scale", format!("{0} {0}", number(n)?), "1 1"),
        ("scaleX", [n]) => ("scale", format!("{} 1", number(n)?), "1 1"),
        ("scaleY", [n]) => ("scale", format!("1 {}", number(n)?), "1 1"),
        ("scale", [x, y]) => ("scale", format!("{} {}", number(x)?, number(y)?), "1 1"),
        _ => {
            return Err("Use matching 2D rotate, translate, scale, skewX or skewY functions".into())
        }
    };
    Ok(Function {
        name,
        args,
        identity,
    })
}

fn parse(text: &str) -> Result<Vec<Function>> {
    if text == "none" {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    let input = text
        .strip_suffix(')')
        .ok_or("Expected a CSS transform ending in ')'")?;
    for part in input.split(')') {
        if parts.len() >= 12 {
            return Err("Too many functions in one CSS transform".into());
        }
        parts.push(function(part)?);
    }
    Ok(parts)
}

pub(super) fn normalize(
    node: Node<'_, '_>,
    style: &Style<'_>,
    values: &mut [String],
) -> Result<Option<&'static str>> {
    if style.contains_key("transform") {
        return Err("Place the starting transform on the SVG element, outside static CSS".into());
    }
    let reference = values
        .iter()
        .find(|s| *s != "none")
        .ok_or("An animation cannot contain only transform: none")?;
    let template = parse(reference)?;
    let (x, y) = origin(node, style)?;
    let pivot = x != 0. || y != 0.;
    let single =
        template.len() == 1 && (!pivot || matches!(template[0].name, "rotate" | "translate"));
    for value in values {
        let funcs = parse(value)?;
        if !funcs.is_empty()
            && !funcs
                .iter()
                .map(|f| f.name)
                .eq(template.iter().map(|f| f.name))
        {
            return Err("Use matching transform functions at every CSS keyframe".into());
        }
        let mut text = String::new();
        for (i, f) in template.iter().enumerate() {
            // CSS 'none' expands into the identity for each function in the
            // other stops. This handles a to-only transform without guessing.
            let args = funcs.get(i).map_or(f.identity, |f| f.args.as_str());
            if single {
                text.push_str(args);
                if pivot && f.name == "rotate" {
                    text.push_str(&format!(" {x} {y}"));
                }
            } else {
                if i != 0 {
                    text.push(' ');
                }
                text.push_str(&format!("{}({args})", f.name));
            }
        }
        if pivot && !single {
            text = format!("translate({x} {y}) {text} translate({} {})", -x, -y);
        }
        *value = text;
    }
    Ok(single.then_some(template[0].name))
}
