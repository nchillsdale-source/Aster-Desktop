//! Restrict imported artwork to local, declarative SVG. Check the decoded XML
//! tree before CSS expansion and again after it. XML entities, comments and
//! namespace prefixes make substring checks of the source alone insufficient.
//!
//! Besides limiting the source tree we bound the tree a renderer would visit.
//! A handful of nested, repeated <use> elements can represent millions of
//! shapes even when the file itself is tiny.

use roxmltree::{Document, Node};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, String>;
const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const INK: &str = "http://www.inkscape.org/namespaces/inkscape";
const SODIPODI: &str = "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd";
const MAX_DEPTH: usize = 64;

pub(super) fn check(document: &Document<'_>) -> Result<()> {
    let root = document.root_element();
    if root.tag_name().name() != "svg" || !matches!(root.tag_name().namespace(), None | Some(SVG)) {
        return Err("Choose a document with an SVG root element".into());
    }
    let count = document.descendants().count();
    if count > 12_000 || document.input_text().len() > 3 * 1024 * 1024 {
        return Err("SVG exceeds the document size or node limit".into());
    }
    let mut resources = Resources::default();
    for node in document.descendants() {
        resources.index(node)?;
    }

    // Resolve forward references only after collecting all IDs. Keep the
    // markup edges and local resource edges in one graph so indirect cycles
    // (e.g. group -> use -> ancestor group) are visible to the same walk.
    let mut graph: Vec<_> = (0..count).map(|_| Vertex::default()).collect();
    for node in document.descendants() {
        let vertex = &mut graph[node.id().get_usize()];
        vertex
            .children
            .extend(node.children().map(|n| n.id().get_usize()));
        if node.is_text() {
            vertex.bytes = node.text().map_or(0, str::len);
        }
        if !node.is_element() {
            continue;
        }
        resources.scan(node, vertex)?;
    }
    measure(&mut graph, document.root().id().get_usize(), 0)?;
    Ok(())
}

/// The validation index borrows names and nodes only for the duration of the
/// import. Neither the resource graph nor its XML tree survives into frames.
#[derive(Default)]
struct Resources<'a, 'input> {
    ids: HashMap<&'a str, Node<'a, 'input>>,
    tracks: usize,
    links: usize,
    css_bytes: usize,
}

impl<'a, 'input: 'a> Resources<'a, 'input> {
    fn index(&mut self, node: Node<'a, 'input>) -> Result<()> {
        if node.is_pi() {
            return Err("XML processing instructions are not supported".into());
        }
        if !node.is_element() {
            return Ok(());
        }
        if node.ancestors().take(MAX_DEPTH + 1).count() > MAX_DEPTH || node.attributes().len() > 128
        {
            return Err("SVG elements have too much nesting or too many attributes".into());
        }
        let name = node.tag_name().name();
        if matches!(name, "script" | "foreignObject") {
            return Err("Scripts and embedded foreign content are not supported".into());
        }
        if matches!(node.tag_name().namespace(), None | Some(SVG)) {
            match name {
                "svg" | "defs" | "g" | "symbol" | "use" | "title" | "desc" | "style" | "metadata"
                | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
                | "text" | "tspan" | "textPath" | "linearGradient" | "radialGradient" | "stop" | "clipPath" => (),
                "animate" | "animateTransform" | "set" => {
                    self.tracks += 1;
                    if self.tracks > 96 { return Err("Use at most 96 SVG animation tracks".into()); }
                    animation(node)?;
                }
                "image" | "filter" | "pattern" | "mask" => {
                    return Err("Use vector shapes, gradients and clips without images, filters, patterns or masks".into())
                }
                _ => return Err("Unsupported SVG element. Use ordinary shapes or declarative animations".into()),
            }
        } else if !metadata(node) {
            return Err("Foreign SVG elements are not supported".into());
        }
        // Count metadata IDs too. No editor annotation may shadow a shape
        // when the frame writer resolves a local animation target.
        if let Some(id) = node.attribute("id") {
            if id.is_empty() || id.len() > 256 || self.ids.insert(id, node).is_some() {
                return Err("Give SVG elements short, unique IDs".into());
            }
        }
        if matches!(
            name,
            "style" | "title" | "desc" | "animate" | "animateTransform" | "set"
        ) && node.children().any(|n| n.is_element())
        {
            return Err("Unexpected nested content in an SVG text or animation element".into());
        }
        Ok(())
    }

    fn scan(&mut self, node: Node<'_, '_>, vertex: &mut Vertex) -> Result<()> {
        let tag = node.tag_name().name();
        let mut target = None;
        for attr in node.attributes() {
            let key = attr.name().to_ascii_lowercase();
            let value = attr.value();
            vertex.bytes += value.len();
            if key.starts_with("on") || matches!(key.as_str(), "base" | "src" | "poster") {
                return Err(
                    "Remove event handlers, base URLs and external sources from this SVG".into(),
                );
            }
            if key == "href" {
                if !matches!(attr.namespace(), None | Some(XLINK)) {
                    return Err("Ambiguous or unsupported SVG reference".into());
                }
                // Some editors write both SVG 2 href and legacy XLink href.
                // They must agree so every stage uses the same target.
                if let Some(previous) = target.replace(value) {
                    if previous != value {
                        return Err("Conflicting SVG href targets".into());
                    }
                    continue;
                }
                let kind = match tag {
                    "use" => Reference::Use,
                    "linearGradient" | "radialGradient" => Reference::Gradient,
                    "textPath" => Reference::Text,
                    "animate" | "animateTransform" | "set" => Reference::Animation,
                    _ => return Err("Unsupported SVG link. Use local fragments in gradients, use elements, text paths or animations".into()),
                };
                self.link(vertex, value.trim(), kind)?;
            } else if attr.namespace().is_some() {
                if !matches!(attr.namespace(), Some(XML | INK | SODIPODI)) && !metadata(node) {
                    return Err("Unsupported SVG attribute namespace".into());
                }
            } else if matches!(key.as_str(), "filter" | "mask") && value.trim() != "none" {
                return Err("SVG filters and masks are not supported".into());
            } else if key == "style" {
                self.stylesheet(vertex, value)?;
            } else if value.contains(['(', '\\', '@']) {
                // Presentation attributes such as fill and clip-path can use
                // the same url() notation as declarations in a stylesheet.
                css(value, |id| self.link(vertex, id, Reference::Paint))?;
            }
        }
        if tag == "style" {
            let text: String = node
                .children()
                .filter(Node::is_text)
                .filter_map(|n| n.text())
                .collect();
            self.stylesheet(vertex, &text)?;
        }
        Ok(())
    }

    fn stylesheet(&mut self, vertex: &mut Vertex, text: &str) -> Result<()> {
        self.css_bytes += text.len();
        if self.css_bytes > 256 * 1024 {
            return Err("Keep SVG stylesheets under 256 KiB".into());
        }
        css(text, |id| self.link(vertex, id, Reference::Paint))
    }

    fn link(&mut self, vertex: &mut Vertex, id: &str, kind: Reference) -> Result<()> {
        let id = id
            .strip_prefix('#')
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 256
                    && s.chars().all(|c| c.is_alphanumeric() || "-_.:".contains(c))
            })
            .ok_or("SVG references must be local fragments such as #gradient")?;
        let item = self
            .ids
            .get(id)
            .ok_or("A local SVG reference points to a missing ID")?;
        self.links += 1;
        if self.links > 4096 {
            return Err("Too many local SVG references".into());
        }
        let name = item.tag_name().name();
        if !matches!(item.tag_name().namespace(), None | Some(SVG)) {
            return Err("SVG references cannot target editor metadata".into());
        }
        let valid = match kind {
            // SMIL target links select an element without rendering a
            // copy. A child can legitimately animate its own parent.
            Reference::Animation => return animation_target(*item),
            Reference::Use => matches!(
                name,
                "path"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "polyline"
                    | "polygon"
                    | "g"
                    | "text"
                    | "use"
                    | "symbol"
            ),
            Reference::Text => name == "path",
            Reference::Paint => {
                matches!(name, "linearGradient" | "radialGradient" | "clipPath")
            }
            Reference::Gradient => matches!(name, "linearGradient" | "radialGradient"),
        };
        if !valid {
            return Err("Unsupported local SVG reference target".into());
        }
        vertex.children.push(item.id().get_usize());
        Ok(())
    }
}

enum Reference {
    Use,
    Gradient,
    Paint,
    Text,
    Animation,
}

fn metadata(node: Node<'_, '_>) -> bool {
    match node.tag_name().namespace() {
        Some(INK | SODIPODI) => matches!(
            node.tag_name().name(),
            "namedview" | "guide" | "grid" | "page" | "perspective" | "path-effect" | "export"
        ),
        Some(
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            | "http://purl.org/dc/elements/1.1/"
            | "http://creativecommons.org/ns#",
        ) => node.ancestors().any(|n| n.tag_name().name() == "metadata"),
        _ => false,
    }
}

fn animation(node: Node<'_, '_>) -> Result<()> {
    if !node.attributes().any(|attr| attr.name() == "href") {
        animation_target(
            node.parent_element()
                .ok_or("Missing SVG animation target")?,
        )?;
    }
    let transform = node.tag_name().name() == "animateTransform";
    let key = node
        .attribute("attributeName")
        .or(transform.then_some("transform"))
        .ok_or("Animation requires an attributeName")?;
    if transform && !matches!(key, "transform" | "gradientTransform") {
        return Err("animateTransform requires a transform target".into());
    }
    match key {
        "opacity" | "fill" | "stroke" | "stroke-width" | "fill-opacity" | "stroke-opacity"
        | "stroke-dasharray" | "stroke-dashoffset" | "color" | "stop-color" | "stop-opacity"
        | "transform" | "gradientTransform" | "x" | "y" | "x1" | "y1" | "x2" | "y2" | "cx"
        | "cy" | "r" | "rx" | "ry" | "fx" | "fy" | "fr" | "width" | "height" | "offset" | "d"
        | "points" | "visibility" | "display" | "font-size" | "letter-spacing" | "viewBox" => {
            Ok(())
        }
        _ => Err("This SVG animation targets an unsupported attribute".into()),
    }
}

fn animation_target(node: Node<'_, '_>) -> Result<()> {
    if !matches!(node.tag_name().namespace(), None | Some(SVG))
        || matches!(
            node.tag_name().name(),
            "style" | "title" | "desc" | "metadata" | "animate" | "animateTransform" | "set"
        )
    {
        return Err("Target an SVG shape, group or paint element for animation".into());
    }
    Ok(())
}

/// Validate CSS after XML decoding, CSS comment removal and case folding.
/// Never try to interpret escapes, variables or URLs as trusted file paths.
/// ID comparisons still use the original case, as required for SVG references.
fn css(raw: &str, mut local: impl FnMut(&str) -> Result<()>) -> Result<()> {
    if raw.contains('\\') {
        return Err("CSS escapes are not supported in SVG wallpapers".into());
    }
    let checked = super::css::checked_text(raw)?;
    let compact = checked
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    let lower = compact.to_ascii_lowercase();
    if lower
        .split('@')
        .skip(1)
        .any(|at| !at.starts_with("keyframes") && !at.starts_with("media"))
        || [
            "javascript:",
            "expression(",
            "image(",
            "image-set(",
            "src(",
            "var(",
            "attr(",
            "filter:",
            "mask:",
        ]
        .iter()
        .any(|word| lower.contains(word))
    {
        return Err("Remove CSS imports, dynamic resources and filters from this SVG".into());
    }
    for (i, _) in lower.match_indices("url(") {
        let (arg, _) = compact[i + 4..]
            .split_once(')')
            .ok_or("Malformed SVG URL")?;
        let id = match arg.chars().next() {
            Some(q @ ('\'' | '"')) => arg[1..].strip_suffix(q).ok_or("Malformed SVG URL quotes")?,
            _ => arg,
        };
        local(id)?;
    }
    Ok(())
}

#[derive(Default)]
struct Vertex {
    children: Vec<usize>,
    bytes: usize,
    visiting: bool,
    size: Option<Cost>,
}

#[derive(Clone, Copy)]
struct Cost {
    nodes: usize,
    bytes: usize,
    depth: usize,
}

/// Memoize completed subtrees but charge each instance its full cost. Depth
/// is checked both on entry (stack safety) and after reusing a cached cost.
fn measure(graph: &mut [Vertex], index: usize, depth: usize) -> Result<Cost> {
    if depth > MAX_DEPTH || graph[index].visiting {
        return Err("Recursive or excessively deep SVG references".into());
    }
    if let Some(cost) = graph[index].size {
        return Ok(cost);
    }
    graph[index].visiting = true;
    let mut cost = Cost {
        nodes: 1,
        bytes: graph[index].bytes,
        depth: 1,
    };
    for i in 0..graph[index].children.len() {
        let child = graph[index].children[i];
        let next = measure(graph, child, depth + 1)?;
        cost.nodes += next.nodes;
        cost.bytes += next.bytes;
        cost.depth = cost.depth.max(1 + next.depth);
        if cost.nodes > 48_000 || cost.bytes > 12 * 1024 * 1024 || cost.depth > MAX_DEPTH {
            return Err("Expanded SVG is too complex. Simplify repeated groups or paths".into());
        }
    }
    graph[index].visiting = false;
    graph[index].size = Some(cost);
    Ok(cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(source: &str) -> Result<()> {
        check(&Document::parse(source).unwrap())
    }

    #[test]
    fn curves_clips_gradients_and_local_symbols_are_allowed() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
            <title>Sampler</title><desc>A local illustration</desc>
            <style>.tile { fill: URL( '#Shine' ); }</style>
            <use href="#tile" xlink:href="#tile" clip-path="url(#frame)" />
            <defs>
                <linearGradient id="base"><stop offset="0" stop-color="#111"/></linearGradient>
                <radialGradient id="Shine" xlink:href="#base"/>
                <clipPath id="frame"><circle r="10"/></clipPath>
                <symbol id="tile"><path class="tile" d="M0 0L10 20Z"/></symbol>
            </defs>
            <use xlink:href="#tile"><animateTransform type="rotate" dur="2s" values="0;360"/></use>
            <circle id="ball"><animate href="#ball" attributeName="cx" values="0;10" dur="1s"/></circle>
            <set xlink:href="#ball" attributeName="opacity" to=".5" dur="2s"/>
        </svg>"##;
        validate(svg).unwrap();
    }

    #[test]
    fn inert_editor_metadata_does_not_grant_rendering_permissions() {
        let svg = r#"<svg xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
            xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:dc="http://purl.org/dc/elements/1.1/">
            <sodipodi:namedview><inkscape:grid/></sodipodi:namedview>
            <metadata><rdf:RDF><dc:title>Night</dc:title></rdf:RDF></metadata>
            <g inkscape:label="Layer 1"><text xml:space="preserve">Sample </text></g>
        </svg>"#;
        validate(svg).unwrap();
        assert!(validate(&svg.replace("inkscape:grid", "inkscape:script")).is_err());
        assert!(validate(&svg.replace("Night", "<script/>")).is_err());
    }

    #[test]
    fn reject_active_content_remote_uris_and_unsafe_animation_targets() {
        for content in [
            "<script/>",
            "<foreignObject/>",
            "<filter/>",
            "<image/>",
            "<path onLoad='x'/>",
            "<g xml:base='https://invalid.example'/>",
            "<path xmlns='urn:other'/>",
            "<use href='https://invalid.example/file.svg#shape'/>",
            "<use xmlns:xlink='http://www.w3.org/1999/xlink' xlink:href='file:///tmp/example'/>",
            "<use href='data:image/svg+xml,invalid'/>",
            "<animate attributeName='href' values='x;y'/>",
            "<set attributeName='style' to='display:none'/>",
            "<animateTransform attributeName='d'/>",
            "<set href='#missing' attributeName='x' to='20'/>",
            "<animate href='https://invalid.example' attributeName='x' values='10;20'/>",
            "<title id='t'>Label</title><animate href='#t' attributeName='x' values='10;20'/>",
            "<rect clip-path='u&#x72;l(&quot;file:///tmp/example&quot;)'/>",
            "<g style='filter:blur(10px)'/>",
            "<style>@im/**/port 'file:///tmp/example';</style>",
            r"<style>.x{fill:u\72l(x)}</style>",
            "<style>.x{fill:U<!-- skipped -->RL(https://invalid.example)}</style>",
            "<style>.x{fill:U/**/rL ( 'https://invalid.example' )}</style>",
            "<style>.x{fill:var(--paint)}</style>",
            "<style><![CDATA[ @import 'remote.css'; ]]></style>",
            "<style>/* invalid</style>",
            "<path fill='url(#unknown)'/>",
        ] {
            assert!(
                validate(&format!("<svg>{content}</svg>")).is_err(),
                "accepted {content}"
            );
        }
        assert!(validate("<?xml-stylesheet href='extra.css'?><svg/>").is_err());
    }

    #[test]
    fn duplicate_ids_recursive_uses_and_exponential_expansion_fail() {
        for body in [
            "<rect id='x'/><circle id='x'/>",
            "<path id='a'/><g id='b'/><use xmlns:xlink='http://www.w3.org/1999/xlink' href='#a' xlink:href='#b'/>",
            "<use id='x' href='#x'/>",
            "<g id='x'><use href='#y'/></g><use id='y' href='#x'/>",
            "<linearGradient id='x' href='#y'/><linearGradient id='y' href='#x'/>",
            "<clipPath id='x'><g clip-path='url(#x)'/></clipPath>",
        ] {
            assert!(
                validate(&format!("<svg>{body}</svg>")).is_err(),
                "accepted {body}"
            );
        }
        let mut svg = String::from("<svg><circle id='n0'/>");
        for level in 1..17 {
            let next = level - 1;
            svg.push_str(&format!(
                "<g id='n{level}'><use href='#n{next}'/><use href='#n{next}'/></g>"
            ));
        }
        svg.push_str("</svg>");
        assert!(validate(&svg).unwrap_err().contains("complex"));
        let deep = format!("<svg>{}{}</svg>", "<g>".repeat(100), "</g>".repeat(100));
        assert!(validate(&deep).unwrap_err().contains("nesting"));
    }
}
