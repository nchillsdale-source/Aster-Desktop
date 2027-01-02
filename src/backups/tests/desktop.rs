//! Portable settings and machine-local choices must stay independent.
use super::*;
use crate::config;

const DESKTOP: &[Group] = &[Group::Canvas, Group::Transfers, Group::Switching];

fn save(root: &Path, key: &str, value: Value) {
    config::write(&root.join(format!("{key}.json")), &value).unwrap();
}

#[test]
fn legacy_switching_restores_defaults_without_touching_new_groups() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let backup = root.join("legacy.json");
    config::write(
        &backup,
        &json!({
            "format":"aster-settings", "version":1, "exported_at":1,
            "settings":{"switching-effects":{"workspace":"off","alt_tab":"slide","duration_ms":185}}
        }),
    )
    .unwrap();
    let old = files::import(&backup).unwrap();
    assert_eq!(old.groups(), [Group::Switching]);
    assert!(old.settings["alt-tab"]["carousel"].is_null());
    save(
        root,
        "alt-tab",
        json!({"carousel":false,"live_previews":false}),
    );
    save(root, "canvas", json!({"titles":false}));
    save(root, "lumen-transfers", json!({"history":false}));
    let changes = compare(root, &old, Group::Switching).unwrap();
    assert!(changes.iter().any(|v| v.ends_with("Classic  →  Default")));
    Plan::queue(root, old).unwrap();
    recovery::start(root).unwrap();
    assert_eq!(read(root, "switching-effects")["alt_tab"], "slide");
    assert_eq!(
        serde_json::from_value::<crate::effects::Switcher>(read(root, "alt-tab")).unwrap(),
        crate::effects::Switcher {
            live_previews: false,
            ..Default::default()
        }
    );
    assert_eq!(read(root, "canvas")["titles"], false);
    assert_eq!(read(root, "lumen-transfers")["history"], false);
}

#[test]
fn transfer_restore_and_undo_keep_the_latest_machine_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = json!({"concurrency":4,"limit_mib":0,"verify":true});
    let portable = |n| json!({"concurrency":n,"limit_mib":32,"verify":false});
    let policy = |mut v: Value, keep: bool| {
        v["history"] = json!(keep);
        v["recovery"] = json!(keep);
        v["notify"] = json!(keep);
        v
    };
    let key = "lumen-transfers";
    save(root, key, policy(original.clone(), true));
    let snapshot = recovery::collect(root, &[Group::Transfers]).unwrap();
    assert_eq!(json!(snapshot.settings[key]), original);
    Plan::queue(root, snapshot.clone()).unwrap();
    // Device policy can change after the user has scheduled a restore.
    save(root, key, policy(portable(2), false));
    let changes = compare(root, &snapshot, Group::Transfers).unwrap();
    assert_eq!(changes.len(), 3);
    assert!(changes
        .iter()
        .any(|v| v.ends_with("32 MiB/s  →  Unlimited speed")));
    recovery::start(root).unwrap();
    assert_eq!(read(root, key), policy(original.clone(), false));
    let undo = Plan::load(root).unwrap().undo.unwrap();
    assert_eq!(json!(undo.settings[key]), portable(2));
    Plan::queue(root, undo).unwrap();
    save(root, key, policy(original, true));
    recovery::start(root).unwrap();
    assert_eq!(read(root, key), policy(portable(2), true));
}

#[test]
fn restoring_portable_fields_cannot_reactivate_a_rejected_private_document() {
    for (key, group) in [
        ("alt-tab", Group::Switching),
        ("canvas", Group::Canvas),
        ("lumen-transfers", Group::Transfers),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(format!("{key}.json"));
        let empty = recovery::collect(root, &[group]).unwrap();
        Plan::queue(root, empty).unwrap();
        let doc = match key {
            "alt-tab" => json!({"carousel":true,"live_previews":false}),
            "canvas" => json!({"zoom":120,"titles":true}),
            _ => json!({"limit_mib":8,"recovery":true,"history":true}),
        };
        save(root, key, doc);
        let bytes = fs::read(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(recovery::start(root).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let alias = root.join("alias");
        fs::hard_link(&path, &alias).unwrap();
        assert!(recovery::start(root).is_err());
        fs::remove_file(alias).unwrap();
        let huge = json!({"extension":"a".repeat(4096)});
        assert!(files::replace(root, path.file_name().unwrap().to_str().unwrap(), &huge).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        save(root, key, huge);
        assert!(recovery::collect(root, &[group]).is_err());
        assert!(Plan::load(root).unwrap().pending.is_some());
    }
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), "alt-tab", json!({"live_previews":"invalid"}));
    assert!(recovery::collect(dir.path(), &[Group::Switching]).is_err());
    for key in ["history", "notify", "recovery"] {
        save(dir.path(), "lumen-transfers", json!({(key): "invalid"}));
        assert!(recovery::collect(dir.path(), &[Group::Transfers]).is_err());
    }
}

#[test]
fn only_portable_fields_can_be_imported() {
    let dir = tempfile::tempdir().unwrap();
    let defaults = recovery::collect(dir.path(), DESKTOP).unwrap();
    let snapshot = serde_json::to_value(defaults).unwrap();
    let file = dir.path().join("backup.json");
    let import = |v: &Value| {
        config::write(&file, v).unwrap();
        files::import(&file)
    };
    for (document, key, valid, invalid) in [
        ("canvas", "zoom", 60, 59),
        ("canvas", "zoom", 160, 161),
        ("lumen-transfers", "concurrency", 1, 0),
        ("lumen-transfers", "concurrency", 4, 5),
        ("lumen-transfers", "limit_mib", 0, -1),
        ("lumen-transfers", "limit_mib", 10240, 10241),
    ] {
        let mut changed = snapshot.clone();
        changed["settings"][document][key] = json!(valid);
        import(&changed).unwrap();
        for value in [json!(invalid), json!(1.5), json!("true"), json!(true)] {
            changed["settings"][document][key] = value;
            assert!(import(&changed).is_err(), "{document} · {key}");
        }
    }
    for (document, key) in [
        ("canvas", "titles"),
        ("canvas", "minimized"),
        ("canvas", "motion"),
        ("lumen-transfers", "verify"),
        ("alt-tab", "carousel"),
    ] {
        let mut changed = snapshot.clone();
        changed["settings"][document][key] = json!(false);
        import(&changed).unwrap();
        changed["settings"][document][key] = json!("private title");
        assert!(import(&changed).is_err());
        changed["settings"][document]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(import(&changed).is_err());
    }
    for (document, key) in [
        ("canvas", "windows"),
        ("canvas", "projects"),
        ("alt-tab", "force"),
        ("alt-tab", "live_previews"),
        ("lumen-transfers", "history"),
        ("lumen-transfers", "recovery"),
        ("lumen-transfers", "notify"),
        ("lumen-transfers", "browser-downloads"),
        ("lumen-transfers", "queue"),
        ("browser-downloads", "enabled"),
        ("lumen-transfer-history", "entries"),
        ("lumen-transfer-resume-sample", "target"),
    ] {
        let mut changed = snapshot.clone();
        changed["settings"][document][key] = json!(true);
        assert!(import(&changed).is_err(), "{document} · {key}");
    }
    // Canvas and Transfers identify a new snapshot. Do not treat a
    // missing Alt+Tab document in it as a complete legacy Switching group.
    let mut changed = snapshot;
    changed["settings"]
        .as_object_mut()
        .unwrap()
        .remove("alt-tab");
    assert!(import(&changed).is_err());
}
