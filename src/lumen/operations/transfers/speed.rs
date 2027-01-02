//! A short rolling sample per transfer, scoped to its running intervals.
//! Speed and ETA are estimates for payload bytes. Comparisons read data
//! twice and do not count those bytes as additional payload.
use super::flow::Flow;
use crate::locale::tr;
use std::{
    collections::VecDeque,
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};

const SAMPLES: usize = 173;

pub(super) struct Speed {
    from: Instant,
    previous: u64,
    previous_time: [u64; 3],
    pub recent: VecDeque<f64>,
    pub rate: f64,
    hint: &'static str,
    stalled: u32,
}

impl Default for Speed {
    fn default() -> Self {
        Self {
            from: Instant::now(),
            previous: 0,
            previous_time: [0; 3],
            recent: VecDeque::new(),
            rate: 0.,
            hint: "",
            stalled: 0,
        }
    }
}

fn durations(flow: &Flow) -> [u64; 3] {
    [
        flow.reading.load(Relaxed),
        flow.writing.load(Relaxed),
        flow.throttled.load(Relaxed),
    ]
}

fn bottleneck([reading, writing, waiting]: [u64; 3]) -> &'static str {
    if waiting > reading + writing && waiting > 100_000 {
        "Speed limit active"
    } else if reading > writing * 2 && reading > 100_000 {
        "Reading from source"
    } else if writing > reading * 2 && writing > 100_000 {
        "Writing to destination"
    } else {
        ""
    }
}

impl Speed {
    pub fn reset(&mut self, bytes: u64, flow: &Flow) {
        self.from = Instant::now();
        self.previous = bytes;
        self.previous_time = durations(flow);
        self.stalled = 0;
        self.rate = 0.;
        self.hint = "";
    }

    pub fn tick(&mut self, bytes: u64, flow: &Flow) {
        let now = Instant::now();
        let span = now.duration_since(self.from);
        if span < Duration::from_millis(240) {
            return;
        }
        let payload = bytes.saturating_sub(self.previous);
        self.previous = bytes;
        self.from = now;
        let timing = durations(flow);
        self.hint = bottleneck(std::array::from_fn(|i| {
            timing[i].saturating_sub(self.previous_time[i])
        }));
        self.previous_time = timing;
        let rate = payload as f64 / span.as_secs_f64();
        self.stalled = if payload == 0 {
            self.stalled.saturating_add(1)
        } else {
            0
        };
        self.rate = if self.rate == 0. || self.stalled >= 12 {
            rate
        } else {
            self.rate * 0.65 + rate * 0.35
        };
        self.recent.push_back(rate);
        if self.recent.len() > SAMPLES {
            self.recent.pop_front();
        }
    }

    pub fn hint(&self) -> &'static str {
        if self.stalled >= 12 {
            tr("Waiting for storage")
        } else {
            tr(self.hint)
        }
    }

    pub fn eta(&self, left: u64) -> Option<String> {
        if self.rate < 1. || left == 0 {
            return None;
        }
        let seconds = (left as f64 / self.rate).ceil() as u64;
        Some(if seconds >= 3600 {
            format!("~{} h {} min", seconds / 3600, seconds % 3600 / 60)
        } else if seconds >= 60 {
            format!("~{} min {} s", seconds / 60, seconds % 60)
        } else {
            format!("~{seconds} s")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hints_require_a_dominant_cost_and_eta_requires_samples() {
        assert_eq!(bottleneck([500_000, 230_000, 0]), "Reading from source");
        assert_eq!(bottleneck([450_000, 475_000, 0]), "");
        assert_eq!(bottleneck([1000, 400_000, 0]), "Writing to destination");
        assert_eq!(bottleneck([10, 400_000, 500_000]), "Speed limit active");
        let speed = Speed::default();
        assert!(speed.eta(100).is_none());
        let speed = Speed {
            rate: 100.,
            ..Default::default()
        };
        assert_eq!(speed.eta(61_250).unwrap(), "~10 min 13 s");
        assert_eq!(speed.eta(790_000).unwrap(), "~2 h 11 min");
    }
}
