//! One read-only sample per device snapshot. Match a GPU to its own DRM
//! device so a second card or an unrelated temperature sensor can't supply
//! its readings. Never substitute shared system RAM for dedicated VRAM.
use super::readings::{text, Capacity};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_GPUS: usize = 16;

pub(super) struct Hardware {
    pub cpu_temp: Option<Temperature>,
    pub gpus: Vec<Gpu>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Temperature {
    pub degrees: i16,
    pub sensor: &'static str,
}

pub(super) struct Gpu {
    // A model name can be shared by several cards. Match successive samples
    // by bus address even if nvidia-smi changes its order or times out.
    pub slot: String,
    pub name: String,
    pub busy: Option<u8>,
    pub vram: Option<Capacity>,
    pub temp: Option<Temperature>,
}

fn degrees(celsius: f64, sensor: &'static str) -> Option<Temperature> {
    (-60.0..=150.).contains(&celsius).then(|| Temperature {
        degrees: celsius.round() as i16,
        sensor,
    })
}

fn millidegrees(file: &Path, sensor: &'static str) -> Option<Temperature> {
    let raw = text(file, 32)?.parse::<i32>().ok()?;
    degrees(f64::from(raw) / 1000., sensor)
}

fn entries(root: &Path, limit: usize) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .take(limit)
        .flatten()
        .map(|entry| entry.path())
}

fn cpu_temp(class: &Path) -> Option<Temperature> {
    // Prefer die and package temperatures. AMD's Tctl may include a fan
    // control offset, so identify it explicitly when Tdie isn't exported.
    let mut best = None;
    for hw in entries(&class.join("hwmon"), 64) {
        let Some(driver) = text(&hw.join("name"), 64) else {
            continue;
        };
        if !matches!(driver.as_str(), "coretemp" | "k10temp" | "zenpower") {
            continue;
        }
        for input in entries(&hw, 384) {
            let Some(id) = input
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix("temp"))
                .and_then(|suffix| suffix.strip_suffix("_input"))
                .and_then(|id| id.parse::<u16>().ok())
            else {
                continue;
            };
            let label = text(&hw.join(format!("temp{id}_label")), 64).unwrap_or_default();
            let (rank, sensor) = match label.as_str() {
                "Tdie" => (3, "Die"),
                name if name.starts_with("Package id ") => (3, "Package"),
                "Tctl" => (2, "Tctl"),
                "" if driver == "k10temp" && id == 1 => (2, "Tctl"),
                name if name.starts_with("Core ") => (1, "Hottest core"),
                _ => continue,
            };
            if let Some(temp) = millidegrees(&input, sensor) {
                if best
                    .is_none_or(|(r, t): (i32, Temperature)| (rank, temp.degrees) > (r, t.degrees))
                {
                    best = Some((rank, temp));
                }
            }
        }
    }
    best.map(|(_, temp)| temp).or_else(|| {
        entries(&class.join("thermal"), 128)
            .filter_map(|zone| match text(&zone.join("type"), 64)?.as_str() {
                "x86_pkg_temp" | "cpu-thermal" | "cpu_thermal" => {
                    millidegrees(&zone.join("temp"), "CPU")
                }
                _ => None,
            })
            .max_by_key(|temp| temp.degrees)
    })
}

fn vram(used: &str, total: &str, unit: u64) -> Option<Capacity> {
    let bytes = |s: &str| s.parse::<u64>().ok()?.checked_mul(unit);
    let total = bytes(total)?;
    Capacity::new(total, total.checked_sub(bytes(used)?)?)
}

fn name(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"');
    if raw.is_empty()
        || raw.len() > 128
        || raw.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return None;
    }
    Some(raw.to_owned())
}

fn nvidia() -> Option<String> {
    // Proprietary NVIDIA drivers don't export the AMD DRM counters. Query
    // all cards once, without loading a driver on machines that lack one.
    if !Path::new("/sys/module/nvidia").is_dir() {
        return None;
    }
    let mut child = Command::new("/usr/bin/timeout")
        .env_clear()
        .env("LC_ALL", "C")
        .current_dir("/")
        .args([
            "--kill-after=0.3s",
            "1.5s",
            "/usr/bin/nvidia-smi",
            "--query-gpu=pci.bus_id,name,utilization.gpu,memory.used,memory.total,temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut output = String::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(8193)
        .read_to_string(&mut output);
    let status = child.wait().ok()?;
    (status.success() && read.ok()? <= 8192).then_some(output)
}

fn nvidia_card(line: &str) -> Option<(&str, Gpu)> {
    // NVIDIA prints an eight-digit PCI domain, Linux commonly uses four.
    let (slot, rest) = line.split_once(',')?;
    let slot = slot.trim().trim_start_matches('0');
    if !slot.contains(':') || !slot.contains('.') {
        return None;
    }
    let mut fields = rest.rsplitn(5, ',').map(str::trim);
    let temp = fields.next()?.parse().ok().and_then(|v| degrees(v, "GPU"));
    let total = fields.next()?;
    let used = fields.next()?;
    let busy = fields.next()?.parse().ok().filter(|&v| v <= 100);
    Some((
        slot,
        Gpu {
            slot: slot.to_ascii_lowercase(),
            name: name(fields.next()?)?,
            busy,
            vram: vram(used, total, 1 << 20),
            temp,
        },
    ))
}

fn drm_card(device: &Path, slot: String) -> Option<Gpu> {
    let vendor = text(&device.join("vendor"), 16)?;
    let fallback = match vendor.as_str() {
        "0x1002" => "AMD graphics",
        "0x8086" => "Intel graphics",
        "0x10de" => "NVIDIA graphics",
        _ => return None,
    };
    let name = text(&device.join("product_name"), 129)
        .and_then(|raw| name(&raw))
        .unwrap_or_else(|| fallback.into());
    let busy = text(&device.join("gpu_busy_percent"), 8)
        .and_then(|v| v.parse().ok())
        .filter(|&v| v <= 100);
    let used = text(&device.join("mem_info_vram_used"), 32);
    let total = text(&device.join("mem_info_vram_total"), 32);
    let vram = used
        .zip(total)
        .and_then(|(used, total)| vram(&used, &total, 1));
    // AMD temp1 is the GPU edge, not the memory or junction sensor.
    let temp = entries(&device.join("hwmon"), 8)
        .find_map(|hw| millidegrees(&hw.join("temp1_input"), "GPU"));
    Some(Gpu {
        slot,
        name,
        busy,
        vram,
        temp,
    })
}

fn sample(class: &Path, smi: &str) -> Hardware {
    let (slots, mut gpus): (Vec<_>, Vec<_>) =
        smi.lines().filter_map(nvidia_card).take(MAX_GPUS).unzip();
    let mut cards: Vec<_> = entries(&class.join("drm"), 256)
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix("card"))
                .is_some_and(|suffix| suffix.parse::<u16>().is_ok())
        })
        .collect();
    cards.sort_unstable();
    for card in cards {
        if gpus.len() == MAX_GPUS {
            break;
        }
        let device = card.join("device");
        let event = text(&device.join("uevent"), 4096).unwrap_or_default();
        let slot = event
            .lines()
            .find_map(|line| line.strip_prefix("PCI_SLOT_NAME="))
            .map(|id| id.trim_start_matches('0').to_ascii_lowercase())
            .unwrap_or_else(|| card.to_string_lossy().into_owned());
        if slots.iter().any(|id| id.eq_ignore_ascii_case(&slot)) {
            continue;
        }
        if let Some(gpu) = drm_card(&device, slot) {
            gpus.push(gpu);
        }
    }
    Hardware {
        cpu_temp: cpu_temp(class),
        gpus,
    }
}

pub(super) fn read() -> Hardware {
    sample(Path::new("/sys/class"), &nvidia().unwrap_or_default())
}

#[cfg(test)]
mod tests;
