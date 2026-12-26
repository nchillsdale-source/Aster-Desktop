//! Check CSS animation import at three levels. Inspect the generated XML
//! for cascade and timing decisions, sample the resulting SMIL tracks, then
//! compare pixels from the documented example. The pixel check catches a
//! static style that masks an otherwise correct animation.

use super::*;

fn expand_xml(svg: &str) -> Result<Option<String>> {
    expand(&Document::parse(svg).map_err(|err| err.to_string())?)
}

fn inspect(svg: &str, check: impl FnOnce(Document<'_>)) {
    let out = expand_xml(svg).unwrap().expect("expected CSS animation");
    let doc = Document::parse(&out).expect("CSS expansion must preserve well-formed XML");
    assert_eq!(
        expand(&doc).unwrap(),
        None,
        "expansion should be idempotent"
    );
    check(doc);
}

fn track_for<'a>(doc: &'a Document<'_>, id: &str, key: &str) -> Node<'a, 'a> {
    doc.descendants()
        .find(|n| n.attribute("id") == Some(id))
        .unwrap()
        .children()
        .find(|n| n.attribute("attributeName") == Some(key) && n.tag_name().name() != "set")
        .unwrap_or_else(|| panic!("missing animation on {id} for {key}"))
}

#[test]
fn static_and_native_smil_are_unchanged() {
    let svg = r#"<svg><style>@media screen{g:hover{fill:orange}}</style><g>
        <animate attributeName="x" values="2;4" dur="1s"/></g></svg>"#;
    assert_eq!(expand_xml(svg).unwrap(), None);
}

#[test]
fn css_cascade_cdata_and_nested_elements_survive_expansion() {
    let svg = r##"<svg><g id="group" class="a pulse" data-label="a > b">
        <circle id="dot" class="pulse a" style="animation-delay: -250ms; stroke: #123;"/>
        <path class="pulse-two"/><rect class="pulse" style="animation:none"/>
        </g><style><![CDATA[
          /* } .ignored { animation: bad } */
          g > path:hover { fill: red; }
          #dot { animation-duration: 4s }
          circle.pulse.a, #group { animation: fade 2s linear infinite; fill: #abc }
          .pulse { animation-duration: 7s }
          @keyframes fade { 100%, from {opacity: 10%} 35% {opacity: 1} }
        ]]></style></svg>"##;
    inspect(svg, |doc| {
        let dot = track_for(&doc, "dot", "opacity");
        for (attr, value) in [
            ("dur", "4s"),
            ("begin", "-0.25s"),
            ("repeatCount", "indefinite"),
            ("values", "0.1;1;0.1"),
            ("keyTimes", "0;0.35;1"),
        ] {
            assert_eq!(dot.attribute(attr), Some(value));
        }
        assert_eq!(
            track_for(&doc, "group", "opacity").attribute("dur"),
            Some("2s")
        );
        assert_eq!(
            dot.parent().unwrap().attribute("style"),
            Some("stroke: #123;")
        );
        let text = doc
            .descendants()
            .find(|n| n.tag_name().name() == "style")
            .unwrap()
            .text()
            .unwrap();
        assert!(text.contains("g > path:hover") && text.contains("fill: #abc"));
        assert!(!text.contains("animation") && !text.contains("@keyframes"));
        assert_eq!(
            doc.descendants()
                .filter(|n| n.tag_name().name() == "animate")
                .count(),
            2
        );
    });
}

#[test]
fn longhands_underlying_values_and_later_percentage_wins() {
    let svg = r##"<svg><style>@keyframes pulse {
        75% {fill:#ff0000; opacity:.6} 25% {opacity:.2} 75% {opacity:.8}
    }</style><path id="p" opacity=".4" style="fill:#102030; animation-name:pulse;
        animation-duration:750ms; animation-iteration-count:3;
        animation-timing-function:cubic-bezier(0.1, 0.2, 0.3, 0.4)"/></svg>"##;
    inspect(svg, |doc| {
        let track = track_for(&doc, "p", "opacity");
        assert_eq!(track.attribute("dur"), Some("0.75s"));
        assert_eq!(track.attribute("values"), Some("0.4;0.2;0.8;0.4"));
        assert_eq!(track.attribute("keyTimes"), Some("0;0.25;0.75;1"));
        assert_eq!(track.attribute("keySplines").unwrap().split(';').count(), 3);
        assert_eq!(
            track_for(&doc, "p", "fill").attribute("values"),
            Some("#102030;#ff0000;#102030")
        );
    });
}

#[test]
fn prefixes_implicit_identity_and_pivots_are_preserved() {
    let svg = r#"<v:svg xmlns:v="http://www.w3.org/2000/svg" viewBox="-10 20 100 80">
        <v:style>@keyframes wheel { to {transform: rotate(1turn)} }
            .spin { animation: wheel 3s linear infinite; transform-origin: center }
        </v:style><v:g class="spin" id="g"/>
        <v:circle id="c" class="spin" cx="12" cy="24" r="10" style="transform-box:fill-box" />
    </v:svg>"#;
    inspect(svg, |doc| {
        let turn = track_for(&doc, "g", "transform");
        assert_eq!(turn.tag_name().name(), "animateTransform");
        assert_eq!(
            turn.tag_name().namespace(),
            Some("http://www.w3.org/2000/svg")
        );
        assert_eq!(turn.attribute("type"), Some("rotate"));
        assert_eq!(turn.attribute("values"), Some("0 40 60;360 40 60"));
        assert_eq!(
            track_for(&doc, "c", "transform").attribute("values"),
            Some("0 12 24;360 12 24")
        );
    });
}

#[test]
fn alternate_reverse_and_delayed_both_fill_mirror_time_and_values() {
    let svg = r#"<svg><style>@keyframes slide {
       from{transform:translateX(0)} 25%{transform: translate(15px, 0)} to{transform:translateX(40px)}
    }</style><g id="s" style="animation:slide 5s ease-in 200ms 3 alternate-reverse both"/></svg>"#;
    inspect(svg, |doc| {
        let slide = track_for(&doc, "s", "transform");
        for (attr, value) in [
            ("dur", "10s"),
            ("begin", "0.2s"),
            ("repeatCount", "1.5"),
            ("fill", "freeze"),
            ("type", "translate"),
            ("values", "40 0;15 0;0 0;15 0;40 0"),
            ("keyTimes", "0;0.375;0.5;0.625;1"),
        ] {
            assert_eq!(slide.attribute(attr), Some(value));
        }
        assert_eq!(slide.attribute("keySplines").unwrap().split(';').count(), 4);
        let hold = slide.prev_sibling_element().unwrap();
        assert_eq!(hold.tag_name().name(), "set");
        assert_eq!(hold.attribute("dur"), Some("0.2s"));
        assert_eq!(hold.attribute("to"), Some("translate(40 0)"));
    });
}

#[test]
fn transform_chains_and_static_quoted_declarations() {
    let svg = r#"<svg><style>@keyframes bob {
        from {transform:none} to {transform: translateY(-3px) scale(2)}
    }</style><g id="p" style="font-family:'A; B'; animation: bob 1s; transform-origin: 4px 8px"/></svg>"#;
    inspect(svg, |doc| {
        let t = track_for(&doc, "p", "transform");
        assert_eq!(t.tag_name().name(), "animate");
        assert_eq!(t.attribute("values"), Some("translate(4 8) translate(0 0) scale(1 1) translate(-4 -8);translate(4 8) translate(0 -3) scale(2 2) translate(-4 -8)"));
        assert!(t
            .parent()
            .unwrap()
            .attribute("style")
            .unwrap()
            .contains("'A; B'"));
    });
}

#[test]
fn unsupported_or_malformed_dynamic_css_fails_clearly() {
    for css in [
        ".a:hover{ animation:x 1s }",
        ".a{ animation:x 1s, y 2s }",
        ".a{ animation:x 1s steps(3) }",
        ".a{ animation:x 1s } @keyframes x { 101% {opacity:1} }",
        ".a{ animation:x 1s } @keyframes x { to {filter:blur(4px)} }",
        ".a{ animation:x 1s } @keyframes x { to {transform:rotate(2deg)} from{transform:scale(1)} }",
        ".a{ animation:x 1s } @keyframes x { to {fill:url(https://invalid.example)} }",
        ".a{ animation:x 1s } @keyframes x { to {opacity:NaN} }",
        ".a{ animation:x 1s } @keyframes x { to {fill:'&quot; onload=&quot;bad'} }",
        ".a{ animation:x 1s } /* unclosed",
        ".a{ animation:x 1s } @keyframes x { to {opacity:1} ",
        ".a{ animation:x 1s }",
    ] {
        let svg = format!(r#"<svg><style>{css}</style><path class="a"/></svg>"#);
        assert!(expand_xml(&svg).is_err(),"unexpected success for {css}");
    }
}

#[test]
fn bounded_expansion_rejects_excess_tracks_and_stops() {
    let svg = format!(
        "<svg><style>@keyframes x{{to{{opacity:0}}}}g{{animation:x 1s}}</style>{}</svg>",
        "<g/>".repeat(97)
    );
    assert!(expand_xml(&svg).unwrap_err().contains("96"));
    let stops = (0..257)
        .map(|i| format!("{}%{{opacity:1}}", i as f64 / 3.))
        .collect::<String>();
    let svg = format!("<svg><style>@keyframes x{{{stops}}}</style></svg>");
    assert!(expand_xml(&svg).unwrap_err().contains("256"));
}

#[test]
fn expanded_css_uses_the_native_sampler_clock_and_interpolation() {
    use super::super::{animation, validate};
    let svg = r##"<svg><style>
        @keyframes orbit {
          from {transform:rotate(0deg); opacity:0; fill:#000}
          to   {transform:rotate(1turn); opacity:1; fill:#fff}
        }
        .ball {animation:orbit 2s linear 1s 3 alternate both; transform-origin: 25px 10px}
    </style><circle class="ball" id="ball" r="5"/></svg>"##;
    validate::check(&Document::parse(svg).unwrap()).unwrap();
    inspect(svg, |doc| {
        validate::check(&doc).unwrap();
        let turn = track_for(&doc, "ball", "transform");
        let hold =
            animation::sample(turn.prev_sibling_element().unwrap(), "transform", None).unwrap();
        let rotation = animation::sample(turn, "transform", None).unwrap();
        assert_eq!(hold.at(0.5).as_deref(), Some("rotate(0 25 10)"));
        assert_eq!(hold.at(1.), None);
        assert_eq!(rotation.at(0.5), None);
        assert_eq!(rotation.at(2.).as_deref(), Some("rotate(180 25 10)"));
        assert_eq!(rotation.at(4.).as_deref(), Some("rotate(180 25 10)"));
        assert_eq!(rotation.at(7.).as_deref(), Some("rotate(360 25 10)"));
        let opacity =
            animation::sample(track_for(&doc, "ball", "opacity"), "opacity", None).unwrap();
        assert_eq!(opacity.at(2.).as_deref(), Some("0.5"));
        let color = animation::sample(track_for(&doc, "ball", "fill"), "fill", None).unwrap();
        assert_ne!(color.at(1.), color.at(2.));
    });
}

#[test]
fn documented_example_moves_between_real_raster_frames() {
    use super::super::{scene::Scene, Fit};
    let example = include_str!("../../../docs/svg-css.md")
        .split_once("```xml\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    let scene = Scene::load(example).unwrap();
    let frame = |time| scene.render(time, (160, 90), Fit::Cover).unwrap();
    // The example's circle centers map to x=40 and x=120 at this scale.
    // Comparing pixels directly also catches static styles masking playback.
    let first = frame(0.);
    let last = frame(6.);
    for x in [40, 120] {
        let start = (45 * 160 + x) * 4;
        assert_ne!(&first[start..start + 4], &last[start..start + 4]);
    }
    assert_eq!(&first[..], &frame(12.)[..]);
}
