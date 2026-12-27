// SPDX-License-Identifier: GPL-3.0-only
//! Smooth the displayed pointer only. Keep a small part of the displacement
//! for the next sample, independent of the device's USB polling rate.
//! No buffer of events, timers, synthetic motion or work while stationary.
#[derive(Debug, Default)]
pub(crate) struct Filter {
    last_us: Option<u64>,
    carry: (f64, f64),
}

impl Filter {
    pub fn motion(&mut self, now_us: u64, (dx, dy): (f64, f64), strength: i32) -> (f64, f64) {
        let elapsed = self
            .last_us
            .replace(now_us)
            .and_then(|t| now_us.checked_sub(t));
        // Start a new gesture immediately after a pause. Never replay an
        // old displacement into the first movement after a pointer lock.
        let Some(dt) = elapsed.filter(|&dt| dt < 40_000 && strength > 0) else {
            self.carry = (0., 0.);
            return (dx, dy);
        };
        let amount = f64::from(strength) / 100.;
        let tau = 10_000. * amount;
        let mut hold = tau / (tau + dt.max(1) as f64);
        // A quick reversal must not continue in the old direction.
        // Clear only that axis so a turn still tracks the other one.
        let combine = |d: f64, old: f64| if d * old < 0. { d } else { d + old };
        let x = combine(dx, self.carry.0);
        let y = combine(dy, self.carry.1);
        // Fast motion should stay responsive even at maximum strength.
        // Bound lag in logical pixels across both axes, including diagonals.
        let distance_sq = x * x + y * y;
        let limit = 3. * amount;
        if hold * hold * distance_sq > limit * limit {
            hold = limit / distance_sq.sqrt();
        }
        self.carry = (x * hold, y * hold);
        (x - self.carry.0, y - self.carry.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_and_idle_are_immediate_no_jump_after_pause() {
        let mut filter = Filter::default();
        assert_eq!(filter.motion(1, (2., 1.), 100), (2., 1.));
        assert!(filter.motion(1_001, (1., 0.), 100).0 < 1.);
        assert_eq!(filter.motion(101_001, (-1., 0.), 100), (-1., 0.));
        assert_eq!(filter.motion(102_001, (0., 10.), 0), (0., 10.));
        assert_eq!(filter.motion(102_002, (-2., -1.), 0), (-2., -1.));
    }

    #[test]
    fn a_slow_reversal_never_keeps_moving_forward() {
        let mut f = Filter::default();
        f.motion(0, (1., 0.), 100);
        f.motion(1_000, (24., 9.), 100);
        let (x, y) = f.motion(2_000, (-0.25, 2.), 100);
        assert!(x < 0. && y > 0.);
    }

    #[test]
    fn jitter_is_reduced_without_losing_long_distance_motion() {
        let mut f = Filter::default();
        f.motion(0, (1., 0.), 100);
        let forward = f.motion(1_000, (1., 0.), 100).0;
        let reverse = f.motion(2_000, (-1., 0.), 100).0;
        assert!(forward > 0. && forward < 0.2 && reverse < 0. && reverse > -0.2);
        for period in [125, 1_000, 8_000, 16_000] {
            let mut f = Filter::default();
            let (mut x, mut y) = (0., 0.);
            for i in 0..200 {
                let (dx, dy) = f.motion(i * period, (6., -8.), 100);
                x += dx;
                y += dy;
                let n = (i + 1) as f64;
                assert!((x - 6. * n).hypot(y + 8. * n) <= 3.00001);
            }
        }
    }
}
