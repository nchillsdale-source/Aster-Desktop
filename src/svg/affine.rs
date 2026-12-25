//! Convert SVG transform lists into forward matrices for cached artwork.
//! Accept commas, exponents and compact signed coordinates in addition to
//! the sampler's unitless numbers. A fixed argument buffer avoids a fresh
//! allocation on every frame.
//!
//! An unsupported transform returns `None` so the player can fall back to
//! vector rendering. A zero scale is a valid frame with no visible area.

use cairo::Matrix;

/// SVG lists describe nested coordinate systems. In "translate(10) scale(2)"
/// a local point is scaled first, then translated. Cairo's translate, rotate
/// and scale methods already append transforms in this order. For explicit
/// matrices, multiply applies its first argument to the point first.
pub(super) fn parse(text: &str) -> Option<Matrix> {
    let mut input = text.trim();
    let mut result = Matrix::identity();
    if input == "none" {
        return Some(result);
    }
    while !input.is_empty() {
        let (name, rest) = input.split_once('(')?;
        let (mut args, tail) = rest.split_once(')')?;
        let mut values = [0.; 6];
        let mut count = 0;
        args = args.trim();
        while !args.is_empty() {
            *values.get_mut(count)? = number(&mut args)?;
            count += 1;
            args = separator(args)?;
        }
        match (name.trim(), &values[..count]) {
            ("translate", &[x]) => result.translate(x, 0.),
            ("translate", &[x, y]) => result.translate(x, y),
            ("scale", &[s]) => result.scale(s, s),
            ("scale", &[x, y]) => result.scale(x, y),
            ("rotate", &[degrees]) => result.rotate(degrees.to_radians()),
            ("rotate", &[degrees, x, y]) => {
                result.translate(x, y);
                result.rotate(degrees.to_radians());
                result.translate(-x, -y);
            }
            (kind @ ("skewX" | "skewY"), &[degrees]) => {
                if degrees.rem_euclid(180.) == 90. {
                    return None;
                }
                let slope = degrees.to_radians().tan();
                let mut skew = Matrix::identity();
                if kind == "skewX" {
                    skew.set_xy(slope);
                } else {
                    skew.set_yx(slope);
                }
                result = Matrix::multiply(&skew, &result);
            }
            ("matrix", &[a, b, c, d, e, f]) => {
                result = Matrix::multiply(&Matrix::new(a, b, c, d, e, f), &result);
            }
            _ => return None,
        }
        input = separator(tail)?;
    }
    // An otherwise valid series of scales can still overflow when composed.
    // A zero scale is valid SVG. Callers should skip singular frames before
    // applying them to a Cairo context, which requires an invertible CTM.
    [
        result.xx(),
        result.yx(),
        result.xy(),
        result.yy(),
        result.x0(),
        result.y0(),
    ]
    .into_iter()
    .all(f64::is_finite)
    .then_some(result)
}

fn separator(text: &str) -> Option<&str> {
    let rest = text.trim_start();
    if let Some(after) = rest.strip_prefix(',') {
        let next = after.trim_start();
        return (!next.is_empty()).then_some(next);
    }
    Some(rest)
}

/// A sign starts another coordinate unless it follows an exponent. Let Rust
/// validate the resulting numeric token, including a missing exponent digit.
fn number(input: &mut &str) -> Option<f64> {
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
        end += 1;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    let value = input[..end].parse::<f64>().ok()?;
    *input = &input[end..];
    (value.is_finite() && value.abs() <= 1e9).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maps(text: &str, point: (f64, f64), expected: (f64, f64)) {
        let actual = parse(text).unwrap().transform_point(point.0, point.1);
        assert!(
            (actual.0 - expected.0).abs() < 1e-8 && (actual.1 - expected.1).abs() < 1e-8,
            "{text}: {actual:?} != {expected:?}"
        );
    }

    #[test]
    fn transform_order_and_matrix_coefficients_match_svg() {
        maps("translate(10) scale(2)", (1., 3.), (12., 6.));
        maps("scale(2) translate(10)", (1., 3.), (22., 6.));
        maps("translate(10,5),matrix(1 2 3 4 5 6)", (2., 3.), (26., 27.));
        maps("matrix(2,0,0,3,4,5)translate(2,-1)", (1., 2.), (10., 8.));
        maps("scale(2,-1) skewX(45)", (1., 2.), (6., -2.));
        maps("skewY(-45)", (2., 3.), (2., 1.));
    }

    #[test]
    fn rotation_pivots_and_signed_exponents() {
        maps("rotate(90 10 20)", (12., 20.), (10., 22.));
        maps("translate(3,-5) rotate(-90)", (2., 0.), (3., -7.));
        maps("translate(1e+2-2.5E-1) scale(.5)", (4., 2.), (102., 0.75));
        maps(" translate ( +.25, -.5 ) ", (1., 2.), (1.25, 1.5));
        maps("scale(0)", (2., 3.), (0., 0.));
        for text in ["", "   ", "none"] {
            assert_eq!(parse(text), Some(Matrix::identity()));
        }
    }

    #[test]
    fn invalid_or_unbounded_input_falls_back() {
        for text in [
            "rotate()",
            "rotate(0 1)",
            "scale(2,)",
            "scale(1,,2)",
            "matrix(1 0 1)",
            "translate(10px)",
            "rotate(90deg)",
            "skewX(90)",
            "rotate(NaN)",
            "scale(1e900)",
            "scale(1e)",
            "translate(π)",
            "matrix(1 2 3 4 5 6 7)",
            "translate(2),",
            "skewZ(5)",
            "scale(2)junk",
        ] {
            assert!(parse(text).is_none(), "accepted {text}");
        }
        assert!(parse(&"scale(1e9)".repeat(40)).is_none());
    }
}
