//! Synthetic monitor identities, modes and picture capabilities only.
//! Every persistence test owns its directory. No live monitor is queried.
use super::*;
mod controls;
use crate::displays::{
    guard::{confirmation, Request, Trial},
    layout::{AdaptiveSync, Mode, SyncSupport},
    picture::{Icc, Picture, BRIGHTNESS, HDR, ICC},
    tests::{
        picture::{profile_bytes, ALL},
        sample,
    },
    wire::Commit,
};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
};

fn workstation() -> Layout {
    let mut layout = sample(2);
    for output in &mut layout.outputs {
        output.current.picture = Some(Picture::default());
        output.picture_caps = ALL;
        output.current.sync = Some(AdaptiveSync::Off);
        output.sync_support = SyncSupport::Supported;
        output.modes.push(Mode {
            w: 3440,
            h: 1440,
            mhz: 240_000,
        });
    }
    layout
}

fn gaming() -> Layout {
    let mut layout = workstation();
    layout.serial += 1;
    let a = &mut layout.outputs[0];
    a.current.mode = a.modes[3];
    a.current.scale = 1375;
    a.current.picture = Some(Picture {
        brightness: 82,
        hdr: true,
        paper_white: 350,
        peak: 850,
        hdr_calibrated: true,
        accurate: true,
        intensity: 65,
        tearing: true,
        x11_system: true,
        ..Default::default()
    });
    a.current.sync = Some(AdaptiveSync::Automatic);
    let x = a.current.logical().0;
    let b = &mut layout.outputs[1];
    b.current.picture = Some(Picture {
        profile: 2,
        icc: Icc::parse(&profile_bytes()),
        x11_system: true,
        ..Default::default()
    });
    b.current.transform = 1;
    b.current.x = x;
    layout
}

#[test]
fn shared_display_profiles_are_not_applied_or_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("display-profiles.json");
    let layout = workstation();
    Library::read(&path)
        .unwrap()
        .edit(&path, Edit::Save, "Desk", &layout)
        .unwrap();
    let saved = Library::read(&path).unwrap();
    let before = fs::read(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(saved.unchanged(&path), Err(INVALID));
    assert_eq!(
        saved.edit(&path, Edit::Delete(0), "", &layout),
        Err(INVALID)
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&path, dir.path().join("second")).unwrap();
    assert_eq!(Library::read(&path), Err(INVALID));
    assert_eq!(
        saved.edit(&path, Edit::Delete(0), "", &layout),
        Err(INVALID)
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn named_setup_round_trips_exact_modes_vrr_color_and_icc_without_live_handles() {
    let wanted = gaming();
    let setup = Setup::capture(&wanted).unwrap();
    let bytes = serde_json::to_string(&setup).unwrap();
    for forbidden in [
        "serial",
        "preferred",
        "modes",
        "picture_caps",
        "path",
        "/home/",
        "\"id\"",
    ] {
        assert!(!bytes.contains(forbidden), "{forbidden}");
    }
    let req = Request::Preview(42, Trial::Saved(setup.clone()));
    let req: Request = serde_json::from_slice(&serde_json::to_vec(&req).unwrap()).unwrap();
    let Request::Preview(42, Trial::Saved(roundtrip)) = req else {
        panic!()
    };
    assert_eq!(setup, roundtrip);
    let mut old = workstation();
    let choices = roundtrip.resolve(&old).unwrap();
    assert_eq!(choices, wanted.choices());
    assert_eq!(
        choices[1].picture.unwrap().icc.unwrap().label(),
        "Studio Display RGB Calibrated 01"
    );
    let trial = confirmation(&old, &choices, Ok(Commit::Confirmed(wanted.clone())))
        .unwrap()
        .unwrap();
    assert!(roundtrip.matches(&trial));
    assert_eq!(
        trial.rollback(Scope::Login, &old, &trial),
        Some(old.choices())
    );
    // A new login or unplug/replug changes transient ids and enumeration.
    old.outputs.swap(0, 1);
    old.serial = 71;
    old.outputs[0].id = 55;
    old.outputs[1].id = 64;
    let mut ordered = wanted.choices();
    ordered.reverse();
    assert_eq!(roundtrip.resolve(&old).unwrap(), ordered);
}

#[test]
fn a_different_display_set_or_unavailable_mode_cannot_partially_apply() {
    let saved = Setup::capture(&gaming()).unwrap();
    let layout = workstation();
    assert_eq!(saved.resolve(&sample(1)), Err(DISPLAY_SET));
    assert_eq!(saved.resolve(&sample(3)), Err(DISPLAY_SET));
    let mut other = layout.clone();
    other.outputs[1].name = "HDMI-A-1".into();
    assert_eq!(saved.resolve(&other), Err(DISPLAY_SET));
    other = layout.clone();
    other.outputs[1].make = "New make".into();
    assert_eq!(saved.resolve(&other), Err(DISPLAY_SET));
    other = layout.clone();
    other.outputs[1].model = "New model".into();
    assert_eq!(saved.resolve(&other), Err(DISPLAY_SET));
    other = layout.clone();
    other.outputs[1].name = other.outputs[0].name.clone();
    assert_eq!(saved.resolve(&other), Err(IDENTIFY));
    assert_eq!(Setup::capture(&other), Err(IDENTIFY));
    other = layout.clone();
    other.outputs[0].modes[3].mhz = 239_999;
    assert!(saved.resolve(&other).is_err());
    other = layout.clone();
    other.outputs[1].mirrored = true;
    assert!(saved.resolve(&other).is_err());
    // Refuse a clean destination if an overlap or gap prevents rollback.
    for x in [1850, 2100] {
        other = layout.clone();
        other.outputs[1].current.x = x;
        assert!(saved.resolve(&other).is_err());
    }
    other = layout.clone();
    other.outputs[0].sync_support = SyncSupport::RequiresModeset;
    assert!(saved.resolve(&other).is_err());
    for (i, missing) in [(0, HDR), (1, ICC), (0, BRIGHTNESS)] {
        other = layout.clone();
        other.outputs[i].picture_caps &= !missing;
        assert_eq!(saved.resolve(&other), Err(CAPABILITY));
    }
    other = layout.clone();
    other.outputs[0].current.picture = None;
    assert!(saved.resolve(&other).is_err());
    let mut broken = saved.clone();
    broken.0[1].active.as_mut().unwrap().x = 1;
    assert!(broken.resolve(&layout).is_err());
    let mut global = saved.clone();
    global.0[1]
        .active
        .as_mut()
        .unwrap()
        .picture
        .as_mut()
        .unwrap()
        .x11_system = false;
    assert!(global.resolve(&layout).is_err());
    assert_eq!(layout, workstation());
}

#[test]
fn a_disabled_head_carries_no_fallback_mode_and_must_return_exactly() {
    let mut both = workstation();
    both.outputs[1].current.sync = Some(AdaptiveSync::Automatic);
    let dual = Setup::capture(&both).unwrap();
    let mut off = both.clone();
    off.serial += 1;
    off.outputs[1].current.on = false;
    off.outputs[1].current.sync = None;
    off.outputs[1].sync_support = SyncSupport::Unknown;
    off.outputs[1].current.mode = Mode::default();
    let single = Setup::capture(&off).unwrap();
    assert!(single.0[1].active.is_none());
    let turn_off = single.resolve(&both).unwrap();
    assert!(!turn_off[1].on);
    assert!(single.matches(&off));
    let turn_on = dual.resolve(&off).unwrap();
    assert!(turn_on[1].on);
    assert_eq!(turn_on[1].sync, None);
    assert_eq!(turn_on[1].mode, both.outputs[1].current.mode);
    assert!(dual.matches(&both));
    let mut changed = both.clone();
    changed.outputs[1].current.sync = Some(AdaptiveSync::On);
    assert!(changed.matches(&turn_on));
    assert!(!dual.matches(&changed));
    off.outputs[1].current.picture.as_mut().unwrap().brightness = 69;
    assert_eq!(dual.resolve(&off), Err(ENABLE_FIRST));
}

#[test]
fn names_follow_unicode_and_changes_are_private_atomic_and_explicit() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("display-profiles.json");
    let empty = Library::read(&path).unwrap();
    assert!(!path.exists());
    let original = workstation();
    let next = gaming();
    for text in [
        " ",
        "\t",
        "A\nB",
        "a\0b",
        "abc\u{202e}",
        "\u{2067}",
        "\u{200b}",
        "\u{200d}",
        "\u{0301}",
        "\u{feff}",
        &"X".repeat(49),
    ] {
        assert_eq!(
            empty.edit(&path, Edit::Save, text, &original),
            Err(NAME),
            "{text:?}"
        );
        assert!(!path.exists());
    }
    assert_eq!(
        empty
            .edit(&path, Edit::Save, "  Día  ", &original)
            .unwrap()
            .as_deref(),
        Some("Día")
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(empty.edit(&path, Edit::Save, "Stale", &next), Err(CHANGED));
    let one = Library::read(&path).unwrap();
    let data = fs::read(&path).unwrap();
    assert_eq!(
        one.edit(&path, Edit::Save, "DI\u{301}A", &next),
        Err(DUPLICATE)
    );
    assert_eq!(
        one.edit(&path, Edit::Rename(4), "Test", &next),
        Err(CHANGED)
    );
    assert_eq!(one.edit(&path, Edit::Delete(14), "", &next), Err(CHANGED));
    assert_eq!(fs::read(&path).unwrap(), data);
    let save = "M".repeat(48);
    one.edit(&path, Edit::Save, &save, &next).unwrap();
    let two = Library::read(&path).unwrap();
    assert_eq!(
        two.edit(&path, Edit::Rename(0), &save, &next),
        Err(DUPLICATE)
    );
    two.edit(&path, Edit::Rename(1), "Movie Night", &original)
        .unwrap();
    let named = Library::read(&path).unwrap();
    assert_eq!(named.profiles[1].name, "Movie Night");
    assert!(named.profiles[1].setup.matches(&next));
    named.edit(&path, Edit::Replace(1), "", &original).unwrap();
    let replaced = Library::read(&path).unwrap();
    assert_eq!(replaced.profiles[1].name, "Movie Night");
    assert!(replaced.profiles[1].setup.matches(&original));
    assert_eq!(
        replaced
            .edit(&path, Edit::Delete(1), "", &original)
            .unwrap()
            .as_deref(),
        Some("Día")
    );
    assert_eq!(Library::read(&path).unwrap(), one);
    one.edit(&path, Edit::Delete(0), "", &original).unwrap();
    assert_eq!(Library::read(&path).unwrap(), empty);
}

#[test]
fn a_full_library_can_still_be_renamed_updated_and_trimmed() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("saved.json");
    let current = workstation();
    let setup = Setup::capture(&current).unwrap();
    let mut library = Library {
        version: 1,
        profiles: (0..MAX_PROFILES)
            .map(|i| Profile {
                name: format!("Studio {i}"),
                setup: setup.clone(),
            })
            .collect(),
    };
    config::write(&path, &library).unwrap();
    assert_eq!(
        library.edit(&path, Edit::Save, "Video", &current),
        Err(FULL)
    );
    for action in [
        Edit::Rename(0),
        Edit::Replace(0),
        Edit::Delete(1),
        Edit::Save,
    ] {
        let name = if matches!(action, Edit::Rename(_)) {
            "Evening"
        } else {
            "Video"
        };
        library.edit(&path, action, name, &gaming()).unwrap();
        library = Library::read(&path).unwrap();
    }
    assert_eq!(library.profiles.len(), MAX_PROFILES);
    assert_eq!(library.profiles[0].name, "Evening");
    assert_eq!(library.profiles.last().unwrap().name, "Video");
    assert!(library.profiles[0].setup.matches(&gaming()));

    let mut mixed = gaming();
    mixed.outputs[1]
        .current
        .picture
        .as_mut()
        .unwrap()
        .x11_system = false;
    assert!(Setup::capture(&mixed).is_err());
    assert!(Setup::capture(&sample(MAX_OUTPUTS as u64 + 1)).is_err());
}

#[test]
fn invalid_profiles_are_never_replaced_or_sent_to_a_monitor() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("profiles.json");
    let layout = gaming();
    let empty = Library::read(&path).unwrap();
    let setup = Setup::capture(&layout).unwrap();
    let profile = Profile {
        name: "Gaming".into(),
        setup: setup.clone(),
    };
    let valid = Library {
        version: 1,
        profiles: vec![profile.clone()],
    };
    let mut corrupted = setup.clone();
    corrupted.0[1]
        .active
        .as_mut()
        .unwrap()
        .picture
        .as_mut()
        .unwrap()
        .icc
        .as_mut()
        .unwrap()
        .matrix[0][0] = i32::MAX;
    assert!(corrupted.resolve(&layout).is_err());
    let mut oversized = valid.clone();
    oversized.profiles.resize(MAX_PROFILES + 1, profile);
    let mut missing = serde_json::to_value(&valid).unwrap();
    missing["profiles"][0]["setup"][0]
        .as_object_mut()
        .unwrap()
        .remove("active");
    let mut overlap = valid.clone();
    overlap.profiles[0].setup.0[1].active.as_mut().unwrap().x = 0;
    let mut blank = valid.clone();
    for screen in &mut blank.profiles[0].setup.0 {
        screen.active = None;
    }
    for invalid in [
        vec![0u8; MAX_BYTES as usize + 1],
        br#"{"version":2,"profiles":[]}"#.to_vec(),
        br#"{"version":1,"profiles":[],"later":true}"#.to_vec(),
        b"{".to_vec(),
        serde_json::to_vec(&missing).unwrap(),
        serde_json::to_vec(&blank).unwrap(),
        serde_json::to_vec(&overlap).unwrap(),
        serde_json::to_vec(&oversized).unwrap(),
        serde_json::to_vec(&Library {
            version: 1,
            profiles: vec![Profile {
                name: "Bad".into(),
                setup: corrupted,
            }],
        })
        .unwrap(),
    ] {
        fs::write(&path, &invalid).unwrap();
        assert_eq!(Library::read(&path), Err(INVALID));
        assert_eq!(empty.edit(&path, Edit::Save, "New", &layout), Err(INVALID));
        assert_eq!(fs::read(&path).unwrap(), invalid);
    }
    let other = tmp.path().join("target.json");
    config::write(&other, &valid).unwrap();
    let link = tmp.path().join("alias.json");
    symlink(&other, &link).unwrap();
    assert_eq!(Library::read(&link), Err(INVALID));
    assert_eq!(
        valid.edit(&link, Edit::Delete(0), "", &layout),
        Err(INVALID)
    );
    assert!(link.is_symlink());
    assert_eq!(Library::read(&other).unwrap(), valid);
    let blocker = other.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::write(&blocker, "do not replace").unwrap();
    assert_eq!(
        valid.edit(&other, Edit::Delete(0), "", &layout),
        Err(FAILED)
    );
    assert_eq!(Library::read(&other).unwrap(), valid);
    assert_eq!(fs::read_to_string(blocker).unwrap(), "do not replace");
}
