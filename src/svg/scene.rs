//! Compile a declarative SVG into XML byte ranges and animation tracks.
//! Each sample rewrites the affected ranges to produce a static document
//! that librsvg can render. Preserve inline style precedence when a track
//! changes a presentation attribute.
//!
//! Compute the final active time during compilation so the player can stop
//! a finite animation without scanning every track on each tick.

use super::{
    animation::{self, Track},
    css, raster, validate, Fit,
};
use roxmltree::{Document, Node, ParsingOptions};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    ops::Range,
};

pub const MAX_BYTES: usize = 2 * 1024 * 1024;

pub struct Scene {
    pub(super) source: String,
    edits: Vec<Edit>,
    aspect: f64,
    // Zero for still artwork, infinity for a repeating scene. Compute
    // this once so playback never scans all tracks to decide when to stop.
    last_frame: f64,
}

struct Edit {
    range: Range<usize>,
    // An existing but empty value and a missing XML attribute can both
    // have an empty byte range. Only the latter needs a name and quotes.
    insert: bool,
    operation: Operation,
}

enum Operation {
    Remove,
    Attribute { key: String, tracks: Vec<Track> },
    // Presentation attributes also participate in the CSS cascade. Apply
    // active values together at the end of a single inline style attribute.
    Style(BTreeMap<String, Vec<Track>>),
}

fn parse(source: &str) -> Result<Document<'_>, String> {
    let doc = Document::parse_with_options(
        source,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 12_000,
            ..Default::default()
        },
    )
    .map_err(|err| format!("Invalid SVG. {err}"))?;
    validate::check(&doc)?;
    Ok(doc)
}

fn aspect_ratio(root: Node<'_, '_>) -> Result<f64, String> {
    let pair = if let Some(view) = root.attribute("viewBox") {
        let nums: Vec<_> = view
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|v| !v.is_empty())
            .take(5)
            .map(str::parse::<f64>)
            .collect::<Result<_, _>>()
            .map_err(|_| "Invalid SVG viewBox")?;
        let [x, y, w, h] = nums[..] else {
            return Err("SVG viewBox needs four numbers".into());
        };
        if !x.is_finite() || !y.is_finite() {
            return Err("Invalid SVG origin".into());
        }
        (w, h)
    } else {
        let px = |name| {
            root.attribute(name)
                .and_then(|s| s.trim().trim_end_matches("px").parse::<f64>().ok())
        };
        match (px("width"), px("height")) {
            (Some(w), Some(h)) => (w, h),
            _ => (16., 9.),
        }
    };
    let ratio = pair.0 / pair.1;
    if pair.0 <= 0. || pair.1 <= 0. || !(0.01..=100.).contains(&ratio) {
        return Err("Use an SVG with positive, ordinary wallpaper dimensions".into());
    }
    Ok(ratio)
}

fn presentation(key: &str) -> bool {
    matches!(
        key,
        "opacity"
            | "fill"
            | "stroke"
            | "color"
            | "stroke-width"
            | "fill-opacity"
            | "stroke-opacity"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stop-color"
            | "stop-opacity"
            | "visibility"
            | "display"
            | "font-size"
            | "letter-spacing"
    )
}

fn underlying<'a>(node: Node<'a, '_>, key: &str) -> Option<&'a str> {
    // Inline declarations take precedence over a presentation attribute.
    let value = node.attribute("style").and_then(|style| {
        style.rsplit(';').find_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            name.trim().eq_ignore_ascii_case(key).then(|| value.trim())
        })
    });
    value.or_else(|| node.attribute(key))
}

fn animated(name: &str) -> bool {
    matches!(name, "animate" | "animateTransform" | "set")
}

impl Scene {
    pub fn load(svg: &str) -> Result<Self, String> {
        if svg.len() > MAX_BYTES {
            return Err("Choose an SVG of 2 MiB or less".into());
        }
        // Validate the original and any rewritten markup. Native SMIL and
        // still artwork can keep the first tree through track compilation.
        let original = parse(svg)?;
        let source;
        let doc = if let Some(expanded) = css::expand(&original)? {
            drop(original);
            if expanded.len() > 3 * MAX_BYTES / 2 {
                return Err("Expanded SVG exceeds 3 MiB".into());
            }
            source = expanded;
            parse(&source)?
        } else {
            source = svg.to_owned();
            original
        };
        let aspect = aspect_ratio(doc.root_element())?;
        let mut last_frame = 0_f64;
        let mut edits = Vec::new();
        let ids: HashMap<_, _> = doc
            .descendants()
            .filter_map(|node| Some((node.attribute("id")?, node)))
            .collect();

        // Target order depends on the document, not on a hash-table seed.
        // Multiple tracks on one property have document-order priority.
        type Tracks = BTreeMap<String, Vec<Track>>;
        let mut targets = BTreeMap::<usize, (Node<'_, '_>, Tracks)>::new();
        for node in doc.descendants().filter(|n| n.is_element()) {
            let name = node.tag_name().name();
            if name == "animateMotion" {
                return Err("Use animateTransform instead of animateMotion".into());
            }
            if !animated(name) {
                continue;
            }
            if edits.len() >= 96 {
                return Err("Use at most 96 SVG animation tracks".into());
            }
            if node.children().any(|c| c.is_element()) {
                return Err("Nested SVG animation elements are unsupported".into());
            }
            let reference = node.attributes().find(|a| a.name() == "href");
            let target = if let Some(link) = reference {
                link.value()
                    .strip_prefix('#')
                    .and_then(|id| ids.get(id).copied())
            } else {
                node.parent_element()
            }
            .ok_or("Missing SVG animation target")?;
            if animated(target.tag_name().name())
                || matches!(target.tag_name().name(), "style" | "title" | "desc")
            {
                return Err("Invalid SVG animation target".into());
            }
            let key = node
                .attribute("attributeName")
                .or_else(|| (name == "animateTransform").then_some("transform"))
                .ok_or("Missing SVG attributeName")?;
            let track = animation::sample(node, key, underlying(target, key))
                .map_err(|e| format!("Cannot animate {key}. {e}"))?;
            last_frame = last_frame.max(track.settles_at());
            let (_, tracks) = targets
                .entry(target.range().start)
                .or_insert_with(|| (target, Tracks::new()));
            tracks.entry(key.to_owned()).or_default().push(track);
            edits.push(Edit {
                range: node.range(),
                insert: false,
                operation: Operation::Remove,
            });
        }
        for (_, (target, tracks)) in targets {
            // The opening name ends before the first space, slash or '>'.
            // Missing attributes can be inserted here, even on a self-closing
            // element or when quoted attributes contain '>' characters.
            let pos = target.range().start
                + source[target.range()]
                    .find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
                    .ok_or("Malformed SVG opening tag")?;
            let range = |key: &str| {
                target
                    .attribute_node(key)
                    .map_or(pos..pos, |a| a.range_value())
            };
            let mut style = BTreeMap::new();
            for (key, tracks) in tracks {
                if presentation(&key) {
                    style.insert(key, tracks);
                } else {
                    edits.push(Edit {
                        range: range(&key),
                        insert: !target.has_attribute(key.as_str()),
                        operation: Operation::Attribute { key, tracks },
                    });
                }
            }
            if !style.is_empty() {
                edits.push(Edit {
                    range: range("style"),
                    insert: !target.has_attribute("style"),
                    operation: Operation::Style(style),
                });
            }
        }
        edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
        if edits.windows(2).any(|e| e[0].range.end > e[1].range.start) {
            return Err("Overlapping SVG animation elements".into());
        }
        Ok(Self {
            source,
            edits,
            aspect,
            last_frame,
        })
    }

    pub fn finished(&self, seconds: f64) -> bool {
        animation::reached(seconds, self.last_frame)
    }

    /// Give the last image its true timestamp even when an irregular
    /// render interval would put it beyond the end of the scene. Otherwise
    /// the player could stop with part of the previous frame still visible.
    pub fn clip_time(&self, seconds: f64) -> f64 {
        if self.finished(seconds) {
            self.last_frame
        } else {
            seconds
        }
    }

    fn frame(&self, seconds: f64) -> Cow<'_, str> {
        if self.edits.is_empty() {
            return Cow::Borrowed(&self.source);
        }
        let mut output = String::with_capacity(self.source.len());
        let mut pos = 0;
        let value = |tracks: &[Track]| tracks.iter().rev().find_map(|track| track.at(seconds));
        for edit in &self.edits {
            output.push_str(&self.source[pos..edit.range.start]);
            let raw = &self.source[edit.range.clone()];
            match &edit.operation {
                Operation::Remove => (),
                Operation::Attribute { key, tracks } => {
                    if let Some(sample) = value(tracks) {
                        if edit.insert {
                            output.push(' ');
                            output.push_str(key);
                            output.push_str("=\"");
                        }
                        output.push_str(&glib::markup_escape_text(&sample));
                        if edit.insert {
                            output.push('"');
                        }
                    } else {
                        output.push_str(raw);
                    }
                }
                Operation::Style(properties) => {
                    output.push_str(raw);
                    let mut opened = false;
                    for (key, tracks) in properties {
                        if let Some(sample) = value(tracks) {
                            if !opened && edit.insert {
                                output.push_str(" style=\"");
                            }
                            if opened || !raw.is_empty() {
                                output.push(';');
                            }
                            output.push_str(key);
                            output.push(':');
                            output.push_str(&glib::markup_escape_text(&sample));
                            opened = true;
                        }
                    }
                    if opened && edit.insert {
                        output.push('"');
                    }
                }
            }
            pos = edit.range.end;
        }
        output.push_str(&self.source[pos..]);
        Cow::Owned(output)
    }

    pub fn render(
        &self,
        seconds: f64,
        size: (i32, i32),
        fit: Fit,
    ) -> Result<cairo::ImageSurfaceDataOwned, String> {
        raster::render(&self.frame(seconds), size.0, size.1, self.aspect, fit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultrawide_collection_has_native_vectors_and_matching_stills() {
        use crate::svg::{CINDERGROVE, JELLYLIGHT, OVERTONE, PRISMFLOW, SUNSPOKE, UMBRA};
        let load = |svg: &str| {
            let doc = Document::parse(svg).unwrap();
            let root = doc.root_element();
            assert_eq!(root.attribute("width"), Some("3440"));
            assert_eq!(root.attribute("height"), Some("1440"));
            assert_eq!(root.attribute("viewBox"), Some("0 0 3440 1440"));
            assert!(!doc.descendants().any(|node| node.has_tag_name("image")));
            Scene::load(svg).unwrap()
        };
        for xml in [UMBRA, SUNSPOKE, OVERTONE] {
            let still = load(xml);
            assert!(still.finished(0.));
            let image = still.render(0., (3440, 1440), Fit::Cover).unwrap();
            assert_eq!(image.as_ref().len(), 3440 * 1440 * 4);
        }
        for (xml, still) in [
            (
                JELLYLIGHT,
                include_str!("../../assets/wallpapers/jellylight-still.svg"),
            ),
            (
                CINDERGROVE,
                include_str!("../../assets/wallpapers/cindergrove-still.svg"),
            ),
            (
                PRISMFLOW,
                include_str!("../../assets/wallpapers/prismflow-still.svg"),
            ),
        ] {
            let scene = load(xml);
            let still = load(still);
            assert!(!scene.finished(120.));
            assert!(still.finished(0.));
            let frame = |s: &Scene, time| s.render(time, (3440, 1440), Fit::Cover).unwrap();
            let opening = frame(&scene, 0.);
            assert!(opening.as_ref() == frame(&still, 0.).as_ref());
            assert!(opening.as_ref() != frame(&scene, 4.).as_ref());
        }
    }

    #[test]
    fn final_frame_lands_on_the_boundary_at_any_render_rate() {
        let scene = Scene::load(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4">
                <rect width="4" height="4">
                    <animate attributeName="fill" values="red;blue" dur="2s" fill="freeze"/>
                    <set attributeName="x" to="0" begin="1s"/>
                </rect>
            </svg>"#,
        )
        .unwrap();
        // Repeated 12 fps additions finish just below 2.0. Other render
        // rates and late workers can finish beyond it. Neither should
        // leave the player in the middle of a crossfade.
        let at_twelve: f64 = (0..24).map(|_| 1. / 12.).sum();
        for time in [at_twelve, 2., 2.04, 30.] {
            assert_eq!(scene.clip_time(time), 2.);
            assert!(scene.finished(scene.clip_time(time)));
        }
        assert_eq!(scene.clip_time(1.99), 1.99);
        assert!(!scene.finished(1.99));
        let pixel = scene
            .render(scene.clip_time(2.04), (4, 4), Fit::Cover)
            .unwrap();
        assert_eq!(
            u32::from_ne_bytes(pixel.as_ref()[..4].try_into().unwrap()),
            0xff0000ff
        );
    }

    #[test]
    fn mountains_and_css_really_change_pixels() {
        for svg in [
            super::super::AURORA,
            include_str!("../../examples/drift.svg"),
        ] {
            let scene = Scene::load(svg).unwrap();
            assert!(!scene.finished(120.));
            let a = scene.render(0., (640, 360), Fit::Cover).unwrap();
            let b = scene.render(3., (640, 360), Fit::Cover).unwrap();
            assert!(
                a.as_ref()
                    .iter()
                    .zip(b.as_ref())
                    .filter(|(x, y)| x != y)
                    .count()
                    > 5000
            );
            assert!(!scene.frame(3.).contains("<animate"));
        }
    }

    #[test]
    fn css_rules_and_existing_style_use_the_sampled_color() {
        let scene = Scene::load(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
        <style>@keyframes glow {from {fill: red} to {fill: blue}} .dot{fill:green;animation:glow 1s linear forwards}</style>
        <rect class="dot" width="16" height="16" style="opacity:1;fill:red"/></svg>"#).unwrap();
        let pixels = scene.render(1.2, (16, 16), Fit::Cover).unwrap();
        assert_eq!(
            u32::from_ne_bytes(pixels.as_ref()[0..4].try_into().unwrap()),
            0xff0000ff
        );
        assert!(scene.finished(1.2));
    }

    #[test]
    fn multiple_values_insert_cleanly_with_fragment_targets() {
        let scene = Scene::load(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
        <circle id="bubble" style='' r="3"/>
        <animate href="#bubble" attributeName="cx" from="0" to="10" dur="1s" fill="freeze"/>
        <animate href="#bubble" attributeName="cy" from="10" to="20" dur="1s" fill="freeze"/>
        <set href="#bubble" attributeName="opacity" to="0.2" dur="1s"/>
        <set href="#bubble" attributeName="opacity" to="1" begin="1s"/>
        </svg>"##,
        )
        .unwrap();
        for (time, x, y, style) in [
            (0.5, "5", "15", "opacity:0.2"),
            (1.1, "10", "20", "opacity:1"),
        ] {
            let frame = scene.frame(time);
            let doc = Document::parse(&frame).unwrap();
            let circle = doc
                .descendants()
                .find(|n| n.has_tag_name("circle"))
                .unwrap();
            assert_eq!(circle.attribute("cx"), Some(x));
            assert_eq!(circle.attribute("cy"), Some(y));
            assert_eq!(circle.attribute("style"), Some(style));
        }
    }

    #[test]
    fn css_expansion_revalidates_the_generated_targets() {
        // The metadata and stylesheet are valid separately. Compiling the
        // selector would attach an animation to a non-renderable target.
        let svg = r#"<svg><style>
            @keyframes fade { to { opacity:0 } }
            .label { animation:fade 1s }
        </style><metadata class="label"/></svg>"#;
        let original = parse(svg).unwrap();
        assert!(css::expand(&original).unwrap().is_some());
        assert!(Scene::load(svg)
            .err()
            .unwrap()
            .contains("Target an SVG shape"));
    }

    #[test]
    fn refuses_invalid_document_sizes_before_rendering() {
        assert!(Scene::load(&" ".repeat(MAX_BYTES + 1))
            .err()
            .unwrap()
            .contains("2 MiB"));
        assert!(Scene::load(r#"<svg viewBox="0 0 0 32"/>"#).is_err());
        assert!(Scene::load(r#"<svg viewBox="0 0 NaN 32"/>"#).is_err());
        assert!(Scene::load(r#"<svg><image href="file:///tmp/photo.jpg"/></svg>"#).is_err());
        let single = Scene::load("<svg/>").unwrap();
        assert!(single.finished(0.));
        assert!(matches!(single.frame(0.), Cow::Borrowed(_)));
    }
}
