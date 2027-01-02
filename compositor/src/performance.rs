// SPDX-License-Identifier: GPL-3.0-only
//! Per-output frame pacing and opt-in KMS measurements. A render thread
//! must never wait for the shell, another output or a sampling timer.
use super::protocol::{DisplayTiming, FrameStats, Reply};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

/// Nominal frame period and longest safe delay for a cursor-only update.
/// The EDID floor is a minimum frequency, so it bounds the *maximum* gap.
/// Leave 2 Hz above it and never suppress the cursor without a usable range.
pub(crate) fn frame_intervals(rate_mhz: u32, min_hz: Option<u32>) -> (Duration, Option<Duration>) {
    if rate_mhz <= 1_000 {
        // Timings stores sub-second intervals. Avoid a zero-duration timer
        // if the driver cannot provide a meaningful refresh rate.
        return (Duration::from_secs_f64(1. / 60.), None);
    }
    let nominal = Duration::from_secs_f64(1_000. / f64::from(rate_mhz));
    let gap = min_hz
        .filter(|min| *min > 0)
        .map(|min| min.saturating_add(2).max(30))
        .filter(|hz| hz.saturating_mul(1_000) < rate_mhz)
        .map(|hz| Duration::from_secs_f64(1. / f64::from(hz)));
    (nominal, gap)
}

/// One failed Automatic enable per fullscreen interval per output. Never
/// suppress a disable, a manual request or a request after reconfiguration.
#[derive(Default)]
pub(crate) struct VrrRetry {
    declined: bool,
}

impl VrrRetry {
    /// Run under the existing compositor lock. On failure Smithay leaves
    /// the pending value unchanged, so pacing must still use that value.
    pub(crate) fn apply(
        &mut self,
        automatic: bool,
        requested: bool,
        pending: bool,
        set: impl FnOnce(bool) -> bool,
    ) -> bool {
        if !automatic || !requested || pending {
            self.declined = false;
        }
        if requested == pending || self.declined {
            return pending;
        }
        if set(requested) {
            return requested;
        }
        self.declined = automatic && requested;
        pending
    }
}

const LEASE: Duration = Duration::from_secs(3);

// The single shell owns this subscription. It cannot drain the independent
// ten-second diagnostic run. Never wait for a reader on a render thread.
static DISPLAY_ACTIVE: AtomicBool = AtomicBool::new(false);
static DISPLAY: Mutex<Option<DisplayProbe>> = Mutex::new(None);

struct DisplayProbe {
    output: String,
    last_read: Instant,
    previous: Option<Duration>,
    intervals: u32,
    total_us: u64,
    timing: DisplayTiming,
}

impl DisplayProbe {
    fn record(&mut self, output: &str, clock: Duration) {
        if self.output != output {
            return;
        }
        self.timing.frames = self.timing.frames.saturating_add(1);
        if let Some(gap) = self
            .previous
            .replace(clock)
            .and_then(|old| clock.checked_sub(old))
            .filter(|gap| (Duration::from_micros(1)..=LEASE).contains(gap))
        {
            let us = gap.as_micros() as u32;
            self.intervals = self.intervals.saturating_add(1);
            self.total_us = self.total_us.saturating_add(u64::from(us));
            self.timing.longest_us = self.timing.longest_us.max(us);
        }
    }
}

fn poll_display(
    slot: &mut Option<DisplayProbe>,
    output: Option<String>,
    now: Instant,
) -> DisplayTiming {
    let Some(output) = output else {
        *slot = None;
        return DisplayTiming::default();
    };
    if let Some(probe) = slot
        .as_mut()
        .filter(|probe| probe.output == output && now.duration_since(probe.last_read) <= LEASE)
    {
        let mut timing = std::mem::take(&mut probe.timing);
        timing.elapsed_us = now.duration_since(probe.last_read).as_micros() as u32;
        // FPS counts presentations in the polling window. Both frame times
        // use the same actual intervals, including the one across its edge.
        let count = u64::from(std::mem::take(&mut probe.intervals));
        timing.average_us = std::mem::take(&mut probe.total_us)
            .checked_div(count)
            .unwrap_or(0) as u32;
        probe.last_read = now;
        return timing;
    }
    *slot = Some(DisplayProbe {
        output,
        last_read: now,
        previous: None,
        intervals: 0,
        total_us: 0,
        timing: DisplayTiming::default(),
    });
    DisplayTiming::default()
}

pub(crate) fn sample_display(output: Option<String>) -> Reply {
    let Ok(mut slot) = DISPLAY.lock() else {
        return Reply::Unavailable;
    };
    let timing = poll_display(&mut slot, output, Instant::now());
    DISPLAY_ACTIVE.store(slot.is_some(), Ordering::Release);
    Reply::DisplayTiming(timing)
}

#[inline]
pub(crate) fn display_presented(output: &str, clock: Duration) {
    if !DISPLAY_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let Ok(mut slot) = DISPLAY.try_lock() else {
        return;
    };
    if let Some(probe) = slot.as_mut() {
        if probe.last_read.elapsed() > LEASE {
            *slot = None;
            DISPLAY_ACTIVE.store(false, Ordering::Release);
        } else {
            probe.record(output, clock);
        }
    }
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PROBE: Mutex<Option<Probe>> = Mutex::new(None);

/// The compositor's event loop owns both subscriptions. Stop collecting
/// before clearing any partially measured intervals. A quick unlock must
/// never make counts or timings from the lock screen available to either.
pub(crate) fn revoke_for_lock() {
    ACTIVE.store(false, Ordering::Release);
    DISPLAY_ACTIVE.store(false, Ordering::Release);
    if let Ok(mut probe) = PROBE.lock() {
        *probe = None;
    }
    if let Ok(mut display) = DISPLAY.lock() {
        *display = None;
    }
}

struct Probe {
    id: u64,
    last_read: Instant,
    stats: FrameStats,
}

/// The first read arms the probe. Every subsequent read drains one interval.
/// A stale client cannot stop a newer run or consume its results.
pub(crate) fn sample(id: u64, finish: bool) -> Reply {
    let Ok(mut slot) = PROBE.lock() else {
        return Reply::Unavailable;
    };
    let reply = poll(&mut slot, id, finish, Instant::now());
    ACTIVE.store(slot.is_some(), Ordering::Release);
    reply
}

fn poll(slot: &mut Option<Probe>, id: u64, finish: bool, now: Instant) -> Reply {
    if slot
        .as_ref()
        .is_some_and(|p| now.duration_since(p.last_read) > LEASE)
    {
        *slot = None;
    }
    if id == 0 || slot.as_ref().is_some_and(|p| p.id != id) {
        return Reply::Unavailable;
    }
    let previous = slot.take().map(|p| p.stats);
    if !finish {
        *slot = Some(Probe {
            id,
            last_read: now,
            stats: FrameStats::default(),
        });
    } else if previous.is_none() {
        return Reply::Unavailable;
    }
    Reply::Frames(previous.unwrap_or_default())
}

/// The existing KMS timers measure preparation and drawing. Do not count
/// the gap between updates, vblank waits, or deliberate VRR pacing as work.
#[inline]
pub(crate) fn presented(draw: Duration, refresh: Duration, adaptive: bool) {
    if !ACTIVE.load(Ordering::Acquire) || refresh.is_zero() {
        return;
    }
    let Ok(mut slot) = PROBE.try_lock() else {
        return;
    };
    if let Some(window) = slot.as_mut() {
        if window.last_read.elapsed() > LEASE {
            *slot = None;
            ACTIVE.store(false, Ordering::Release);
        } else {
            record(&mut window.stats, draw, refresh, adaptive);
        }
    }
}

fn record(stats: &mut FrameStats, draw: Duration, refresh: Duration, adaptive: bool) {
    stats.frames = stats.frames.saturating_add(1);
    stats.longest_us = stats
        .longest_us
        .max(draw.as_micros().min(u32::MAX as u128) as u32);
    stats.over_budget = stats.over_budget.saturating_add(u32::from(draw > refresh));
    stats.adaptive = stats.adaptive.saturating_add(u32::from(adaptive));
}

#[cfg(test)]
mod tests {
    use super::*;

    static SHARED_PROBES: Mutex<()> = Mutex::new(());

    #[test]
    fn aster_lock_revokes_both_display_and_diagnostic_samples() {
        let _guard = SHARED_PROBES.lock().unwrap();
        let monitor = || Some("DP-7".to_string());
        let _ = sample_display(monitor());
        let _ = sample(77, false);
        display_presented("DP-7", Duration::from_secs(8));
        presented(Duration::from_millis(12), Duration::from_millis(16), false);
        revoke_for_lock();
        display_presented("DP-7", Duration::from_secs(9));
        presented(Duration::from_millis(15), Duration::from_millis(16), false);
        assert!(!ACTIVE.load(Ordering::Acquire));
        assert!(!DISPLAY_ACTIVE.load(Ordering::Acquire));
        assert!(matches!(sample(77, true), Reply::Unavailable));
        assert!(matches!(
            sample_display(monitor()),
            Reply::DisplayTiming(DisplayTiming { frames: 0, .. })
        ));
        let _ = sample_display(None);
    }

    #[test]
    fn display_timing_tracks_one_output_and_gaps_across_samples() {
        let now = Instant::now();
        let mut probe = None;
        let dp = || Some("DP-1".to_string());
        assert_eq!(
            poll_display(&mut probe, dp(), now),
            DisplayTiming::default()
        );
        let s = probe.as_mut().unwrap();
        s.record("DP-1", Duration::from_millis(980));
        s.record("DP-2", Duration::from_millis(988));
        s.record("DP-1", Duration::from_millis(996));
        assert_eq!(
            poll_display(&mut probe, dp(), now + Duration::from_secs(1)),
            DisplayTiming {
                frames: 2,
                elapsed_us: 1_000_000,
                average_us: 16_000,
                longest_us: 16_000
            }
        );
        probe
            .as_mut()
            .unwrap()
            .record("DP-1", Duration::from_millis(1022));
        probe
            .as_mut()
            .unwrap()
            .record("DP-1", Duration::from_millis(1032));
        let t = poll_display(&mut probe, dp(), now + Duration::from_secs(2));
        assert_eq!((t.frames, t.average_us, t.longest_us), (2, 18_000, 26_000));
        let idle = poll_display(&mut probe, dp(), now + Duration::from_secs(3));
        assert_eq!((idle.frames, idle.average_us, idle.longest_us), (0, 0, 0));
        let stale = now + Duration::from_secs(7);
        assert_eq!(
            poll_display(&mut probe, dp(), stale),
            DisplayTiming::default()
        );
        probe
            .as_mut()
            .unwrap()
            .record("DP-1", Duration::from_secs(7));
        assert_eq!(
            poll_display(&mut probe, Some("DP-2".into()), stale),
            DisplayTiming::default()
        );
        assert_eq!(probe.as_ref().unwrap().previous, None);
        let _ = poll_display(&mut probe, None, stale);
        assert!(probe.is_none());
    }

    #[test]
    fn overlay_sampling_is_independent_of_diagnostics() {
        let _guard = SHARED_PROBES.lock().unwrap();
        let _ = sample_display(Some("DP-1".to_string()));
        display_presented("DP-1", Duration::from_secs(8));
        assert!(matches!(
            sample_display(Some("DP-1".to_string())),
            Reply::DisplayTiming(DisplayTiming { frames: 1, .. })
        ));
        let _ = sample_display(None);
        assert!(!DISPLAY_ACTIVE.load(Ordering::Acquire));
    }

    #[test]
    fn refresh_changes_preserve_monitor_floor_and_transition_back() {
        let (fast, gap) = frame_intervals(240_000, Some(40));
        let (slow, slower_gap) = frame_intervals(144_000, Some(40));
        assert_eq!(fast, Duration::from_nanos(4_166_667));
        assert_eq!(slow, Duration::from_nanos(6_944_444));
        assert_eq!(gap, Some(Duration::from_nanos(23_809_524)));
        assert_eq!(slower_gap, gap);
        assert_eq!(frame_intervals(240_000, Some(40)), (fast, gap));
        assert_eq!(
            frame_intervals(59_940, Some(48)).1,
            Some(Duration::from_millis(20))
        );
        assert_eq!(
            frame_intervals(120_000, Some(20)).1,
            Some(Duration::from_nanos(33_333_333))
        );
    }

    #[test]
    fn missing_or_invalid_ranges_never_skip_cursor_updates() {
        for floor in [None, Some(0), Some(58), Some(60), Some(u32::MAX)] {
            assert!(frame_intervals(60_000, floor).1.is_none());
        }
        for rate in [0, 1_000] {
            let (interval, gap) = frame_intervals(rate, Some(40));
            assert!(!interval.is_zero() && interval < Duration::from_secs(1));
            assert!(gap.is_none());
        }
    }

    #[test]
    fn automatic_refusal_is_local_and_clears_on_exit_or_reconfigure() {
        let mut monitor = VrrRetry::default();
        let mut other = VrrRetry::default();
        assert!(!monitor.apply(true, true, false, |_| false));
        for _ in 0..240 {
            assert!(!monitor.apply(true, true, false, |_| panic!("driver retry")));
        }
        assert!(other.apply(true, true, false, |on| on));
        assert!(!monitor.apply(true, false, false, |_| panic!("already off")));
        assert!(monitor.apply(true, true, false, |on| on));
        assert!(!monitor.apply(true, true, false, |_| false));
        monitor = VrrRetry::default();
        assert!(monitor.apply(true, true, false, |on| on));
    }

    #[test]
    fn refusal_never_blocks_manual_enable_disable_or_rollback() {
        let mut monitor = VrrRetry::default();
        assert!(!monitor.apply(true, true, false, |_| false));
        assert!(monitor.apply(false, true, false, |on| on));
        assert!(monitor.apply(false, false, true, |_| false));
        assert!(!monitor.apply(false, false, true, |on| !on));
        assert!(monitor.apply(true, true, false, |on| on));
        assert!(!monitor.apply(true, false, true, |on| !on));
        assert!(monitor.apply(true, true, false, |on| on));
    }

    #[test]
    fn budget_is_per_output_and_intervals_are_consumed_once() {
        let now = Instant::now();
        let mut slot = None;
        assert!(matches!(poll(&mut slot, 4, false, now), Reply::Frames(_)));
        for (us, interval) in [(6000, 4167), (6000, 16667), (4167, 4167)] {
            record(
                &mut slot.as_mut().unwrap().stats,
                Duration::from_micros(us),
                Duration::from_micros(interval),
                interval == 4167,
            );
        }
        assert!(matches!(poll(&mut slot, 9, true, now), Reply::Unavailable));
        let Reply::Frames(stats) = poll(&mut slot, 4, false, now) else {
            panic!()
        };
        assert_eq!(
            (
                stats.frames,
                stats.over_budget,
                stats.longest_us,
                stats.adaptive
            ),
            (3, 1, 6000, 2)
        );
        let Reply::Frames(next) = poll(&mut slot, 4, true, now) else {
            panic!()
        };
        assert_eq!(next, FrameStats::default());
        assert!(slot.is_none());
    }

    #[test]
    fn idle_client_expires_and_does_not_own_later_samples() {
        let mut slot = None;
        let start = Instant::now();
        let _ = poll(&mut slot, 10, false, start);
        let late = start + LEASE + Duration::from_millis(3);
        assert!(matches!(
            poll(&mut slot, 10, true, late),
            Reply::Unavailable
        ));
        assert!(matches!(poll(&mut slot, 11, false, late), Reply::Frames(_)));
        assert!(matches!(
            poll(&mut slot, 10, false, late),
            Reply::Unavailable
        ));
    }

    #[test]
    fn stopped_or_invalid_probe_does_not_collect() {
        let _guard = SHARED_PROBES.lock().unwrap();
        let _ = sample(0, false);
        presented(Duration::from_millis(25), Duration::from_millis(16), false);
        assert!(matches!(
            sample(55, false),
            Reply::Frames(FrameStats { frames: 0, .. })
        ));
        presented(Duration::from_millis(25), Duration::ZERO, false);
        assert!(matches!(
            sample(55, true),
            Reply::Frames(FrameStats { frames: 0, .. })
        ));
    }
}
