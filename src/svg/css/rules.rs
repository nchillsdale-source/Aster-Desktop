//! Collect CSS keyframes and match animation declarations to SVG elements.
//! Sort by specificity, preserving document order for ties. Leave decorative
//! rules with unsupported selectors for librsvg to render.
//!
//! Keep selector work bounded across the whole document. A rule that is
//! cheap to match once can still be expensive across thousands of nodes.

use super::{
    syntax::{self, block, identifier, number, split},
    timing, Result,
};
use roxmltree::Node;
use std::{collections::BTreeMap, rc::Rc};

pub(super) type Style<'a> = BTreeMap<&'a str, &'a str>;
pub(super) type Props = BTreeMap<String, String>;
pub(super) type Frames = BTreeMap<String, Vec<(f64, String)>>;

#[derive(Default)]
pub(super) struct Sheet {
    rules: Vec<(Selector, Rc<Props>)>,
    pub frames: BTreeMap<String, Frames>,
    stop_bytes: usize,
}

struct Selector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

impl Selector {
    fn parse(text: &str) -> Option<Self> {
        let mut selector = Self {
            tag: None,
            id: None,
            classes: Vec::new(),
        };
        let end = text.find(['.', '#']).unwrap_or(text.len());
        let tag = &text[..end];
        if !tag.is_empty() && tag != "*" {
            if !identifier(tag) {
                return None;
            }
            selector.tag = Some(tag.to_owned());
        }
        let mut tail = &text[end..];
        while !tail.is_empty() {
            let (kind, rest) = tail.split_at(1);
            let end = rest.find(['.', '#']).unwrap_or(rest.len());
            let token = &rest[..end];
            if !identifier(token) {
                return None;
            }
            match kind {
                "#" if selector.id.is_none() => selector.id = Some(token.to_owned()),
                "." if selector.classes.len() < 8 => selector.classes.push(token.to_owned()),
                _ => return None,
            }
            tail = &rest[end..];
        }
        Some(selector)
    }

    fn rank(&self) -> (bool, usize, bool) {
        (self.id.is_some(), self.classes.len(), self.tag.is_some())
    }

    fn matches(&self, node: Node<'_, '_>) -> bool {
        self.tag
            .as_deref()
            .is_none_or(|tag| node.tag_name().name() == tag)
            && self
                .id
                .as_deref()
                .is_none_or(|id| node.attribute("id") == Some(id))
            && self.classes.iter().all(|class| {
                node.attribute("class")
                    .is_some_and(|list| list.split_ascii_whitespace().any(|c| c == class))
            })
    }
}

/// Keep just the properties needed to calculate animation timing, starting
/// values and pivots. Other declarations remain in the static stylesheet.
pub(super) fn declarations(css: &str) -> Result<(Props, Option<String>)> {
    let mut props = Props::new();
    let mut kept = String::new();
    let mut changed = false;
    for raw in split(css, ';')? {
        let Some((key, value)) = raw.split_once(':') else {
            if raw.starts_with("animation") {
                return Err("Missing colon in CSS animation declaration".into());
            }
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if key == "animation" || key.starts_with("animation-") {
            if value.len() > 1024 || value.contains('!') || split(value, ',')?.len() != 1 {
                return Err("Use one CSS animation per element without !important".into());
            }
            timing::declare(&mut props, &key, value)?;
            changed = true;
        } else {
            if supported(&key) || matches!(key.as_str(), "transform-origin" | "transform-box") {
                props.insert(key, value.to_owned());
            }
            kept.push_str(raw);
            kept.push(';');
        }
    }
    Ok((props, changed.then_some(kept)))
}

fn supported(key: &str) -> bool {
    matches!(
        key,
        "transform"
            | "opacity"
            | "fill"
            | "stroke"
            | "color"
            | "stop-color"
            | "fill-opacity"
            | "stroke-opacity"
            | "stop-opacity"
            | "stroke-width"
            | "stroke-dashoffset"
            | "offset"
            | "r"
            | "rx"
            | "ry"
            | "cx"
            | "cy"
            | "x"
            | "y"
            | "width"
            | "height"
            | "font-size"
            | "letter-spacing"
    )
}

impl Sheet {
    /// Return a replacement only when this block actually contains animation
    /// syntax. A static style tag then keeps even its original XML formatting.
    pub fn collect(&mut self, raw: &str) -> Result<Option<String>> {
        let css = syntax::comments(raw)?;
        let mut kept = String::new();
        let mut changed = false;
        for rule in split(&css, '}')? {
            let lower = rule.to_ascii_lowercase();
            let animated = lower.contains("animation") || lower.contains("@keyframes");
            if rule.starts_with('@') && !animated {
                kept.push_str(rule);
                continue;
            }
            let (head, body) = block(rule)?;
            if head
                .split_ascii_whitespace()
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("@keyframes"))
            {
                let name = head["@keyframes".len()..].trim();
                if !identifier(name) || self.frames.len() >= 96 {
                    return Err("Use up to 96 simple CSS keyframe names".into());
                }
                let frames = self.keyframes(body)?;
                self.frames.insert(name.to_owned(), frames);
                changed = true;
                continue;
            }
            if animated && (head.starts_with('@') || body.contains('{')) {
                return Err("Use top-level @keyframes and simple animation rules".into());
            }
            let (values, static_css) = declarations(body)?;
            if !values.is_empty() {
                let props = Rc::new(values);
                for raw in split(head, ',')? {
                    if let Some(selector) = Selector::parse(raw) {
                        if self.rules.len() >= 256 {
                            return Err("Use at most 256 CSS selectors for animated artwork".into());
                        }
                        self.rules.push((selector, props.clone()));
                    } else if static_css.is_some() {
                        return Err("Target CSS animations with an element, .class or #id".into());
                    }
                }
            }
            if let Some(rest) = static_css {
                changed = true;
                if !rest.is_empty() {
                    kept.push_str(head);
                    kept.push('{');
                    kept.push_str(&rest);
                    kept.push('}');
                }
            } else {
                kept.push_str(rule);
            }
        }
        Ok(changed.then_some(kept))
    }

    fn keyframes(&mut self, css: &str) -> Result<Frames> {
        let mut tracks = Frames::new();
        for rule in split(css, '}')? {
            let (stops, body) = block(rule)?;
            let declarations = split(body, ';')?;
            for offset in split(stops, ',')? {
                let time = match offset.to_ascii_lowercase().as_str() {
                    "from" => 0.,
                    "to" => 1.,
                    _ => {
                        number(
                            offset
                                .strip_suffix('%')
                                .ok_or("Use percentages in @keyframes")?,
                        )? / 100.
                    }
                };
                if !(0.0..=1.).contains(&time) {
                    return Err("Keyframe stops must be between 0% and 100%".into());
                }
                for raw in &declarations {
                    let (key, value) = raw
                        .split_once(':')
                        .ok_or("Malformed CSS keyframe property")?;
                    let key = key.trim().to_ascii_lowercase();
                    let value = value.trim();
                    if !supported(&key) {
                        return Err("Unsupported CSS keyframe property. Try opacity, fill, stroke or transform".into());
                    }
                    self.stop_bytes += value.len() + 32;
                    if value.is_empty() || value.len() > 8192 || self.stop_bytes > 2 * 1024 * 1024 {
                        return Err("CSS keyframe values are empty or too large".into());
                    }
                    let track = tracks.entry(key).or_default();
                    if let Some(stop) = track.iter_mut().find(|stop| stop.0 == time) {
                        // Later declarations win at a repeated percentage.
                        stop.1 = value.to_owned();
                    } else {
                        if track.len() >= 256 {
                            return Err("Use at most 256 stops per animation".into());
                        }
                        track.push((time, value.to_owned()));
                    }
                }
            }
        }
        if tracks.is_empty() {
            return Err("Empty CSS keyframes".into());
        }
        for track in tracks.values_mut() {
            track.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        Ok(tracks)
    }

    pub fn prepare(&mut self) {
        // Stable sorting resolves equal specificity in document order.
        self.rules.sort_by_key(|(selector, _)| selector.rank());
    }

    pub fn style<'a>(
        &'a self,
        node: Node<'_, '_>,
        inline: &'a Props,
        budget: &mut usize,
    ) -> Result<Style<'a>> {
        // Repeating a very long class list on many nodes can otherwise turn a
        // small source document into an unbounded amount of selector work.
        let work = self.rules.len() * (1 + node.attribute("class").map_or(0, str::len));
        *budget = budget
            .checked_sub(work)
            .ok_or("Too many CSS selector comparisons")?;
        let mut style = Style::new();
        for (selector, props) in &self.rules {
            if selector.matches(node) {
                style.extend(props.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            }
        }
        style.extend(inline.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        Ok(style)
    }
}
