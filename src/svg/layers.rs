//! Cache independent moving or fading SVG groups. Rasterize each group
//! once and sample its original timelines at display time. The cache keeps
//! the cropped texture's position in SVG coordinates so artwork can start
//! outside the viewport and move into view.
//!
//! Keep the complete vector scene available for artwork whose groups depend
//! on one another or exceed the texture budget.

mod cpu;

use super::{
    animation::{self, Track},
    gpu::Pose,
    raster, Fit,
};
use roxmltree::{Document, Node};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

const MAX_LAYERS: usize = 10;
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// Cover may show only the center of the artwork. A 3440×1440 viewBox
/// needs a 5160×2160 texture on a 4K screen to keep the visible portion
/// sharp. Cap extreme aspect mismatches independently of the output cap.
fn native_size(view: [f64; 4], size: (i32, i32), fit: Fit) -> (i32, i32) {
    let [_, _, w, h] = view;
    // GTK may report its initial 1×1 allocation during profile restore.
    // A moving shape can vanish at that size. Use a provisional raster
    // until the first real allocation schedules the normal rebuild.
    let size = if size.0 <= 1 || size.1 <= 1 {
        (1280, 720)
    } else {
        size
    };
    let (sx, sy) = (f64::from(size.0.max(1)) / w, f64::from(size.1.max(1)) / h);
    let ratio = if fit == Fit::Contain {
        sx.min(sy)
    } else {
        sx.max(sy)
    };
    let scale = ratio
        .min((12_000_000. / w / h).sqrt())
        .min(8192. / w.max(h));
    ((w * scale).round() as i32, (h * scale).round() as i32)
}

#[derive(Default)]
struct Motion {
    matrix: Option<(Track, cairo::Matrix)>,
    alpha: Option<Track>,
    base_alpha: Option<f64>,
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

struct Pending {
    picture: raster::Picture,
    part: Part,
    weight: usize,
}

/// Divide the remaining pixels among overlays. Satisfy small requests
/// first so moving details stay crisp while broad gradients can share
/// a reduced density. Give fixed foreground details twice the normal share.
/// Sorting indices leaves the SVG's paint order unchanged.
fn budgets(layers: &[Pending], mut available: usize) -> Vec<usize> {
    let mut pixels = vec![0; layers.len()];
    let mut order: Vec<_> = (0..layers.len()).collect();
    order.sort_unstable_by_key(|&i| layers[i].picture.pixels() / layers[i].weight);
    let mut weight: usize = order.iter().map(|&i| layers[i].weight).sum();
    for i in order {
        let share = available * layers[i].weight / weight;
        pixels[i] = layers[i].picture.pixels().min(share);
        available -= pixels[i];
        weight -= layers[i].weight;
    }
    pixels
}

pub(super) struct Batch {
    textures: Vec<cairo::ImageSurfaceDataOwned>,
    opaque_base: bool,
    parts: Vec<Part>,
    view: [f64; 4],
    native: (i32, i32),
}

pub(super) struct Cache {
    pub images: Rc<Vec<cairo::ImageSurface>>,
    opaque_base: bool,
    parts: Vec<Part>,
    // GL and Cairo normally finish a draw before the next one starts.
    // Copy on write only if a previous sample is still in use.
    poses: RefCell<Rc<[Pose]>>,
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

/// librsvg can isolate a translucent subtree in a viewport-sized surface.
/// This clips its offscreen pixels *before* we can measure any ink. The
/// compositor can apply a top-level opacity after moving the whole group,
/// but cannot reproduce a separate blend or viewport inside that group.
fn isolated(node: Node<'_, '_>) -> bool {
    node.has_attribute("opacity")
        || node.has_attribute("clip-path")
        || node.has_attribute("mix-blend-mode")
        || matches!(node.tag_name().name(), "svg" | "symbol")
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
                || lower.contains("clip-path")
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
                motion.matrix = Some((track, animation::base_transform(base.unwrap_or(""))?));
            }
            "opacity" if motion.alpha.is_none() => {
                motion.alpha = Some(track);
            }
            _ => return None,
        }
        if let Some(attribute) = node.attribute_node(key) {
            erase.push(attribute.range());
        }
        erase.push(timing.range());
        moving = true;
    }
    if moving {
        if let Some(attribute) = node.attribute_node("opacity") {
            motion.base_alpha = Some(opacity(attribute.value())?);
            // A dynamic opacity was already removed alongside its track.
            if motion.alpha.is_none() {
                erase.push(attribute.range());
            }
        }
        if motion.matrix.is_some()
            && (node.has_attribute("clip-path")
                || node.has_attribute("mix-blend-mode")
                || matches!(node.tag_name().name(), "svg" | "symbol")
                || node.descendants().skip(1).any(isolated))
        {
            return None;
        }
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
    /// Translate the crop and any budget reduction back to SVG coordinates
    /// once. Both compositors then sample identical unrounded motion.
    fn push(&mut self, mut part: Part, layer: raster::Layer) {
        part.origin.0 += layer.x * part.step.0;
        part.origin.1 += layer.y * part.step.1;
        part.step.0 *= layer.step.0;
        part.step.1 *= layer.step.1;
        self.parts.push(part);
        self.textures.push(layer.pixels);
    }

    fn bytes(&self) -> usize {
        self.textures.iter().map(|image| image.as_ref().len()).sum()
    }

    /// Called off-thread at load or after a settled resize. Limit the canvas
    /// and the retained, alpha-cropped texture memory. No cached markup is
    /// accepted until the original file has passed the normal validator.
    pub fn build(xml: &str, size: (i32, i32), fit: Fit) -> Option<Self> {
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
                    // Definitions may be referenced by moving groups.
                    if node.descendants().any(|n| is_track(n) || isolated(n)) {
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
        let mut pending = Vec::with_capacity(groups.len());
        let native = native_size(view, size, fit);
        if native.0 <= 0 || native.1 <= 0 {
            return None;
        }
        let root_end = root.first_child()?.range().start;
        let mut batch = Self {
            textures: Vec::with_capacity(groups.len()),
            opaque_base: false,
            parts: Vec::with_capacity(groups.len()),
            view,
            native,
        };
        for (index, group) in groups.into_iter().enumerate() {
            let fixed = group.motion.is_none();
            let motion = group.motion.unwrap_or_default();
            // Keep the document's viewBox intact. Changing it also moves
            // percentage-based geometry, including shapes referenced from
            // shared definitions. The recorder handles offscreen ink.
            let (width, height) = native;
            let svg = format!("{}{}{}</svg>", &xml[..root_end], common, group.markup);
            let part = Part {
                origin: (vx, vy),
                step: (vw / f64::from(width), vh / f64::from(height)),
                motion,
            };
            if index == 0 && fixed {
                if let Some(layer) = raster::background(&svg, width, height).ok()? {
                    batch.opaque_base = layer.opaque_canvas(width, height);
                    batch.push(part, layer);
                }
            } else {
                pending.push(Pending {
                    picture: raster::Picture::record(
                        &svg,
                        width,
                        height,
                        part.motion.matrix.is_some(),
                    )
                    .ok()?,
                    part,
                    weight: if fixed { 2 } else { 1 },
                });
            }
        }
        let limits = budgets(&pending, MAX_BYTES.checked_sub(batch.bytes())? / 4);
        for (plane, limit) in pending.into_iter().zip(limits) {
            let moving = plane.part.motion.matrix.is_some();
            let Some(layer) = plane.picture.rasterize(limit).ok()? else {
                if moving {
                    // A shape entirely outside the viewport may enter later.
                    return None;
                }
                continue;
            };
            if layer.clipped && moving {
                return None;
            }
            batch.push(plane.part, layer);
        }
        let bytes = batch.bytes();
        if bytes > MAX_BYTES || batch.parts.is_empty() {
            return None;
        }
        if std::env::var_os("ASTER_DEBUG_WALLPAPER").is_some() {
            eprintln!(
                "Wallpaper layers: {}×{} output, {}×{} art, {} textures, {} KiB",
                size.0,
                size.1,
                native.0,
                native.1,
                batch.textures.len(),
                bytes / 1024
            );
        }
        Some(batch)
    }

    pub fn into_cache(self) -> Cache {
        Cache {
            opaque_base: self.opaque_base,
            images: Rc::new(
                self.textures
                    .into_iter()
                    .map(|image| image.into_inner())
                    .collect(),
            ),
            poses: RefCell::new(vec![Pose::default(); self.parts.len()].into()),
            parts: self.parts,
            view: self.view,
            native: self.native,
            buffer: RefCell::default(),
        }
    }
}

impl Cache {
    pub fn matches(&self, size: (i32, i32), fit: Fit) -> bool {
        self.native == native_size(self.view, size, fit)
    }

    pub fn poses(&self, time: f64, width: i32, height: i32, fit: Fit) -> Rc<[Pose]> {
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
        let mut poses = self.poses.borrow_mut();
        for (part, output) in self.parts.iter().zip(Rc::make_mut(&mut poses)) {
            let matrix = part
                .motion
                .matrix
                .as_ref()
                .map_or_else(cairo::Matrix::identity, |(track, base)| {
                    track.matrix_at(time, *base).unwrap_or(*base)
                });
            let alpha = part
                .motion
                .alpha
                .as_ref()
                .and_then(|track| track.opacity_at(time))
                .or(part.motion.base_alpha)
                .unwrap_or(1.);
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
            *output = if pose.matrix.into_iter().all(f32::is_finite)
                && pose.opacity.is_finite()
                && pose
                    .clip
                    .is_none_or(|clip| clip.into_iter().all(f32::is_finite))
            {
                pose
            } else {
                Pose::default()
            };
        }
        poses.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_pose_storage_without_overwriting_an_outstanding_sample() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <rect width="12" height="12">
                <animateTransform type="translate" values="0 0;12 8" dur="1s"/>
            </rect></svg>"#;
        let cache = Batch::build(xml, (100, 100), Fit::Cover)
            .unwrap()
            .into_cache();
        let poses = |t| cache.poses(t, 100, 100, Fit::Cover);
        let retained = poses(0.);
        let original = retained[0];
        let next = poses(0.25);
        assert_ne!(next[0], original);
        assert_eq!(retained[0], original);
        let storage = next.as_ptr();
        drop(next);
        assert_eq!(poses(0.5).as_ptr(), storage);
        assert_eq!(retained[0], original);
    }

    #[test]
    fn gallery_art_keeps_its_cached_layers_at_native_size() {
        use crate::svg::{
            Scene, AURORA, CINDERGROVE, EMBERFALL, JELLYLIGHT, PRISMFLOW, STARVEIL, TIDELIGHT,
        };
        for (name, xml) in [
            ("Northlight", AURORA),
            ("Emberfall", EMBERFALL),
            ("Tidelight", TIDELIGHT),
            ("Starveil", STARVEIL),
            ("Jellylight", JELLYLIGHT),
            ("Cindergrove", CINDERGROVE),
            ("Prismflow", PRISMFLOW),
        ] {
            let start = std::time::Instant::now();
            let scene = Scene::load(xml).unwrap_or_else(|reason| panic!("{name}: {reason}"));
            eprintln!("{name} scene prepared in {:?}", start.elapsed());
            for size in [(3440, 1440), (3840, 2160)] {
                let start = std::time::Instant::now();
                let batch = Batch::build(&scene.source, size, Fit::Cover)
                    .unwrap_or_else(|| panic!("{name} at {size:?} missed the layer cache"));
                let bytes: usize = batch
                    .textures
                    .iter()
                    .map(|image| image.as_ref().len())
                    .sum();
                assert!(bytes <= MAX_BYTES);
                assert!(batch.native.0 >= size.0 && batch.native.1 >= size.1);
                assert!(batch.parts.iter().any(|part| part.motion.matrix.is_some()));
                // File dimensions alone cannot detect a reduced texture.
                // Check every sampled layer on the target ultrawide canvas.
                if size == (3440, 1440)
                    && matches!(name, "Jellylight" | "Cindergrove" | "Prismflow")
                {
                    assert_eq!(batch.native, size);
                    for part in &batch.parts {
                        assert_eq!(part.step, (1., 1.), "{name} lost detail at native size");
                    }
                }
                let cache = batch.into_cache();
                let base = &cache.images[0];
                eprintln!(
                    "{name} {size:?} · {}×{} base · {} KiB in {:?}",
                    base.width(),
                    base.height(),
                    bytes / 1024,
                    start.elapsed()
                );
                assert_eq!(cache.poses(0., size.0, size.1, Fit::Cover)[0].matrix[0], 1.);
            }
        }
    }

    #[test]
    fn native_density_follows_physical_output_and_fit() {
        let view = [0., 0., 3440., 1440.];
        assert_eq!(native_size(view, (3440, 1440), Fit::Cover), (3440, 1440));
        assert_eq!(native_size(view, (3840, 2160), Fit::Cover), (5160, 2160));
        assert_eq!(native_size(view, (3840, 2160), Fit::Contain), (3840, 1607));
        for fit in [Fit::Contain, Fit::Cover, Fit::Stretch] {
            let (w, h) = native_size(view, (16000, 32000), fit);
            assert!(w.max(h) <= 8192 && w * h < 12_010_000);
        }
    }

    #[test]
    fn ten_layers_share_memory_without_softening_the_base_or_small_motion() {
        // A 4K cover viewport needs all 5160 columns of this ultrawide
        // artwork. Eight full-screen fades would exceed 380 MiB at 1:1.
        let haze = r#"<rect width="3440" height="1440" fill="navy">
            <animate attributeName="opacity" values=".01;.06" dur="2s"/></rect>"#;
        let scene = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3440 1440">
            <rect width="3440" height="1440" fill="black"/>{}
            <g><animateTransform type="translate" values="0 0;4 0" dur="2s"/>
            <animate attributeName="opacity" values=".25;.75" dur="2s"/>
            <rect x="500" y="400" width="4" height="6" fill="white"/></g></svg>"#,
            haze.repeat(8)
        );
        let batch = Batch::build(&scene, (3840, 2160), Fit::Cover).unwrap();
        let bytes: usize = batch.textures.iter().map(|data| data.as_ref().len()).sum();
        assert!(bytes <= MAX_BYTES);
        let cache = batch.into_cache();
        assert_eq!(cache.images.len(), 10);
        let size = |i: usize| (cache.images[i].width(), cache.images[i].height());
        assert_eq!(size(0), (5160, 2160));
        assert!(size(1).0 < 2000);
        assert_eq!(size(9), (8, 11)); // 6×9 plus a one-texel gutter
        let poses = cache.poses(1., 3840, 2160, Fit::Cover);
        assert_eq!(poses[0].matrix, [1., 0., 0., 1., -660., 0.]);
        assert_eq!(poses[9].matrix, [1., 0., 0., 1., 92., 599.]);
        assert_eq!(poses[9].opacity, 0.5);
        assert!(!cache.matches((3840, 2160), Fit::Contain));
        assert!(cache.matches((3840, 2160), Fit::Cover));
    }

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
            assert!(Batch::build(&svg, (320, 320), Fit::Cover).is_none());
        }
        for size in [(1280, 800), (1600, 1000), (2225, 931)] {
            assert!(Batch::build(super::super::AURORA, size, Fit::Cover).is_some());
        }
    }

    #[test]
    fn disjoint_group_cannot_silently_lose_a_shape_outside_the_cache() {
        // Both shapes share a transform. The gap between them means a
        // clipped recording would appear to fit perfectly inside the crop.
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <g><rect x="20" y="10" width="15" height="40" fill="blue"/>
            <rect x="130" y="10" width="30" height="40" fill="red"/>
            <animateTransform type="translate" values="0 0;-90 0" dur="3s" fill="freeze"/>
            </g></svg>"#;
        let scene = super::super::Scene::load(xml).unwrap();
        assert!(Batch::build(&scene.source, (100, 100), Fit::Cover).is_none());
        let finish = scene.render(3., (100, 100), Fit::Cover).unwrap();
        let pixel = (25 * 100 + 55) * 4;
        assert_eq!(&finish[pixel..pixel + 4], &0xffff0000u32.to_ne_bytes());
    }

    #[test]
    fn moving_group_keeps_nearby_offscreen_ink_and_percentage_geometry() {
        let xml = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <defs><rect id="shape" x="20%" y="10" width="15" height="40" fill="blue"/></defs>
            <g><use href="#shape"/>
            <rect x="-10" y="10" width="8" height="40" fill="red"/>
            <animateTransform type="translate" values="0 0;40 0" dur="3s" fill="freeze"/>
            </g></svg>"##;
        let scene = super::super::Scene::load(xml).unwrap();
        let cache = Batch::build(&scene.source, (100, 100), Fit::Cover)
            .unwrap()
            .into_cache();
        for time in [0., 3.] {
            let reference = scene.render(time, (100, 100), Fit::Cover).unwrap();
            let frame = cairo::ImageSurface::create(cairo::Format::ARgb32, 100, 100).unwrap();
            cache
                .paint(
                    &cairo::Context::new(&frame).unwrap(),
                    time,
                    100,
                    100,
                    Fit::Cover,
                )
                .unwrap();
            assert!(frame.take_data().unwrap().as_ref() == reference.as_ref());
        }
    }

    #[test]
    fn translucent_motion_preserves_ink_and_falls_back_for_nested_blends() {
        let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
          <g opacity=".5">
            <rect x="-10" y="10" width="8" height="40" fill="red"/>
            <rect x="30" y="10" width="8" height="40" fill="blue"/>
            <animateTransform type="translate" values="0 0;40 0" dur="3s" fill="freeze"/>
          </g></svg>"#;
        let scene = super::super::Scene::load(xml).unwrap();
        let cache = Batch::build(&scene.source, (100, 100), Fit::Cover)
            .unwrap()
            .into_cache();
        let frame = cairo::ImageSurface::create(cairo::Format::ARgb32, 100, 100).unwrap();
        cache
            .paint(
                &cairo::Context::new(&frame).unwrap(),
                3.,
                100,
                100,
                Fit::Cover,
            )
            .unwrap();
        let reference = scene.render(3., (100, 100), Fit::Cover).unwrap();
        assert_eq!(cache.poses(3., 100, 100, Fit::Cover)[0].opacity, 0.5);
        assert!(frame.take_data().unwrap().as_ref() == reference.as_ref());
        for nested in [
            xml.replace("fill=\"red\"", "opacity=\".3\" fill=\"red\""),
            xml.replace("<g opacity=\".5\">", "<g><g opacity=\".5\">")
                .replace("<animateTransform", "</g><animateTransform"),
            xml.replace("<g opacity=\".5\">", "<defs><g opacity=\".5\"/></defs><g>"),
        ] {
            assert!(Batch::build(&nested, (100, 100), Fit::Cover).is_none());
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
        let cache = Batch::build(xml, (1280, 720), Fit::Cover)
            .unwrap()
            .into_cache();
        let poses = cache.poses(0., 1280, 720, Fit::Cover);
        assert_eq!(poses.len(), 2);
        assert!(poses[0].opacity > 0.);
        assert_eq!(poses[1].opacity, 0.);
        assert!(poses[1].matrix.into_iter().all(f32::is_finite));
        assert!(cache.poses(1.5, 1280, 720, Fit::Cover)[1].opacity > 0.);
    }
}
