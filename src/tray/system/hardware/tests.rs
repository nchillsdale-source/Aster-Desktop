use super::*;

fn device(root: &Path, path: &str, files: &[(&str, &str)]) -> PathBuf {
    let path = root.join(path);
    fs::create_dir_all(&path).unwrap();
    for (key, value) in files {
        fs::write(path.join(key), value).unwrap();
    }
    path
}

#[test]
fn cpu_prefers_die_over_control_and_ignores_unrelated_sensors() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path();
    device(
        sys,
        "hwmon/hwmon0",
        &[("name", "nvme"), ("temp1_input", "84000")],
    );
    device(
        sys,
        "thermal/thermal_zone0",
        &[("type", "acpitz"), ("temp", "60000")],
    );
    assert!(cpu_temp(sys).is_none());
    let hw = device(
        sys,
        "hwmon/hwmon1",
        &[
            ("name", "k10temp\n"),
            ("temp1_label", "Tctl"),
            ("temp1_input", "50125"),
            ("temp3_label", "Tccd1"),
            ("temp3_input", "45125"),
        ],
    );
    assert_eq!(cpu_temp(sys), degrees(50., "Tctl"));
    fs::write(hw.join("temp2_label"), "Tdie").unwrap();
    fs::write(hw.join("temp2_input"), "39250").unwrap();
    assert_eq!(cpu_temp(sys), degrees(39., "Die"));
}

#[test]
fn package_wins_over_individual_cores_with_thermal_zone_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path();
    device(
        sys,
        "thermal/thermal_zone1",
        &[("type", "x86_pkg_temp"), ("temp", "66500")],
    );
    assert_eq!(cpu_temp(sys), degrees(67., "CPU"));
    device(
        sys,
        "hwmon/hwmon2",
        &[
            ("name", "coretemp"),
            ("temp1_label", "Package id 0"),
            ("temp1_input", "56000"),
            ("temp2_label", "Core 0"),
            ("temp2_input", "76000"),
            ("temp3_label", "Package id 1"),
            ("temp3_input", "59000"),
        ],
    );
    assert_eq!(cpu_temp(sys), degrees(59., "Package"));
}

#[test]
fn mixed_graphics_use_per_device_memory_units_and_sensor_values() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path();
    device(
        sys,
        "drm/card1/device",
        &[
            ("vendor", "0x10de"),
            ("uevent", "DRIVER=nvidia\nPCI_SLOT_NAME=0000:0a:00.0\n"),
        ],
    );
    let amd = device(
        sys,
        "drm/card0/device",
        &[
            ("vendor", "0x1002"),
            ("product_name", "AMD Radeon"),
            ("gpu_busy_percent", "52"),
            ("mem_info_vram_used", "123456789"),
            ("mem_info_vram_total", "2000000000"),
        ],
    );
    device(
        &amd,
        "hwmon/hwmon0",
        &[("temp1_input", "51250"), ("temp2_input", "73000")],
    );
    device(sys, "drm/card0-DP-1/device", &[("vendor", "0x1002")]);
    let report = sample(
        sys,
        "00000000:0A:00.0, NVIDIA GeForce RTX 4090, 47, 904, 24564, 30.11\n",
    );
    assert_eq!(report.gpus.len(), 2);
    let nvidia = &report.gpus[0];
    assert_eq!(nvidia.name, "NVIDIA GeForce RTX 4090");
    assert_eq!(nvidia.temp, degrees(30., "GPU"));
    assert_eq!(nvidia.busy, Some(47));
    let memory = nvidia.vram.as_ref().unwrap();
    assert_eq!(memory.total, 24564 << 20);
    assert_eq!(memory.total - memory.available, 904 << 20);
    let amd = &report.gpus[1];
    assert_eq!(amd.name, "AMD Radeon");
    assert_eq!(amd.busy, Some(52));
    assert_eq!(amd.temp, degrees(51., "GPU"));
    let memory = amd.vram.as_ref().unwrap();
    assert_eq!(memory.total - memory.available, 123456789);
    // A failed or missing helper still leaves a device identity.
    let fallback = sample(sys, "");
    assert_eq!(fallback.gpus[1].name, "NVIDIA graphics");
    assert!(fallback.gpus[1].vram.is_none());
}

#[test]
fn unavailable_unsupported_and_invalid_fields_never_become_zero() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path();
    let missing = sample(sys, "No devices were found.");
    assert!(missing.gpus.is_empty() && missing.cpu_temp.is_none());
    let report = sample(
        sys,
        "00000000:01:00.0, Example, [N/A], 800, 200, NaN\n\
         00000000:02:00.0, Example, 101, N/A, N/A, 900\n\
         00000000:03:00.0, Example, 0, 18446744073709551615, 18446744073709551615, 47\n\
         00000000:04:00.0, Hidden\u{202e}, 20, 64, 256, 35\n",
    );
    assert_eq!(report.gpus.len(), 3);
    assert!(report.gpus.iter().all(|g| g.vram.is_none()));
    assert!(report.gpus[..2]
        .iter()
        .all(|g| g.busy.is_none() && g.temp.is_none()));
    assert_eq!(report.gpus[2].busy, Some(0));
    assert_eq!(report.gpus[2].temp, degrees(47., "GPU"));
}
