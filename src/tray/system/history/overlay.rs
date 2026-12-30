//! Feed the same bounded, read-only kernel and sensor helpers to the HUD.
//! Showing the HUD never turns on History or changes its pause state.
use super::model;

#[derive(Default)]
pub(crate) struct SensorReader(model::Baseline);

#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct Readout {
    pub cpu: Option<u8>,
    pub cpu_temp: Option<i16>,
    pub gpu: Option<u8>,
    pub gpu_temp: Option<i16>,
    pub vram: Option<(u64, u64)>,
    pub card: Option<String>,
}

impl SensorReader {
    /// Runs on a worker, at most once every two seconds. Prefer a reporting
    /// GPU with actual work. Keep all GPU readings on the same device.
    pub fn sample(&mut self) -> Readout {
        let (frame, next) = model::read(0, self.0.take(), true);
        self.0 = next;
        let mut data = Readout {
            cpu: frame.cpu,
            ..Readout::default()
        };
        if let Some(sensors) = frame.sensors {
            data.cpu_temp = sensors.cpu_temp.map(|t| t.degrees);
            if let Some(gpu) = sensors
                .gpus
                .iter()
                .max_by_key(|gpu| (gpu.busy, gpu.vram.is_some(), gpu.temp.is_some()))
            {
                data.gpu = gpu.busy;
                data.gpu_temp = gpu.temp.map(|t| t.degrees);
                data.vram = gpu.vram.as_ref().map(|v| (v.total - v.available, v.total));
                if sensors.gpus.len() > 1 {
                    data.card = Some(gpu.name.clone());
                }
            }
        }
        data
    }
}
