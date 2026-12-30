//! Positioning uses logical monitor coordinates. An output crop is in
//! native pixels, so round its edges outwards before reserving the area.
use super::Region;

pub(super) const EDGE: i32 = 10;
const GAP: i32 = 8;
pub(super) const NO_ROOM: &str =
    "Leave more room beside the selected area or choose a window instead.";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub(super) struct Layout {
    pub size: (i32, i32),
    pub header: (i32, i32),
    pub excluded: Option<Rect>,
}

impl Layout {
    pub fn reserved(size: (i32, i32), ((x, y, w, h), (source_w, source_h)): Region) -> Rect {
        let map = |p: u32, span: i32, native: u32, round_up: bool| {
            let distance = u64::from(p) * span as u64;
            let native = u64::from(native.max(1));
            if round_up {
                distance.div_ceil(native) as i32
            } else {
                (distance / native) as i32
            }
        };
        let left = map(x, size.0, source_w, false);
        let top = map(y, size.1, source_h, false);
        Rect {
            x: left,
            y: top,
            w: map(x + w, size.0, source_w, true) - left,
            h: map(y + h, size.1, source_h, true) - top,
        }
    }

    // The entire floating window must stay outside the capture. Return
    // the four safe edge positions only when it would overlap the source.
    fn overlap(&self, pos: Rect) -> Option<(i32, i32, i32, i32)> {
        let r = self.excluded?;
        let left = r.x - GAP - pos.w;
        let right = r.x + r.w + GAP;
        let top = r.y - GAP - pos.h;
        let bottom = r.y + r.h + GAP;
        (left < pos.x && pos.x < right && top < pos.y && pos.y < bottom)
            .then_some((left, right, top, bottom))
    }

    // A drag can reach the far side in one gesture. Repeated arrow steps
    // would stick forever at the nearest edge. Stop at that edge first,
    // then cross on the next press if the whole view fits beyond it.
    pub fn arrow(&self, from: Rect, dx: i32, dy: i32) -> Option<Rect> {
        let mut next = Rect {
            x: from.x + dx,
            y: from.y + dy,
            ..from
        };
        if let Some((left, right, top, bottom)) = self.overlap(next) {
            let step = |at, delta, low, high, limit| {
                let (near, far) = if delta > 0 { (low, high) } else { (high, low) };
                if at == near && (EDGE..=limit).contains(&far) {
                    far
                } else {
                    near
                }
            };
            if dx != 0 {
                next.x = step(from.x, dx, left, right, self.size.0 - from.w - EDGE);
            } else {
                next.y = step(from.y, dy, top, bottom, self.size.1 - from.h - EDGE);
            }
        }
        self.place(next)
    }

    // A pointer or resize follows the closest legal position.
    pub fn place(&self, wanted: Rect) -> Option<Rect> {
        let (max_x, max_y) = (self.size.0 - wanted.w - EDGE, self.size.1 - wanted.h - EDGE);
        if max_x < EDGE || max_y < EDGE {
            return None;
        }
        let x = wanted.x.clamp(EDGE, max_x);
        let y = wanted.y.clamp(EDGE, max_y);
        let pos = Rect { x, y, ..wanted };
        let Some((left, right, top, bottom)) = self.overlap(pos) else {
            return Some(pos);
        };
        [(left, y), (right, y), (x, top), (x, bottom)]
            .into_iter()
            .filter(|(a, b)| (EDGE..=max_x).contains(a) && (EDGE..=max_y).contains(b))
            .min_by_key(|(a, b)| i64::from(a - x).pow(2) + i64::from(b - y).pow(2))
            .map(|(x, y)| Rect { x, y, ..pos })
    }

    pub fn fit(&self, x: i32, y: i32, width: i32, aspect: (i32, i32)) -> Option<Rect> {
        let low = self.header.0.max(196);
        let high = (self.size.0 - 2 * EDGE).min(1280);
        if low > high {
            return None;
        }
        let mut w = width.clamp(low, high);
        // An extreme portrait crop can letterbox instead of hiding controls.
        let max_h = (self.size.1 - 2 * EDGE - self.header.1).min(850);
        if max_h < 72 {
            return None;
        }
        loop {
            let h = (w * aspect.1 / aspect.0.max(1)).clamp(72, max_h) + self.header.1;
            let rect = Rect { x, y, w, h };
            if let Some(placed) = self.place(rect) {
                return Some(placed);
            }
            if w == low {
                return None;
            }
            w = (w - 12).max(low);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_arrow_crosses_reserved_strip_but_drag_keeps_nearest_edge() {
        let mut layout = Layout {
            size: (1720, 720),
            header: (178, 40),
            excluded: Some(Rect {
                x: 700,
                y: 0,
                w: 200,
                h: 720,
            }),
        };
        let left = Rect {
            x: 292,
            y: 145,
            w: 400,
            h: 150,
        };
        let right = Rect { x: 908, ..left };
        for step in [20, 128] {
            let approach = Rect {
                x: left.x - 5,
                ..left
            };
            assert_eq!(layout.arrow(approach, step, 0), Some(left));
            assert_eq!(layout.arrow(left, step, 0), Some(right));
            assert_eq!(layout.arrow(right, -step, 0), Some(left));
            assert_eq!(
                layout.place(Rect {
                    x: left.x + step,
                    ..left
                }),
                Some(left)
            );
        }
        layout.excluded = Some(Rect {
            x: 0,
            y: 300,
            w: 1720,
            h: 100,
        });
        let above = Rect { y: 142, ..left };
        let below = Rect { y: 408, ..above };
        assert_eq!(layout.arrow(above, 0, 20), Some(below));
        assert_eq!(layout.arrow(below, 0, -128), Some(above));
        // There is no room above a source that starts near the top.
        layout.excluded = Some(Rect {
            x: 0,
            y: 50,
            w: 1720,
            h: 350,
        });
        assert_eq!(layout.arrow(below, 0, -20), Some(below));
        // Even near a corner, horizontal input must not shift vertically.
        layout.excluded = Some(Rect {
            x: 700,
            y: 0,
            w: 200,
            h: 138,
        });
        assert_eq!(layout.arrow(left, 128, 0), Some(right));
        let clear = Rect { y: 146, ..left };
        assert_eq!(layout.arrow(clear, 20, 0), Some(Rect { x: 312, ..clear }));
    }

    #[test]
    fn picture_region_fit_cannot_reflect_itself() {
        let size = (1720, 720);
        let excluded = Layout::reserved(size, ((201, 103, 2580, 1286), (3440, 1440)));
        assert_eq!(
            excluded,
            Rect {
                x: 100,
                y: 51,
                w: 1291,
                h: 644
            }
        );
        let layout = Layout {
            size,
            excluded: Some(excluded),
            header: (178, 40),
        };
        for x in [-600, 0, 400, 800, 1310, 1700, 4000] {
            for y in [-40, 0, 260, 419, 715, 800] {
                for aspect in [(16, 9), (1, 44), (100, 1)] {
                    let pos = layout.fit(x, y, 520, aspect).unwrap();
                    assert!(
                        pos.x >= 1399
                            && pos.x + pos.w <= 1710
                            && pos.y >= EDGE
                            && pos.y + pos.h <= 710
                    );
                }
            }
        }
        assert!(Layout {
            excluded: Some(Rect {
                x: 0,
                y: 0,
                w: 1720,
                h: 720
            }),
            ..layout
        }
        .fit(120, 12, 480, (4, 3))
        .is_none());
    }

    #[test]
    fn picture_window_fit_stays_inside_small_outputs() {
        let layout = Layout {
            size: (640, 436),
            excluded: None,
            header: (208, 58),
        };
        let r = layout.fit(1200, -70, 960, (3, 4)).unwrap();
        assert_eq!(
            r,
            Rect {
                x: 10,
                y: 10,
                w: 620,
                h: 416
            }
        );
        assert!(Layout {
            size: (162, 96),
            ..layout
        }
        .fit(0, 0, 300, (16, 9))
        .is_none());
    }
}
