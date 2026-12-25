//! Turn a bounded subset of CSS animations into the same tracks as native SMIL.
//! This runs once on import. The frame loop only sees numeric/color tracks,
//! never CSS selectors, JavaScript, a browser engine or a second clock.
//!
//! The caller checks the SVG safety policy both before and after expansion.
//! This module copies untouched XML verbatim and escapes replacement text.

mod rules;
mod syntax;
mod timing;
mod transform;

#[cfg(test)]
mod tests;

use roxmltree::{Document, Node, ParsingOptions};
use rules::{Sheet, Style};
use std::ops::Range;
use timing::Timing;

type Result<T> = std::result::Result<T, String>;
const MIB: usize = 1024 * 1024;

/// Share the same comment and nesting rules with the SVG reference checker.
/// In particular it must see resource references before animation rules are
/// removed, even if this document has no keyframes at all.
pub(super) fn checked_text(input: &str) -> Result<std::borrow::Cow<'_, str>> {
    let clean = syntax::comments(input)?;
    syntax::split(&clean, '}')?;
    Ok(clean)
}

/// Keep source ranges stable until all matches are known. Expanding a group
/// first must not shift any child element's offsets.
struct Edits {
    items: Vec<(Range<usize>, String)>,
    size: usize,
    tracks: usize,
}

impl Edits {
    fn replace(&mut self, range: Range<usize>, text: String) -> Result<()> {
        self.size = self
            .size
            .checked_sub(range.len())
            .ok_or("Overlapping SVG style edits")?
            + text.len();
        if self.size > 3 * MIB {
            return Err("Expanded SVG animation exceeds 3 MiB".into());
        }
        self.items.push((range, text));
        Ok(())
    }

    fn apply(mut self, svg: &str) -> Result<String> {
        self.items.sort_by_key(|(r, _)| r.start);
        let mut out = String::with_capacity(self.size);
        let mut cursor = 0;
        for (range, text) in self.items {
            out.push_str(
                svg.get(cursor..range.start)
                    .ok_or("Overlapping SVG style edits")?,
            );
            out.push_str(&text);
            cursor = range.end;
        }
        out.push_str(&svg[cursor..]);
        Ok(out)
    }
}

fn escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(super) fn expand(svg: &str) -> Result<String> {
    if svg.len() > 2 * MIB {
        return Err("SVG wallpaper exceeds 2 MiB".into());
    }
    let doc = Document::parse_with_options(
        svg,
        ParsingOptions {
            nodes_limit: 12_000,
            ..ParsingOptions::default()
        },
    )
    .map_err(|err| format!("Invalid SVG XML: {err}"))?;
    let mut css = Sheet::default();
    let mut edits = Edits {
        items: Vec::new(),
        size: svg.len(),
        tracks: 0,
    };

    // Pass one collects all style blocks, even those below the target in the
    // XML tree. Without animation syntax, leave other CSS entirely to librsvg.
    let elements = || doc.descendants().filter(Node::is_element);
    let mut blocks = Vec::new();
    let mut animated = false;
    for node in elements() {
        if let Some(inline) = node.attribute("style") {
            animated |= inline.to_ascii_lowercase().contains("animation");
        }
        match node.tag_name().name() {
            "style" => {
                let text = node
                    .children()
                    .filter(Node::is_text)
                    .filter_map(|n| n.text())
                    .collect::<String>();
                let lower = text.to_ascii_lowercase();
                animated |= lower.contains("animation") || lower.contains("@keyframes");
                blocks.push((node, text));
            }
            "animate" | "animateTransform" | "set" => edits.tracks += 1,
            _ => (),
        }
    }
    if !animated {
        return Ok(svg.to_owned());
    }
    for (node, text) in blocks {
        if let Some(kept) = css.collect(&text)? {
            if node.children().any(|n| n.is_element()) || node.has_attribute("media") {
                return Err(
                    "Use plain SVG style blocks without nested elements or media conditions".into(),
                );
            }
            let start = opening_end(svg, node)?;
            let close = svg[node.range()]
                .rfind("</")
                .ok_or("Missing style end tag")?;
            edits.replace(start..node.range().start + close, escape(&kept))?;
        }
    }
    css.prepare();

    // Pass two applies the cascade separately to each eligible target.
    let mut budget = 32 * MIB;
    for node in elements() {
        if matches!(
            node.tag_name().name(),
            "style" | "animate" | "animateTransform" | "set" | "title" | "desc"
        ) {
            continue;
        }
        let mut inline = rules::Props::new();
        if let Some(attr) = node.attribute_node("style") {
            let (values, keep) = rules::declarations(&syntax::comments(attr.value())?)?;
            inline = values;
            if let Some(rest) = keep {
                edits.replace(attr.range(), format!(r#"style="{}""#, escape(&rest)))?;
            }
        }
        let style = css.style(node, &inline, &mut budget)?;
        let Some((name, clock)) = Timing::read(&style)? else {
            continue;
        };
        let frames = css
            .frames
            .get(name)
            .ok_or("CSS animation refers to a missing @keyframes definition")?;
        let start = opening_end(svg, node)?;
        let raw = &svg[node.range().start..start];
        let tag = raw[1..]
            .split([' ', '\n', '\r', '\t', '/', '>'])
            .next()
            .unwrap_or("");
        if tag.is_empty() || tag.len() > 256 {
            return Err("Invalid animation target name".into());
        }
        let namespace = tag.find(':').map_or("", |i| &tag[..=i]);
        let mut children = String::new();
        for (key, stops) in frames {
            edits.tracks += 1 + usize::from(clock.backwards && clock.delay > 0.);
            if edits.tracks > 96 {
                return Err("Use at most 96 SVG animation tracks".into());
            }
            children.push_str(&track(node, &style, &clock, key, stops, namespace)?);
            if children.len() > 3 * MIB {
                return Err("Expanded SVG animation exceeds 3 MiB".into());
            }
        }
        if raw.ends_with("/>") {
            edits.replace(start - 2..start, format!(">{children}</{tag}>"))?;
        } else {
            edits.replace(start..start, children)?;
        }
    }
    edits.apply(svg)
}

/// A '>' inside a quoted XML attribute does not close the element. Only
/// inspect an opening tag, even when the animated group is deeply nested.
fn opening_end(svg: &str, node: Node<'_, '_>) -> Result<usize> {
    let mut quote = None;
    for (i, c) in svg[node.range()].char_indices() {
        match quote {
            Some(end) if c == end => quote = None,
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None if c == '>' => return Ok(node.range().start + i + 1),
            _ => (),
        }
    }
    Err("Missing SVG opening tag".into())
}

fn track(
    node: Node<'_, '_>,
    style: &Style<'_>,
    clock: &Timing,
    key: &str,
    stops: &[(f64, String)],
    namespace: &str,
) -> Result<String> {
    let mut times: Vec<_> = stops.iter().map(|(time, _)| *time).collect();
    let mut values: Vec<_> = stops.iter().map(|(_, value)| value.clone()).collect();
    if times.first() != Some(&0.) || times.last() != Some(&1.) {
        // CSS supplies any missing endpoint from the underlying presentation
        // value. This also makes the common "to { transform: rotate(1turn) }"
        // shorthand work on an initially untransformed shape.
        let base = style
            .get(key)
            .copied()
            .or_else(|| node.attribute(key))
            .unwrap_or(match key {
                "transform" | "stroke" => "none",
                "fill" | "color" | "stop-color" => "black",
                "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "stroke-width" => {
                    "1"
                }
                "font-size" => "16",
                _ => "0",
            });
        if base.len() > 8192 {
            return Err("Oversized underlying CSS value".into());
        }
        if times.first() != Some(&0.) {
            times.insert(0, 0.);
            values.insert(0, base.to_owned());
        }
        if times.last() != Some(&1.) {
            times.push(1.);
            values.push(base.to_owned());
        }
    }
    let kind = if key == "transform" {
        transform::normalize(node, style, &mut values)?
    } else {
        for value in &mut values {
            *value = normalize(key, value)?;
        }
        None
    };
    if values.iter().any(|s| s.len() > 8192) {
        return Err("Oversized CSS animation value".into());
    }
    let attrs = clock.arrange(&mut times, &mut values)?;
    let mut out = String::new();
    if clock.backwards && clock.delay > 0. {
        // A set that ends at the first sample implements CSS backwards fill
        // without making the initial delay part of every repeated cycle.
        let first = kind.map_or_else(
            || values[0].clone(),
            |kind| format!("{kind}({})", values[0]),
        );
        out.push_str(&format!(
            r#"<{namespace}set attributeName="{key}" to="{}" dur="{}s"/>"#,
            escape(&first),
            clock.delay
        ));
    }
    let tag = kind.map_or_else(
        || "animate".to_owned(),
        |kind| format!(r#"animateTransform type="{kind}""#),
    );
    out.push_str(&format!(
        r#"<{namespace}{tag} attributeName="{key}" values="{}" {attrs}/>"#,
        escape(&values.join(";"))
    ));
    Ok(out)
}

fn normalize(key: &str, value: &str) -> Result<String> {
    if matches!(key, "color" | "fill" | "stroke" | "stop-color") {
        // The SMIL color parser checks the actual color. No other functions,
        // arbitrary CSS declarations or paint-server URLs pass through.
        let value = value.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        let valid_function = value.split_once('(').is_none_or(|(name, args)| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "rgb" | "rgba" | "hsl" | "hsla"
            ) && !args.contains('(')
                && args.ends_with(')')
        });
        if valid_function
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"#(),.% +-/".contains(&c))
        {
            return Ok(value);
        }
        return Err("Use named, hex, RGB or HSL colors in CSS keyframes".into());
    }
    if let Some(n) = value.strip_suffix('%') {
        let n = syntax::number(n)?;
        return if key.ends_with("opacity") {
            Ok((n / 100.).to_string())
        } else {
            Ok(format!("{n}%"))
        };
    }
    Ok(syntax::number(value.strip_suffix("px").unwrap_or(value))?.to_string())
}
