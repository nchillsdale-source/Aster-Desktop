//! Linux reports process RSS in pages and overall available memory in KiB.
//! Keep both in bytes until display. They answer different questions, so
//! never add per-process estimates to derive the machine's total usage.
use super::hardware::{self, Gpu, Hardware, Temperature};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

const MAX_GROUPS: usize = 64;
const MAX_TASKS: usize = 4096;
const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

pub(super) struct Snapshot {
    pub system: String,
    pub chip: String,
    pub threads: Option<usize>,
    pub cpu: Option<u8>,
    pub hardware: Hardware,
    pub ram: Option<Capacity>,
    pub disk: Option<Capacity>,
    pub network: &'static str,
    pub power: Option<String>,
    pub apps: Apps,
}

#[derive(Default)]
pub(super) struct Apps {
    pub rows: Vec<App>,
    pub limited: bool,
}

pub(super) struct App {
    pub name: String,
    pub count: usize,
    pub bytes: u64,
}

pub(crate) struct Capacity {
    pub total: u64,
    pub available: u64,
}

impl Capacity {
    pub(super) fn new(total: u64, available: u64) -> Option<Self> {
        (total > 0 && available <= total).then_some(Self { total, available })
    }

    pub fn fraction(&self) -> f64 {
        (self.total - self.available) as f64 / self.total as f64
    }
}

pub(super) fn size(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{} MiB", bytes / MIB)
    } else {
        format!("{} KiB", bytes / 1024)
    }
}

pub(super) fn text(path: &Path, bytes: u64) -> Option<String> {
    let mut data = String::new();
    File::open(path)
        .ok()?
        .take(bytes)
        .read_to_string(&mut data)
        .ok()?;
    // Most kernel files end in one newline. Reuse the read buffer instead
    // of allocating a second string for each process and sensor file.
    data.truncate(data.trim_end().len());
    let leading = data.len() - data.trim_start().len();
    if leading > 0 {
        data.drain(..leading);
    }
    Some(data)
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
}

fn memory(info: &str) -> Option<Capacity> {
    let kib = |key| {
        field(info, key)?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    Capacity::new(kib("MemTotal:")?, kib("MemAvailable:")?)
}

pub(crate) fn memory_sample() -> Option<Capacity> {
    text(Path::new("/proc/meminfo"), 2048).and_then(|info| memory(&info))
}

pub(crate) fn storage() -> Option<Capacity> {
    let mut value = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path is a terminated literal and statvfs initializes
    // value on success. Use blocks available to the current user.
    if unsafe { libc::statvfs(c"/".as_ptr(), value.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: statvfs succeeded above.
    let fs = unsafe { value.assume_init() };
    Capacity::new(
        fs.f_blocks.checked_mul(fs.f_frsize)?,
        fs.f_bavail.checked_mul(fs.f_frsize)?,
    )
}

/// The desktop monitor, History, the HUD and Overview all use the same
/// aggregate and delta rules. Keep only the two counters between samples.
#[derive(Clone, Copy)]
pub(crate) struct Cpu {
    total: u64,
    idle: u64,
}

impl Cpu {
    pub(crate) fn sample() -> Option<Self> {
        text(Path::new("/proc/stat"), 512).and_then(|line| Self::parse(&line))
    }

    // The first eight counters include guest time via user/nice. Ignore
    // the explicit guest counters and treat idle plus IO wait as idle.
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.lines().next()?.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        let mut values = [0u64; 8];
        for v in &mut values {
            *v = fields.next()?.parse().ok()?;
        }
        Some(Self {
            total: values.into_iter().try_fold(0u64, u64::checked_add)?,
            idle: values[3].checked_add(values[4])?,
        })
    }

    pub(crate) fn usage(self, previous: Self) -> Option<u8> {
        let total = self.total.checked_sub(previous.total)?;
        let busy = total.checked_sub(self.idle.checked_sub(previous.idle)?)?;
        (total != 0).then(|| (busy as f64 * 100. / total as f64).round() as u8)
    }
}

/// Process labels are untrusted. Apply the same plain-text rules in
/// the overview, task list and performance reports.
pub(super) fn displayable(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    })
}

fn process_name(name: String) -> Option<String> {
    if !displayable(&name) {
        return None;
    }
    if name.eq_ignore_ascii_case("ollama") || name.starts_with("ollama_llama") {
        Some("Ollama".into())
    } else {
        Some(name)
    }
}

fn groups(root: &Path, page: u64) -> Apps {
    let Ok(entries) = fs::read_dir(root) else {
        return Apps::default();
    };
    let mut apps = Apps::default();
    let mut groups = HashMap::<String, (usize, u64)>::new();
    // Count only process leaders in /proc. Never inspect command lines,
    // environment variables, user names or process-owned file descriptors.
    for (index, entry) in entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
        })
        .enumerate()
    {
        if index >= MAX_TASKS {
            apps.limited = true;
            break;
        }
        let path = entry.path();
        let Some(name) = text(&path.join("comm"), 128).and_then(process_name) else {
            continue;
        };
        let Some(bytes) = text(&path.join("statm"), 160).and_then(|stat| {
            stat.split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()?
                .checked_mul(page)
        }) else {
            continue;
        };
        if bytes == 0 {
            continue;
        }
        let group = groups.entry(name).or_default();
        group.0 += 1;
        group.1 = group.1.saturating_add(bytes);
    }
    apps.rows = groups
        .into_iter()
        .map(|(name, (count, bytes))| App { name, count, bytes })
        .collect();
    // Keep the local model service visible even below the top memory users.
    apps.rows.sort_unstable_by(|a, b| {
        (b.name == "Ollama")
            .cmp(&(a.name == "Ollama"))
            .then_with(|| b.bytes.cmp(&a.bytes))
            .then_with(|| a.name.cmp(&b.name))
    });
    apps.limited |= apps.rows.len() > MAX_GROUPS;
    apps.rows.truncate(MAX_GROUPS);
    apps
}

fn network(root: &Path) -> &'static str {
    let Ok(entries) = fs::read_dir(root) else {
        return "Network unavailable";
    };
    let mut status = "No active links";
    for entry in entries.take(32).flatten() {
        if entry.file_name() == "lo" {
            continue;
        }
        let path = entry.path();
        if text(&path.join("operstate"), 32).as_deref() == Some("up") {
            if path.join("wireless").is_dir() {
                return "Wi-Fi link active";
            }
            status = "Network link active";
        }
    }
    status
}

fn power(root: &Path) -> Option<String> {
    let mut connected = false;
    for entry in fs::read_dir(root).ok()?.take(24).flatten() {
        let path = entry.path();
        if text(&path.join("scope"), 32).as_deref() == Some("Device") {
            continue;
        }
        match text(&path.join("type"), 32).as_deref() {
            Some("Battery") => {
                let Some(level) = text(&path.join("capacity"), 8)
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|v| *v <= 100)
                else {
                    continue;
                };
                let state = match text(&path.join("status"), 32).as_deref() {
                    Some("Charging") => "Charging",
                    Some("Full") => "Charged",
                    Some("Discharging") => "On battery",
                    _ => "Battery",
                };
                return Some(format!("{state} · {level}%"));
            }
            Some("Mains") => connected |= text(&path.join("online"), 4).as_deref() == Some("1"),
            _ => {}
        }
    }
    connected.then(|| "Plugged in".to_owned())
}

/// Run on a GIO worker. The two CPU reads are a single measurement with
/// a short baseline. There is no recurring timer, even while this is open.
pub(super) fn snapshot() -> Snapshot {
    if cfg!(test) || std::env::var_os("ASTER_TEST_MODE").is_some() {
        return fixture();
    }
    let before = Cpu::sample();
    let began = Instant::now();
    let system = text(Path::new("/etc/os-release"), 8192)
        .and_then(|s| field(&s, "PRETTY_NAME=").map(|name| name.trim_matches('"').to_owned()))
        .unwrap_or_else(|| "Linux".into());
    let chip = text(Path::new("/proc/cpuinfo"), 4096)
        .and_then(|s| {
            s.lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(key, _)| matches!(key.trim(), "model name" | "Hardware"))
                .map(|(_, value)| value.trim().to_owned())
        })
        .unwrap_or_else(|| format!("{} processor", std::env::consts::ARCH));
    let ram = memory_sample();
    // SAFETY: sysconf queries process-independent kernel constants only.
    let (page, processors) = unsafe {
        (
            libc::sysconf(libc::_SC_PAGESIZE),
            libc::sysconf(libc::_SC_NPROCESSORS_ONLN),
        )
    };
    let apps = if page > 0 {
        groups(Path::new("/proc"), page as u64)
    } else {
        Apps::default()
    };
    let disk = storage();
    let network = network(Path::new("/sys/class/net"));
    let power = power(Path::new("/sys/class/power_supply"));
    let hardware = hardware::read();
    if let Some(remaining) = Duration::from_millis(160).checked_sub(began.elapsed()) {
        std::thread::sleep(remaining);
    }
    let cpu = Cpu::sample()
        .zip(before)
        .and_then(|(now, old)| now.usage(old));
    Snapshot {
        system,
        chip,
        threads: usize::try_from(processors).ok().filter(|n| *n > 0),
        cpu,
        hardware,
        ram,
        disk,
        network,
        power,
        apps,
    }
}

fn fixture() -> Snapshot {
    let rows = [
        ("Ollama", 2, 3540),
        ("Editor", 4, 1120),
        ("Browser", 3, 710),
        ("aster-desktop", 1, 94),
        ("Terminal", 2, 56),
        ("Files", 1, 48),
        // Let Show more exercise a real vertical scrollbar even in a
        // desktop-sized Settings window, without enumerating host apps.
        ("Calendar", 1, 46),
        ("Image Viewer", 1, 44),
        ("System Monitor", 1, 41),
        ("Notifications", 1, 39),
        ("Document viewer", 1, 37),
        ("Session manager", 1, 33),
        ("File indexer", 2, 29),
        ("Audio service", 1, 27),
        ("Desktop portal", 1, 24),
        ("Screenshot", 1, 21),
        ("Search", 1, 19),
        ("Keyring", 1, 16),
        ("Update checker", 1, 13),
        ("Clipboard", 1, 11),
        ("Network", 1, 8),
        ("Session bus", 1, 5),
    ]
    .into_iter()
    .map(|(name, count, mib)| App {
        name: name.into(),
        count,
        bytes: mib * MIB,
    })
    .collect();
    Snapshot {
        system: "Linux · Test device".into(),
        chip: "Example processor".into(),
        threads: Some(8),
        cpu: Some(23),
        hardware: Hardware {
            cpu_temp: Some(Temperature {
                degrees: 51,
                sensor: "Tctl",
            }),
            gpus: vec![Gpu {
                slot: "01:00.0".into(),
                name: "Example graphics processor".into(),
                busy: Some(43),
                vram: Capacity::new(8 * GIB, 5 * GIB),
                temp: Some(Temperature {
                    degrees: 42,
                    sensor: "GPU",
                }),
            }],
        },
        ram: Capacity::new(16 * GIB, 9 * GIB),
        disk: Capacity::new(500 * GIB, 186 * GIB),
        network: "Wi-Fi link active",
        power: Some("Charging · 76%".into()),
        apps: Apps {
            rows,
            limited: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_counters_use_available_memory_io_wait_and_guest_time_once() {
        let a = Cpu::parse("cpu 40 0 20 30 10 0 0 0 5 0").unwrap();
        let b = Cpu::parse("cpu 50 0 30 100 20 0 0 0 12 0").unwrap();
        assert_eq!(b.usage(a), Some(20));
        assert!(a.usage(a).is_none() && a.usage(b).is_none());
        assert!(Cpu::parse("cpu 18446744073709551615 1 0 0 0 0 0 0").is_none());
        assert!(Cpu::parse("cpu 0 0 0 0 0 0 0").is_none());
        let reset = Cpu::parse("cpu 1 0 0 140 0 0 0 0").unwrap();
        assert!(reset.usage(a).is_none());
        let ram = memory("MemTotal: 4096 kB\nMemFree: 11 kB\nMemAvailable: 1024 kB").unwrap();
        assert_eq!(ram.total, 4 * MIB);
        assert_eq!(ram.fraction(), 0.75);
        assert!(memory("MemTotal: 1 kB\nMemAvailable: 12 kB").is_none());
        assert_eq!(size(1536 * MIB), "1.5 GiB");
    }

    #[test]
    fn a_small_ollama_group_survives_the_limit_and_exiting_processes() {
        let data = tempfile::tempdir().unwrap();
        let fake = |id: usize, name: &str, pages: u64| {
            let dir = data.path().join(id.to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("comm"), format!("{name}\n")).unwrap();
            fs::write(dir.join("statm"), format!("1000 {pages} 51\n")).unwrap();
        };
        fake(1, "ollama", 5);
        fake(2, "ollama_llama_se", 2);
        fake(3, "ignored\nprocess", 500);
        fake(4, "Editor", 200);
        fake(5, "Editor", 120);
        fake(7, "Editor\u{200f}", 600);
        fake(8, "Editor\u{2060}", 700);
        fake(9, "Editor\u{061c}", 800);
        fs::write(data.path().join("4/comm"), "  Editor  \n").unwrap();
        fs::create_dir(data.path().join("6")).unwrap();
        for i in 10..90 {
            fake(i, &format!("Other{i}"), i as u64);
        }
        let result = groups(data.path(), 4096);
        assert!(result.limited);
        assert_eq!(result.rows.len(), MAX_GROUPS);
        assert_eq!(result.rows[0].name, "Ollama");
        assert_eq!((result.rows[0].count, result.rows[0].bytes), (2, 7 * 4096));
        assert_eq!(result.rows[1].name, "Editor");
        assert_eq!(result.rows[1].bytes, 320 * 4096);
    }

    #[test]
    fn only_device_links_and_system_power_are_reported() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path();
        fs::create_dir_all(path.join("lo")).unwrap();
        fs::write(path.join("lo/operstate"), "up").unwrap();
        assert_eq!(network(path), "No active links");
        fs::create_dir_all(path.join("w0/wireless")).unwrap();
        fs::write(path.join("w0/operstate"), "up\n").unwrap();
        assert_eq!(network(path), "Wi-Fi link active");
        fs::create_dir(path.join("battery")).unwrap();
        fs::write(path.join("battery/type"), "Battery").unwrap();
        fs::write(path.join("battery/scope"), "Device").unwrap();
        fs::write(path.join("battery/capacity"), "80").unwrap();
        assert!(power(path).is_none());
        fs::write(path.join("battery/scope"), "System").unwrap();
        assert_eq!(power(path).as_deref(), Some("Battery · 80%"));
    }
}
