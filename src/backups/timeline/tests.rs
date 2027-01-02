use super::*;
use crate::config;
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
};

fn put(root: &Path, name: &str, value: Value) {
    config::write(&root.join(format!("{name}.json")), &value).unwrap();
}
fn get(root: &Path, name: &str) -> Value {
    files::preferences(root, name).unwrap()
}
fn point(root: &Path) -> Point {
    update(root, Edit::Save("Before editing".into(), None))
        .unwrap()
        .history
        .points
        .remove(0)
}
fn selection(id: &str) -> BTreeSet<String> {
    BTreeSet::from([id.to_owned()])
}
fn layout() -> Arrangement {
    serde_json::from_value(json!({"project":7,"slots":[{
        "key":{"app":"org.example.Editor","output":"DP-1","ordinal":0},
        "rect":[0,0,5000,10000]
    }]}))
    .unwrap()
}

#[test]
fn checkpoints_are_opt_in_private_and_only_the_allowed_preferences_enter_history() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(!History::automatic_check(root).unwrap());
    assert!(!root.join(FILE).exists());
    assert!(watches("lumen-views.json") && watches("taskbar.json"));
    for name in [
        FILE,
        "credentials.json",
        "agent-history.json",
        "clipboard.json",
        "launcher.json.tmp",
        "workspaces.json",
        "audio-profiles.json",
        "display-profiles.json",
    ] {
        assert!(!watches(name));
    }
    put(
        root,
        "launcher",
        json!({"grid":true,"favorites":["PrivateApp"],"pins":["Personal"]}),
    );
    put(
        root,
        "appearance",
        json!({"name":"Secret","library":["Hidden"]}),
    );
    put(root, "widgets", json!({"content":"Personal"}));
    put(
        root,
        "terminal",
        json!({"width":70,"directory":"/private/path"}),
    );
    put(root, "workspaces", json!({"project":"Personal"}));
    update(root, Edit::Automatic(true)).unwrap();
    let data = fs::read_to_string(root.join(FILE)).unwrap();
    for key in [
        "PrivateApp",
        "Personal",
        "Secret",
        "Hidden",
        "/private/path",
        "workspaces.json",
        "content",
    ] {
        assert!(!data.contains(key), "{key}");
    }
    assert_eq!(
        fs::metadata(root.join(FILE)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let history = History::load(root).unwrap();
    assert_eq!(history.points.len(), 1);
    let saved = &history.points[0];
    assert!(saved.automatic && saved.arrangement.is_none() && saved.name.is_empty());
    assert_eq!(saved.settings.settings["launcher"]["grid"], true);
    assert!(saved.settings.settings["taskbar"]["clipboard"].is_null());
    assert!(!History::automatic_check(root).unwrap());
    put(root, "launcher", json!({"grid":true,"pins":["Changed"]}));
    assert!(!History::automatic_check(root).unwrap());
    put(root, "launcher", json!({"grid":false}));
    assert!(History::automatic_check(root).unwrap());
    let view = update(root, Edit::Open).unwrap();
    assert_eq!(view.changes[0].len(), 1);
    assert_eq!(view.changes[0][0].id, "launcher:grid");
}

#[test]
fn changing_previews_on_a_fresh_profile_keeps_the_implicit_switcher_default() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let first = update(root, Edit::Automatic(true)).unwrap();
    let point = &first.history.points[0];
    assert!(point.settings.settings["alt-tab"]["carousel"].is_null());
    for value in [false, true] {
        put(root, "alt-tab", json!({"live_previews":value}));
        assert!(!History::automatic_check(root).unwrap());
    }
    let mut latest = update(root, Edit::Open).unwrap();
    assert_eq!(latest.history.points.len(), 1);
    let review = Review::read(root, latest.history.points.remove(0)).unwrap();
    assert!(review.changes.is_empty());
    assert!(!fs::read_to_string(root.join(FILE))
        .unwrap()
        .contains("live_previews"));
}

#[test]
fn desktop_checkpoints_can_restore_one_control_without_replaying_private_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["canvas", "alt-tab", "switching-effects", "lumen-transfers"] {
        assert!(watches(&format!("{name}.json")));
    }
    for name in [
        "lumen-transfer-history",
        "lumen-transfer-resume-example",
        "browser-downloads",
        "io.asterdesktop.lumen",
    ] {
        assert!(!watches(&format!("{name}.json")));
        put(root, name, json!({"private":"hidden device data"}));
    }
    let controls = |enabled: bool, limit: u32| json!({"limit_mib":limit,"history":enabled,"notify":enabled,"recovery":enabled});
    put(root, "lumen-transfers", controls(true, 0));
    put(
        root,
        "canvas",
        json!({"zoom":100,"titles":false,"windows":["hidden device data"]}),
    );
    put(
        root,
        "alt-tab",
        json!({"carousel":false,"live_previews":true,"renderer":"hidden device data"}),
    );
    let mut view = update(root, Edit::Automatic(true)).unwrap();
    let point = view.history.points.remove(0);
    let saved = &point.settings.settings;
    assert_eq!(saved["lumen-transfers"].len(), 3);
    assert_eq!(saved["canvas"].len(), 4);
    assert_eq!(saved["alt-tab"].len(), 1);
    assert!(!saved["alt-tab"].contains_key("live_previews"));
    assert!(!fs::read_to_string(root.join(FILE))
        .unwrap()
        .contains("hidden device data"));

    put(root, "lumen-transfers", controls(false, 0));
    put(
        root,
        "alt-tab",
        json!({"carousel":false,"live_previews":false}),
    );
    assert!(!History::automatic_check(root).unwrap());
    put(root, "lumen-transfers", controls(false, 64));
    put(root, "canvas", json!({"zoom":120,"titles":true}));
    put(root, "alt-tab", json!({"carousel":true}));
    assert!(History::automatic_check(root).unwrap());
    let review = Review::read(root, point).unwrap();
    assert_eq!(review.changes.len(), 4);
    for key in [
        "lumen-transfers:history",
        "lumen-transfers:notify",
        "lumen-transfers:recovery",
        "browser-downloads:enabled",
        "canvas:windows",
        "alt-tab:renderer",
        "alt-tab:live_previews",
    ] {
        assert!(review.prepare(root, selection(key)).is_err());
    }
    let keys: BTreeSet<_> = [
        "canvas:zoom",
        "lumen-transfers:limit_mib",
        "alt-tab:carousel",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    review
        .prepare(root, keys.clone())
        .unwrap()
        .schedule(root)
        .unwrap();
    put(root, "switching-effects", json!({"alt_tab":"fade"}));
    put(
        root,
        "alt-tab",
        json!({"carousel":true,"live_previews":false}),
    );
    put(
        root,
        "canvas",
        json!({"zoom":120,"titles":true,"motion":false}),
    );
    recovery::start(root).unwrap();
    assert_eq!(get(root, "switching-effects")["alt_tab"], "fade");
    assert_eq!(get(root, "alt-tab")["carousel"], false);
    assert_eq!(get(root, "alt-tab")["live_previews"], false);
    assert_eq!(
        get(root, "canvas"),
        json!({"zoom":100,"titles":true,"motion":false})
    );
    assert_eq!(get(root, "lumen-transfers"), controls(false, 0));
    assert_eq!(
        get(root, "browser-downloads")["private"],
        "hidden device data"
    );
    assert_eq!(Plan::load(root).unwrap().undo_fields.0, keys);
}

#[test]
fn one_setting_survives_restart_and_undo_without_rewinding_unrelated_later_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        "launcher",
        json!({"grid":false,"accent":"mint","pins":["old"]}),
    );
    let p = point(root);
    put(
        root,
        "launcher",
        json!({"grid":true,"accent":"sky","pins":["new"]}),
    );
    let review = Review::read(root, p).unwrap();
    assert_eq!(review.changes.len(), 2);
    assert!(review.prepare(root, BTreeSet::new()).is_err());
    assert!(review.prepare(root, selection("launcher:pins")).is_err());
    assert!(review.prepare(root, selection("launcher:compact")).is_err());
    review
        .prepare(root, selection("launcher:grid"))
        .unwrap()
        .schedule(root)
        .unwrap();
    put(
        root,
        "launcher",
        json!({"grid":true,"accent":"lilac","pins":["later"],"search_bottom":true}),
    );
    recovery::start(root).unwrap();
    assert_eq!(
        get(root, "launcher"),
        json!({"grid":false,"accent":"lilac","pins":["later"],"search_bottom":true})
    );
    let plan = Plan::load(root).unwrap();
    assert_eq!(plan.undo_fields.0, selection("launcher:grid"));
    Plan::queue_selection(root, plan.undo.unwrap(), plan.undo_fields).unwrap();
    put(
        root,
        "launcher",
        json!({"grid":false,"accent":"apricot","pins":["latest"]}),
    );
    recovery::start(root).unwrap();
    assert_eq!(
        get(root, "launcher"),
        json!({"grid":true,"accent":"apricot","pins":["latest"]})
    );
    assert!(recovery::start(root).unwrap().is_none());
}

#[test]
fn restores_independent_nested_theme_and_file_view_fields_including_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = point(root);
    let mut theme = crate::appearance::default_design();
    theme["glass"]["blur"] = json!(1);
    theme["accent"] = json!([21, 46, 89]);
    put(
        root,
        "appearance",
        json!({"current":theme,"local":"My name"}),
    );
    let mut views = crate::lumen::default_view_profiles();
    views[0]["size"] = json!(3);
    views[2]["spacing"] = json!("tight");
    put(root, "lumen-views", json!({"profiles":views}));
    let review = Review::read(root, p).unwrap();
    let mut keys = selection("appearance:current/accent");
    keys.insert("lumen-views:profiles/0/size".into());
    review.prepare(root, keys).unwrap().schedule(root).unwrap();
    theme["glass"]["blur"] = json!(8);
    put(
        root,
        "appearance",
        json!({"current":theme,"local":"My new name"}),
    );
    recovery::start(root).unwrap();
    let saved = get(root, "appearance");
    assert_eq!(
        saved["current"]["accent"],
        crate::appearance::default_design()["accent"]
    );
    assert_eq!(saved["current"]["glass"]["blur"], 8);
    assert_eq!(saved["local"], "My new name");
    let views = get(root, "lumen-views");
    assert_eq!(views["profiles"][0]["size"], 1);
    assert_eq!(views["profiles"][2]["spacing"], "tight");
}

#[test]
fn a_stale_review_never_overwrites_a_new_selection_or_another_pending_plan() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = point(root);
    put(root, "mouse", json!({"speed":10,"smoothing":18}));
    let review = Review::read(root, p.clone()).unwrap();
    put(root, "mouse", json!({"speed":20,"smoothing":25}));
    assert!(review.prepare(root, selection("mouse:speed")).is_err());
    let next = Review::read(root, p.clone())
        .unwrap()
        .prepare(root, selection("mouse:speed"))
        .unwrap();
    Plan::queue(
        root,
        recovery::collect(root, &[super::super::Group::Taskbar]).unwrap(),
    )
    .unwrap();
    assert!(next.schedule(root).is_err());
    assert!(cancel(root).is_err());
    Plan::cancel(root).unwrap();
    let review = Review::read(root, p.clone()).unwrap();
    review
        .prepare(root, selection("mouse:speed"))
        .unwrap()
        .schedule(root)
        .unwrap();
    cancel(root).unwrap();
    assert!(recovery::start(root).unwrap().is_none());
    let deleted = update(root, Edit::Delete(Box::new(p.clone()))).unwrap();
    assert!(!deleted.deletion_refused);
    let previous = fs::read(root.join(FILE)).unwrap();
    let stale = update(root, Edit::Delete(Box::new(p))).unwrap();
    assert!(stale.deletion_refused);
    assert_eq!(stale.ids(), deleted.ids());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), previous);
    assert!(review.prepare(root, selection("mouse:speed")).is_err());
    assert_eq!(get(root, "mouse")["speed"], 20);
}

#[test]
fn automatic_retention_preserves_manual_layouts_and_clear_confirms_exact_records() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    update(root, Edit::Automatic(true)).unwrap();
    let manual = update(root, Edit::Save("  Coding  ".into(), Some(layout()))).unwrap();
    let ids = manual.ids();
    for speed in 0..AUTOMATIC + 2 {
        put(root, "mouse", json!({"speed":speed}));
        assert!(History::automatic_check(root).unwrap());
    }
    let previous = fs::read(root.join(FILE)).unwrap();
    let view = update(root, Edit::Clear(ids)).unwrap();
    assert!(view.deletion_refused);
    assert!(view.history.automatic);
    assert_eq!(view.ids(), update(root, Edit::Open).unwrap().ids());
    assert_eq!(fs::read(root.join(FILE)).unwrap(), previous);
    assert_eq!(view.history.manual(), 1);
    assert_eq!(view.history.points.len(), AUTOMATIC + 1);
    assert_eq!(view.history.points.last().unwrap().name, "Coding");
    assert_eq!(
        view.history.points.last().unwrap().arrangement,
        Some(layout())
    );
    assert!(view.history.points[0].automatic);
    let clean = update(root, Edit::Clear(view.ids())).unwrap();
    assert!(!clean.deletion_refused);
    assert!(clean.history.points.is_empty());
    assert!(!History::automatic_check(root).unwrap());
    assert!(!fs::read_to_string(root.join(FILE))
        .unwrap()
        .contains("org.example.Editor"));
}

#[test]
fn manual_limit_does_not_silently_replace_a_named_point_and_corrupt_data_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for _ in 0..MANUAL {
        point(root);
    }
    let path = root.join(FILE);
    let saved = fs::read(&path).unwrap();
    assert!(update(root, Edit::Save("extra".into(), None)).is_err());
    assert_eq!(fs::read(&path).unwrap(), saved);
    for data in [
        r#"{"version":1,"automatic":false,"points":[],"points":[]}"#,
        r#"{"version":3,"automatic":false,"points":[]}"#,
        "{",
    ] {
        fs::write(&path, data).unwrap();
        assert!(update(root, Edit::Automatic(true)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), data);
    }
    fs::remove_file(&path).unwrap();
    symlink("target", &path).unwrap();
    assert!(update(root, Edit::Automatic(true)).is_err());
    assert!(!root.join("target").exists());
}

#[test]
fn reject_bad_layouts_hidden_labels_invalid_masks_and_unreviewed_fields() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut bad = layout();
    bad.slots[0].rect = [-1, 0, 3000, 2000];
    assert!(update(root, Edit::Save("layout".into(), Some(bad))).is_err());
    for name in ["a\nline", "a\u{202e}b", "a\u{200b}b", &"x".repeat(49)] {
        assert!(update(root, Edit::Save(name.into(), None)).is_err());
    }
    let snapshot = point(root)
        .settings
        .selected(&[super::super::Group::Menu])
        .unwrap();
    for id in [
        "launcher:folder",
        "launcher:grid/extra",
        "mouse:speed",
        "appearance:current/tone",
    ] {
        let key = Selection(selection(id));
        assert!(Plan::queue_selection(root, snapshot.clone(), key).is_err());
    }
    assert!(!root.join("restore-plan.json").exists());
}

#[test]
fn selective_restore_recovers_after_a_failed_write_and_keeps_the_existing_undo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = point(root);
    put(root, "launcher", json!({"grid":true,"pins":["Keep me"]}));
    put(root, "taskbar", json!({"top":true}));
    let review = Review::read(root, old).unwrap();
    let fields = review.changes.iter().map(|c| c.id.clone()).collect();
    review
        .prepare(root, fields)
        .unwrap()
        .schedule(root)
        .unwrap();
    let fail = root.join(format!("launcher.json.{}.tmp", std::process::id()));
    fs::create_dir(fail).unwrap();
    assert!(recovery::start(root).is_err());
    assert_eq!(get(root, "taskbar")["top"], true);
    assert_eq!(get(root, "launcher")["pins"], json!(["Keep me"]));
    let plan = Plan::load(root).unwrap();
    assert!(plan.pending.is_none() && plan.recovery.is_none() && plan.pending_fields.is_empty());
}

#[test]
fn interrupted_restore_recovers_nested_fields_while_preserving_later_edits() {
    use super::super::Group;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let groups = [Group::Appearance, Group::Lumen];
    // Neither group was customized before the attempted restore.
    let old = recovery::collect(root, &groups).unwrap();
    let mut design = crate::appearance::default_design();
    let mut views = crate::lumen::default_view_profiles();
    design["accent"] = json!([23, 35, 99]);
    views[0]["size"] = json!(3);
    views[1]["size"] = json!(2);
    put(root, "appearance", json!({"current":design}));
    put(root, "lumen-views", json!({"profiles":views}));
    let pending = recovery::collect(root, &groups).unwrap();
    let selection = Selection(
        [
            "appearance:current/accent",
            "lumen-views:profiles/0/size",
            "lumen-views:profiles/1/size",
        ]
        .map(String::from)
        .into(),
    );
    files::replace(
        root,
        "restore-plan.json",
        &Plan {
            pending: Some(pending),
            recovery: Some(old),
            pending_fields: selection,
            ..Plan::default()
        },
    )
    .unwrap();
    design["glass"]["blur"] = json!(8);
    views[0]["spacing"] = json!("tight");
    views[1]["size"] = json!(0);
    put(
        root,
        "appearance",
        json!({"current":design,"local":"new name"}),
    );
    put(root, "lumen-views", json!({"profiles":views,"local":true}));
    assert!(recovery::start(root)
        .unwrap()
        .unwrap()
        .contains("recovered"));
    design["accent"] = crate::appearance::default_design()["accent"].clone();
    views[0]["size"] = crate::lumen::default_view_profiles()[0]["size"].clone();
    assert_eq!(
        get(root, "appearance"),
        json!({"current":design,"local":"new name"})
    );
    assert_eq!(
        get(root, "lumen-views"),
        json!({"profiles":views,"local":true})
    );
    assert!(recovery::start(root).unwrap().is_none());
}
