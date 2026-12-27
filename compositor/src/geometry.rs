// SPDX-License-Identifier: GPL-3.0-only
//! Convert between a usable output axis and its saved fractional position.
//! These functions are also compiled into the shell's offline test suite.
use super::protocol::UNIT;

#[derive(Clone, Copy)]
pub(super) enum Anchor {
    Start,
    Center,
    End,
}

fn scale(value: i32, from: i32, to: i32) -> i32 {
    ((i64::from(value) * i64::from(to) + i64::from(from / 2)) / i64::from(from)) as i32
}

pub(super) fn encode(pos: i32, size: i32, span: i32) -> (i32, i32) {
    let size = scale(size.clamp(1, span), span, UNIT).clamp(1, UNIT);
    (
        scale(pos.clamp(0, span), span, UNIT).clamp(0, UNIT - size),
        size,
    )
}

/// Honor an app's limits before choosing its final position. A narrow
/// utility can still be centered or aligned to the right edge of a tile.
/// Layout restore uses Start on both axes to preserve the saved origin.
pub(super) fn fit(
    pos: i32,
    size: i32,
    span: i32,
    minimum: i32,
    maximum: i32,
    anchor: Anchor,
) -> (i32, i32) {
    let min = minimum.clamp(1, span);
    let max = if maximum <= 0 {
        span
    } else {
        maximum.clamp(min, span)
    };
    let width = scale(size, UNIT, span).clamp(min, max);
    let origin = match anchor {
        Anchor::Start => scale(pos, UNIT, span),
        Anchor::Center => (span - width) / 2,
        Anchor::End => scale(pos + size, UNIT, span) - width,
    };
    (origin.clamp(0, span - width), width)
}

#[cfg(test)]
mod tests {
    use super::{Anchor::*, *};

    #[test]
    fn constrained_tiles_keep_their_intended_anchor() {
        assert_eq!(fit(1500, 7000, 1440, 200, 550, Center), (445, 550));
        let (x, w) = encode(724, 708, 1440);
        assert_eq!(fit(x, w, 1440, 200, 550, End), (882, 550));
        assert_eq!(fit(x, w, 1440, 200, 550, Start), (724, 550));
        assert_eq!(fit(x, w, 1440, 200, 0, End), (724, 708));
        assert_eq!(fit(0, UNIT, 900, 120, 0, Start), (0, 900));
    }

    #[test]
    fn resized_outputs_keep_a_visible_nonempty_window() {
        for span in [1, 159, 720, 1365, 3840, 7680] {
            for (x, w) in [(-64, 0), (0, span), (span / 2, 12), (span, 550)] {
                let (p, s) = encode(x, w, span);
                for anchor in [Start, Center, End] {
                    let (left, width) = fit(p, s, span, 192, 0, anchor);
                    assert!((0..span).contains(&left));
                    assert!((1..=span - left).contains(&width));
                }
            }
        }
    }
}
