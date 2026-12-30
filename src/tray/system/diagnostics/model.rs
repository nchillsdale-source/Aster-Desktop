//! The report contains only the top few processes and aggregate timings.
//! Never keep a process handle or grant a task action from sampled data.
use super::super::tasks::process::{Counters, Identity};
use crate::shell::FrameStats;
use std::{cmp::Reverse, time::Duration};

pub(super) const SECONDS: usize = 10;
pub(super) const HEARTBEAT: Duration = Duration::from_millis(50);

#[derive(Default)]
pub(super) struct Delays {
    pub count: u32,
    pub worst_ms: u64,
    pub worst_tick: usize,
}

impl Delays {
    /// Account for the *extra* time spent waiting for the main loop.
    pub fn observe(&mut self, previous: Duration, now: Duration, step: Duration) {
        let due = previous + HEARTBEAT;
        let late = now.saturating_sub(due);
        if late >= Duration::from_millis(50) {
            self.count += 1;
        }
        let ms = late.as_millis() as u64;
        if ms > self.worst_ms {
            self.worst_ms = ms;
            // The normal wait before the deadline is not a stall. When
            // lateness spans two samples, use the one with more overlap.
            self.worst_tick = (0..SECONDS)
                .max_by_key(|&tick| {
                    let start = step * tick as u32;
                    let end = (start + step).min(now);
                    (end.saturating_sub(start.max(due)), Reverse(tick))
                })
                .unwrap_or(0);
        }
    }
}

#[derive(Clone)]
pub(super) struct Peak {
    pub name: String,
    pub pid: i32,
    pub value: u64,
}

#[derive(Default)]
pub(super) struct Report {
    pub delays: Delays,
    pub frames: FrameStats,
    pub intervals: usize,
    pub cpu: Vec<Peak>,
    pub memory: Vec<Peak>,
    pub limited: bool,
    pub process_reads: usize,
    busy: [Option<Peak>; SECONDS],
    worst: Option<(usize, u32)>,
}

impl Report {
    pub fn frames(&mut self, tick: usize, sample: FrameStats) {
        self.intervals += 1;
        let sum = &mut self.frames;
        sum.frames = sum.frames.saturating_add(sample.frames);
        sum.adaptive = sum.adaptive.saturating_add(sample.adaptive);
        sum.over_budget = sum.over_budget.saturating_add(sample.over_budget);
        sum.longest_us = sum.longest_us.max(sample.longest_us);
        if sample.over_budget > self.worst.map_or(0, |(_, count)| count) {
            self.worst = Some((tick, sample.over_budget));
        }
    }

    pub fn overlap(&self) -> Option<(usize, &Peak)> {
        let tick = self
            .worst
            .map(|(i, _)| i)
            .or_else(|| (self.delays.count > 0).then_some(self.delays.worst_tick))?;
        self.busy.get(tick)?.as_ref().map(|top| (tick, top))
    }
}

// Keys include the kernel process start time and inode. Name or PID alone
// would join unrelated processes if a program restarted during the check.
#[derive(Default)]
pub(super) struct Tasks {
    peaks: std::collections::HashMap<Identity, (Option<u32>, u64)>,
    last: Option<Counters>,
}

impl Tasks {
    pub fn collect(&mut self, tick: Option<usize>, sample: Option<Counters>, report: &mut Report) {
        if let Some(current) = &sample {
            report.limited |= current.limited;
            report.process_reads += 1;
            let mut busy = None;
            for (id, cpu, rss) in current.usage(self.last.as_ref()) {
                let row = self.peaks.entry(id.clone()).or_default();
                row.0 = row.0.max(cpu);
                row.1 = row.1.max(rss);
                if let Some(value) = cpu.filter(|v| *v > 0) {
                    let rank = (value, Reverse(id.pid));
                    if busy.is_none_or(|(best, _)| rank > best) {
                        busy = Some((rank, id));
                    }
                }
            }
            if let (Some(i), Some(((value, _), id))) = (tick, busy) {
                report.busy[i] = Some(Peak::new(id, value.into()));
            }
        }
        // Never attribute work across an unreadable interval.
        self.last = sample;
    }

    pub fn finish(self, report: &mut Report) {
        for (id, (cpu, memory)) in self.peaks {
            if let Some(value) = cpu.filter(|v| *v > 0) {
                report.cpu.push(Peak::new(&id, value.into()));
            }
            if memory > 0 {
                report.memory.push(Peak::new(&id, memory));
            }
        }
        report.cpu = top(report.cpu.drain(..));
        report.memory = top(report.memory.drain(..));
    }
}

impl Peak {
    fn new(id: &Identity, value: u64) -> Self {
        Self {
            name: id.name.clone(),
            pid: id.pid,
            value,
        }
    }
}

fn top(values: impl Iterator<Item = Peak>) -> Vec<Peak> {
    let mut items: Vec<_> = values.collect();
    items.sort_unstable_by_key(|p| (Reverse(p.value), p.pid));
    items.into_iter().take(3).collect()
}

#[cfg(test)]
pub(super) fn fixture(report: &mut Report) {
    let example = |name: &str, pid, value| Peak {
        name: name.to_owned(),
        pid,
        value,
    };
    report.cpu = vec![
        example("Video Editor", 810, 136),
        example("Browser", 243, 58),
        example("aster-comp", 138, 12),
    ];
    report.memory = vec![
        example("Browser", 243, 3 << 30),
        example("Video Editor", 810, 1587 << 20),
        example("Terminal", 822, 125 << 20),
    ];
    report.process_reads = SECONDS + 1;
    report.busy[3] = report.cpu.first().cloned();
    for i in 0..SECONDS {
        report.frames(
            i,
            FrameStats {
                frames: 144,
                adaptive: 132,
                longest_us: 9840,
                over_budget: if i == 3 { 8 } else { 0 },
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missed_deadline_uses_the_cpu_sample_overlapping_the_delay() {
        let step = Duration::from_secs(1);
        for (previous, now, expected) in [
            (980, 1170, 1), // deadline at 1.03 s
            (930, 1130, 1), // 20 ms before the boundary, 130 ms after
            (810, 1010, 0), // 140 ms before the boundary, 10 ms after
            (850, 2600, 1), // middle second completely blocked
            (950, 3000, 1), // ties favor the first missed sample
        ] {
            let mut delays = Delays::default();
            delays.observe(
                Duration::from_millis(previous),
                Duration::from_millis(now),
                step,
            );
            assert_eq!(delays.worst_tick, expected);
            assert_eq!(delays.count, 1);
            assert_eq!(delays.worst_ms, now - previous - 50);
        }
    }

    #[test]
    fn only_late_heartbeats_count_and_idle_has_no_culprit() {
        let mut report = Report::default();
        for (tick, ms) in [50, 52, 99, 100, 176, 95].into_iter().enumerate() {
            let previous = Duration::from_secs(tick as u64);
            report.delays.observe(
                previous,
                previous + Duration::from_millis(ms),
                Duration::from_secs(1),
            );
        }
        assert_eq!(
            (
                report.delays.count,
                report.delays.worst_ms,
                report.delays.worst_tick
            ),
            (2, 126, 4)
        );
        assert!(report.overlap().is_none());
        assert_eq!(report.intervals, 0);
        report.frames(1, FrameStats::default());
        assert_eq!(report.intervals, 1);
        assert_eq!(report.frames.frames, 0);
    }

    #[test]
    fn reports_peak_in_slow_interval_and_distinguishes_a_missing_sample() {
        let mut report = Report::default();
        fixture(&mut report);
        assert_eq!(report.frames.frames, 1440);
        assert_eq!(report.frames.over_budget, 8);
        assert_eq!(report.frames.adaptive, 1320);
        assert_eq!(report.overlap().unwrap().0, 3);
        assert_eq!(report.overlap().unwrap().1.value, 136);
        report.busy[3] = None;
        assert!(report.overlap().is_none());
    }

    #[test]
    fn peaks_sort_by_usage_then_pid_without_combining_names() {
        let values = top([5, 7, 1, 3, 2].into_iter().map(|pid| Peak {
            name: "Browser".into(),
            pid,
            value: if pid == 5 { 120 } else { 75 },
        }));
        assert_eq!(values.iter().map(|p| p.pid).collect::<Vec<_>>(), [5, 1, 2]);
    }
}
