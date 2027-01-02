//! Snapshot choices once on the GTK thread. Only the checked groups are
//! read, on a worker for file and subprocess I/O. No EDID, hardware serial
//! number, monitor title, process arguments or environment are exported.
use super::{logs, scrub, tr, Desk, Mode};
use gtk::prelude::*;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct Choices {
    pub build: bool,
    pub displays: bool,
    pub hardware: bool,
    pub performance: bool,
    pub app: Option<logs::Source>,
    pub compositor: bool,
    pub minutes: u8,
}

#[derive(Default)]
pub(super) struct Snapshot {
    pub build: Option<String>,
    pub displays: Option<String>,
    // In-memory matching keys only. Never rendered or saved.
    connectors: Vec<Option<String>>,
    pub hardware: Option<String>,
    pub performance: Option<Option<String>>,
    pub application: Option<(String, Option<String>)>,
    pub compositor: Option<Option<String>>,
    pub minutes: u8,
}

impl Choices {
    pub fn desktop(&self, desk: &Desk) -> Snapshot {
        let build = self.build.then(|| {
            let login = if crate::session::recovery() {
                tr("Recovery")
            } else if crate::session::standalone() {
                tr("Aster login")
            } else if desk
                .shell
                .as_ref()
                .and_then(std::rc::Weak::upgrade)
                .is_some_and(|s| s.nested)
            {
                tr("Nested desktop")
            } else {
                tr("Windowed preview")
            };
            format!(
                "Aster Desktop {} · {} · {}\nGTK {}.{}.{}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::ARCH,
                login,
                gtk::major_version(),
                gtk::minor_version(),
                gtk::micro_version()
            )
        });
        let mut connectors = Vec::new();
        let displays = self.displays.then(|| {
            let managed = desk
                .shell
                .as_ref()
                .and_then(std::rc::Weak::upgrade)
                .is_some_and(|s| s.nested);
            let display = desk.body.display();
            let mut rows = Vec::new();
            for i in 0..display.n_monitors().min(16) {
                if managed {
                    connectors.push(crate::displays::connector(i));
                }
                if let Some(monitor) = display.monitor(i) {
                    use gdk::prelude::MonitorExt;
                    let area = monitor.geometry();
                    let mut row = tr("Display {n} · {w} × {h} logical pixels · GTK scale {scale}")
                        .replace("{n}", &(i + 1).to_string())
                        .replace("{w}", &area.width().to_string())
                        .replace("{h}", &area.height().to_string())
                        .replace("{scale}", &monitor.scale_factor().to_string());
                    let hz = monitor.refresh_rate();
                    if hz > 0 {
                        row.push_str(&format!(" · {:.2} Hz", f64::from(hz) / 1000.));
                    }
                    rows.push(row);
                }
            }
            rows.join("\n")
        });
        Snapshot {
            build,
            displays,
            connectors,
            performance: self.performance.then(crate::tray::performance_report),
            minutes: self.minutes,
            ..Snapshot::default()
        }
    }

    pub fn complete(self, mut out: Snapshot, canceled: &AtomicBool) -> Option<Snapshot> {
        let stop = || canceled.load(Ordering::Acquire);
        if stop() {
            return None;
        }
        if let Some(build) = &mut out.build {
            if let Some(kernel) = identifier(Path::new("/proc/sys/kernel/osrelease")) {
                line(build, &format!("Linux {kernel}"));
            }
            if let Some(dist) = os_name(Path::new("/etc/os-release")) {
                line(build, &dist);
            }
        }
        if let Some(displays) = &mut out.displays {
            for row in crate::displays::report::readings(&out.connectors, canceled) {
                line(displays, &row);
            }
            out.connectors.clear();
            if stop() {
                return None;
            }
            for row in drivers(Path::new("/sys/class/drm")) {
                line(displays, &row);
            }
        }
        if self.hardware && !stop() {
            let mut hardware = crate::tray::hardware_readings();
            if let Some(load) = load(Path::new("/proc/loadavg")) {
                line(&mut hardware, &load);
            }
            out.hardware = Some(hardware);
        }
        if let Some(source @ logs::Source::Application(name)) = &self.app {
            if stop() {
                return None;
            }
            out.application = Some((name.clone(), source.read(self.minutes, canceled)));
        }
        if self.compositor && !stop() {
            out.compositor = Some(logs::Source::Compositor.read(self.minutes, canceled));
        }
        (!stop()).then_some(out)
    }
}

fn line(text: &mut String, row: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(row);
}

fn data(path: &Path, limit: u64) -> Option<String> {
    let mut raw = String::new();
    let len = File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut raw)
        .ok()?;
    (len as u64 <= limit).then(|| raw.trim().to_owned())
}

fn plain(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
}

fn identifier(path: &Path) -> Option<String> {
    data(path, 128).filter(|name| plain(name))
}

fn os_name(path: &Path) -> Option<String> {
    let raw = data(path, 8192)?;
    let id = |k: &str| {
        raw.lines()
            .find_map(|s| s.strip_prefix(k))
            .map(|s| s.trim_matches(['\'', '"']))
            .filter(|s| plain(s))
    };
    Some(format!("{} {}", id("ID=")?, id("VERSION_ID=")?))
}

fn load(path: &Path) -> Option<String> {
    let raw = data(path, 256)?;
    let mut values = raw.split_whitespace();
    let mut value = || {
        values
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.)
    };
    Some(format!(
        "Load (1/5/15 min)  {:.2} / {:.2} / {:.2}",
        value()?,
        value()?,
        value()?
    ))
}

fn drivers(root: &Path) -> Vec<String> {
    let mut rows = Vec::new();
    let Ok(files) = fs::read_dir(root) else {
        return rows;
    };
    for item in files.take(128).flatten() {
        let Some(card) = item
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix("card")?.parse::<u16>().ok())
        else {
            continue;
        };
        let device = item.path().join("device");
        let Ok(target) = fs::read_link(device.join("driver")) else {
            continue;
        };
        let Some(name) = target
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| plain(s))
        else {
            continue;
        };
        let mut row = format!("DRM card{card} · {name}");
        if let Some(version) = identifier(&device.join("driver/module/version")) {
            row.push_str(&format!(" {version}"));
        }
        let id = |key| {
            identifier(&device.join(key)).filter(|s| {
                s.len() == 6 && s.starts_with("0x") && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
            })
        };
        if let (Some(vendor), Some(model)) = (id("vendor"), id("device")) {
            row.push_str(&format!(" · PCI {}:{}", &vendor[2..], &model[2..]));
        }
        rows.push(row);
        if rows.len() == 16 {
            break;
        }
    }
    rows.sort_unstable();
    rows
}

fn records(text: Option<String>) -> String {
    match text {
        Some(rows) if rows.is_empty() => tr("No matching messages were returned.").into(),
        Some(rows) => rows,
        None => tr("These journal entries could not be read.").into(),
    }
}

impl Snapshot {
    /// Run on GTK, so every label uses the user's current language. The
    /// returned string is the only text retained for the review step.
    pub fn draft(self, mode: Mode, notes: &str) -> String {
        let mut parts = Vec::new();
        if !notes.trim().is_empty() {
            parts.push(notes.to_owned());
        } else if mode == Mode::Bug {
            parts.push(tr("What happened\n\nSteps to reproduce\n\nExpected result").to_owned());
        }
        let mut section = |label: &str, body: String| {
            let value = if body.is_empty() {
                tr("No readings available.")
            } else {
                &body
            };
            let masked = scrub::mask(value, "[…]");
            parts.push(format!("{label}\n{masked}"));
        };
        if let Some(build) = self.build {
            section(tr("Aster build and session"), build);
        }
        if let Some(displays) = self.displays {
            section(tr("Displays and graphics"), displays);
        }
        if let Some(hw) = self.hardware {
            section(
                tr("Hardware readings"),
                hw.replace("Load (1/5/15 min)", tr("Load (1/5/15 min)")),
            );
        }
        if let Some(report) = self.performance {
            section(
                tr("Latest performance check"),
                report.unwrap_or_else(|| {
                    tr("Run a performance check in System Monitor first.").into()
                }),
            );
        }
        if let Some((name, entries)) = self.application {
            section(
                &format!(
                    "{} · {name} · {} min",
                    tr("Application warnings and errors"),
                    self.minutes
                ),
                records(entries),
            );
        }
        if let Some(entries) = self.compositor {
            section(
                &format!("{} · {} min", tr("Compositor events"), self.minutes),
                records(entries),
            );
        }
        parts.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_metadata_excludes_serials_host_names_and_pids() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let device = root.join("card1/device");
        fs::create_dir_all(root.join("sample_driver/module")).unwrap();
        fs::create_dir_all(&device).unwrap();
        std::os::unix::fs::symlink(root.join("sample_driver"), device.join("driver")).unwrap();
        for (name, value) in [
            ("vendor", "0x1234"),
            ("device", "0xabcd"),
            ("serial", "PRIVATE"),
            ("driver/module/version", "2.1"),
        ] {
            fs::write(device.join(name), value).unwrap();
        }
        assert_eq!(
            drivers(root),
            vec!["DRM card1 · sample_driver 2.1 · PCI 1234:abcd"]
        );
        let file = root.join("fixture");
        fs::write(&file, "NAME=privatemachine\nID=fedora\nVERSION_ID=\"45\"").unwrap();
        assert_eq!(os_name(&file).as_deref(), Some("fedora 45"));
        fs::write(&file, "1.5 1 0.00 1/550 98176").unwrap();
        assert_eq!(
            load(&file).unwrap(),
            "Load (1/5/15 min)  1.50 / 1.00 / 0.00"
        );
        fs::write(&file, "1.5 NaN -1 1/550 98176").unwrap();
        assert!(load(&file).is_none());
    }

    #[test]
    fn only_included_sources_have_sections() {
        let data = Snapshot {
            hardware: Some("RAM  5 GiB".into()),
            ..Default::default()
        };
        let report = data.draft(Mode::Explain, "Why does switching feel slow?");
        assert_eq!(
            report,
            "Why does switching feel slow?\n\nHardware readings\nRAM  5 GiB"
        );
        let source = Snapshot {
            performance: Some(None),
            compositor: Some(None),
            minutes: 15,
            ..Default::default()
        };
        let text = source.draft(Mode::Bug, "");
        assert!(text.contains("System Monitor") && text.contains("Compositor events · 15 min"));
        assert!(!text.contains("Hardware readings"));
    }
}
