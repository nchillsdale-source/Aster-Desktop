//! All distances are logical pixels. The center of the wave follows the
//! unmodified row, so an expanding icon never moves its own hover target.

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Motion {
    pub x: f64,
    pub strength: f64,
    last: i64,
}

impl Motion {
    /// Exponential smoothing has the same decay at 60, 120 and 240 Hz.
    /// Bound the lag on fast flicks so the crest stays under the pointer.
    pub fn step(&mut self, target: Option<f64>, time: i64) -> bool {
        let dt = if self.last == 0 {
            0.016
        } else {
            (time - self.last).max(0) as f64 / 1_000_000.
        };
        self.last = time;
        let (strength, decay) = if let Some(x) = target {
            if self.strength == 0. {
                self.x = x;
            }
            self.x = x + ((self.x - x) * (-dt / 0.021).exp()).clamp(-16., 16.);
            if (x - self.x).abs() < 0.10 {
                self.x = x;
            }
            (1., 0.033)
        } else {
            (0., 0.043)
        };
        self.strength = strength + (self.strength - strength) * (-dt / decay).exp();
        if (strength - self.strength).abs() < 0.005 {
            self.strength = strength;
        }
        let settled = self.strength == strength && target.is_none_or(|x| self.x == x);
        if settled {
            self.last = 0;
        }
        settled
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(in crate::panel) struct Shape {
    pub dx: f64,
    pub lift: f64,
    pub size: f64,
}

impl Shape {
    /// Buttons have 7–8 px between the icon and text. Lift the artwork
    /// clear of the caption before its growing edge reaches the letters.
    pub(super) fn clear_caption(&mut self, base: f64, caption: f64) {
        let t = ((self.size - base) / 14.).clamp(0., 1.);
        let clearance = (self.size * 0.5 + caption) * t * t * (3. - 2. * t);
        self.lift = self.lift.max(clearance);
    }
}

pub(super) fn headroom(size: i32, scale: f64, caption: f64, height: i32) -> i32 {
    if scale == 0. {
        return 0;
    }
    let peak = f64::from(size) * scale;
    let outside = if caption > 0. {
        peak + caption - f64::from(height) * 0.5
    } else {
        0.
    };
    (peak * 0.6).max(outside).ceil() as i32 + 6
}

/// A compact bell shape with zero slope at the center and at both ends.
/// Spread neighbors gently at the shoulders, leaving the peak centered.
/// The peak crosses the inner edge even for a tall Dock with small icons.
pub(in crate::panel) fn shape(
    distance: f64,
    pitch: f64,
    size: f64,
    height: f64,
    scale: f64,
    strength: f64,
) -> Shape {
    let steps = distance / pitch;
    let gap = pitch - size;
    let growth = size * (scale - 1.);
    // Narrow the crest for a crowded row, while still lifting neighbors.
    let radius = (4.4 * gap / growth).clamp(2.1, 2.85);
    let u = (steps.abs() / radius).min(1.);
    let weight = (1. - u * u).powi(3) * strength;
    // Integrate the same bell from the pointer to this icon. Spread by
    // the extra width in that interval minus the available empty space.
    // This also moves the next neighbor out of a very large icon's way.
    let extra = growth * radius * (u - u.powi(3) + 0.6 * u.powi(5) - u.powi(7) / 7.);
    let space = steps.abs() * (gap - size * 0.10).max(1.);
    Shape {
        dx: steps.signum() * (extra - space).max(0.) * strength,
        lift: (height * 0.5 + size * scale * 0.08) * weight,
        size: size + growth * weight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_crest_lifts_neighbors_and_tapers_symmetrically() {
        let at = |steps: f64| shape(steps * 49., 49., 31., 65., 1.85, 1.);
        let crest = at(0.);
        assert_eq!(crest.dx, 0.);
        assert_eq!(crest.size, 31. * 1.85);
        assert!(crest.lift > 65. / 2.);
        for steps in [0.5, 1., 2.] {
            let (left, right) = (at(-steps), at(steps));
            assert!(right.dx > 0. && right.size < crest.size && right.size > 31.);
            assert_eq!(left.lift, right.lift);
            assert_eq!(left.size, right.size);
            assert_eq!(left.dx, -right.dx);
        }
        assert!(at(1.).lift > at(2.).lift);
        assert_eq!(at(3.).lift, 0.);
        assert_eq!(at(3.).size, 31.);
    }

    #[test]
    fn dense_icon_centers_stay_separated_at_maximum_wave_size() {
        for (size, pitch) in [(25., 33.), (31., 49.), (40., 52.), (40., 58.)] {
            for step in -50..50 {
                let at = f64::from(step) * pitch / 10.;
                let first = shape(at, pitch, size, 65., 2.2, 1.);
                let next = shape(at + pitch, pitch, size, 65., 2.2, 1.);
                let distance = (pitch + next.dx - first.dx).hypot(next.lift - first.lift);
                assert!(distance > (first.size + next.size) / 2.);
            }
        }
    }

    #[test]
    fn wave_maximum_fits_the_overlay_and_clears_either_edge() {
        assert_eq!(headroom(40, 0., 0., 40), 0);
        for size in [16., 23., 25., 31., 40.] {
            for scale in [1.4, 1.85, 2.2] {
                for height in [40., 65., 112.] {
                    for caption in [0., 17., 27.] {
                        let room = f64::from(headroom(size as i32, scale, caption, height as i32));
                        let mut peak = shape(0., size + 14., size, height, scale, 1.);
                        if caption > 0. {
                            peak.clear_caption(size, caption);
                            if peak.size - size >= 14. {
                                assert!(peak.lift >= peak.size * 0.5 + caption);
                            }
                        }
                        let outside = peak.lift + peak.size * 0.5 - height * 0.5;
                        assert!(outside > size * 0.5 && outside + 2. < room);
                    }
                    let idle = shape(0., size + 14., size, height, scale, 0.);
                    assert_eq!((idle.dx, idle.lift, idle.size), (0., 0., size));
                }
            }
        }
    }

    #[test]
    fn wave_reverses_smoothly_and_stops_requesting_frames() {
        let mut motion = Motion::default();
        assert!(!motion.step(Some(40.), 1_000_000));
        let rising = motion.strength;
        assert!(!motion.step(None, 1_008_000));
        assert!(motion.strength > 0. && motion.strength < rising);
        assert!(!motion.step(Some(360.), 1_016_000));
        assert!(motion.x >= 344. && motion.x <= 360.);
        assert!(motion.step(Some(360.), 1_500_000));
        assert_eq!((motion.x, motion.strength), (360., 1.));
        assert!(!motion.step(None, 9_500_000));
        assert!(motion.step(None, 9_900_000));
        assert_eq!(motion.strength, 0.);
    }
}
