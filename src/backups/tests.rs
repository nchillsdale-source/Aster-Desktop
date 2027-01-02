//! Every test operates on a temporary profile. A "private" field below is a
//! sentinel for data that must never appear in portable files or journals.
mod desktop;

use super::*;
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::Path,
};

fn write(root: &Path, name: &str, value: Value) {
    fs::write(
        root.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
}
fn read(root: &Path, name: &str) -> Value {
    files::preferences(root, name).unwrap()
}

fn compare(root: &Path, next: &Snapshot, group: Group) -> Result<Vec<String>> {
    let current = recovery::collect(root, &[group])?;
    Ok(super::compare(&current, next, group))
}

#[test]
fn local_snapshots_follow_the_running_profiles_write_access_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("taskbar.json");
    assert_eq!(read(root, "taskbar"), json!({}));
    write(root, "taskbar", json!({"dock":true}));
    for mode in [0o620, 0o602] {
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        assert!(files::preferences(root, "taskbar").is_err());
        assert!(recovery::collect(root, &GROUPS).is_err());
    }
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(read(root, "taskbar"), json!({"dock":true}));
    let snapshot = recovery::collect(root, &GROUPS).unwrap();
    let exported = dir.path().join("portable.json");
    fs::write(&exported, serde_json::to_vec(&snapshot).unwrap()).unwrap();
    fs::set_permissions(&exported, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(files::import(&exported).unwrap(), snapshot);
    fs::write(file, br#"{"dock":true,"dock":false}"#).unwrap();
    assert!(files::preferences(root, "taskbar").is_err());
}

#[test]
fn exported_projection_excludes_data_and_roundtrips_selected_groups() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("source");
    fs::create_dir(&profile).unwrap();
    write(
        &profile,
        "taskbar",
        json!({"dock":true,"bar_style":{"align":"center","private":"private"}}),
    );
    write(
        &profile,
        "launcher",
        json!({"compact":true,"accent":"mint","favorites":["private"],"pins":["private"]}),
    );
    write(
        &profile,
        "terminal-appearance",
        json!({"font_family":"private","font_size":19,"opacity":65,"command":"private"}),
    );
    write(
        &profile,
        "wallpaper",
        json!({"source":"imported","imported":"private","playback":{"fit":"contain","fps":60,"custom":"private"}}),
    );
    write(
        &profile,
        "assistant-window",
        json!({"position":[22,33],"snapped":"Right","private":"private"}),
    );
    for name in [
        "desktop",
        "agent-history",
        "workspaces",
        "calendar",
        "tray",
        "templates",
        "lumen-folder-views",
        "assistant-model",
    ] {
        write(&profile, name, json!({"data":"private"}));
    }
    let source = recovery::collect(&profile, &GROUPS).unwrap();
    let file = dir.path().join("backup.json");
    files::export(&profile, &file, &source).unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let bytes = fs::read_to_string(&file).unwrap();
    assert!(!bytes.contains("private"));
    assert!(!bytes.contains("imported"));
    assert!(!bytes.contains("agent-history"));
    let restored = files::import(&file).unwrap();
    assert_eq!(source, restored);
    assert_eq!(restored.groups(), GROUPS);
    assert!(restored.exported_at > 0);
    assert!(files::export(&profile, &file, &source).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), bytes);
    assert!(files::export(&profile, &profile.join("launcher.json"), &source).is_err());
    assert!(files::export(&profile, &dir.path().join("wrong.desktop"), &source).is_err());

    let destination = dir.path().join("target");
    fs::create_dir(&destination).unwrap();
    write(
        &destination,
        "launcher",
        json!({"grid":true,"pins":["private"],"shortcuts":[{"app":"private"}]}),
    );
    write(
        &destination,
        "terminal-appearance",
        json!({"font_family":"private","font_size":12}),
    );
    write(
        &destination,
        "wallpaper",
        json!({"source":"imported","imported":"private","playback":{"fps":12,"local":true}}),
    );
    let selected = restored
        .selected(&[Group::Menu, Group::Terminal, Group::Wallpaper])
        .unwrap();
    Plan::queue(&destination, selected).unwrap();
    // Changing a portable file after review cannot change the pending values.
    fs::write(&file, "{}").unwrap();
    assert_eq!(read(&destination, "launcher")["grid"], true);
    assert!(!fs::read_to_string(destination.join("restore-plan.json"))
        .unwrap()
        .contains("private"));
    // A user edit between scheduling and restart must be in the undo point.
    write(
        &destination,
        "terminal-appearance",
        json!({"font_family":"private","font_size":14}),
    );
    recovery::start(&destination).unwrap();
    let menu = read(&destination, "launcher");
    assert_eq!(
        menu,
        json!({"compact":true,"accent":"mint","pins":["private"],"shortcuts":[{"app":"private"}]})
    );
    assert_eq!(
        read(&destination, "terminal-appearance"),
        json!({"font_family":"private","font_size":19,"opacity":65})
    );
    assert_eq!(
        read(&destination, "wallpaper"),
        json!({"source":"imported","imported":"private","playback":{"fit":"contain","fps":60,"local":true}})
    );
    assert!(!destination.join("taskbar.json").exists());
    let undo = Plan::load(&destination).unwrap().undo.unwrap();
    assert_eq!(undo.settings["terminal-appearance"]["font_size"], 14);
    assert!(!fs::read_to_string(destination.join("restore-plan.json"))
        .unwrap()
        .contains("private"));
    assert!(recovery::start(&destination).unwrap().is_none());
    Plan::queue(&destination, undo).unwrap();
    recovery::start(&destination).unwrap();
    assert_eq!(
        read(&destination, "terminal-appearance"),
        json!({"font_family":"private","font_size":14})
    );
    assert_eq!(
        read(&destination, "launcher"),
        json!({"grid":true,"pins":["private"],"shortcuts":[{"app":"private"}]})
    );
}

#[test]
fn export_resolves_folder_aliases_without_replacing_links_or_entering_the_profile() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let profile = root.join("settings");
    let out = root.join("external");
    let alias = root.join("alias");
    fs::create_dir(&profile).unwrap();
    fs::create_dir(&out).unwrap();
    symlink(&out, &alias).unwrap();
    let snapshot = recovery::collect(&profile, &[Group::Menu]).unwrap();
    files::export(&profile, &alias.join("saved.json"), &snapshot).unwrap();
    assert_eq!(files::import(&out.join("saved.json")).unwrap(), snapshot);
    symlink(profile.join("workspaces.json"), out.join("alias.json")).unwrap();
    assert!(files::export(&profile, &alias.join("alias.json"), &snapshot).is_err());
    assert!(out.join("alias.json").is_symlink());
    assert!(files::export(&profile, &alias.join("folder.json/"), &snapshot).is_err());
    fs::remove_file(&alias).unwrap();
    symlink(&profile, &alias).unwrap();
    assert!(files::export(&profile, &alias.join("workspaces.json"), &snapshot).is_err());
    assert_eq!(fs::read_dir(&profile).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 2);
}

#[test]
fn restoring_absent_styles_returns_the_dock_to_its_own_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let defaults = recovery::collect(root, &[Group::Taskbar]).unwrap();
    let customized = json!({
        "dock": true,
        "dock_style": {"align": "right", "size": 38},
        "bar_style": {"labels": false, "private": "untouched"}
    });
    write(root, "taskbar", customized.clone());
    Plan::queue(root, defaults).unwrap();
    recovery::start(root).unwrap();
    // Preserve extension keys without leaving empty style objects behind.
    assert_eq!(
        read(root, "taskbar"),
        json!({"bar_style":{"private":"untouched"}})
    );
    Plan::queue(root, Plan::load(root).unwrap().undo.unwrap()).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(read(root, "taskbar"), customized);
}

#[test]
fn portable_panel_appearance_and_tray_settings_upgrade_complete_v1_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "taskbar",
        json!({
            "bar_style": {"font_family":"private","font_size":18,"font_weight":"bold","height":82,"hide_animation":"instant"},
            "dock_style": {"font_size":12,"height":45,"font_weight":"regular","hide_animation":"slide_fade","wave":true,"wave_size":190},
            "status":false,"system":true,"tray_settings":false,"session":false,"indicators":false
        }),
    );
    let current = recovery::collect(root, &[Group::Taskbar]).unwrap();
    assert!(!serde_json::to_string(&current).unwrap().contains("private"));
    let fields = &current.settings["taskbar"];
    assert_eq!(fields["dock_style.height"], 45);
    assert_eq!(fields["bar_style.font_size"], 18);
    assert_eq!(fields["bar_style.font_weight"], "bold");
    assert_eq!(fields["system"], true);
    assert_eq!(fields["status"], false);
    assert_eq!(fields["bar_style.hide_animation"], "instant");
    assert_eq!(fields["dock_style.hide_animation"], "slide_fade");
    assert_eq!(fields["dock_style.wave"], true);
    assert_eq!(fields["dock_style.wave_size"], 190);
    let mut legacy = serde_json::to_value(&current).unwrap();
    // Previous exports lack all four effects. A partial set is invalid.
    for key in [
        "bar_style.hide_animation",
        "dock_style.hide_animation",
        "dock_style.wave",
        "dock_style.wave_size",
    ] {
        legacy["settings"]["taskbar"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        let upgraded = serde_json::from_value::<Snapshot>(legacy.clone()).unwrap();
        assert_eq!(upgraded.validate().is_ok(), key == "dock_style.wave_size");
    }
    for key in [
        "bar_style.height",
        "bar_style.font_size",
        "bar_style.font_weight",
        "dock_style.height",
        "dock_style.font_size",
        "dock_style.font_weight",
        "system",
        "tray_settings",
        "session",
        "indicators",
    ] {
        legacy["settings"]["taskbar"]
            .as_object_mut()
            .unwrap()
            .remove(key);
    }
    let upgraded = serde_json::from_value::<Snapshot>(legacy.clone()).unwrap();
    upgraded.validate().unwrap();
    assert!(upgraded.settings["taskbar"]["system"].is_null());
    legacy["settings"]["taskbar"]["session"] = json!(true);
    assert!(serde_json::from_value::<Snapshot>(legacy)
        .unwrap()
        .validate()
        .is_err());
    Plan::queue(root, upgraded).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(
        read(root, "taskbar"),
        json!({"status":false,"bar_style":{"font_family":"private"}})
    );
    Plan::queue(root, Plan::load(root).unwrap().undo.unwrap()).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(
        recovery::collect(root, &[Group::Taskbar]).unwrap().settings,
        current.settings
    );
}

#[test]
fn start_views_upgrade_complete_v1_menus_without_exporting_apps() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "launcher",
        json!({
            "group_by": "category", "open_favorites": false,
            "pins":["private"], "favorites":["private"]
        }),
    );
    let current = recovery::collect(root, &[Group::Menu]).unwrap();
    assert_eq!(current.settings["launcher"]["group_by"], "category");
    assert!(!serde_json::to_string(&current).unwrap().contains("private"));
    let mut legacy = serde_json::to_value(&current).unwrap();
    legacy["settings"]["launcher"]
        .as_object_mut()
        .unwrap()
        .remove("group_by");
    let upgraded = serde_json::from_value::<Snapshot>(legacy.clone()).unwrap();
    upgraded.validate().unwrap();
    assert!(upgraded.settings["launcher"]["group_by"].is_null());
    Plan::queue(root, upgraded).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(
        read(root, "launcher"),
        json!({
            "open_favorites": false, "pins":["private"], "favorites":["private"]
        })
    );
    Plan::queue(root, Plan::load(root).unwrap().undo.unwrap()).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(
        recovery::collect(root, &[Group::Menu]).unwrap().settings,
        current.settings
    );
    legacy["settings"]["launcher"]["group_by"] = json!("private");
    assert!(serde_json::from_value::<Snapshot>(legacy.clone())
        .unwrap()
        .validate()
        .is_err());
    let fields = legacy["settings"]["launcher"].as_object_mut().unwrap();
    fields.remove("group_by");
    fields.remove("grid");
    assert!(serde_json::from_value::<Snapshot>(legacy)
        .unwrap()
        .validate()
        .is_err());
}

#[test]
fn unknown_incomplete_malformed_or_executable_values_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = recovery::collect(dir.path(), &GROUPS).unwrap();
    let raw = serde_json::to_value(&snapshot).unwrap();
    let file = dir.path().join("sample.json");
    for (section, property, invalid) in [
        ("taskbar", "bar_style.gap", json!(31)),
        ("taskbar", "bar_style.hide_animation", json!("unknown")),
        ("taskbar", "dock_style.hide_animation", json!(0)),
        ("taskbar", "dock_style.wave", json!(1)),
        ("taskbar", "dock_style.wave_size", json!(139)),
        ("taskbar", "dock_style.wave_size", json!(221)),
        ("taskbar", "bar_style.height", json!(39)),
        ("taskbar", "dock_style.font_weight", json!("heavy")),
        ("taskbar", "dock_style.font_size", json!(23)),
        ("taskbar", "dock_style.font_family", json!("private")),
        ("taskbar", "indicators", json!(1)),
        ("taskbar", "top", json!(1)),
        ("terminal", "height", json!(19)),
        ("terminal", "width", json!(-20)),
        ("terminal-appearance", "font_family", json!("private")),
        ("launcher", "accent", json!("private")),
        ("launcher", "command", json!("private")),
        ("wallpaper", "playback.fps", json!(80)),
        ("settings-window", "position", json!([4, -1])),
        ("settings-window", "position", json!([1, 2, 3])),
        ("settings-window", "position", json!("private")),
        ("settings-window", "snapped", json!("/private")),
    ] {
        let mut value = raw.clone();
        value["settings"][section][property] = invalid;
        fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(files::import(&file).is_err(), "{section} {property}");
    }
    for (pointer, name) in [("/settings", "terminal"), ("/settings/launcher", "grid")] {
        let mut incomplete = raw.clone();
        incomplete
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(name);
        fs::write(&file, serde_json::to_vec(&incomplete).unwrap()).unwrap();
        assert!(files::import(&file).is_err());
    }
    let mut extra = raw.clone();
    extra["settings"]["../../private"] = json!({});
    assert!(serde_json::from_value::<Snapshot>(extra)
        .unwrap()
        .validate()
        .is_err());
    let mut wrong = raw.clone();
    wrong["version"] = json!(99);
    assert!(serde_json::from_value::<Snapshot>(wrong)
        .unwrap()
        .validate()
        .is_err());
    let mut extra = raw.clone();
    extra["token"] = json!("private");
    assert!(serde_json::from_value::<Snapshot>(extra).is_err());
    assert!(snapshot.selected(&[]).is_err());
    let duplicate = serde_json::to_string(&raw).unwrap().replacen(
        "\"version\":1",
        "\"version\":2,\"version\":1",
        1,
    );
    fs::write(&file, duplicate).unwrap();
    assert!(files::import(&file).is_err());
    fs::write(&file, vec![b' '; 65537]).unwrap();
    assert!(files::import(&file).is_err());
    fs::write(&file, "[]").unwrap();
    assert!(files::import(&file).is_err());
    let link = dir.path().join("alias.json");
    symlink(&file, &link).unwrap();
    assert!(files::import(&link).is_err());
    assert!(files::import(dir.path()).is_err());
}

#[test]
fn cancellation_and_preflight_leave_live_files_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let snapshot = recovery::collect(root, &[Group::Taskbar, Group::Menu]).unwrap();
    write(root, "taskbar", json!({"dock":true}));
    Plan::queue(root, snapshot.clone()).unwrap();
    assert!(Plan::queue(root, snapshot.clone()).is_err());
    Plan::cancel(root).unwrap();
    assert!(recovery::start(root).unwrap().is_none());
    Plan::queue(root, snapshot).unwrap();
    for invalid in [
        "{",
        "[]",
        r#"{"grid":false,"grid":true}"#,
        r#"{"grid":"private"}"#,
    ] {
        fs::write(root.join("launcher.json"), invalid).unwrap();
        assert!(recovery::start(root).is_err());
        assert_eq!(read(root, "taskbar")["dock"], true);
        assert_eq!(
            fs::read_to_string(root.join("launcher.json")).unwrap(),
            invalid
        );
    }
    fs::remove_file(root.join("launcher.json")).unwrap();
    symlink(root.join("taskbar.json"), root.join("launcher.json")).unwrap();
    assert!(recovery::start(root).is_err());
    assert_eq!(read(root, "taskbar")["dock"], true);
    assert!(Plan::load(root).unwrap().recovery.is_none());
}

#[test]
fn failed_second_write_reverts_the_first_and_preserves_previous_undo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let snapshot = recovery::collect(root, &[Group::Taskbar, Group::Menu]).unwrap();
    write(root, "taskbar", json!({"dock":true}));
    write(root, "launcher", json!({"grid":true}));
    let original = recovery::collect(root, &[Group::Taskbar, Group::Menu]).unwrap();
    Plan::queue(root, snapshot.clone()).unwrap();
    recovery::start(root).unwrap();
    let old_undo = Plan::load(root).unwrap().undo;
    // Prevent atomic creation for the second document only. This is
    // deterministic even when a test runs with elevated privileges.
    Plan::queue(root, original).unwrap();
    let collision = root.join(format!("launcher.json.{}.tmp", std::process::id()));
    fs::write(&collision, "unrelated").unwrap();
    assert!(recovery::start(root).is_err());
    assert_eq!(fs::read_to_string(collision).unwrap(), "unrelated");
    assert_eq!(read(root, "taskbar"), json!({}));
    assert_eq!(read(root, "launcher"), json!({}));
    let plan = Plan::load(root).unwrap();
    assert!(plan.pending.is_none() && plan.recovery.is_none());
    assert_eq!(plan.undo, old_undo);
}

#[test]
fn interrupted_partial_transaction_recovers_before_next_ui_load() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let groups = [Group::Taskbar, Group::Menu];
    let pending = recovery::collect(root, &groups).unwrap();
    write(root, "taskbar", json!({"dock":true}));
    write(root, "launcher", json!({"grid":true,"pins":["private"]}));
    let recovery = recovery::collect(root, &groups).unwrap();
    let plan = Plan {
        pending: Some(pending),
        recovery: Some(recovery),
        undo: None,
        ..Plan::default()
    };
    files::replace(root, "restore-plan.json", &plan).unwrap();
    // Simulate a crash after the first document reached disk.
    write(root, "taskbar", json!({}));
    assert!(Plan::cancel(root).is_err());
    assert!(recovery::start(root)
        .unwrap()
        .unwrap()
        .contains("recovered"));
    assert_eq!(read(root, "taskbar"), json!({"dock":true}));
    assert_eq!(
        read(root, "launcher"),
        json!({"grid":true,"pins":["private"]})
    );
    assert!(recovery::start(root).unwrap().is_none());
}

#[test]
fn interrupted_restore_preserves_a_later_change_in_the_same_document() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let groups = [Group::Menu];
    write(root, "launcher", json!({"grid":true,"accent":"sky"}));
    let pending = recovery::collect(root, &groups).unwrap();
    write(root, "launcher", json!({"grid":false,"accent":"mint"}));
    let recovery = recovery::collect(root, &groups).unwrap();
    files::replace(
        root,
        "restore-plan.json",
        &Plan {
            pending: Some(pending),
            recovery: Some(recovery),
            undo: None,
            ..Plan::default()
        },
    )
    .unwrap();
    write(
        root,
        "launcher",
        json!({"grid":true,"accent":"lilac","pins":["private"]}),
    );
    recovery::start(root).unwrap();
    assert_eq!(
        read(root, "launcher"),
        json!({"grid":false,"accent":"lilac","pins":["private"]})
    );
    assert!(recovery::start(root).unwrap().is_none());
}

#[test]
fn review_compares_only_transferable_values_and_keeps_groups_independent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "launcher",
        json!({"accent":"mint", "pins":["private"]}),
    );
    write(root, "terminal", json!({"opacity": 77, "width": 90}));
    let source = recovery::collect(root, &GROUPS).unwrap();
    write(
        root,
        "launcher",
        json!({"accent":"sky","compact":true,"pins":["private-2"]}),
    );
    let lines = compare(root, &source, Group::Menu).unwrap();
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().any(|v| v.contains("sky → mint")));
    assert!(lines.iter().any(|v| v.contains("On → Default")));
    assert!(lines
        .iter()
        .all(|v| !v.contains("private") && !v.contains("pins")));
    write(root, "terminal", json!({"width": 900}));
    assert!(compare(root, &source, Group::Terminal).is_err());
    assert!(compare(root, &source, Group::Windows).unwrap().is_empty());
}

#[test]
fn reading_and_language_preferences_are_separate_and_strictly_typed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "accessibility",
        json!({"size":"larger","reduce_motion":true,"contrast":true,"private":"private"}),
    );
    write(
        root,
        "language",
        json!({"language":"spanish","week":"monday","date":"day_first"}),
    );
    write(root, "idle", json!(0));
    let all = recovery::collect(root, &GROUPS).unwrap();
    let data = serde_json::to_string(&all).unwrap();
    assert!(!data.contains("private") && !data.contains("idle"));
    // Old backups can continue to omit both groups completely.
    let legacy = all.selected(&[Group::Wallpaper, Group::Taskbar]).unwrap();
    assert!(!legacy.settings.contains_key("language"));
    assert!(!legacy.settings.contains_key("accessibility"));
    let mut reading = all.selected(&[Group::Accessibility]).unwrap();
    assert_eq!(reading.settings.len(), 1);
    assert_eq!(reading.settings["accessibility"]["size"], "larger");
    reading
        .settings
        .get_mut("accessibility")
        .unwrap()
        .insert("size".into(), json!("500px"));
    assert!(reading.validate().is_err());
    let mut dates = all.selected(&[Group::Language]).unwrap();
    assert_eq!(dates.settings["language"]["week"], "monday");
    dates
        .settings
        .get_mut("language")
        .unwrap()
        .insert("language".into(), json!("missing"));
    assert!(dates.validate().is_err());
}

#[test]
fn desktop_effects_are_optional_bounded_and_in_their_own_group() {
    let profile = tempfile::tempdir().unwrap();
    let value = crate::effects::Effects::default();
    let mut json = serde_json::to_value(value).unwrap();
    json["extra"] = json!("excluded");
    fs::write(
        profile.path().join("desktop-effects.json"),
        json.to_string(),
    )
    .unwrap();
    let all = recovery::collect(profile.path(), &GROUPS).unwrap();
    assert!(!all
        .selected(&[Group::Windows])
        .unwrap()
        .settings
        .contains_key("desktop-effects"));
    let mut effects = all.selected(&[Group::Effects]).unwrap();
    assert_eq!(
        serde_json::to_value(&effects.settings["desktop-effects"]).unwrap(),
        serde_json::to_value(value).unwrap()
    );
    effects
        .settings
        .get_mut("desktop-effects")
        .unwrap()
        .insert("opacity".into(), json!(0));
    assert!(effects.validate().is_err());
}

#[test]
fn file_view_profiles_require_all_five_views_and_nothing_private() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut profiles = vec![json!({"size":1,"spacing":"normal"}); 5];
    profiles[4] = json!({"size":3,"spacing":"roomy"});
    let value = json!({"mode":"gallery","profiles":profiles,"folder":"private"});
    write(source.path(), "lumen-views", value);
    write(source.path(), "welcome", json!(true));
    let snapshot = recovery::collect(source.path(), &[Group::Lumen]).unwrap();
    snapshot.validate().unwrap();
    assert!(!serde_json::to_string(&snapshot)
        .unwrap()
        .contains("private"));
    assert_eq!(snapshot.settings.len(), 1);
    let changes = compare(target.path(), &snapshot, Group::Lumen).unwrap();
    assert_eq!(changes.len(), 6);
    assert!(changes
        .iter()
        .any(|s| s.contains("gallery · size, spacing    Default → 4/4, roomy")));
    assert!(compare(source.path(), &snapshot, Group::Lumen)
        .unwrap()
        .is_empty());

    for invalid in [
        json!({"size":1,"spacing":"normal","path":"private"}),
        json!({"size":4,"spacing":"normal"}),
        json!({"size":1,"spacing":"enormous"}),
        json!({"size":1}),
        json!(null),
    ] {
        let mut bad = snapshot.clone();
        bad.settings
            .get_mut("lumen-views")
            .unwrap()
            .get_mut("profiles")
            .unwrap()[1] = invalid;
        assert!(bad.validate().is_err());
    }
    for (name, value) in [("mode", json!("private")), ("profiles", json!([]))] {
        let mut bad = snapshot.clone();
        bad.settings
            .get_mut("lumen-views")
            .unwrap()
            .insert(name.into(), value);
        assert!(bad.validate().is_err());
    }
}

#[test]
fn mouse_backup_contains_only_the_six_portable_controls() {
    let profile = tempfile::tempdir().unwrap();
    fs::write(
        profile.path().join("mouse.json"),
        json!({"speed":-75,"acceleration":false,"smoothing":45,"swap_buttons":true,
            "natural_scroll":true,"scroll_speed":175,"device":"private"})
        .to_string(),
    )
    .unwrap();
    fs::write(
        profile.path().join("window-positions.json"),
        json!([{"app":"private-window"}]).to_string(),
    )
    .unwrap();
    let all = recovery::collect(profile.path(), &GROUPS).unwrap();
    let mut mouse = all.selected(&[Group::Mouse]).unwrap();
    mouse.validate().unwrap();
    assert_eq!(mouse.settings.len(), 1);
    assert_eq!(mouse.settings["mouse"].len(), 6);
    assert_eq!(mouse.settings["mouse"]["speed"], -75);
    assert_eq!(mouse.settings["mouse"]["swap_buttons"], true);
    assert!(!mouse.settings["mouse"].contains_key("device"));
    assert!(!all.settings.contains_key("window-positions"));
    mouse
        .settings
        .get_mut("mouse")
        .unwrap()
        .insert("scroll_speed".into(), json!(0));
    assert!(mouse.validate().is_err());
}

#[test]
fn lock_screen_exports_only_the_layout_preference() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    write(
        source.path(),
        "lock-screen",
        json!({"show_layout":false,"picture":"private","fingerprint":"private"}),
    );
    fs::write(
        source.path().join("lock-screen.png"),
        b"private still image",
    )
    .unwrap();
    fs::write(target.path().join("lock-screen.png"), b"target still image").unwrap();
    let snapshot = recovery::collect(source.path(), &[Group::LockScreen]).unwrap();
    snapshot.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&snapshot.settings["lock-screen"]).unwrap(),
        json!({"show_layout":false})
    );
    Plan::queue(target.path(), snapshot.clone()).unwrap();
    recovery::start(target.path()).unwrap();
    assert_eq!(read(target.path(), "lock-screen")["show_layout"], false);
    assert_eq!(
        fs::read(target.path().join("lock-screen.png")).unwrap(),
        b"target still image"
    );
    for (key, val) in [
        ("show_layout", json!(1)),
        ("picture", json!("private")),
        ("fingerprint", json!(true)),
    ] {
        let mut invalid = snapshot.clone();
        invalid
            .settings
            .get_mut("lock-screen")
            .unwrap()
            .insert(key.into(), val);
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn appearance_and_switching_are_independent_and_keep_private_themes() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let styles = serde_json::to_value(crate::effects::Switching::default()).unwrap();
    let theme = json!({"accent":[120,170,210],"tone":"ocean",
        "decorations":{"radius":15,"height":51,"side":"left","style":"round"},
        "glass":{"enabled":true,"transparency":24,"blur":8,"reflection":25,"shadow":32}});
    write(src.path(), "switching-effects", styles.clone());
    write(
        src.path(),
        "appearance",
        json!({"current":theme,"saved":[{"name":"private source","design":theme}]}),
    );
    let kept = json!([{"name":"private target","design":theme}]);
    write(dst.path(), "appearance", json!({"saved":kept}));
    let groups = [Group::Appearance, Group::Switching];
    let backup = recovery::collect(src.path(), &groups).unwrap();
    assert!(!serde_json::to_string(&backup).unwrap().contains("private"));
    for group in groups {
        backup.selected(&[group]).unwrap().validate().unwrap();
    }
    for (file, key, input) in [
        ("switching-effects", "duration_ms", json!(501)),
        ("switching-effects", "workspace", json!("other")),
        ("appearance", "current", json!({"path":"private"})),
        ("appearance", "current", json!({"glass":{"blur":100}})),
    ] {
        let mut copy = backup.clone();
        copy.settings
            .get_mut(file)
            .unwrap()
            .insert(key.into(), input);
        assert!(copy.validate().is_err());
    }
    Plan::queue(dst.path(), backup).unwrap();
    recovery::start(dst.path()).unwrap();
    assert_eq!(
        read(dst.path(), "appearance"),
        json!({"current":theme,"saved":kept})
    );
    assert_eq!(read(dst.path(), "switching-effects"), styles);
}
