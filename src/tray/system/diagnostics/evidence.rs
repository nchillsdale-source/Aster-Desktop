//! Bounded text snapshots for the local review. Nothing polls the system or
//! starts a performance check on behalf of a report. Never export PIDs,
//! arguments, bus addresses, device paths or machine identifiers.
use super::{model::Report, record::State, shared, size, SECONDS};
use crate::tray::system::{hardware, memory_sample, process_label_safe, Capacity};

fn label(value: &str) -> &str {
    if value.len() <= 128 && process_label_safe(value) {
        value
    } else {
        "?"
    }
}

fn used(cap: &Capacity) -> String {
    format!("{} / {}", size(cap.total - cap.available), size(cap.total))
}

fn snapshot(ram: Option<Capacity>, hw: hardware::Hardware) -> String {
    let mut lines = Vec::new();
    if let Some(ram) = ram {
        lines.push(format!("RAM  {}", used(&ram)));
    }
    if let Some(t) = hw.cpu_temp {
        lines.push(format!("CPU  {} °C ({})", t.degrees, t.sensor));
    }
    for gpu in hw.gpus {
        let mut row = vec![format!("GPU  {}", label(&gpu.name))];
        if let Some(busy) = gpu.busy {
            row.push(format!("{busy}%"));
        }
        if let Some(vram) = gpu.vram {
            row.push(format!("VRAM  {}", used(&vram)));
        }
        if let Some(t) = gpu.temp {
            row.push(format!("{} °C", t.degrees));
        }
        lines.push(row.join(" · "));
    }
    lines.join("\n")
}

/// Called on a worker only, after the user requests these readings.
pub(crate) fn hardware_readings() -> String {
    snapshot(memory_sample(), hardware::read())
}

/// GTK thread only. The full process table never leaves System Monitor.
pub(crate) fn performance_report() -> Option<String> {
    match &*shared().state.borrow() {
        State::Done(report) => Some(summary(report)),
        _ => None,
    }
}

fn summary(report: &Report) -> String {
    use crate::locale::tr;
    let mut lines = vec![
        format!("{} · {SECONDS} s", tr("Performance check")),
        tr("Interface delays ≥ 50 ms · {n}  /  Longest delay · {ms} ms")
            .replace("{n}", &report.delays.count.to_string())
            .replace("{ms}", &report.delays.worst_ms.to_string()),
    ];
    let frames = &report.frames;
    if frames.frames > 0 {
        lines.push(
            tr("Slow draws · {slow} of {all}  /  Longest draw · {ms} ms")
                .replace("{slow}", &frames.over_budget.to_string())
                .replace("{all}", &frames.frames.to_string())
                .replace("{ms}", &format!("{:.1}", frames.longest_us as f64 / 1000.)),
        );
        lines.push(
            tr("Adaptive Sync active on {n} sampled frames.")
                .replace("{n}", &frames.adaptive.to_string()),
        );
    }
    if report.intervals < SECONDS || frames.frames == 0 {
        lines.push(tr("Some frame samples were unavailable.").into());
    }
    if report.limited || report.process_reads < SECONDS + 1 {
        lines.push(tr("Some process readings were unavailable.").into());
    }
    for (peaks, heading, cpu) in [
        (&report.cpu, "Peak CPU by process", true),
        (&report.memory, "Peak resident memory", false),
    ] {
        if !peaks.is_empty() {
            lines.push(tr(heading).into());
            for item in peaks.iter().take(3) {
                let value = if cpu {
                    format!("{}%", item.value)
                } else {
                    size(item.value)
                };
                lines.push(format!("  {}  {value}", label(&item.name)));
            }
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::super::model::Peak;
    use super::*;
    #[test]
    fn hardware_snapshot_omits_identifiers_and_unknown_values() {
        let hw = hardware::Hardware {
            cpu_temp: None,
            gpus: vec![hardware::Gpu {
                name: "Test GPU".into(),
                slot: "PRIVATE-SLOT".into(),
                busy: Some(0),
                temp: None,
                vram: Capacity::new(1024 * 1024 * 512, 1024 * 1024 * 320),
            }],
        };
        assert_eq!(
            snapshot(None, hw),
            "GPU  Test GPU · 0% · VRAM  192 MiB / 512 MiB"
        );
    }
    #[test]
    fn performance_evidence_does_not_imply_complete_coverage_or_include_pid() {
        let mut report = Report::default();
        report.cpu.push(Peak {
            name: "worker\nspoof".into(),
            pid: 91724,
            value: 102,
        });
        let text = summary(&report);
        assert!(text.contains("102%"));
        assert!(!text.contains("91724") && !text.contains("spoof"));
        assert!(text.contains(crate::locale::tr("Some frame samples were unavailable.")));
        assert!(!text.contains("0 of 0"));
    }
}
