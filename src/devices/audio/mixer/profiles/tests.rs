//! Synthetic mixer state and a real temporary profile directory. Unit
//! builds never invoke pactl, even when an Aster session is active.
use super::{
    restore::{update, Seen},
    store::{self, Profile, Route, Settings},
    *,
};
use crate::devices::audio::mixer::{parse, read, Change, Request, STALE};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
};

fn stream(id: u32, label: &str, level: u8) -> Value {
    json!({
        "index":id, "client":id+1, "sink":7, "mute":false,
        "volume":{"left":{"value_percent":format!("{level}%")},"right":{"value_percent":format!("{level}%")}},
        "properties":{
            "object.serial":id+100, "application.name":label,
            "application.process.id":id+512, "application.id":format!("org.example.{label}"),
            "application.process.binary":"player", "media.name":"Private document title",
            "application.process.host":"Private host"
        }
    })
}

fn sink(id: u32, name: &str, label: &str) -> Value {
    json!({"index":id,"name":name,"description":label,"properties":{"object.serial":id+100}})
}

fn fixture() -> Job {
    let session = Session::default();
    {
        let mut r = session.fixture.lock().unwrap();
        r.sinks = Some(vec![
            sink(7, "speaker", "Speakers"),
            sink(9, "usb", "Headphones"),
        ]);
        r.streams = vec![stream(41, "Music", 75), stream(46, "Video", 35)];
    }
    Job::new(gio::Cancellable::new(), session)
}

fn with_profile(job: &Job, level: u8) -> Settings {
    let data = read(job).unwrap();
    let song = &data.apps[0];
    assert_eq!(song.name, "Music");
    let mut prefs = Settings::default();
    prefs
        .set(Profile {
            key: song.key.clone(),
            name: song.name.clone(),
            level,
            output: Route::capture(&data.outputs[1]),
        })
        .unwrap();
    prefs
}

#[test]
fn persistence_contains_only_approved_names_levels_and_routes() {
    let job = fixture();
    let prefs = with_profile(&job, 37);
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("audio-profiles.json");
    assert!(Settings::load(&file).unwrap().profiles.is_empty());
    prefs.save(&file).unwrap();
    assert_eq!(Settings::load(&file).unwrap(), prefs);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let text = fs::read_to_string(&file).unwrap();
    for forbidden in [
        "Private",
        "Video",
        "stream",
        "serial",
        "pid",
        "client",
        "media.name",
    ] {
        assert!(!text.contains(forbidden));
    }
    let bad = root.path().join("link");
    symlink(&file, &bad).unwrap();
    assert_eq!(Settings::load(&bad), Err(store::INVALID));
    assert_eq!(prefs.save(&bad), Err(store::FAILED));
    assert_eq!(fs::read_to_string(file).unwrap(), text);
}

#[test]
fn changed_or_shared_audio_profiles_cannot_be_replaced_from_a_stale_editor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let job = fixture();
    let mut prefs = with_profile(&job, 44);
    prefs.automatic = false;
    prefs.save(&path).unwrap();
    let service = AudioProfiles::open(path.clone(), true, job.session.clone());
    let mut different = prefs.clone();
    different.profiles[0].level = 20;
    different.save(&path).unwrap();
    assert_eq!(service.automatic(true), Err(store::CHANGED));
    assert_eq!(service.invalid.get(), Some(store::CHANGED));
    assert!(!service.active());
    assert_eq!(Settings::load(&path).unwrap(), different);
    let service = AudioProfiles::open(path.clone(), true, job.session.clone());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(service.automatic(true), Err(store::INVALID));
    assert_eq!(Settings::load(&path), Err(store::INVALID));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&path, dir.path().join("second")).unwrap();
    assert_eq!(Settings::load(&path), Err(store::INVALID));
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn invalid_or_oversized_profiles_leave_existing_files_intact() {
    let job = fixture();
    let mut prefs = with_profile(&job, 37);
    let mut profile = prefs.profiles[0].clone();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    prefs.save(&file).unwrap();
    for key in [
        Key::Single(45),
        Key::Client(9, None),
        Key::App("".into(), "program".into()),
        Key::Program("program".into(), "name\n".into()),
        Key::App("fake\u{202e}".into(), "".into()),
    ] {
        assert!(!store::stable(&key));
    }
    for (field, invalid) in [
        ("name", json!("control\n")),
        ("level", json!(101)),
        ("key", json!({"single":1})),
        ("unexpected", json!(true)),
    ] {
        let mut data = serde_json::to_value(&prefs).unwrap();
        data["profiles"][0][field] = invalid;
        fs::write(&file, serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(Settings::load(&file), Err(store::INVALID));
    }
    for (path, field) in [("/profiles/0", "output"), ("/profiles/0/output", "port")] {
        let mut data = serde_json::to_value(&prefs).unwrap();
        assert!(data
            .pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field)
            .is_some());
        fs::write(&file, serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(Settings::load(&file), Err(store::INVALID));
    }
    let mut volume_only = prefs.clone();
    volume_only.profiles[0].output = None;
    volume_only.save(&file).unwrap();
    assert_eq!(Settings::load(&file).unwrap(), volume_only);
    fs::write(&file, vec![b' '; 512 * 1024 + 1]).unwrap();
    assert_eq!(Settings::load(&file), Err(store::INVALID));
    for i in 1..=63 {
        profile.key = Key::App(format!("org.example.{i}"), "player".into());
        prefs.set(profile.clone()).unwrap();
    }
    profile.key = Key::App("one-too-many".into(), "player".into());
    assert_eq!(prefs.set(profile), Err(store::LIMIT));
    prefs.profiles[0].level = 101;
    assert_eq!(prefs.save(&file), Err(store::FAILED));
    assert_eq!(fs::metadata(file).unwrap().len(), 512 * 1024 + 1);
}

#[test]
fn route_and_attenuate_before_move_without_unmuting_or_changing_other_players() {
    let job = fixture();
    job.session.fixture.lock().unwrap().streams[0]["mute"] = true.into();
    let prefs = with_profile(&job, 35);
    let before = read(&job).unwrap();
    let next = update(&job, &prefs, Seen::default(), None);
    assert_eq!(next.applied, [prefs.profiles[0].key.clone()]);
    let data = next.snapshot.unwrap();
    assert_eq!(data.apps[0].level(), 35);
    assert_eq!(data.apps[0].sink(), Some(9));
    assert!(data.apps[0].muted());
    assert_eq!(data.apps[1], before.apps[1]);
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        ["set-sink-input-volume", "move-sink-input"]
    );
}

#[test]
fn raising_the_level_waits_for_a_verified_output_and_idle_refresh_does_nothing() {
    let job = fixture();
    let prefs = with_profile(&job, 80);
    let seen = update(&job, &prefs, Seen::default(), None).seen;
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        ["move-sink-input", "set-sink-input-volume"]
    );
    {
        let mut r = job.session.fixture.lock().unwrap();
        r.writes.clear();
        r.streams[0] = stream(41, "Music", 17);
    }
    let next = update(&job, &prefs, seen, None);
    assert!(next.applied.is_empty());
    assert_eq!(next.snapshot.unwrap().apps[0].level(), 17);
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    job.session
        .fixture
        .lock()
        .unwrap()
        .streams
        .push(stream(47, "Music", 19));
    let next = update(&job, &prefs, next.seen, None);
    let data = next.snapshot.unwrap();
    assert_eq!(data.apps[0].streams[0].levels, [17, 17]);
    assert_eq!(data.apps[0].streams[0].sink, 7);
    assert_eq!(data.apps[0].streams[1].levels, [80, 80]);
    assert_eq!(data.apps[0].streams[1].sink, 9);
    assert_eq!(job.session.fixture.lock().unwrap().writes.len(), 2);
}

#[test]
fn waits_for_the_named_device_and_handles_reconnect_with_different_numeric_target() {
    let job = fixture();
    let prefs = with_profile(&job, 87);
    let first = update(&job, &prefs, Seen::default(), None);
    {
        let mut r = job.session.fixture.lock().unwrap();
        r.streams[0] = stream(41, "Music", 14);
        r.sinks.as_mut().unwrap()[1] = sink(9, "other", "Headphones");
        r.writes.clear();
    }
    let off = update(&job, &prefs, first.seen, None);
    assert!(off.seen.is_empty());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    job.session
        .fixture
        .lock()
        .unwrap()
        .sinks
        .as_mut()
        .unwrap()
        .push(sink(93, "usb", "Renamed headset"));
    let next = update(&job, &prefs, off.seen, None);
    let data = next.snapshot.unwrap();
    assert_eq!(data.apps[0].level(), 87);
    assert_eq!(data.apps[0].sink(), Some(93));
    job.session
        .fixture
        .lock()
        .unwrap()
        .sinks
        .as_mut()
        .unwrap()
        .push(sink(94, "usb", "Renamed headset"));
    let duplicate = update(&job, &prefs, Seen::default(), None);
    assert!(duplicate.seen.is_empty());
    assert!(duplicate.applied.is_empty());
}

#[test]
fn shared_jacks_require_the_same_active_port_and_an_available_output() {
    let job = fixture();
    let ports = json!([
        {"name":"phones","description":"Headphones","availability":"available"},
        {"name":"line","description":"Line Out","availability":"available"}
    ]);
    {
        let mut r = job.session.fixture.lock().unwrap();
        let card = &mut r.sinks.as_mut().unwrap()[1];
        card["ports"] = ports;
        card["active_port"] = "phones".into();
    }
    let prefs = with_profile(&job, 64);
    let data = read(&job).unwrap();
    let request = Request {
        app: data.apps[0].clone(),
        change: Change::Move(data.outputs[1].clone()),
    };
    for (active, availability) in [
        ("line", "available"),
        ("phones", "not available"),
        ("unknown", "unknown"),
    ] {
        {
            let mut r = job.session.fixture.lock().unwrap();
            let card = &mut r.sinks.as_mut().unwrap()[1];
            card["active_port"] = active.into();
            card["ports"][0]["availability"] = availability.into();
        }
        let result = update(&job, &prefs, Seen::default(), None);
        assert!(result.applied.is_empty());
        assert_eq!(request.apply(&job).unwrap_err(), STALE);
        assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    }
    {
        let mut r = job.session.fixture.lock().unwrap();
        let card = &mut r.sinks.as_mut().unwrap()[1];
        card["active_port"] = "phones".into();
        card["ports"][0]["availability"] = "available".into();
        card["ports"][1]["name"] = "phones".into();
    }
    assert!(update(&job, &prefs, Seen::default(), None)
        .applied
        .is_empty());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn no_mute_or_route_changes_when_choosing_volume_only_or_pausing() {
    let job = fixture();
    let mut prefs = with_profile(&job, 0);
    prefs.profiles[0].output = None;
    prefs.automatic = false;
    let paused = update(&job, &prefs, Seen::default(), None);
    assert!(paused.applied.is_empty());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    let manual = update(&job, &prefs, paused.seen, Some(&prefs.profiles[0].key));
    let data = manual.snapshot.unwrap();
    assert_eq!(data.apps[0].level(), 0);
    assert_eq!(data.apps[0].sink(), Some(7));
    assert!(!data.apps[0].muted());
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        ["set-sink-input-volume"]
    );
}

#[test]
fn no_failed_write_replay_until_an_explicit_action_or_real_playback_change() {
    let job = fixture();
    let prefs = with_profile(&job, 55);
    job.session.fixture.lock().unwrap().denied = true;
    let first = update(&job, &prefs, Seen::default(), None);
    assert_eq!(first.failed, [prefs.profiles[0].key.clone()]);
    {
        let mut r = job.session.fixture.lock().unwrap();
        r.denied = false;
        r.no_pulse = true;
    }
    let down = update(&job, &prefs, first.seen, None);
    assert!(down.snapshot.is_err());
    job.session.fixture.lock().unwrap().no_pulse = false;
    let next = update(&job, &prefs, down.seen, None);
    assert!(next.applied.is_empty());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    // An unrelated replacement using an old index is never targeted.
    job.session.fixture.lock().unwrap().streams[0] = stream(41, "Other", 12);
    let next = update(&job, &prefs, next.seen, None);
    assert!(next.applied.is_empty());
    job.session.fixture.lock().unwrap().streams[0] = stream(41, "Music", 12);
    let next = update(&job, &prefs, next.seen, None);
    assert_eq!(next.applied, [prefs.profiles[0].key.clone()]);
}

#[test]
fn shared_hardware_volume_cannot_be_changed_by_an_automatic_or_explicit_profile() {
    let job = fixture();
    let mut prefs = with_profile(&job, 37);
    for index in [1, 0] {
        {
            let mut r = job.session.fixture.lock().unwrap();
            let outputs = r.sinks.as_mut().unwrap();
            outputs[1]["flags"] = json!(["LATENCY"]);
            outputs[index]["flags"] = json!(["HW_VOLUME_CTRL", "FLAT_VOLUME"]);
        }
        let data = read(&job).unwrap();
        assert!(Route::capture(&data.outputs[index]).is_none());
        let result = update(&job, &prefs, Seen::default(), None);
        assert!(result.applied.is_empty());
        let explicit = update(&job, &prefs, result.seen, Some(&prefs.profiles[0].key));
        assert!(explicit.applied.is_empty());
    }
    prefs.profiles[0].output = None;
    let result = update(&job, &prefs, Seen::default(), None);
    assert!(result.applied.is_empty());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn interrupted_readback_skips_replaying_the_write_but_recovers_unattempted_players() {
    let job = fixture();
    let mut prefs = with_profile(&job, 60);
    let video = read(&job).unwrap().apps[1].clone();
    prefs
        .set(Profile {
            key: video.key.clone(),
            name: video.name,
            level: 22,
            output: None,
        })
        .unwrap();
    job.session.fixture.lock().unwrap().disconnect_after_write = true;
    let first = update(&job, &prefs, Seen::default(), None);
    assert!(first.snapshot.is_err());
    assert_eq!(first.failed, [prefs.profiles[0].key.clone()]);
    assert!(!first.seen.contains_key(&video.key));
    {
        let mut rig = job.session.fixture.lock().unwrap();
        rig.disconnect_after_write = false;
        rig.no_pulse = false;
    }
    let next = update(&job, &prefs, first.seen, None);
    assert_eq!(next.applied, [video.key]);
    let data = next.snapshot.unwrap();
    assert_eq!(data.apps[0].sink(), Some(7));
    assert_eq!(data.apps[1].level(), 22);
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        ["set-sink-input-volume", "set-sink-input-volume"]
    );
}

#[test]
fn inactive_controller_and_damaged_settings_do_not_monitor_or_write() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let session = Session::default();
    let service = AudioProfiles::open(path.clone(), true, session.clone());
    assert!(!service.active());
    assert!(service.timer.borrow().is_none());
    assert!(service.watch.borrow().is_none());
    fs::write(&path, "invalid").unwrap();
    let damaged = AudioProfiles::open(path.clone(), true, session.clone());
    assert_eq!(damaged.invalid.get(), Some(store::INVALID));
    assert!(damaged.automatic(true).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
    let prefs = with_profile(&fixture(), 50);
    prefs.save(&path).unwrap();
    let preview = AudioProfiles::open(path, false, session.clone());
    assert!(!preview.active());
    assert!(preview.automatic(true).is_err());
    let r = session.fixture.lock().unwrap();
    assert_eq!((r.mixer_reads, r.sink_reads), (0, 0));
}

#[test]
fn application_identity_never_relies_on_an_anonymous_index_or_display_name_alone() {
    let mut row = stream(12, "Music", 67);
    row["properties"]["application.id"] = Value::Null;
    row["properties"]["application.process.binary"] = Value::Null;
    let data = parse(&json!([]), &json!([row])).unwrap();
    assert!(!store::stable(&data.apps[0].key));
    row["properties"]["application.process.binary"] = "player".into();
    let data = parse(&json!([]), &json!([row])).unwrap();
    assert!(store::stable(&data.apps[0].key));
    assert_ne!(
        data.apps[0].key,
        Key::Program("other".into(), "Music".into())
    );
    for id in [json!(""), json!("x".repeat(513)), json!(123)] {
        row["properties"]["application.id"] = id;
        let data = parse(&json!([]), &json!([row])).unwrap();
        assert!(!store::stable(&data.apps[0].key));
    }
    row["properties"]["application.id"] = Value::Null;
    row["properties"]["application.name"] = Value::Null;
    let data = parse(&json!([]), &json!([row])).unwrap();
    assert!(!store::stable(&data.apps[0].key));
    row["properties"]["application.id"] = "org.example.Player".into();
    row["properties"]["application.process.binary"] = json!(false);
    let data = parse(&json!([]), &json!([row])).unwrap();
    assert!(!store::stable(&data.apps[0].key));
}

mod gui;
