//! Buffer complete frames for SVG effects that change paths, colors or
//! nested shapes. The display clock chooses which image to show. The cost
//! of recent renders and the selected frame rate limit how far to sample
//! ahead, with room for at most three images.
//!
//! After a long pause, schedule the next sample at the current time if the
//! renderer has fallen behind. Replaying missed frames would delay recovery.

use super::Playback;
use std::collections::VecDeque;

#[derive(Clone)]
pub(super) struct Frame {
    /// A resize or a change of fit can replace a frame at the same time.
    /// Identify its pixels by insertion order, never by timestamp or the
    /// address of a Cairo buffer that an allocator can later reuse.
    pub serial: u64,
    time: f64,
    pub image: cairo::ImageSurface,
}

/// One or two immutable, reference-counted images. Cloning a surface only
/// borrows its pixels for a little longer, without copying the backing store.
/// Both backends consume this same snapshot and use the same interpolation.
pub(super) struct Blend {
    pub first: Frame,
    pub next: Option<(Frame, f64)>,
}

pub(super) struct Frames {
    ready: VecDeque<Frame>,
    target: (i32, i32),
    cost: f64,
    serial: u64,
}

impl Frames {
    pub fn new(first: cairo::ImageSurface) -> Self {
        Self {
            target: (first.width(), first.height()),
            ready: VecDeque::from([Frame {
                serial: 1,
                time: 0.,
                image: first,
            }]),
            cost: 0.,
            serial: 1,
        }
    }

    pub fn size(&self) -> (i32, i32) {
        self.target
    }

    pub fn reset(&mut self, size: (i32, i32)) {
        self.target = size;
        // Keep a complete image on screen while resizing or changing fit.
        self.ready.truncate(1);
        self.cost = 0.;
    }

    pub fn replace(&mut self, image: cairo::ImageSurface, time: f64) {
        self.ready.clear();
        self.insert(image, time);
    }

    pub fn push(&mut self, image: cairo::ImageSurface, time: f64, cost: f64) {
        // Respond quickly to expensive effects, recover quality gradually.
        self.cost = cost.max(self.cost * 0.9 + cost * 0.1);
        self.insert(image, time);
    }

    fn insert(&mut self, image: cairo::ImageSurface, time: f64) {
        self.serial = self.serial.wrapping_add(1);
        self.ready.push_back(Frame {
            serial: self.serial,
            time,
            image,
        });
    }

    pub fn end(&self) -> f64 {
        self.ready.back().unwrap().time
    }

    /// The longest interval wins. A deliberately slow render budget never
    /// starts back-to-back work to make up for a missed frame.
    pub fn next(&self, now: f64, period: f64, fps: u8) -> Option<f64> {
        if self.ready.len() >= 3 {
            return None;
        }
        let limit = if fps == 0 {
            period
        } else {
            period.max(1. / f64::from(fps))
        };
        let step = limit.max((self.cost * 1.12).min(0.4));
        // Discard the missed part of the timeline after unmapping or a
        // delayed worker. There is no backlog of historical frame jobs.
        Some((self.end() + step).max(now))
    }

    pub fn advance(&mut self, time: f64, smooth: bool) -> f64 {
        while self.ready.get(1).is_some_and(|f| f.time <= time + 0.000_01) {
            self.ready.pop_front();
        }
        if smooth {
            time.clamp(self.ready[0].time, self.end())
        } else {
            self.ready[0].time
        }
    }

    pub fn blend(&self, time: f64) -> Blend {
        let first = &self.ready[0];
        let next = self
            .ready
            .get(1)
            .filter(|f| time > first.time && f.time > first.time)
            .map(|next| {
                let weight = ((time - first.time) / (next.time - first.time)).clamp(0., 1.);
                (next.clone(), weight)
            });
        Blend {
            first: first.clone(),
            next,
        }
    }

    pub fn paint(
        &self,
        cr: &cairo::Context,
        width: i32,
        height: i32,
        time: f64,
    ) -> Result<(), cairo::Error> {
        let Blend { first, next } = self.blend(time);
        let paint = |frame: &Frame, opacity: f64| {
            cr.save()?;
            cr.scale(
                f64::from(width) / f64::from(frame.image.width()),
                f64::from(height) / f64::from(frame.image.height()),
            );
            cr.set_source_surface(&frame.image, 0., 0.)?;
            cr.source().set_extend(cairo::Extend::Pad);
            cr.source().set_filter(cairo::Filter::Bilinear);
            cr.paint_with_alpha(opacity)?;
            cr.restore()
        };
        paint(&first, 1.)?;
        if let Some((next, opacity)) = next {
            // A crossfade is reserved for shapes without a reusable motion
            // layer. Translation and rotation use the actual vector path.
            paint(&next, opacity)?;
        }
        Ok(())
    }
}

/// Quantize only a strict cap, anchored to the timeline. Never measure
/// delays relative to the end of a worker job, which would accumulate drift.
pub(super) fn sample_time(now: f64, prefs: Playback) -> f64 {
    if prefs.fps == 0 || prefs.smooth {
        now
    } else {
        let hz = f64::from(prefs.fps);
        // The compositor can round the refresh period to whole
        // microseconds. Tolerate a half millisecond at slot boundaries.
        ((now + 0.0005) * hz).floor() / hz
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn low_fps_smoothing_and_strict_caps_stay_in_phase() {
        for hz in [60, 120, 240] {
            let mut p = Playback {
                fps: 12,
                ..Playback::default()
            };
            let times = |p| {
                (0..hz * 5)
                    .map(|i| sample_time(i as f64 / hz as f64, p))
                    .collect::<Vec<_>>()
            };
            let smooth = times(p);
            assert!(smooth
                .windows(2)
                .all(|v| (v[1] - v[0] - 1. / hz as f64).abs() < 1e-9));
            p.smooth = false;
            let mut strict = times(p);
            strict.dedup();
            assert_eq!(strict.len(), 60);
            assert_eq!(strict.last(), Some(&(59. / 12.)));
        }
    }

    #[test]
    fn fractional_and_uneven_refresh_rates_keep_the_selected_cadence() {
        for refresh in [59.94, 75., 90., 119.88, 144., 165., 239.76] {
            for fps in [12, 20, 30, 60] {
                let prefs = Playback {
                    fps,
                    smooth: false,
                    ..Playback::default()
                };
                let mut previous = 0.;
                let mut changes = 0;
                for i in 1..=6000 {
                    let now = (f64::from(i) * 1_000_000. / refresh).round() / 1_000_000.;
                    let sample = sample_time(now, prefs);
                    assert!(sample >= previous);
                    assert!(sample - now <= 0.000_501 && now - sample <= 1. / f64::from(fps));
                    changes += i32::from(sample != previous);
                    previous = sample;
                }
                let expected = 6000. * f64::from(fps).min(refresh) / refresh;
                assert!(
                    (f64::from(changes) - expected).abs() <= 1.0,
                    "{refresh} Hz at {fps} fps"
                );
            }
        }
    }

    #[test]
    fn old_profiles_gain_smoothing_and_keep_the_requested_rate() {
        let old: Playback =
            serde_json::from_str(r#"{"fps":12,"fit":"cover","paused":false}"#).unwrap();
        assert!(old.smooth);
        assert_eq!(old.normalized().fps, 12);
        assert_eq!(Playback::default().fps, 0);
    }

    #[test]
    fn repeats_reuse_the_same_pixels_but_replacements_have_fresh_ids() {
        let image = || cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
        let mut frames = Frames::new(image());
        frames.push(image(), 1., 0.02);
        assert!(frames.blend(0.).next.is_none());
        let pair = frames.blend(0.25);
        let (next, opacity) = pair.next.unwrap();
        assert_eq!(opacity, 0.25);
        assert_eq!(frames.blend(0.75).next.unwrap().0.serial, next.serial);
        frames.advance(1., true);
        assert_eq!(frames.blend(1.).first.serial, next.serial);
        frames.reset((1, 1));
        frames.replace(image(), 1.);
        assert_ne!(frames.blend(1.).first.serial, next.serial);
    }

    #[test]
    fn fills_slow_frames_but_keeps_exact_endpoints() {
        let pixel = |v| {
            let image = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
            let cr = cairo::Context::new(&image).unwrap();
            cr.set_source_rgb(v, v, v);
            cr.paint().unwrap();
            image
        };
        let mut frames = Frames::new(pixel(0.));
        frames.push(pixel(1.), 0.1, 0.001);
        let mut result = pixel(0.);
        {
            let cr = cairo::Context::new(&result).unwrap();
            frames.paint(&cr, 1, 1, 0.05).unwrap();
        }
        assert!((126..=129).contains(&result.data().unwrap()[1]));
        assert_eq!(frames.advance(0.05, false), 0.);
        assert_eq!(frames.advance(0.05, true), 0.05);
        assert_eq!(frames.advance(0.12, true), 0.1);
    }
}
