//! Synthetic events exercise the production parser, target rechecks and
//! argument selection. Unit builds cannot contact the real audio server.
use super::*;
use crate::devices::model::Session;
use gtk::prelude::*;
use serde_json::json;
use std::time::{Duration, Instant};

fn stream_info(id: u32, app: &str, level: u16) -> Value {
    json!({
        "index": id, "client": (id + 10).to_string(), "sink": 7, "mute": false,
        "volume": {"left": {"value_percent": format!("{level}%")},
                   "right": {"value_percent": format!("{level}%")}},
        "properties": {"application.name": app, "application.id": app,
            "application.process.binary": "player", "application.process.id": (id + 99).to_string(),
            "object.serial": (id + 400).to_string(), "media.name": "Private title"}
    })
}

fn test_job() -> Job {
    let session = Session::default();
    session.fixture.lock().unwrap().streams = vec![
        stream_info(42, "Browser", 68),
        stream_info(41, "Browser", 68),
        stream_info(43, "Music", 42),
    ];
    Job::new(gio::Cancellable::new(), session)
}

#[test]
fn idle_polls_skip_output_discovery_until_playback_returns() {
    let job = Job::new(gio::Cancellable::new(), Session::default());
    let fixture = &job.session.fixture;
    assert!(poll(&job).unwrap().apps.is_empty());
    {
        let mut rig = fixture.lock().unwrap();
        assert_eq!((rig.mixer_reads, rig.sink_reads), (1, 0));
        rig.streams.push(stream_info(41, "Browser", 68));
    }
    let data = poll(&job).unwrap();
    assert_eq!(data.apps.len(), 1);
    assert_eq!(data.outputs.len(), 2);
    let rig = fixture.lock().unwrap();
    assert_eq!((rig.mixer_reads, rig.sink_reads), (2, 1));
}

#[test]
fn apportion_controls_only_to_the_selected_app_and_read_back() {
    let job = test_job();
    let before = read(&job).unwrap();
    assert_eq!(before.apps.len(), 2);
    assert_eq!(before.apps[0].name, "Browser");
    assert_eq!(before.apps[0].streams.len(), 2);
    let request = |change| {
        Request {
            app: read(&job).unwrap().apps.remove(0),
            change,
        }
        .apply(&job)
        .unwrap()
    };
    let after = request(Change::Level(30));
    assert_eq!(after.apps[0].level(), 30);
    assert!(request(Change::Mute(true)).apps[0].muted());
    let after = request(Change::Move(before.outputs[1].clone()));
    assert!(after.apps[0].muted());
    assert_eq!(after.apps[0].level(), 30);
    assert_eq!(after.apps[0].sink(), Some(9));
    assert_eq!(before.apps[1], after.apps[1]);
    assert!(!request(Change::Mute(false)).apps[0].muted());
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        [
            "set-sink-input-volume",
            "set-sink-input-volume",
            "set-sink-input-mute",
            "set-sink-input-mute",
            "move-sink-input",
            "move-sink-input",
            "set-sink-input-mute",
            "set-sink-input-mute"
        ]
    );
}

#[test]
fn equalizing_at_the_peak_writes_only_quieter_streams() {
    let job = test_job();
    {
        let mut rig = job.session.fixture.lock().unwrap();
        rig.streams[0] = stream_info(42, "Browser", 100);
        rig.streams[1] = stream_info(41, "Browser", 25);
        rig.streams[1]["volume"]["right"]["value_percent"] = "100%".into();
    }
    let before = read(&job).unwrap();
    let app = before.apps[0].clone();
    assert_eq!(app.level(), 100);
    let after = Request {
        app,
        change: Change::Level(100),
    }
    .apply(&job)
    .unwrap();
    assert!(after.apps[0].streams.iter().all(|s| s.levels == [100, 100]));
    assert_eq!(after.apps[1], before.apps[1]);
    assert_eq!(
        job.session.fixture.lock().unwrap().writes,
        ["set-sink-input-volume"]
    );
}

#[test]
fn stale_targets_and_invalid_requests_never_write() {
    let job = test_job();
    let before = read(&job).unwrap();
    let app = before.apps[0].clone();
    let mut output = before.outputs[1].clone();
    output.serial = Some(999);
    for change in [Change::Move(output), Change::Level(101)] {
        assert_eq!(
            Request {
                app: app.clone(),
                change
            }
            .apply(&job)
            .unwrap_err(),
            STALE
        );
    }
    let request = Request {
        app,
        change: Change::Mute(true),
    };
    let initial = job.session.fixture.lock().unwrap().streams.clone();
    for bad in 0..6 {
        {
            let mut rig = job.session.fixture.lock().unwrap();
            rig.streams.clone_from(&initial);
            match bad {
                0 => rig.streams[1]["properties"]["object.serial"] = "777".into(),
                1 => rig.streams[1]["client"] = "123".into(),
                2 => rig.streams[1]["sink"] = 9.into(),
                3 => rig.streams[1]["mute"] = true.into(),
                4 => rig.streams.push(stream_info(87, "Browser", 68)),
                _ => {
                    rig.streams.remove(0);
                }
            }
        }
        assert_eq!(request.apply(&job).unwrap_err(), STALE);
    }
    job.session.fixture.lock().unwrap().streams = initial;
    job.cancel.cancel();
    assert!(request.apply(&job).is_err());
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
}

#[test]
fn playback_labels_are_plain_and_anonymous_or_ambiguous_targets_are_not_writable() {
    let info = stream_info(77, "App\n<hi>\u{202e}", 121);
    let (_, name) = identity(&info).unwrap();
    let row = stream(&info).unwrap();
    assert_eq!(name, "App�<hi>�");
    assert_eq!(row.levels, [121, 121]);
    let mut anonymous = info.clone();
    anonymous["client"] = Value::Null;
    anonymous["properties"]["object.serial"] = Value::Null;
    assert!(stream(&anonymous).is_none());
    let mut invalid = info.clone();
    invalid["volume"]["right"]["value_percent"] = "mute 1".into();
    assert!(stream(&invalid).is_none());
    let mut other = info.clone();
    other["index"] = 78.into();
    other["properties"]["application.id"] = "another".into();
    assert_eq!(
        parse(&json!([]), &json!([info, other])).unwrap().apps.len(),
        2
    );
    assert!(parse(&json!([]), &json!([info, info])).is_err());
    assert!(parse(&json!([]), &json!([info, invalid])).is_err());
    invalid["index"] = 78.into();
    assert!(
        parse(&json!([]), &json!([anonymous, invalid]))
            .unwrap()
            .skipped
    );
    let long: Vec<_> = (1..=33).map(|id| stream_info(id, "Too many", 50)).collect();
    let data = parse(&json!([]), &json!(long)).unwrap();
    assert!(data.apps.is_empty() && data.skipped);
}

#[test]
fn unreadable_members_disable_only_the_affected_app() {
    let job = test_job();
    let request = Request {
        app: read(&job).unwrap().apps.remove(0),
        change: Change::Mute(true),
    };
    let mut incomplete = stream_info(60, "Browser", 27);
    incomplete["mute"] = Value::Null;
    job.session.fixture.lock().unwrap().streams.push(incomplete);
    let data = read(&job).unwrap();
    assert!(data.skipped);
    assert_eq!(data.apps.len(), 1);
    assert_eq!(data.apps[0].name, "Music");
    assert_eq!(request.apply(&job).unwrap_err(), STALE);
    assert!(job.session.fixture.lock().unwrap().writes.is_empty());
    let mut named = stream_info(61, "Browser", 50);
    named["properties"] = json!({"application.name":"Browser", "application.process.id":172});
    let mut unnamed = named.clone();
    unnamed["index"] = 62.into();
    unnamed["properties"]["application.name"] = Value::Null;
    let data = parse(&json!([]), &json!([named, unnamed])).unwrap();
    assert!(data.skipped && data.apps.is_empty());
    let sinks = json!([{"name":"valid","index":7}, {"index":"7"}]);
    assert!(parse(&sinks, &json!([])).is_err());
    assert_eq!(panel::caption("Headphones", 9, true), "#9 · Headphones");
}

fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| find(child, name))
}

#[track_caller]
fn until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "mixer did not settle"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle(ms: u64) {
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(ms));
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn app_mixer_live_controls() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    crate::install_styles();
    let job = test_job();
    let rig = job.session.fixture;
    let session = Session {
        fixture: rig.clone(),
        ..Default::default()
    };
    let root = widget(session);
    root.style_context().add_class("devices");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(472, 498);
    window.add(&crate::ui::scroll(&root));
    window.show_all();
    let get = |id: &str| find(root.upcast_ref(), id);
    let button = |id: &str| get(id).unwrap().downcast::<gtk::Button>().unwrap();
    let slider = || {
        get("app-mixer-level-41")
            .unwrap()
            .downcast::<gtk::Scale>()
            .unwrap()
    };
    let output = || {
        get("app-mixer-output-41")
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    until(|| get("app-mixer-level-41").is_some());
    let level = slider();
    assert_eq!(level.value(), 68.);
    assert_eq!(
        level.accessible().unwrap().name().as_deref(),
        Some("App volume, percent · Browser")
    );
    level.grab_focus();
    level.set_value(37.);
    let set = button("app-mixer-set-41");
    assert!(set.is_sensitive());
    settle(200);
    crate::ui::capture_widget(&window, "app-mixer");
    // Start another app during a draft. The poll must preserve both
    // the original slider and its pending value without changing audio.
    let mut other = stream_info(81, "Browser", 125);
    other["properties"]["application.process.binary"] = "other-browser".into();
    rig.lock().unwrap().streams.push(other);
    until(|| get("app-mixer-level-81").is_some());
    assert_eq!(level, slider());
    assert_eq!(slider().value(), 37.);
    assert!(level.is_focus() && rig.lock().unwrap().writes.is_empty());
    let text = |id: &str| get(id).unwrap().downcast::<gtk::Label>().unwrap().text();
    assert_eq!(text("app-mixer-title-41"), "#41 · Browser");
    assert_eq!(text("app-mixer-title-81"), "#81 · Browser");
    let boosted = get("app-mixer-level-81")
        .unwrap()
        .downcast::<gtk::Scale>()
        .unwrap();
    let accessible = boosted.accessible().unwrap();
    assert!(accessible.name().unwrap().contains("#81 · Browser"));
    assert!(accessible.description().unwrap().contains("125%"));
    assert_eq!(boosted.value(), 100.);
    assert_eq!(text("app-mixer-value-81"), "100%");
    assert!(button("app-mixer-set-81").is_sensitive());
    settle(150);
    crate::ui::capture_widget(&window, "app-mixer-boost");
    set.grab_focus();
    set.clicked();
    until(|| !set.is_mapped());
    assert!(slider().is_focus());
    assert_eq!(slider().value(), 37.);
    let mute = button("app-mixer-mute-41");
    mute.grab_focus();
    mute.clicked();
    until(|| !mute.is_mapped());
    assert!(button("app-mixer-mute-41").is_focus());
    assert_eq!(
        button("app-mixer-mute-41").label().as_deref(),
        Some("Unmute")
    );
    let combo = output();
    combo.set_active(Some(1));
    assert_eq!(rig.lock().unwrap().writes.len(), 4);
    button("app-mixer-move-41").grab_focus();
    button("app-mixer-move-41").clicked();
    until(|| !combo.is_mapped());
    assert_eq!(output().active(), Some(1));
    button("app-mixer-set-81").clicked();
    until(|| !boosted.is_mapped());
    assert_eq!(text("app-mixer-value-81"), "100%");
    assert!(!button("app-mixer-set-81").is_sensitive());
    assert_eq!(slider().value(), 37.);
    // A denied write must show the actual readback, even if the server
    // returns exactly the same data as before the draft.
    rig.lock().unwrap().denied = true;
    let old = slider();
    old.set_value(73.);
    button("app-mixer-set-41").clicked();
    until(|| !old.is_mapped());
    assert_eq!(slider().value(), 37.);
    assert!(!button("app-mixer-set-41").is_sensitive());
    assert_eq!(rig.lock().unwrap().writes.len(), 7);
    // The same app now has two streams at different levels. Its slider
    // starts at 100%, but Set can still equalize them without a detour.
    let old = slider();
    {
        let mut fixture = rig.lock().unwrap();
        fixture.denied = false;
        fixture.streams[0] = stream_info(42, "Browser", 100);
        fixture.streams[1] = stream_info(41, "Browser", 25);
    }
    button("app-mixer-refresh").clicked();
    until(|| !old.is_mapped());
    let mixed = slider();
    assert_eq!(mixed.value(), 100.);
    let equalize = button("app-mixer-set-41");
    assert!(equalize.is_sensitive());
    mixed.set_value(99.);
    mixed.set_value(100.);
    assert!(equalize.is_sensitive());
    equalize.clicked();
    until(|| !mixed.is_mapped());
    assert_eq!(slider().value(), 100.);
    assert!(!button("app-mixer-set-41").is_sensitive());
    assert_eq!(rig.lock().unwrap().writes.len(), 8);
    // A group write accepted just before leaving the page must finish.
    // The hidden view must neither publish the readback nor restart polling.
    let reads = rig.lock().unwrap().mixer_reads;
    button("app-mixer-mute-41").clicked();
    window.hide();
    button("app-mixer-refresh").clicked();
    set.clicked();
    until(|| rig.lock().unwrap().mixer_reads >= reads + 3);
    settle(140);
    let reads = rig.lock().unwrap().mixer_reads;
    settle(2100);
    assert_eq!(reads, rig.lock().unwrap().mixer_reads);
    assert_eq!(rig.lock().unwrap().writes.len(), 10);
    assert!(get("app-mixer-level-41").is_none());
    window.show_all();
    until(|| get("app-mixer-mute-41").is_some());
    let mute = button("app-mixer-mute-41");
    assert_eq!(mute.label().as_deref(), Some("Unmute"));
    // Remapping before completion must not race a second operation.
    mute.clicked();
    window.hide();
    window.show_all();
    assert!(!button("app-mixer-refresh").is_sensitive());
    until(|| get("app-mixer-mute-41").is_some());
    assert_eq!(button("app-mixer-mute-41").label().as_deref(), Some("Mute"));
    assert_eq!(rig.lock().unwrap().writes.len(), 12);
    // A server outage between the gesture and the preflight clears all
    // stale controls. When it returns, never replay the failed command.
    rig.lock().unwrap().no_pulse = true;
    button("app-mixer-mute-41").clicked();
    until(|| get("app-mixer-level-41").is_none());
    rig.lock().unwrap().no_pulse = false;
    until(|| get("app-mixer-mute-41").is_some());
    assert_eq!(button("app-mixer-mute-41").label().as_deref(), Some("Mute"));
    assert_eq!(rig.lock().unwrap().writes.len(), 12);
    window.close();
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn app_mixer_compact_spanish() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    crate::config::save("language", &json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    crate::config::save("accessibility", &json!({"size":"larger","contrast":true})).unwrap();
    crate::install_styles();
    let session = Session::default();
    let rig = session.fixture.clone();
    let root = widget(session);
    root.style_context().add_class("devices");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(356, 438);
    let scroll = crate::ui::scroll(&root);
    window.add(&scroll);
    window.show_all();
    let get = |id: &str| find(root.upcast_ref(), id);
    let notice = || {
        get("app-mixer-status")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    until(|| notice().contains("Reproduce"));
    let mut rows = vec![
        stream_info(41, &"Reproductor".repeat(10), 72),
        stream_info(42, &"Reproductor".repeat(10), 63),
    ];
    rows[0]["mute"] = true.into();
    rows[1]["mute"] = true.into();
    rows[1]["sink"] = 9.into();
    rig.lock().unwrap().streams = rows;
    let reload = get("app-mixer-refresh")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    reload.clicked();
    until(|| get("app-mixer-level-41").is_some());
    get("app-mixer-output-41").unwrap().grab_focus();
    settle(180);
    crate::ui::capture_widget(&window, "app-mixer-spanish");
    let x = scroll.hadjustment();
    assert!(x.upper() <= x.page_size() + 1., "mixer width {}", x.upper());
    assert!(window.size().0 <= 356);
    rig.lock().unwrap().no_pulse = true;
    reload.clicked();
    until(|| notice().contains("pactl"));
    assert!(get("app-mixer-level-41").is_none());
    // A failed passive read must also recover without clicking Refresh.
    rig.lock().unwrap().no_pulse = false;
    until(|| get("app-mixer-level-41").is_some());
    assert!(!notice().contains("pactl"));
    assert!(rig.lock().unwrap().writes.is_empty());
    window.close();
}
