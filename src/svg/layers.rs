//! Cache independent moving or fading SVG groups. Rasterize each group
//! once and sample its original timelines at display time. The cache keeps
//! the cropped texture's position in SVG coordinates so artwork can start
//! outside the viewport and move into view.
//!
//! Keep the complete vector scene available for artwork whose groups depend
//! on one another or exceed the texture budget.

mod cpu;

use super::{
    affine,
    animation::{self, Track},
    gpu::Pose,
    raster, Fit,
};
use roxmltree::{Document, Node};
use std::{cell::RefCell, collections::HashSet};

const MAX_PIXELS: f64 = 1_920_000.;
const MAX_LAYERS: usize = 10;
const MAX_BYTES: usize = 40 * 1024 * 1024;

#[derive(Default)]
struct Motion {
    matrix: Option<(Track, cairo::Matrix)>,
    alpha: Option<(Track, f64)>,
}

struct Part {
    // Coordinates of the cropped image in the original SVG user space.
    origin: (f64, f64),
    step: (f64, f64),
    motion: Motion,
}

struct Group {
    markup: String,
    motion: Option<Motion>,
}

pub(super) struct Batch {
    textures: Vec<cairo::ImageSurfaceDataOwned>,
    parts: Vec<Part>,
    view: [f64; 4],
    native: (i32, i32),
}

pub(super) struct Cache {
    pub images: Vec<cairo::ImageSurface>,
    parts: Vec<Part>,
    view: [f64; 4],
    // Native size of the original viewBox, excluding the overscan added to
    // moving groups. The CPU path can draw at this density before scaling.
    native: (i32, i32),
    // Allocated lazily on the GTK thread only when CPU scaling pays off.
    buffer: RefCell<Option<cairo::ImageSurface>>,
}

fn is_track(node: Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().name(),
        "animateTransform" | "animate" | "set"
    )
}

fn opacity(text: &str) -> Option<f64> {
    let value = text.trim();
    let number: f64 = match value.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? / 100.,
        None => value.parse().ok()?,
    };
    number.is_finite().then_some(number)
}

/// Layer extraction changes which siblings are present in each document.
/// A stylesheet can therefore change meaning, and applying a root transform,
/// blend, clip or opacity to *each* layer can change the final composite.
/// Keep only neutral root attributes and use the vector player otherwise.
/// The CSS animation compiler has already removed animation-only rules.
fn independent(root: Node<'_, '_>) -> bool {
    if root.attributes().any(|a| match a.name() {
        "viewBox" | "width" | "height" | "id" | "version" | "role" => false,
        "preserveAspectRatio" => !matches!(a.value().trim(), "xMidYMid" | "xMidYMid meet"),
        key => !key.starts_with("aria-"),
    }) {
        return false;
    }
    // Only top-level defs are copied to every texture document. Resolve
    // decoded IDs once, so whitespace and references in comments or data
    // attributes cannot affect which elements we consider shared.
    let shared: HashSet<_> = root
        .children()
        .filter(|n| n.has_tag_name("defs"))
        .flat_map(|defs| defs.descendants())
        .filter_map(|n| n.attribute("id"))
        .collect();
    for node in root.descendants().filter(Node::is_element) {
        if node.has_tag_name("style")
            && node
                .children()
                .filter(Node::is_text)
                .any(|text| !text.text().unwrap_or("").trim().is_empty())
        {
            return false;
        }
        if let Some(style) = node.attribute("style") {
            let lower = style.to_ascii_lowercase();
            if lower.contains("opacity")
                || lower.contains("transform")
                || lower.contains("blend-mode")
            {
                return false;
            }
        }
        match node.tag_name().name() {
            // A url(#paint) may occur anywhere in a presentation attribute.
            // All possible paint servers and clips must survive extraction.
            "linearGradient" | "radialGradient" | "clipPath" => {
                if !node.attribute("id").is_some_and(|id| shared.contains(id)) {
                    return false;
                }
            }
            "use" | "textPath" => {
                let target = node
                    .attributes()
                    .find(|attr| attr.name() == "href")
                    .and_then(|attr| attr.value().trim().strip_prefix('#'));
                if !target.is_some_and(|id| shared.contains(id)) {
                    return false;
                }
            }
            _ => (),
        }
    }
    true
}

/// Extract only direct-child tracks. A nested animation, a mask or a
/// transform from a CSS rule can depend on a larger coordinate system.
fn group(node: Node<'_, '_>, xml: &str) -> Option<Group> {
    let mut motion = Motion::default();
    let mut erase = Vec::new();
    let mut moving = false;
    for timing in node.descendants().filter(|n| is_track(*n)) {
        if timing.parent_element() != Some(node) || timing.attributes().any(|a| a.name() == "href")
        {
            return None;
        }
        let key = timing.attribute("attributeName").unwrap_or("transform");
        let base = node.attribute(key);
        let track = animation::sample(timing, key, base).ok()?;
        match key {
            "transform" if motion.matrix.is_none() => {
                motion.matrix = Some((track, affine::parse(base.unwrap_or(""))?));
            }
            "opacity" if motion.alpha.is_none() => {
                motion.alpha = Some((track, opacity(base.unwrap_or("1"))?));
            }
            _ => return None,
        }
        if let Some(attribute) = node.attribute_node(key) {
            erase.push(attribute.range());
        }
        erase.push(timing.range());
        moving = true;
    }
    let mut markup = xml[node.range()].to_owned();
    let start = node.range().start;
    erase.sort_by_key(|r| r.start);
    for range in erase.into_iter().rev() {
        markup.replace_range(range.start - start..range.end - start, "");
    }
    Some(Group {
        markup,
        motion: moving.then_some(motion),
    })
}

impl Batch {
    /// Called off-thread once per document. Limit both the temporary canvas
    /// and the retained, alpha-cropped texture memory. No cached markup is
    /// accepted until the original file has passed the normal validator.
    pub fn build(xml: &str, size: (i32, i32)) -> Option<Self> {
        let doc = Document::parse(xml).ok()?;
        let root = doc.root_element();
        if !xml[root.range()].starts_with("<svg") || !independent(root) {
            return None;
        }
        let view_box = root.attribute_node("viewBox")?;
        let view: [f64; 4] = view_box
            .value()
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|v| !v.is_empty())
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()?;
        let [vx, vy, vw, vh] = view;
        if !view.into_iter().all(f64::is_finite)
            || vw <= 0.
            || vh <= 0.
            || !(0.25..=5.).contains(&(vw / vh))
        {
            return None;
        }
        let mut common = String::new();
        let mut groups: Vec<Group> = Vec::new();
        for node in root.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "title" | "desc" | "metadata" => continue,
                "defs" | "style" => {
                    if node.descendants().any(is_track) {
                        return None;
                    }
                    common.push_str(&xml[node.range()]);
                    continue;
                }
                _ if is_track(node) => return None,
                _ => (),
            }
            let next = group(node, xml)?;
            // Consecutive static elements use one texture and one draw.
            if let Some(last) = groups
                .last_mut()
                .filter(|g| g.motion.is_none() && next.motion.is_none())
            {
                last.markup.push_str(&next.markup);
            } else {
                groups.push(next);
            }
            if groups.len() > MAX_LAYERS {
                return None;
            }
        }
        if groups.iter().all(|g| g.motion.is_none()) {
            return None;
        }
        let mut textures = Vec::new();
        let mut parts = Vec::new();
        let mut bytes = 0;
        let mut density = (f64::from(size.0.max(1280)) / vw).max(f64::from(size.1.max(720)) / vh);
        density = density.min((MAX_PIXELS / (vw * vh)).sqrt());
        if !density.is_finite() || density <= 0. {
            return None;
        }
        let native = ((vw * density).round() as i32, (vh * density).round() as i32);
        let root_end = root.first_child()?.range().start;
        let range = view_box.range_value();
        for group in groups {
            let motion = group.motion.unwrap_or_default();
            // Preserve off-canvas parts as the group moves. A gutter on all
            // four sides prevents a clipped strip at the start of a pan.
            // Percentages in moving geometry are relative to the original
            // viewBox. Do not change that reference by adding an apron.
            if motion.matrix.is_some() && group.markup.contains('%') {
                return None;
            }
            let apron = if motion.matrix.is_some() { 0.15 } else { 0. };
            let (x, y) = (vx - vw * apron, vy - vh * apron);
            let (w, h) = (vw * (1. + 2. * apron), vh * (1. + 2. * apron));
            let width = (w * density).round().max(1.) as i32;
            let height = (h * density).round().max(1.) as i32;
            let svg = format!(
                "{}{x} {y} {w} {h}{}{}{}</svg>",
                &xml[..range.start],
                &xml[range.end..root_end],
                common,
                group.markup
            );
            let Some(layer) = raster::layer(&svg, width, height).ok()? else {
                if motion.matrix.is_some() {
                    // A shape entirely outside the viewport may enter later.
                    return None;
                }
                continue;
            };
            if layer.clipped && motion.matrix.is_some() {
                return None;
            }
            let raster::Layer {
                pixels: image,
                x: left,
                y: top,
                ..
            } = layer;
            bytes += image.as_ref().len();
            if bytes > MAX_BYTES {
                return None;
            }
            let step = (w / width as f64, h / height as f64);
            let origin = (x + f64::from(left) * step.0, y + f64::from(top) * step.1);
            textures.push(image);
            parts.push(Part {
                origin,
                step,
                motion,
            });
        }
        (!parts.is_empty()).then_some(Self {
            textures,
            parts,
            view,
            native,
        })
    }

    pub fn into_cache(self) -> Cache {
        Cache {
            images: self
                .textures
                .into_iter()
                .map(|image| image.into_inner())
                .collect(),
            parts: self.parts,
            view: self.view,
            native: self.native,
            buffer: RefCell::default(),
        }
    }
}

impl Cache {
    pub fn poses(&self, time: f64, width: i32, height: i32, fit: Fit) -> Vec<Pose> {
        let [x, y, w, h] = self.view;
        let (cw, ch) = (width as f64, height as f64);
        let (mut sx, mut sy) = (cw / w, ch / h);
        if fit != Fit::Stretch {
            sx = if fit == Fit::Cover {
                sx.max(sy)
            } else {
                sx.min(sy)
            };
            sy = sx;
        }
        let (left, top) = ((cw - w * sx) / 2., (ch - h * sy) / 2.);
        let clip = (fit == Fit::Contain).then_some([
            left as f32,
            top as f32,
            (w * sx) as f32,
            (h * sy) as f32,
        ]);
        self.parts
            .iter()
            .map(|part| {
                let matrix = part.motion.matrix.as_ref().map_or_else(
                    cairo::Matrix::identity,
                    |(track, base)| {
                        track
                            .at(time)
                            .and_then(|s| affine::parse(&s))
                            .unwrap_or(*base)
                    },
                );
                let alpha = part.motion.alpha.as_ref().map_or(1., |(track, base)| {
                    track.at(time).and_then(|s| opacity(&s)).unwrap_or(*base)
                });
                let (tx, ty) = matrix.transform_point(part.origin.0, part.origin.1);
                let pose = Pose {
                    matrix: [
                        (sx * matrix.xx() * part.step.0) as f32,
                        (sy * matrix.yx() * part.step.0) as f32,
                        (sx * matrix.xy() * part.step.1) as f32,
                        (sy * matrix.yy() * part.step.1) as f32,
                        (left + sx * (tx - x)) as f32,
                        (top + sy * (ty - y)) as f32,
                    ],
                    opacity: alpha.clamp(0., 1.) as f32,
                    clip,
                };
                // Even a finite double-precision transform may overflow after
                // conversion for GL. Preserve the layer index while hiding
                // the invalid sample from both Cairo and the GPU.
                if pose.matrix.into_iter().all(f32::is_finite)
                    && pose.opacity.is_finite()
                    && pose
                        .clip
                        .is_none_or(|clip| clip.into_iter().all(f32::is_finite))
                {
                    pose
                } else {
                    Pose {
                        matrix: [1., 0., 0., 1., 0., 0.],
                        opacity: 0.,
                        clip: None,
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_offscreen_motion_and_keep_bundled_art_on_fast_path() {
        // A late-arriving object must not vanish when its initial crop is
        // empty or when it starts only partially inside the texture.
        for cx in [-1000, -16] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
                <rect width="100" height="100" fill="black"/>
                <circle cx="{cx}" cy="50" r="10">
                  <animateTransform type="translate" values="0;1100" dur="10s"/>
                </circle></svg>"#
            );
            assert!(Batch::build(&svg, (320, 320)).is_none());
        }
        for size in [(1280, 800), (1600, 1000), (2225, 931)] {
            assert!(Batch::build(super::super::AURORA, size).is_some());
        }
    }

    #[test]
    fn resolve_only_real_definitions_shared_between_groups() {
        let compatible = |svg: &str| independent(Document::parse(svg).unwrap().root_element());
        assert!(compatible(
            r##"<svg><defs><g><path id = "p&#49;"/></g></defs>
            <use href="#p1"/></svg>"##
        ));
        assert!(!compatible(
            r##"<svg><defs><!-- id="p1" --><g data-id="p1"/></defs>
            <g id="p1"/><use href="#p1"/></svg>"##
        ));
        assert!(!compatible(
            r##"<svg><g><defs><path id="p1"/></defs></g>
            <text><textPath href="#p1"/></text></svg>"##
        ));
        assert!(!compatible(
            r##"<svg><linearGradient id="p1"/>
            <rect fill="url(#p1)"/></svg>"##
        ));
    }

    #[test]
    fn root_compositing_and_unresolved_styles_use_the_vector_path() {
        for fragment in [
            r#"opacity=".5""#,
            r#"transform="scale(2)""#,
            r#"style="opacity:.5""#,
            r#"clip-path="url(#frame)""#,
            r#"preserveAspectRatio="xMaxYMin slice""#,
        ] {
            let xml = format!("<svg {fragment}/>");
            assert!(!independent(Document::parse(&xml).unwrap().root_element()));
        }
        let css = "<svg><style>svg { /* rule */ opacity:.6 }</style></svg>";
        assert!(!independent(Document::parse(css).unwrap().root_element()));
    }

    #[test]
    fn unsafe_pose_after_conversion_hides_only_that_layer() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="4" height="8"/>
            <rect width="8" height="8" transform="scale(1e9) scale(1e9) scale(1e9) scale(1e9) scale(1e9)">
                <animateTransform type="scale" values="1;2" begin="1s" dur="1s"/>
            </rect>
        </svg>"#;
        let cache = Batch::build(xml, (1280, 720)).unwrap().into_cache();
        let poses = cache.poses(0., 1280, 720, Fit::Cover);
        assert_eq!(poses.len(), 2);
        assert!(poses[0].opacity > 0.);
        assert_eq!(poses[1].opacity, 0.);
        assert!(poses[1].matrix.into_iter().all(f32::is_finite));
        assert!(cache.poses(1.5, 1280, 720, Fit::Cover)[1].opacity > 0.);
    }
}
