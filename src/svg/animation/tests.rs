//! Test the SMIL sampler directly with small XML fragments and explicit
//! document times. A sample at an exact boundary distinguishes a repeating
//! track from a frozen one. Check the emitted path tokens and color values
//! before a renderer can round away differences. No display or timer is needed.

use super::{sample, Track};
use roxmltree::Document;

fn parse(xml: &str, base: Option<&str>) -> Result<Track, String> {
    let document = Document::parse(xml).unwrap();
    let element = document.root_element();
    sample(element, element.attribute("attributeName").unwrap(), base)
}

fn track(xml: &str) -> Track {
    parse(xml, None).unwrap()
}

#[test]
fn numeric_layer_samples_match_the_vector_renderer() {
    use super::base_transform;
    let original = "translate(12.25,-4) rotate(18 20 8)";
    let base = base_transform(original).unwrap();
    for xml in [
        "<animateTransform type='rotate' attributeName='transform' additive='sum' begin='.1s' dur='1.9s' values='0 30 40;180,30,40'/>",
        "<animate attributeName='transform' dur='2s' fill='freeze' values='scale(1 2) skewX(-12);scale(4 0) skewX(35)'/>",
        "<animate attributeName='transform' dur='2s' calcMode='discrete' values='matrix(1 0 0 1 2 3);translate(8);skewY(90)'/>",
        "<animateTransform attributeName='transform' type='translate' dur='2s' by='3.14159265 8.5'/>",
    ] {
        let track = parse(xml, Some(original)).unwrap();
        for i in 0..=500 {
            let time = f64::from(i) / 240.;
            let reference = track.at(time).as_deref().and_then(base_transform);
            assert_eq!(track.matrix_at(time, base), reference, "{time}: {xml}");
        }
    }
    let alpha = track("<animate attributeName='opacity' dur='2s' values='10%;.995;27%'/>");
    for i in 0..=500 {
        let time = f64::from(i) / 240.;
        let reference = alpha.at(time).map(|text| text.parse::<f64>().unwrap());
        assert_eq!(alpha.opacity_at(time), reference);
    }
}

#[test]
fn delayed_fractional_repeat_freezes_at_the_last_partial_sample() {
    let t = track("<animate attributeName='cx' begin='250ms' dur='2s' values='10;30' repeatCount='1.5' fill='freeze'/>");
    assert_eq!(t.at(0.0), None);
    assert_eq!(t.at(0.25).as_deref(), Some("10"));
    assert_eq!(t.at(1.25).as_deref(), Some("20"));
    assert_eq!(t.at(2.25).as_deref(), Some("10"));
    assert!(!super::reached(3.24, t.settles_at()));
    assert!(super::reached(3.25, t.settles_at()));
    assert_eq!(t.at(300.0).as_deref(), Some("20"));
}

#[test]
fn repeated_decimal_duration_finishes_on_exact_boundary() {
    let t = track(
        "<animate attributeName='cx' dur='100ms' values='10;30' repeatCount='3' fill='freeze'/>",
    );
    assert_eq!(t.at(0.2).as_deref(), Some("10"));
    assert!(super::reached(0.3, t.settles_at()));
    assert_eq!(t.at(0.3).as_deref(), Some("30"));
    // A very short clip at the start of a long animation must freeze
    // near the beginning, never jump to the final value.
    let t = track(
        "<animate attributeName='x' dur='1000000s' end='0.01ms' values='0;1000000' fill='freeze'/>",
    );
    assert_eq!(t.at(1.0).as_deref(), Some("0.00001"));
}

#[test]
fn negative_offset_repeat_duration_and_absolute_end() {
    let t = track("<animate attributeName='x' begin='-1s' dur='00:02' repeatDur='8s' end='00:00:04.5' values='0;100'/>");
    assert_eq!(t.at(0.0).as_deref(), Some("50"));
    assert_eq!(t.at(4.0).as_deref(), Some("50"));
    assert_eq!(t.at(4.5), None);
    assert!(super::reached(4.5, t.settles_at()));
    let t =
        track("<animate attributeName='y' dur='1min' repeatCount='indefinite' values='0;100'/>");
    assert_eq!(t.at(6030.0).as_deref(), Some("50"));
    assert!(!super::reached(6030.0, t.settles_at()));
    assert_eq!(t.at(f64::NAN), None);
}

#[test]
fn set_is_constant_and_respects_delay_and_removal() {
    let t = track("<set attributeName='display' to='none' begin='1s' dur='3s'/>");
    assert_eq!(t.at(0.5), None);
    assert_eq!(t.at(1.0).as_deref(), Some("none"));
    assert!(!super::reached(2.0, t.settles_at()));
    assert_eq!(t.at(4.0), None);
    let t = track("<set attributeName='visibility' to='hidden' begin='2s'/>");
    assert!(!super::reached(1.0, t.settles_at()));
    assert!(super::reached(2.0, t.settles_at()));
    assert_eq!(t.at(24.0).as_deref(), Some("hidden"));
}

#[test]
fn offsets_units_defaults_and_additive_values() {
    let t = parse(
        "<animate attributeName='x' dur='2s' by='-15px'/>",
        Some("20px"),
    )
    .unwrap();
    assert_eq!(t.at(1.0).as_deref(), Some("12.5px"));
    let t = parse(
        "<animate attributeName='r' dur='2s' additive='sum' from='1' by='6'/>",
        Some("10"),
    )
    .unwrap();
    assert_eq!(t.at(1.0).as_deref(), Some("14"));
    let t = track("<animate attributeName='cx' dur='2s' to='80%'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("40%"));
    let t = track("<animate attributeName='opacity' dur='2s' to='20%'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("0.6"));
    let t = track("<animate attributeName='font-size' dur='2s' values='1em;1.5em'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("1.25em"));
}

#[test]
fn transforms_use_the_right_identity_and_preserve_the_original_list() {
    let t = parse("<animateTransform type='rotate' attributeName='transform' additive='sum' dur='2s' values='0 30 40;180,30,40'/>", Some("translate(12,4)")).unwrap();
    assert_eq!(
        t.at(1.0).as_deref(),
        Some("translate(12,4) rotate(90 30 40)")
    );
    let t = track(
        "<animateTransform type='rotate' attributeName='gradientTransform' dur='2s' to='90 8 12'/>",
    );
    assert_eq!(t.at(1.0).as_deref(), Some("rotate(45 8 12)"));
    let t = track("<animateTransform type='scale' attributeName='transform' dur='2s' to='2 3'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("scale(1.5 2)"));
    let t = track("<animate attributeName='transform' dur='2s' to='translate(8 2) scale(3)'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("translate(4 1) scale(2)"));
    let t = track("<set attributeName='transform' to='skewX(10)'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("skewX(10)"));
}

#[test]
fn paths_points_and_view_boxes_interpolate_without_merging_tokens() {
    let t = track("<animate attributeName='d' dur='2s' values='M0-5 1e1,.5Z;M 2,5 L20 1.5Z'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("M1 0L15 1Z"));
    let t = track("<animate attributeName='d' dur='2s' values='M0 0A10 10 0 0110 10;M0 0 A20 20 90 1 0 30 30'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("M0 0A15 15 45 1 1 20 20"));
    let t = track("<animate attributeName='points' dur='2s' values='1,2 3,4;5 6,7 8'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("3 4 5 6"));
    let t = track("<animate attributeName='viewBox' dur='2s' values='0 0 100 200;20 40 50 60'/>");
    assert_eq!(t.at(1.0).as_deref(), Some("10 20 75 130"));
}

#[test]
fn named_hex_rgb_hsl_and_alpha_share_the_same_color_space() {
    let t = track("<animate attributeName='fill' dur='4s' values='Red;#00f;rgb(0 100% 0);hsl(240 100% 50%);#fff'/>");
    for (time, expected) in [
        (0.5, "#800080"),
        (1.0, "#0000ff"),
        (2.0, "#00ff00"),
        (3.0, "#0000ff"),
    ] {
        assert_eq!(t.at(time).as_deref(), Some(expected));
    }
    let t = track(
        "<animate attributeName='stop-color' dur='2s' values='#ffffff00;rgba(255,255,255,1)'/>",
    );
    assert_eq!(t.at(1.0).as_deref(), Some("rgba(255,255,255,0.5)"));
    let t = track("<animate attributeName='stroke' dur='2s' values='none;rebeccapurple'/>");
    assert_eq!(t.at(0.9).as_deref(), Some("none"));
    assert_eq!(t.at(1.0).as_deref(), Some("#663399"));
}

#[test]
fn time_warp_jump_discrete_and_distance_pacing() {
    let t =
        track("<animate attributeName='x' dur='4s' values='0;10;20;50;' keyTimes='0;.25;.25;1;'/>");
    assert_eq!(t.at(0.5).as_deref(), Some("5"));
    assert_eq!(t.at(1.0).as_deref(), Some("20"));
    let t = track("<animate attributeName='x' dur='4s' values='0;10;100' calcMode='paced'/>");
    assert_eq!(t.at(2.0).as_deref(), Some("50"));
    let t = track("<animate attributeName='x' dur='3s' values='0;10;100' calcMode='discrete'/>");
    assert_eq!(t.at(1.99).as_deref(), Some("10"));
    assert_eq!(t.at(2.0).as_deref(), Some("100"));
    let t = track("<animate attributeName='x' dur='2s' values='0;1' calcMode='spline' keyTimes='0;1' keySplines='.42,0,1,1'/>");
    let midpoint: f64 = t.at(1.0).unwrap().parse().unwrap();
    assert!((midpoint - 0.3153568).abs() < 0.00001);
}

#[test]
fn reject_unsafe_malformed_and_incompatible_animations() {
    let invalid = [
        "<animate attributeName='href' to='file:///tmp/image.png'/>",
        "<animate attributeName='fill' values='red;url(https://example.test)'/>",
        "<animate attributeName='opacity' onbegin='x()' values='0;1'/>",
        "<set attributeName='display' to='none; fill: red'/>",
        "<set attributeName='transform' to='translate(2) url(test)'/>",
        "<animateTransform attributeName='transform' type='script' values='0;1'/>",
        "<animate attributeName='opacity' values='0;NaN'/>",
        "<animate attributeName='x' values='0;1e400'/>",
        "<animate attributeName='x' dur='0s' values='0;1'/>",
        "<animate attributeName='x' begin='button.click' values='0;1'/>",
        "<animate attributeName='x' dur='1s' repeatCount='0' values='0;1'/>",
        "<animate attributeName='x' dur='1s' keyTimes='0;.7;.4' values='0;1;2'/>",
        "<animate attributeName='x' dur='1s' values='1px;2em'/>",
        "<animate attributeName='x' dur='1s' calcMode='spline' keySplines='1.1 0 1 0' values='0;1'/>",
        "<animate attributeName='d' values='M0,0L0 0;M0 0C0 1 2 3 4 5'/>",
        "<animate attributeName='d' values='M1'/>",
        "<animate attributeName='d' values='M1 2A1 2 0 1 9 10 12'/>",
        "<animate attributeName='fill' values='#é123;#000'/>",
    ];
    for xml in invalid {
        assert!(parse(xml, None).is_err(), "unexpectedly accepted {xml}");
    }
    let xml =
        "<animateTransform attributeName='transform' type='rotate' additive='sum' values='0;1'/>";
    assert!(parse(xml, Some("translate(2) url(x)")).is_err());
}

#[test]
fn cap_values_keyframes_and_components_before_playback() {
    let xml = |values: &str| format!("<animate attributeName='x' values='{values}'/>");
    assert!(parse(&xml(&"1;".repeat(256)), None).is_ok());
    assert!(parse(&xml(&"1;".repeat(257)), None).is_err());
    assert!(parse(&xml(&"0".repeat(8193)), None).is_err());
    let path = format!("M0 0{}", "H1".repeat(4095));
    assert!(parse(
        &format!("<animate attributeName='d' values='{path}'/>"),
        None
    )
    .is_err());
}

#[test]
fn fragment_targets_and_xml_whitespace_are_allowed_but_external_references_are_not() {
    let path = track("<animate href='#wave' attributeName='d' dur='2s' values='M1&#9;1L2&#10;2;&#13;M3 3 L4 4'/>");
    assert_eq!(path.at(1.0).as_deref(), Some("M2 2L3 3"));
    let namespaced = track("<animate xmlns:xlink='http://www.w3.org/1999/xlink' xlink:href='#star-1' attributeName='opacity' dur='2s' values='0;&#10;1'/>");
    assert_eq!(namespaced.at(1.0).as_deref(), Some("0.5"));
    for href in [
        "",
        "#",
        "other.svg#star",
        "https://example.test/#wave",
        "#a b",
        "javascript:test()",
    ] {
        let xml = format!("<set href='{href}' attributeName='opacity' to='0'/>");
        assert!(parse(&xml, None).is_err());
    }
    assert!(parse("<set attributeName='opacity' to='0&#127;'/>", None).is_err());
}
