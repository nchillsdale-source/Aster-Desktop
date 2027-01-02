//! Synthetic hardware only. Neither the model checks nor the Settings
//! fixture is connected to the compositor controlling the test session.
use super::*;
use crate::displays::{guard::confirmation, picture::*, wire::Commit, Draft};

pub(in crate::displays) const ALL: u32 =
    BRIGHTNESS | SRGB | ICC | HDR | ACCURACY | INTENSITY | TEARING | X11;

fn setup() -> Layout {
    let mut layout = adaptive_sync::two_monitors();
    for output in &mut layout.outputs {
        output.picture_caps = ALL;
        output.recommended_peak = 800;
        output.current.picture = Some(Picture::default());
    }
    layout
}

// A tiny, local matrix/TRC monitor profile. Avoid relying on a host ICC
// installation or packaging a third-party calibration file with the tests.
pub(in crate::displays) fn profile_bytes() -> Vec<u8> {
    let mut data = vec![0; 344];
    data[..4].copy_from_slice(&344u32.to_be_bytes());
    data[8] = 2;
    data[12..24].copy_from_slice(b"mntrRGB XYZ ");
    data[36..40].copy_from_slice(b"acsp");
    data[128..132].copy_from_slice(&7u32.to_be_bytes());
    for (i, (tag, pos, len)) in [
        (b"rXYZ", 216u32, 20u32),
        (b"gXYZ", 236, 20),
        (b"bXYZ", 256, 20),
        (b"rTRC", 276, 16),
        (b"gTRC", 276, 16),
        (b"bTRC", 276, 16),
        (b"desc", 292, 52),
    ]
    .iter()
    .enumerate()
    {
        let record = &mut data[132 + i * 12..][..12];
        record[0..4].copy_from_slice(*tag);
        record[4..8].copy_from_slice(&pos.to_be_bytes());
        record[8..12].copy_from_slice(&len.to_be_bytes());
    }
    for (i, xyz) in [
        [28579u32, 14581, 913],
        [25236, 46981, 6364],
        [9377, 3973, 46804],
    ]
    .iter()
    .enumerate()
    {
        let tag = &mut data[216 + i * 20..][..20];
        tag[..4].copy_from_slice(b"XYZ ");
        for (dst, value) in tag[8..].as_chunks_mut::<4>().0.iter_mut().zip(xyz) {
            dst.copy_from_slice(&value.to_be_bytes());
        }
    }
    data[276..280].copy_from_slice(b"curv");
    data[284..288].copy_from_slice(&1u32.to_be_bytes());
    data[288..290].copy_from_slice(&563u16.to_be_bytes());
    data[292..296].copy_from_slice(b"desc");
    let label = b"Studio Display RGB Calibrated 01";
    data[300..304].copy_from_slice(&(label.len() as u32 + 1).to_be_bytes());
    data[304..][..label.len()].copy_from_slice(label);
    data
}

#[test]
fn imported_monitor_profile_requires_bounded_rgb_tags_and_valid_curves() {
    let good = profile_bytes();
    assert!(Icc::parse(&good).is_some());
    for end in 4..=289 {
        let mut short = good[..end].to_owned();
        short[..4].copy_from_slice(&(end as u32).to_be_bytes());
        assert!(Icc::parse(&short).is_none());
    }
    for (offset, invalid) in [
        (8, &[3u8][..]),                // unknown ICC version
        (12, b"prtr"),                  // printer instead of monitor
        (16, b"CMYK"),                  // wrong color model
        (20, b"Lab "),                  // unsupported connection space
        (36, b"fake"),                  // bad profile signature
        (128, &[255; 4]),               // oversized tag table
        (132, b"A2B0"),                 // no matrix fallback
        (136, &0u32.to_be_bytes()),     // data inside the header
        (136, &u32::MAX.to_be_bytes()), // offset past EOF
        (140, &u32::MAX.to_be_bytes()), // tag length past EOF
        (144, b"rXYZ"),                 // duplicate primary
        (148, &216u32.to_be_bytes()),   // identical primaries
        (276, b"mft2"),                 // unsupported lookup table
        (284, &65537u32.to_be_bytes()), // oversized curve
        (288, &[0; 2]),                 // invalid gamma
    ] {
        let mut input = good.clone();
        input[offset..][..invalid.len()].copy_from_slice(invalid);
        assert!(Icc::parse(&input).is_none(), "tag at offset {offset}");
    }
    // Shared channel data is valid. A v4 parametric gamma and a v2
    // one-entry curve representing that gamma must produce the same result.
    let mut v4 = good.clone();
    v4[8] = 4;
    v4[276..280].copy_from_slice(b"para");
    v4[284..288].fill(0);
    v4[288..292].copy_from_slice(&(563i32 << 8).to_be_bytes());
    assert_eq!(Icc::parse(&v4), Icc::parse(&good));
}

#[test]
fn hdr_sdr_and_custom_profiles_are_reversible_per_display() {
    let mut d = Draft::new(setup(), 0);
    let profile = Icc::parse(&profile_bytes()).unwrap();
    d.set_profile(2, Some(profile));
    let saved = d.choices[0].picture.unwrap();
    assert_eq!(
        saved.icc.unwrap().label(),
        "Studio Display RGB Calibrated 01"
    );
    assert!(d.layout.validate(Scope::Login, &d.choices).is_ok());
    d.set_hdr(true);
    let hdr = d.choices[0].picture.unwrap();
    assert!(hdr.hdr && hdr.profile == 0 && hdr.icc.is_none());
    let mut invalid = hdr;
    invalid.peak = 200;
    invalid.paper_white = 500;
    d.choices[0].picture = Some(invalid);
    assert!(d.layout.validate(Scope::Login, &d.choices).is_err());
    d.set_hdr(false);
    assert_eq!(d.choices[0].picture, Some(saved));
    d.set_hdr(true);
    assert!(d.layout.validate(Scope::Login, &d.choices).is_ok());
    assert_eq!(d.choices[1], d.layout.outputs[1].current);
    d.set_hdr(false);
    assert_eq!(d.choices[0].picture, Some(saved));
    d.set_profile(1, None);
    assert!(d.choices[0].picture.unwrap().icc.is_none());
    d.set_profile(2, None);
    assert_eq!(d.choices[0].picture, Some(saved));
    d.reset();
    assert_eq!(d.choices, d.layout.choices());
    assert!(d.changes().is_empty());
}

#[test]
fn hdr_trials_use_reported_peak_once_and_restore_unapplied_calibration() {
    for (report, peak, white) in [
        (542, 542, 203),
        (200, 200, 200),
        (10_000, 10_000, 203),
        (0, 1000, 203),
        (199, 1000, 203),
        (10_001, 1000, 203),
    ] {
        let mut layout = setup();
        layout.outputs[0].recommended_peak = report;
        let mut d = Draft::new(layout, 0);
        d.set_hdr(true);
        let trial = d.choices[0].picture.unwrap();
        assert_eq!((trial.peak, trial.paper_white), (peak, white));
        assert!(trial.hdr_calibrated);
        assert!(d.layout.validate(Scope::Login, &d.choices).is_ok());
        d.set_hdr(false);
        assert_eq!(d.choices, d.layout.choices());
        assert!(d.changes().is_empty());
        d.set_hdr(true);
        d.choices[0].picture.as_mut().unwrap().peak = 735;
        d.set_hdr(false);
        assert_eq!(d.choices, d.layout.choices());
        d.set_hdr(true);
        assert_eq!(d.choices[0].picture.unwrap().peak, 735);
        d.reset();
        d.set_hdr(true);
        assert_eq!(d.choices[0].picture, Some(trial));
    }
    // Save a calibration that happens to equal the generic fallback,
    // turn HDR off, and enable it again in a fresh editor.
    let mut d = Draft::new(setup(), 0);
    d.set_hdr(true);
    d.choices[0].picture.as_mut().unwrap().peak = 1000;
    let saved = d.choices[0].picture.unwrap();
    let mut layout = d.layout.clone();
    layout.outputs[0].current.picture = Picture::decode(&saved.encode());
    let mut d = Draft::new(layout, 0);
    d.set_hdr(false);
    let mut layout = d.layout.clone();
    layout.outputs[0].current.picture = d.choices[0].picture;
    layout.outputs[0].recommended_peak = 542;
    let mut fresh = Draft::new(layout, 0);
    fresh.set_hdr(true);
    assert_eq!(fresh.choices[0].picture, Some(saved));
}

#[test]
fn capabilities_cannot_be_invented_or_bypassed_by_a_mode_change() {
    let mut layout = setup();
    let initial = Picture::default();
    for (needed, edit) in [
        (
            BRIGHTNESS,
            Picture {
                brightness: 85,
                ..initial
            },
        ),
        (
            SRGB,
            Picture {
                profile: 1,
                ..initial
            },
        ),
        (
            ICC,
            Picture {
                profile: 2,
                icc: Icc::parse(&profile_bytes()),
                ..initial
            },
        ),
        (
            HDR,
            Picture {
                hdr: true,
                ..initial
            },
        ),
        (
            HDR,
            Picture {
                peak: 650,
                ..initial
            },
        ),
        (
            HDR,
            Picture {
                hdr_calibrated: true,
                ..initial
            },
        ),
        (
            ACCURACY,
            Picture {
                accurate: true,
                ..initial
            },
        ),
        (
            INTENSITY,
            Picture {
                intensity: 50,
                ..initial
            },
        ),
        (
            TEARING,
            Picture {
                tearing: true,
                ..initial
            },
        ),
    ] {
        let mut values = layout.choices();
        values[0].mode = layout.outputs[0].modes[1];
        values[0].picture = Some(edit);
        assert!(layout.validate(Scope::Login, &values).is_ok());
        layout.outputs[0].picture_caps = ALL & !needed;
        assert!(layout.validate(Scope::Login, &values).is_err());
        values[0].picture = Some(initial);
        assert!(layout.validate(Scope::Login, &values).is_ok());
        layout.outputs[0].picture_caps = ALL;
    }
    let mut values = layout.choices();
    for invalid in [
        None,
        Some(Picture {
            hdr: true,
            profile: 1,
            ..initial
        }),
        Some(Picture {
            profile: 2,
            ..initial
        }),
        Some(Picture {
            paper_white: 400,
            peak: 300,
            ..initial
        }),
        Some(Picture {
            brightness: 0,
            ..initial
        }),
        Some(Picture {
            intensity: 101,
            ..initial
        }),
    ] {
        values[0].picture = invalid;
        assert!(layout.validate(Scope::Login, &values).is_err());
    }
    layout.outputs[0].current.picture = None;
    values[0].picture = Some(initial);
    assert!(layout.validate(Scope::Login, &values).is_err());
    let mut virtual_only = setup();
    virtual_only.outputs.truncate(1);
    virtual_only.outputs[0].name = "WINIT-0".into();
    values[0].picture.as_mut().unwrap().hdr = true;
    assert!(virtual_only.validate(Scope::Virtual, &values[..1]).is_err());
}

#[test]
fn x11_is_global_even_across_disabling_and_reenabling_a_display() {
    let mut layout = setup();
    let mut values = layout.choices();
    values[0].picture.as_mut().unwrap().x11_system = true;
    assert!(layout.validate(Scope::Login, &values).is_err());
    Layout::set_x11_policy(&mut values, true);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    values[1].picture.as_mut().unwrap().hdr = true;
    layout.toggle(&mut values, 1, false);
    let disabled = values[1].picture.unwrap();
    assert!(disabled.x11_system && !disabled.hdr);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    layout.outputs[1].current.on = false;
    layout.toggle(&mut values, 1, true);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    values[1].picture.as_mut().unwrap().hdr = true;
    assert!(layout.validate(Scope::Login, &values).is_err());
    values[1].picture = Some(disabled);
    layout.outputs[1].picture_caps &= !X11;
    assert!(layout.x11_policy().is_none());
    assert!(layout.validate(Scope::Login, &values).is_err());
}

#[test]
fn losing_hdr_during_a_rate_change_must_not_offer_keep() {
    let mut old = setup();
    old.outputs[0].current.picture.as_mut().unwrap().hdr = true;
    let mut trial = old.clone();
    trial.outputs[0].current.mode = old.outputs[0].modes[1];
    trial.outputs[0].picture_caps &= !HDR;
    assert!(
        confirmation(&old, &trial.choices(), Ok(Commit::Confirmed(trial.clone())))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        trial.rollback(Scope::Login, &old, &trial),
        Some(old.choices())
    );
}

#[test]
fn combined_rate_and_picture_trial_requires_a_complete_restorable_snapshot() {
    let mut old = setup();
    let initial = old.outputs[0].current.picture.as_mut().unwrap();
    initial.profile = 2;
    initial.icc = Icc::parse(&profile_bytes());
    let mut trial = old.clone();
    trial.serial += 1;
    trial.outputs[0].current.picture = Some(Picture {
        hdr: true,
        peak: 800,
        ..Picture::default()
    });
    trial.outputs[0].current.mode = trial.outputs[0].modes[1];
    let next = trial.choices();
    let check =
        |actual: &Layout| confirmation(&old, &next, Ok(Commit::Confirmed(actual.clone()))).unwrap();
    assert!(old.validate(Scope::Login, &next).is_ok());
    assert_eq!(check(&trial), Some(trial.clone()));
    for mut partial in [old.clone(), trial.clone()] {
        partial.outputs[0].current.mode = if partial == old {
            next[0].mode
        } else {
            old.outputs[0].current.mode
        };
        assert!(check(&partial).is_none());
        assert_eq!(
            partial.rollback(Scope::Login, &old, &trial),
            Some(old.choices())
        );
    }
    let mut now = trial.clone();
    now.outputs[0].picture_caps &= !ICC;
    assert!(check(&now).is_none());
    let target = now.rollback(Scope::Login, &old, &trial).unwrap();
    let first = now.recovery_choices(&target);
    assert_eq!(first[0].mode, old.outputs[0].current.mode);
    assert_eq!(first[0].picture, trial.outputs[0].current.picture);
    now.outputs[0].current = first[0];
    now.outputs[0].picture_caps |= ICC;
    assert_eq!(now.recovery_choices(&target), old.choices());
    let mut changed = trial.clone();
    changed.outputs[0]
        .current
        .picture
        .as_mut()
        .unwrap()
        .brightness = 60;
    assert!(changed.rollback(Scope::Login, &old, &trial).is_none());
    let mut changed = trial.clone();
    changed.outputs[0].id += 7;
    assert!(changed.rollback(Scope::Login, &old, &trial).is_none());
}

#[test]
#[ignore = "scripts/test-wayland display_controls_picture"]
fn display_controls_picture() {
    picture_panel(false);
}

#[test]
#[ignore = "scripts/test-wayland display_controls_picture_compact"]
fn display_controls_picture_compact() {
    picture_panel(true);
}

fn picture_panel(compact: bool) {
    use crate::{
        displays::{view, Update},
        ui,
    };
    use gtk::prelude::*;
    use std::{env, fs, time::Duration};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/display-picture");
    env::set_var("G_DEBUG", "fatal-criticals");
    gtk::init().unwrap();
    if compact {
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true}),
        )
        .unwrap();
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    let (frame, page) = view(true, Some(Scope::Login));
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.set_title("Aster");
    parent.style_context().add_class("aster-settings");
    frame.style_context().add_class("aster");
    parent.set_border_width(12);
    if compact {
        parent.set_default_size(700, 480);
        frame.set_valign(gtk::Align::Start);
        frame.set_height_request(288);
    } else {
        parent.set_default_size(850, 680);
    }
    parent.add(&frame);
    parent.show_all();

    fn pump(ms: u64) {
        let wait = glib::MainLoop::new(None, false);
        let done = wait.clone();
        glib::timeout_add_local_once(Duration::from_millis(ms), move || done.quit());
        wait.run();
    }
    fn find(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if w.widget_name().as_str() == name && w.is_mapped() {
            return Some(w.clone());
        }
        w.downcast_ref::<gtk::Container>()?
            .children()
            .into_iter()
            .find_map(|c| find(&c, name))
    }
    fn chooser(w: &gtk::Widget) -> Option<gtk::FileChooserWidget> {
        w.downcast_ref::<gtk::FileChooserWidget>()
            .cloned()
            .or_else(|| {
                w.downcast_ref::<gtk::Container>()?
                    .children()
                    .into_iter()
                    .find_map(|c| chooser(&c))
            })
    }
    let exists = |id| find(frame.upcast_ref(), id).is_some();
    let widget = |id| find(frame.upcast_ref(), id).unwrap_or_else(|| panic!("Missing {id}"));
    let combo = |id| widget(id).downcast::<gtk::ComboBoxText>().unwrap();
    let button = |id| widget(id).downcast::<gtk::Button>().unwrap();
    let flag = |id| widget(id).downcast::<gtk::CheckButton>().unwrap();
    let spin = |id| widget(id).downcast::<gtk::SpinButton>().unwrap();
    let mut layout = setup();
    layout.outputs.truncate(1);
    let screen = &mut layout.outputs[0];
    screen.name = "DP-3".into();
    screen.model = "Studio Wide 34".into();
    screen.current.mode = Mode {
        w: 3440,
        h: 1440,
        mhz: 240_000,
    };
    screen.modes.insert(0, screen.current.mode);
    let show = |layout: &Layout| {
        page.updated(Update {
            layout: layout.clone(),
            confirm_by_us: None,
            message: String::new(),
        });
        pump(175);
    };
    let picture = || {
        page.draft.borrow().as_ref().unwrap().choices[0]
            .picture
            .unwrap()
    };
    let capture = |name: &str| {
        let adjust = widget("display-content")
            .downcast::<gtk::ScrolledWindow>()
            .unwrap()
            .hadjustment();
        assert!(
            adjust.upper() <= adjust.page_size() + 1.,
            "horizontal overflow on {name}: {} / {}",
            adjust.upper(),
            adjust.page_size()
        );
        let suffix = if compact { "-compact" } else { "" };
        ui::capture_widget(&frame, &format!("display-{name}{suffix}"));
        assert!(
            !compact || frame.allocated_height() < 400,
            "compact frame inflated to {}",
            frame.allocated_height()
        );
    };

    show(&layout);
    capture("picture");
    assert!(button("display-open-profiles").is_sensitive());
    assert!(!button("display-apply").is_sensitive());
    assert!(!exists("display-peak"));
    assert!(!exists("display-intensity"));
    let search = frame.action_group("settings-search").unwrap();
    let reveal = |query: &str, expected: &str| {
        search.activate_action("reveal", Some(&query.to_variant()));
        pump(120);
        assert_eq!(
            page.focused_field().as_deref(),
            Some(expected),
            "Search for {query:?}"
        );
    };
    reveal("exact scale", "display-scale-value");
    let scale = spin("display-scale-value");
    scale.set_value(135.2);
    scale.set_value(128.7);
    pump(90);
    assert!(scale.is_mapped() && scale.has_focus());
    assert_eq!(
        combo("display-scale").active_text().as_deref(),
        Some("128.7%")
    );
    assert_eq!(page.draft.borrow().as_ref().unwrap().choices[0].scale, 1287);
    assert!(button("display-apply").is_sensitive());
    assert!(!button("display-open-profiles").is_sensitive());
    scale.set_value(100.);
    pump(90);
    assert_eq!(
        combo("display-scale").active_text().as_deref(),
        Some("100%")
    );
    assert!(!button("display-apply").is_sensitive());
    assert!(button("display-open-profiles").is_sensitive());
    reveal("HDR", "display-hdr");
    reveal("ICC", "display-choose-icc");
    reveal("X11 scaling", "display-x11");
    reveal("display brightness", "display-brightness");
    let slider = widget("display-brightness")
        .downcast::<gtk::Scale>()
        .unwrap();
    let number = spin("display-brightness-value");
    assert!(slider.allocated_height() >= 44 && number.allocated_height() >= 44);
    assert!(slider
        .accessible()
        .unwrap()
        .name()
        .unwrap()
        .contains(if compact { "Brillo" } else { "Brightness" }));
    assert_eq!(page.focused_field().as_deref(), Some("display-brightness"));
    slider.set_value(72.);
    assert_eq!(number.value_as_int(), 72);
    number.set_value(88.);
    assert_eq!(slider.value(), 88.);
    assert_eq!(picture().brightness, 88);
    assert!(slider.is_mapped());
    assert!(button("display-apply").is_sensitive());
    assert!(!combo("display-primary").is_sensitive());
    assert!(!button("display-open-profiles").is_sensitive());
    combo("display-profile").set_active(Some(1));
    pump(100);
    assert_eq!(picture().profile, 1);
    assert!(exists("display-intensity"));
    spin("display-intensity-value").set_value(28.);
    assert_eq!(picture().intensity, 28);
    flag("display-hdr").grab_focus();
    flag("display-hdr").set_active(true);
    pump(125);
    assert!(picture().hdr && picture().profile == 0);
    assert_eq!(picture().peak, 800);
    assert_eq!(spin("display-peak-value").value_as_int(), 800);
    assert_eq!(page.focused_field().as_deref(), Some("display-hdr"));
    assert!(!exists("display-profile") && !exists("display-choose-icc"));
    reveal("calibrar HDR", "display-peak");
    spin("display-paper-white-value").set_value(300.);
    spin("display-peak-value").set_value(250.);
    assert!(!button("display-apply").is_sensitive());
    let hint = widget("display-state").downcast::<gtk::Label>().unwrap();
    assert!(hint.text().contains("SDR"));
    button("display-use-peak").clicked();
    pump(120);
    assert!(button("display-apply").is_sensitive());
    assert_eq!(picture().peak, 800);
    flag("display-hdr").grab_focus();
    pump(100);
    capture("hdr");
    flag("display-hdr").set_active(false);
    pump(100);
    assert_eq!(picture().profile, 1);
    assert!(button("display-choose-icc").allocated_height() >= 44);

    let file = glib::home_dir().join("monitor.icc");
    fs::write(&file, profile_bytes()).unwrap();
    button("display-choose-icc").clicked();
    pump(200);
    assert!(exists("aster-file-picker"));
    assert!(
        !compact || frame.allocated_height() < 400,
        "picker inflated frame to {}",
        frame.allocated_height()
    );
    assert!(!exists("display-apply"));
    button("picker-cancel").clicked();
    pump(125);
    assert_eq!(page.focused_field().as_deref(), Some("display-choose-icc"));
    button("display-choose-icc").clicked();
    pump(300);
    let picker = chooser(frame.upcast_ref()).unwrap();
    assert!(picker.set_filename(&file));
    for _ in 0..40 {
        if button("picker-accept").is_sensitive() {
            break;
        }
        pump(50);
    }
    assert!(button("picker-accept").is_sensitive());
    button("picker-accept").clicked();
    for _ in 0..40 {
        if picture().profile == 2 {
            break;
        }
        pump(50);
    }
    assert_eq!(picture().profile, 2);
    fs::remove_file(&file).unwrap();
    pump(100);
    assert!(combo("display-profile")
        .active_text()
        .unwrap()
        .contains("Studio"));
    assert!(!exists("display-intensity"));
    capture("icc");
    flag("display-accuracy").set_active(true);
    pump(90);
    button("display-motion-link").clicked();
    pump(130);
    assert_eq!(
        page.focused_field().as_deref(),
        Some("display-adaptive-sync")
    );
    flag("display-tearing").set_active(true);
    pump(100);
    combo("display-x11").set_active(Some(1));
    pump(125);
    assert!(picture().accurate && picture().tearing && picture().x11_system);
    button("display-desktop-link").clicked();
    pump(125);
    assert_eq!(page.focused_field().as_deref(), Some("display-x11"));
    capture("desktop");
    let before = picture();
    let mut same = layout.clone();
    same.serial += 1;
    page.updated(Update {
        layout: same,
        confirm_by_us: None,
        message: "Displays changed. Check the current arrangement before applying.".into(),
    });
    assert_eq!(picture(), before);
    assert!(button("display-apply").is_sensitive());
    button("display-reset").clicked();
    pump(120);
    assert_eq!(picture(), Picture::default());
    assert!(!button("display-apply").is_sensitive());
    // Confirmations and recovery results must remain on screen while the
    // user is scrolled to HDR. A new adjustment clears the old response.
    for message in ["Display settings kept.", "Previous layout restored."] {
        page.updated(Update {
            layout: layout.clone(),
            confirm_by_us: None,
            message: message.into(),
        });
        pump(120);
        reveal("HDR", "display-hdr");
        let status = widget("display-state").downcast::<gtk::Label>().unwrap();
        assert_eq!(status.text().as_str(), crate::locale::tr(message));
        assert_eq!(status.parent(), button("display-apply").parent());
        assert_eq!(
            status.accessible().unwrap().role(),
            gtk::atk::Role::Statusbar
        );
        if message == "Previous layout restored." {
            capture("restored");
        }
        spin("display-brightness-value").set_value(90.);
        assert!(!status.style_context().has_class("accent"));
        assert!(button("display-apply").is_sensitive());
    }
    layout.outputs[0].picture_caps = BRIGHTNESS;
    show(&layout);
    assert!(exists("display-brightness"));
    for id in [
        "display-hdr",
        "display-profile",
        "display-choose-icc",
        "display-accuracy",
        "display-x11",
        "display-tearing",
    ] {
        assert!(!exists(id), "Unsupported {id}");
    }
    assert!(exists("display-hdr-info"));
    reveal("HDR", "display-hdr-info");
    reveal("X11 scaling", "display-x11-info");
    let hint = widget("display-x11-info").downcast::<gtk::Label>().unwrap();
    assert!(hint.text().contains(if compact {
        "Apps y herramientas → Compatibilidad"
    } else {
        "Apps & Tools → Compatibility"
    }));
    capture("x11-help");
    reveal("fullscreen tearing", "display-tearing-info");
    layout.outputs[0].picture_caps = 0;
    show(&layout);
    reveal("ICC", "display-color-info");
    capture("unavailable");
    page.disconnect();
    parent.close();
}
