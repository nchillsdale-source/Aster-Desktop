//! Upright tiles around a horizontal ring, seen from slightly above.
//! As in Blip Launcher, the front tile faces the viewer, the side tiles
//! turn inward and the far side rises and darkens. This scene uses actual
//! perspective division on the GPU, including across each tilted tile.
use crate::svg::carousel_gpu::MAX_CARDS;
use std::f32::consts::TAU;

pub(super) const WIDTH: i32 = 884;
pub(super) const HEIGHT: i32 = 400;
const TILE_WIDTH: f32 = 354.;

/// Letterbox the *projection* inside a full-output framebuffer. Logical
/// coordinates keep the panel clearance and caption independent of scale.
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    sx: f32,
    sy: f32,
    y: f32,
    pub title_bottom: i32,
    pub title_top: f32,
}

impl Viewport {
    pub(super) fn fit(
        width: i32,
        height: i32,
        top: i32,
        bottom: i32,
        caption: i32,
    ) -> Option<Self> {
        let usable = height.checked_sub(top)?.checked_sub(bottom)?;
        if width < 360 || usable < 280 || top < 0 || bottom < 0 || caption <= 0 {
            return None;
        }
        let gap = (usable / 44).max(10);
        let span = usable.checked_sub(caption)?.checked_sub(gap)?;
        let margin = if width / 2 >= height {
            usable / 21
        } else {
            usable / 15
        };
        let room = span.checked_sub(margin.max(16) * 2)?;
        if room < 164 {
            return None;
        }
        let scale = (width as f32 / WIDTH as f32).min(room as f32 / HEIGHT as f32);
        let h = scale * HEIGHT as f32;
        let space = (span as f32 - h) * 0.5;
        let title_bottom = bottom + space.round() as i32;
        Some(Self {
            sx: scale * WIDTH as f32 / width as f32,
            sy: h / height as f32,
            y: 1. - (2. * (top as f32 + space) + h) / height as f32,
            title_bottom,
            title_top: (height - title_bottom - caption) as f32 / height as f32,
        })
    }

    /// Match the front card to the monitor's physical pixels. Cap the
    /// working set even on 4K+ displays with fractional scaling enabled.
    pub(super) fn texture_width(self, width: i32, scale: i32) -> i32 {
        let pixels = self.sx * width as f32 * TILE_WIDTH / WIDTH as f32 * scale.max(1) as f32;
        ((pixels.ceil() as i32).clamp(384, 1024) + 63) / 64 * 64
    }

    pub(super) fn project(self, mut matrix: [f32; 9]) -> [f32; 9] {
        // Open the arc on an ultrawide output without stretching the
        // application artwork or changing the selected tile's proportions.
        let extra = (1. / self.sx - 1.).clamp(0., 0.32);
        matrix[6] += extra * (matrix[6] + 0.5 * matrix[0]);
        // Multiply the clip-space offset by w before division so near and
        // distant tiles shift by the same number of physical screen pixels.
        for column in matrix.as_chunks_mut::<3>().0 {
            column[0] *= self.sx;
            column[1] = column[1] * self.sy + column[2] * self.y;
        }
        matrix
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Position {
    pub id: u32,
    pub offset: i32,
}

pub(super) fn neighborhood(ring: &[u32], index: usize) -> Vec<Position> {
    if index >= ring.len() {
        return vec![];
    }
    // Use a sliding neighborhood on very large desktops. The actual MRU
    // order, selected index and accessible count always include every client.
    let count = ring.len().min(MAX_CARDS) as i32;
    let left = (count - 1) / 2;
    (-left..count - left)
        .map(|offset| {
            let i = (index as i64 + i64::from(offset)).rem_euclid(ring.len() as i64);
            Position {
                id: ring[i as usize],
                offset,
            }
        })
        .collect()
}

/// The focus has already moved. Retarget from the visible pose, never
/// from a wrapped index, so reversing while turning immediately unwinds.
/// Limit catch-up during a key repeat faster than the display refresh.
pub(super) fn retarget(previous: Option<f32>, reverse: bool) -> f32 {
    let direction = if reverse { -1. } else { 1. };
    match previous {
        None => direction * 0.34,
        Some(last) => (last + direction).clamp(-1.45, 1.45),
    }
}

pub(super) struct Pose {
    pub id: u32,
    pub perspective: [f32; 9],
    pub light: f32,
    z: f32,
}

pub(super) fn poses(cards: &[Position], turn: f32) -> Vec<Pose> {
    let count = cards.len().max(1) as f32;
    let radius = (count * 57.).clamp(358., 545.);
    let mut poses: Vec<_> = cards
        .iter()
        .map(|card| {
            let angle = (card.offset as f32 + turn) * TAU / count;
            let (sine, cosine) = angle.sin_cos();
            let x = radius * sine;
            let z = radius * (1. - cosine);
            // Inward turn around the upright y axis. Unlike a flat scale,
            // each edge ends at a different depth and projects independently.
            let (yaw_sin, yaw_cos) = (sine * 0.64).sin_cos();
            let width = TILE_WIDTH;
            let height = width / 1.6;
            let eye = 775.;
            let tilt = 0.435;
            let sx = 2. / WIDTH as f32;
            let sy = 2. / HEIGHT as f32;
            let front = 1. - 266. * sy;
            let dx = width * yaw_cos;
            let dz = width * yaw_sin;
            let left_z = z - 0.5 * dz;
            let w = 1. + left_z / eye;
            // Column major. Given texture (u, v), the matrix returns
            // (clip_x, clip_y, 1 + depth / eye) before perspective division.
            let perspective = [
                sx * dx,
                dz * (sy * tilt + front / eye),
                dz / eye,
                0.,
                -sy * height,
                0.,
                sx * (x - 0.5 * dx),
                front * w + sy * (0.5 * height + tilt * left_z),
                w,
            ];
            Pose {
                id: card.id,
                perspective,
                light: 1. - 0.48 * (1. - cosine) * 0.5,
                z,
            }
        })
        .collect();
    poses.sort_by(|a, b| b.z.total_cmp(&a.z));
    poses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_large_rings_keep_exact_reachable_ids_in_bounded_memory() {
        assert!(neighborhood(&[], 0).is_empty());
        assert!(neighborhood(&[7, 9], 2).is_empty());
        for total in [1, 2, 3, 4, 10, 11, 12, 1000] {
            let ring = (1..=total as u32).collect::<Vec<_>>();
            for index in 0..total {
                let cards = neighborhood(&ring, index);
                assert_eq!(cards.len(), total.min(MAX_CARDS));
                assert!(cards.iter().any(|c| c.id == ring[index] && c.offset == 0));
                for (i, pos) in cards.iter().enumerate() {
                    assert!(!cards[..i].iter().any(|c| c.id == pos.id));
                }
                let front = poses(&cards, 0.).pop().unwrap();
                assert_eq!(front.id, ring[index]);
                assert_eq!(front.light, 1.);
                if total > 1 {
                    let prev = poses(&cards, 1.).pop().unwrap();
                    let next = poses(&cards, -1.).pop().unwrap();
                    assert_eq!(prev.id, ring[(index + total - 1) % total]);
                    assert_eq!(next.id, ring[(index + 1) % total]);
                }
            }
        }
    }

    #[test]
    fn projected_corners_remain_in_frame_at_all_angles_and_both_directions() {
        for count in 2..=MAX_CARDS as u32 {
            let ring = (0..count).collect::<Vec<_>>();
            let cards = neighborhood(&ring, 0);
            for step in -150..=150 {
                let poses = poses(&cards, step as f32 / 100.);
                assert!(poses.windows(2).all(|p| p[0].z >= p[1].z));
                for pose in poses {
                    assert!((0.5..=1.).contains(&pose.light));
                    for (u, v) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                        let [a, b, c, d, e, f, g, h, i] = pose.perspective;
                        let w = u * c + v * f + i;
                        assert!(w > 0.9);
                        assert!((u * a + v * d + g).abs() < w);
                        assert!((u * b + v * e + h).abs() < w);
                    }
                }
            }
        }
        let sample = poses(&neighborhood(&[1, 2, 3, 4], 0), 0.);
        // The left and right edges of side tiles must have different w.
        assert!(sample.iter().any(|p| p.perspective[2] > 0.1));
        assert!(sample.iter().any(|p| p.perspective[2] < -0.1));
    }

    #[test]
    fn repeats_catch_up_and_reverse_without_spinning_the_whole_ring() {
        for reverse in [false, true] {
            let start = retarget(None, reverse);
            assert_eq!(start.is_sign_negative(), reverse);
            assert!(
                (retarget(Some(retarget(Some(start), reverse)), !reverse) - start).abs() < 1e-6
            );
            let mut turn = start;
            for _ in 0..500 {
                turn = retarget(Some(turn), reverse);
                assert!(turn.abs() <= 1.45);
            }
            assert!(retarget(Some(turn), !reverse).abs() < 0.5);
        }
    }

    #[test]
    fn desktop_viewport_keeps_perspective_clear_of_either_panel_edge() {
        assert!(Viewport::fit(300, 600, 0, 60, 60).is_none());
        assert!(Viewport::fit(600, 350, 120, 0, 52).is_none());
        for (width, height) in [
            (700, 450),
            (1280, 720),
            (1600, 1000),
            (3440, 1440),
            (900, 1440),
        ] {
            for (top, bottom) in [(0, 0), (0, 64), (80, 0)] {
                let view = Viewport::fit(width, height, top, bottom, 72).unwrap();
                assert!(view.title_bottom >= bottom);
                let pixels = view.texture_width(width, 1);
                assert!((384..=1024).contains(&pixels) && pixels % 64 == 0);
                assert!(view.texture_width(width, 2) >= pixels);
                assert_eq!(view.texture_width(width, 8), 1024);
                let cards = neighborhood(&(0..11).collect::<Vec<_>>(), 0);
                for step in -15..=15 {
                    for pose in poses(&cards, step as f32 / 10.) {
                        let [a, b, c, d, e, f, g, h, i] = view.project(pose.perspective);
                        for (u, v) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                            let w = u * c + v * f + i;
                            let x = (1. + (u * a + v * d + g) / w) * width as f32 * 0.5;
                            let y = (1. - (u * b + v * e + h) / w) * height as f32 * 0.5;
                            assert!(x > 0. && x < width as f32);
                            assert!(y > top as f32 && y < (height - view.title_bottom - 72) as f32);
                        }
                    }
                }
            }
        }
    }
}
