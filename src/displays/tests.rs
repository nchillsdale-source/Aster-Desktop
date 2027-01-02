//! Compositor-free fixtures. These are always safe to run on Plasma.
use super::layout::*;
mod adaptive_sync;
pub(super) mod picture;

/// Publish an identical announcement or an independent scale change
/// while the preview helper is waiting. Only the test harness's private
/// winit seat is eligible.
pub(crate) fn announce_virtual_layout(scale: Option<i32>) {
    use super::{guard, wire::Commit};
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let (scope, path) = guard::endpoint(true).unwrap();
    assert_eq!(scope, Scope::Virtual);
    let mut wire = guard::open(scope, &path).unwrap();
    let before = wire.snapshot().unwrap();
    if std::env::var_os("ASTER_TEST_PICTURE_PROTOCOL").is_some() {
        // Verify the real shell-only companion handshake on a nested
        // compositor. No hardware controls should be offered on winit.
        assert!(before.outputs[0].current.picture.is_some());
        assert_eq!(before.outputs[0].picture_caps, 0);
        let rows = super::report::readings(
            &[Some(before.outputs[0].name.clone())],
            &std::sync::atomic::AtomicBool::new(false),
        );
        assert_eq!(rows.len(), 1);
        assert!(rows[0].starts_with("Aster #1 · ") && rows[0].ends_with(" · SDR"));
        assert!(!rows[0].contains("WINIT"));
    }
    let mut choices = before.choices();
    if let Some(scale) = scale {
        choices[0].scale = scale;
    }
    before.validate(scope, &choices).unwrap();
    let Commit::Confirmed(after) = wire.apply(before.serial, &choices).unwrap() else {
        panic!("The private compositor did not reannounce the layout in time");
    };
    assert_ne!(before.serial, after.serial);
    if scale.is_some() {
        assert_ne!(before.outputs, after.outputs);
        assert!(after.matches(&choices));
    } else {
        assert_eq!(before.outputs, after.outputs);
    }
}

pub(super) fn sample(count: u64) -> Layout {
    let mode = Mode {
        w: 1920,
        h: 1080,
        mhz: 59_940,
    };
    Layout {
        serial: 10,
        outputs: (0..count)
            .map(|index| Output {
                id: index + 1,
                name: format!("DP-{}", index + 1),
                make: "Studio".into(),
                model: "Same model".into(),
                modes: vec![
                    mode,
                    Mode {
                        mhz: 60_000,
                        ..mode
                    },
                    Mode {
                        w: 1280,
                        h: 720,
                        ..mode
                    },
                ],
                preferred: Some(mode),
                mirrored: false,
                sync_support: SyncSupport::Unknown,
                picture_caps: 0,
                recommended_peak: 0,
                current: Choice {
                    mode,
                    x: 1920 * index as i32,
                    y: 0,
                    on: true,
                    scale: 1000,
                    transform: 0,
                    sync: None,
                    picture: None,
                },
            })
            .collect(),
    }
}

#[test]
fn effective_pixel_size_and_rotation_are_precise() {
    let layout = sample(2);
    let mut values = layout.choices();
    assert_eq!(values[0].mode.rate(), "59.94 Hz");
    assert_eq!(layout.outputs[0].modes[1].rate(), "60 Hz");
    let old = values[0];
    values[0].scale = 1250;
    Layout::adapt(&mut values, 0, old);
    assert_eq!(values[0].logical(), (1536, 864));
    assert_eq!(values[1].x, 1536);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    let old = values[0];
    values[0].transform = 1;
    Layout::adapt(&mut values, 0, old);
    assert_eq!(values[0].logical(), (864, 1536));
    assert_eq!(values[1].x, 864);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    values[0].transform = 5; // can't introduce a reflection
    assert!(layout.validate(Scope::Login, &values).is_err());
}

#[test]
fn scope_cannot_be_expanded_by_a_configuration_request() {
    let mut private = sample(1);
    assert!(private.editable(Scope::Virtual).is_err());
    private.outputs[0].name = "WINIT-0".into();
    private.outputs[0].current.transform = 6;
    assert!(private.editable(Scope::Login).is_err());
    let valid = Choice {
        scale: 1250,
        ..private.outputs[0].current
    };
    assert!(private.validate(Scope::Virtual, &[valid]).is_ok());
    for candidate in [
        Choice { on: false, ..valid },
        Choice { x: 5, ..valid },
        Choice { y: 5, ..valid },
        Choice {
            mode: private.outputs[0].modes[1],
            ..valid
        },
        Choice {
            transform: 7,
            ..valid
        },
        Choice {
            scale: 4500,
            ..valid
        },
    ] {
        assert!(private.validate(Scope::Virtual, &[candidate]).is_err());
    }
    private.outputs.push(sample(1).outputs.remove(0));
    assert!(private.editable(Scope::Virtual).is_err());
    // This is independent of any ambient login environment.
    assert!(super::guard::endpoint(false).is_none());
}

#[test]
fn ambiguous_or_hidden_display_names_cannot_become_edit_targets() {
    let mut layout = sample(2);
    for name in [
        "",
        "DP-1",
        " DP-2",
        "DP-2\n",
        "DP-\u{2066}2",
        "DP-\u{200b}2",
        &"x".repeat(257),
    ] {
        layout.outputs[1].name = name.to_owned();
        assert_eq!(layout.editable(Scope::Login), Err(super::layout::IDENTIFY));
    }
    layout.outputs[1].name = "Virtual-2".into();
    assert!(layout.editable(Scope::Login).is_ok());
}

#[test]
fn malformed_and_unrestorable_layouts_are_read_only() {
    let mut layout = sample(1);
    let old = layout.outputs[0].current;
    assert!(layout.validate(Scope::Login, &[]).is_err());
    for candidate in [
        Choice { on: false, ..old },
        Choice { x: -1, ..old },
        Choice { scale: 0, ..old },
        Choice {
            transform: 22,
            ..old
        },
        Choice { scale: 4000, ..old }, // no space for settings
        Choice {
            mode: Mode {
                mhz: 75_000,
                ..old.mode
            },
            ..old
        },
    ] {
        assert!(layout.validate(Scope::Login, &[candidate]).is_err());
    }
    layout.outputs[0].mirrored = true;
    assert!(layout.editable(Scope::Login).is_err());
    layout.outputs[0].mirrored = false;
    layout.outputs[0].modes.clear();
    assert!(layout.editable(Scope::Login).is_err());
    assert!(sample(0).editable(Scope::Login).is_err());
}

#[test]
fn arrangement_requires_a_connected_path_with_positive_crossing_width() {
    let layout = sample(3);
    let mut v = layout.choices();
    assert!(layout.validate(Scope::Login, &v).is_ok());
    for (x, y) in [(3839, 0), (3841, 0), (3840, 1080)] {
        (v[2].x, v[2].y) = (x, y);
        assert!(layout.validate(Scope::Login, &v).is_err());
    }
    (v[2].x, v[2].y) = (-1920, 0);
    normalize(&mut v);
    assert_eq!(v[2].x, 0);
    assert_eq!(v[0].x, 1920);
    assert!(layout.validate(Scope::Login, &v).is_ok());
    Layout::arrange(&mut v, true);
    assert_eq!((v[2].x, v[2].y), (0, 2160));
    layout.toggle(&mut v, 1, false);
    assert!(!v[1].on);
    assert!(layout.validate(Scope::Login, &v).is_ok());
    layout.toggle(&mut v, 1, true);
    assert!(layout.validate(Scope::Login, &v).is_ok());
    assert_eq!(v[1].x, 3840);
}

#[test]
fn rollback_does_not_inherit_a_reused_port_or_overwrite_later_changes() {
    let old = sample(2);
    let mut trial = old.clone();
    trial.serial += 1;
    trial.outputs[0].current.mode = old.outputs[0].modes[1];
    trial.outputs[1].current.scale = 1250;
    let mut now = trial.clone();
    assert_eq!(
        now.rollback(Scope::Login, &old, &trial),
        Some(old.choices())
    );
    now.outputs[1].id = 4; // same port, same model, different monitor
    assert!(!now.same_heads(&old));
    let values = now.rollback(Scope::Login, &old, &trial).unwrap();
    assert_eq!(values[0], old.outputs[0].current);
    assert_eq!(values[1], trial.outputs[1].current);
    now.outputs[0].current.scale = 1500;
    assert_eq!(now.rollback(Scope::Login, &old, &trial), None);
    now.outputs[0].current = trial.outputs[0].current;
    now.outputs[0].modes.remove(0);
    assert_eq!(now.rollback(Scope::Login, &old, &trial), None);
}

#[test]
fn cancelled_commits_do_not_enter_the_rollback_path() {
    use super::{guard::confirmation, wire::Commit};
    let old = sample(1);
    let mut trial = old.clone();
    trial.serial += 1;
    trial.outputs[0].current.scale = 1250;
    let values = trial.choices();
    let check = |result| confirmation(&old, &values, result);
    assert_eq!(check(Err("cancelled")), Err("cancelled"));
    assert_eq!(check(Ok(Commit::Late)), Ok(None));
    assert_eq!(check(Ok(Commit::Confirmed(old.clone()))), Ok(None));
    assert_eq!(
        check(Ok(Commit::Confirmed(trial.clone()))),
        Ok(Some(trial.clone()))
    );
    trial.outputs[0].id += 1; // Replugged at the same scale.
    assert_eq!(check(Ok(Commit::Confirmed(trial))), Ok(None));
}

#[test]
fn rollback_checks_the_merged_geometry_after_replacement_or_another_edit() {
    let old = sample(2);
    let mut trial = old.clone();
    trial.outputs[0].current.mode = old.outputs[0].modes[2]; // 1280 x 720
    trial.outputs[1].current.x = 1280;
    let mut now = trial.clone();
    now.outputs[1].id += 10;
    // Expanding the left screen would cover 640 pixels of its replacement
    // neighbour. The reverse change would leave a 640-pixel gap.
    assert!(now.validate(Scope::Login, &now.choices()).is_ok());
    assert_eq!(now.rollback(Scope::Login, &old, &trial), None);
    let mut reverse = old.clone();
    reverse.outputs[1].id += 10;
    assert_eq!(reverse.rollback(Scope::Login, &trial, &old), None);
    // A new rate from another client also protects this head from edits.
    now = trial.clone();
    now.outputs[1].current.mode = old.outputs[1].modes[1];
    assert_eq!(now.rollback(Scope::Login, &old, &trial), None);

    // If the right screen was unplugged, the original left mode is safe.
    now.outputs.pop();
    assert_eq!(
        now.rollback(Scope::Login, &old, &trial),
        Some(vec![old.outputs[0].current])
    );
}

#[test]
fn rollback_never_turns_off_the_last_live_output() {
    let mut old = sample(2);
    old.outputs[1].current.on = false;
    let mut trial = sample(2);
    trial.outputs[0].current.on = false;
    let mut now = trial.clone();
    now.outputs.remove(0);
    assert_eq!(now.rollback(Scope::Login, &old, &trial), None);
}

#[test]
fn a_resize_during_preview_preserves_the_new_virtual_size() {
    let mut old = sample(1);
    old.outputs[0].name = "WINIT-0".into();
    let mut trial = old.clone();
    trial.outputs[0].current.scale = 1250;
    let mut now = trial.clone();
    now.outputs[0].current.mode = old.outputs[0].modes[2];
    let values = now.rollback(Scope::Virtual, &old, &trial).unwrap();
    assert_eq!(values[0].scale, 1000);
    assert_eq!(values[0].mode, now.outputs[0].current.mode);
    assert!(now.validate(Scope::Virtual, &values).is_ok());
}

/// Exercise the physical editor's widgets under a private KWin test. There
/// is deliberately no display helper in this fixture. The whole draft
/// stays in memory and no KMS configuration can be submitted.
pub(crate) fn sample_panel() -> gtk::Box {
    use gtk::prelude::*;
    let (root, page) = super::view(true, Some(Scope::Login));
    root.connect_map(move |_| {
        page.updated(super::Update {
            layout: adaptive_sync::two_monitors(),
            confirm_by_us: None,
            message: "Two-screen layout test".into(),
        })
    });
    root
}

/// Render the login prompt with a high-refresh mode, without ever opening
/// an output-management connection. Use the smallest supported desktop
/// and exercise the longer translated strings at the largest reading size.
#[test]
#[ignore = "scripts/test-wayland [--nested] display_controls_confirmation"]
fn display_controls_confirmation() {
    use gtk::prelude::*;
    use std::{env, path::Path};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/display-dialog");
    if Path::new("/usr/share/themes/Breeze/gtk-3.0/gtk-dark.css").is_file() {
        env::set_var("GTK_THEME", "Breeze:dark");
    }
    let large = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    gtk::init().unwrap();
    if large {
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true}),
        )
        .unwrap();
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    let (frame, page) = super::view(true, Some(Scope::Login));
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.set_default_size(700, 480);
    parent.add(&frame);
    parent.show_all();
    let mut layout = sample(1);
    let output = &mut layout.outputs[0];
    output.name = super::connector(0).unwrap_or_else(|| "DP-3".into());
    output.picture_caps = picture::ALL;
    output.current.picture = Some(super::picture::Picture {
        hdr: true,
        brightness: 85,
        ..Default::default()
    });
    output.current.sync = Some(AdaptiveSync::Automatic);
    output.sync_support = SyncSupport::Supported;
    output.current.mode = Mode {
        w: 3440,
        h: 1440,
        mhz: 240_000,
    };
    output.modes.push(output.current.mode);
    let show = |layout: &Layout, us| {
        page.updated(super::Update {
            layout: layout.clone(),
            confirm_by_us: Some(glib::monotonic_time() + us),
            message: String::new(),
        })
    };
    let pump = |ms| {
        let wait = glib::MainLoop::new(None, false);
        let done = wait.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || done.quit());
        wait.run();
    };
    let guidance = |dialog: &gtk::Window| {
        super::find_field(dialog.upcast_ref(), "display-hdr-guidance")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    show(&layout, -1);
    assert!(page.prompt.borrow().is_none());
    show(&layout, 9_000_000);
    let dialog = page.prompt.borrow().clone().unwrap();
    pump(650);
    assert!(dialog.is_mapped());
    assert!(guidance(&dialog).contains("SDR"));
    if env::var_os("ASTER_TEST_COLOR_MANAGER").is_some() {
        assert!(guidance(&dialog).contains("PQ"));
        // A real decorated dialog receives another GTK allocation after
        // the PQ labels appear. The synchronized child must resize with it.
        let chart = super::find_field(dialog.upcast_ref(), "display-hdr-chart").unwrap();
        let initial = chart.allocated_height();
        chart.set_height_request(initial + 4);
        pump(250);
        assert!(chart.allocated_height() > initial);
        assert!(guidance(&dialog).contains("PQ"));
    }
    crate::ui::capture_widget(&dialog, "display-confirm-240");
    assert!(dialog.allocated_width() < 700 && dialog.allocated_height() < 480);
    let info = dialog.accessible().unwrap();
    let description = info.description().unwrap();
    assert!(description.contains("3440 × 1440") && description.contains("240 Hz"));
    assert!(description.contains("HDR 1000 nits") && description.contains("85%"));
    assert!(description.contains(if large {
        "VRR Automática"
    } else {
        "VRR Automatic"
    }));
    if large {
        assert_eq!(
            info.name().as_deref(),
            Some("¿Guardar los cambios de pantalla?")
        );
    }
    // A prompt on a different monitor must never label ordinary GTK
    // whites as HDR, even when support for tagged surfaces is present.
    layout.outputs[0].name = "Other-Display".into();
    show(&layout, 9_000_000);
    pump(425);
    assert!(!dialog.is_mapped());
    let second = page.prompt.borrow().clone().unwrap();
    let fallback = guidance(&second);
    assert!(fallback.contains("SDR") && !fallback.contains("PQ"));
    page.disconnect();
    parent.close();
    pump(100);
    assert!(!second.is_mapped());
}

#[test]
fn only_an_all_virtual_guest_can_refresh_modes_after_resume() {
    use super::resume::virtual_only;
    assert!(!virtual_only(&sample(0)));
    let mut layout = sample(2);
    assert!(!virtual_only(&layout));
    for o in &mut layout.outputs {
        o.name = format!("Virtual-{}", o.id);
        o.model = "QEMU Monitor".into();
    }
    assert!(virtual_only(&layout));
    layout.outputs[1].mirrored = true;
    assert!(!virtual_only(&layout));
    layout.outputs[1].mirrored = false;
    layout.outputs[1].model = "Physical display".into();
    assert!(!virtual_only(&layout));
    layout.outputs[1].model = "QEMU Monitor".into();
    for connector in ["DP-1", "Virtual-", "Virtual-1a", "WINIT-0"] {
        layout.outputs[1].name = connector.into();
        assert!(!virtual_only(&layout));
    }
}
