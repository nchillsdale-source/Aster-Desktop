//! CPU and RAM are cheap kernel counters. Read the slower device sensors
//! separately so a missing GPU or one delayed query doesn't invent zeroes.
use super::super::{
    hardware::{self, Hardware},
    readings::{self, Capacity},
};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

pub(super) const STEP: Duration = Duration::from_secs(2);
pub(super) const SENSOR_STEP: Duration = Duration::from_secs(6);
pub(super) const RANGES: [u64; 4] = [60, 300, 900, 3600];
const LIMIT: usize = 1 + (RANGES[3] / STEP.as_secs()) as usize;

pub(super) struct Frame {
    pub at: SystemTime,
    pub epoch: u64,
    pub cpu: Option<u8>,
    pub ram: Option<Capacity>,
    /// None means a scheduled CPU-only tick. An empty Hardware means a
    /// sensor read was attempted and the sensors weren't available.
    pub sensors: Option<Hardware>,
}

pub(super) type Baseline = Option<(SystemTime, String)>;

/// Runs on one GIO worker at a time. Never walk tasks or read user files.
pub(super) fn read(epoch: u64, previous: Baseline, sensors: bool) -> (Frame, Baseline) {
    if cfg!(test) || std::env::var_os("ASTER_TEST_MODE").is_some() {
        let fixture = readings::snapshot();
        return (
            Frame {
                at: SystemTime::now(),
                epoch,
                cpu: fixture.cpu,
                ram: fixture.ram,
                sensors: sensors.then_some(fixture.hardware),
            },
            None,
        );
    }
    let counters = || readings::text(Path::new("/proc/stat"), 512);
    let start = Instant::now();
    let before = previous
        .filter(|(time, _)| time.elapsed().is_ok_and(|age| age < STEP * 2))
        .map(|(_, raw)| raw);
    let first = before.is_none();
    let before = before.or_else(counters);
    let sensors = sensors.then(hardware::read);
    // Prime the very first point without touching the GTK thread. All
    // subsequent deltas use the previous tick, including short CPU spikes.
    if first {
        if let Some(wait) = Duration::from_millis(160).checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
    }
    let current = counters();
    let cpu = before
        .zip(current.as_ref())
        .and_then(|(a, b)| readings::cpu(&a, b));
    let ram =
        readings::text(Path::new("/proc/meminfo"), 2048).and_then(|raw| readings::memory(&raw));
    let at = SystemTime::now();
    (
        Frame {
            at,
            epoch,
            cpu,
            ram,
            sensors,
        },
        current.map(|raw| (at, raw)),
    )
}

#[derive(Default)]
pub(super) struct History(VecDeque<Frame>);

impl History {
    pub fn push(&mut self, frame: Frame) {
        // Wall time includes suspend. Never connect a point to one from
        // the future after a system clock correction.
        if self.0.back().is_some_and(|last| last.at > frame.at) {
            self.0.clear();
        }
        let at = frame.at;
        self.0.push_back(frame);
        while self.0.len() > LIMIT
            || self.0.front().is_some_and(|first| {
                at.duration_since(first.at)
                    .is_ok_and(|age| age > Duration::from_secs(RANGES[3]))
            })
        {
            self.0.pop_front();
        }
    }

    pub fn window(&self, seconds: u64) -> Window<'_> {
        let end = self
            .0
            .back()
            .map_or(SystemTime::UNIX_EPOCH, |frame| frame.at);
        let span = Duration::from_secs(seconds);
        let start = end.checked_sub(span).unwrap_or(end);
        let index = self.0.partition_point(|frame| frame.at < start);
        Window {
            data: &self.0,
            index,
            start,
            end,
            span,
        }
    }
}

pub(super) struct Window<'a> {
    data: &'a VecDeque<Frame>,
    index: usize,
    pub start: SystemTime,
    pub end: SystemTime,
    span: Duration,
}

impl Window<'_> {
    pub fn len(&self) -> usize {
        self.data.len() - self.index
    }

    fn frames(&self) -> impl DoubleEndedIterator<Item = &Frame> {
        self.data.range(self.index..)
    }

    pub fn devices(&self) -> Vec<(String, String)> {
        let mut devices = Vec::new();
        for card in self
            .frames()
            .rev()
            .filter_map(|frame| frame.sensors.as_ref())
            .flat_map(|sample| &sample.gpus)
        {
            if !devices.iter().any(|(slot, _)| slot == &card.slot) {
                devices.push((card.slot.clone(), card.name.clone()));
                if devices.len() == 16 {
                    break;
                }
            }
        }
        devices.sort_unstable();
        devices
    }

    pub fn cpu_sensor(&self) -> Option<&'static str> {
        self.frames()
            .rev()
            .find_map(|frame| Some(frame.sensors.as_ref()?.cpu_temp?.sensor))
    }

    pub fn series(&self, metric: Metric, slot: &str, sensor: Option<&str>) -> Series {
        let mut series = Series::default();
        let mut previous: Option<(u64, SystemTime)> = None;
        let step = if metric.sensor() { SENSOR_STEP } else { STEP };
        for frame in self.frames() {
            let continuous = previous.is_some_and(|(epoch, time)| {
                frame.epoch == epoch && frame.at.duration_since(time).is_ok_and(|d| d < step * 2)
            });
            if metric.sensor() && frame.sensors.is_none() {
                // The monotonic hardware cooldown can still be running
                // after suspend. Expire pre-suspend readings on wall time
                // just as we do when reopening within the cooldown.
                if !continuous {
                    previous = None;
                    series.latest = false;
                }
                continue;
            }
            let Some(value) = metric.value(frame, slot, sensor) else {
                // An unavailable sample breaks the line, including a failed
                // hardware probe or a temporarily disconnected graphics card.
                previous = None;
                series.latest = false;
                continue;
            };
            let elapsed = frame.at.duration_since(self.start).unwrap_or_default();
            let x = elapsed.as_secs_f64() / self.span.as_secs_f64();
            series.points.push(Point {
                at: frame.at,
                x,
                value,
                continuous,
            });
            previous = Some((frame.epoch, frame.at));
            series.latest = true;
        }
        series
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Metric {
    Cpu,
    Ram,
    CpuTemp,
    Gpu,
    Vram,
    GpuTemp,
}

impl Metric {
    fn sensor(self) -> bool {
        !matches!(self, Self::Cpu | Self::Ram)
    }

    pub fn temperature(self) -> bool {
        matches!(self, Self::CpuTemp | Self::GpuTemp)
    }

    fn value(self, frame: &Frame, slot: &str, sensor: Option<&str>) -> Option<Value> {
        let card = || {
            frame
                .sensors
                .as_ref()?
                .gpus
                .iter()
                .find(|gpu| gpu.slot == slot)
        };
        Some(match self {
            Self::Cpu => Value::number(frame.cpu?),
            Self::Ram => Value::memory(frame.ram.as_ref()?),
            Self::CpuTemp => {
                let temp = frame.sensors.as_ref()?.cpu_temp?;
                if Some(temp.sensor) != sensor {
                    return None;
                }
                Value::number(temp.degrees)
            }
            Self::Gpu => Value::number(card()?.busy?),
            Self::Vram => Value::memory(card()?.vram.as_ref()?),
            Self::GpuTemp => Value::number(card()?.temp?.degrees),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Value {
    pub number: f64,
    pub used: Option<u64>,
}

impl Value {
    fn number(raw: impl Into<f64>) -> Self {
        Self {
            number: raw.into(),
            used: None,
        }
    }

    fn memory(capacity: &Capacity) -> Self {
        Self {
            number: capacity.fraction() * 100.,
            used: Some(capacity.total - capacity.available),
        }
    }
}

pub(super) struct Point {
    pub at: SystemTime,
    pub x: f64,
    pub value: Value,
    pub continuous: bool,
}

#[derive(Default)]
pub(super) struct Series {
    pub points: Vec<Point>,
    /// A historical series can still be inspected if its most recent
    /// scheduled measurement failed. Never label a stale reading as live.
    pub latest: bool,
}

impl Series {
    pub fn closest(&self, x: f64) -> Option<usize> {
        let after = self.points.partition_point(|p| p.x < x);
        match after {
            0 => (!self.points.is_empty()).then_some(0),
            n if n >= self.points.len() => Some(n - 1),
            n if x - self.points[n - 1].x < self.points[n].x - x => Some(n - 1),
            n => Some(n),
        }
    }

    /// Keep comparable scales for nearby graphs. Some sensors report
    /// negative degrees or exceed 100 °C, so include them without clipping.
    pub fn bounds(&self) -> (f64, f64) {
        self.points.iter().fold((0., 100.), |(low, high), point| {
            let value = point.value.number / 10.;
            (low.min(value.floor() * 10.), high.max(value.ceil() * 10.))
        })
    }
}
