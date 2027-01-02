//! Exercise the asynchronous import path and real player lifetime with a
//! disposable config directory. No user-selected wallpaper is ever touched.
use super::*;
use crate::widgets::Board;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    time::{Duration, Instant},
};

#[test]
fn preset_names_profiles_and_small_previews() {
    // Existing profile keys survive the expanded palette, including
    // lowercase "northlight" even though its source file is aurora.svg.
    for (index, scene) in SCENES.iter().enumerate() {
        let key = scene.title.to_ascii_lowercase();
        assert_eq!(preset_name(&key), Some(scene.title));
        assert!(PRESET_HELP.contains(scene.title));
        assert_eq!(serde_json::to_value(scene.source).unwrap(), key);
        let old: Preferences = serde_json::from_value(serde_json::json!({
            "source": key, "playback": { "fps": 20 }
        }))
        .unwrap();
        assert_eq!(old.source, scene.source);
        assert_eq!(old.playback.fps, 20);
        let mut data = scene.preview;
        let thumbnail = cairo::ImageSurface::create_from_png(&mut data).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (688, 288));
        // A duplicated include path can otherwise show two different
        // labels for the very same poster or background.
        for previous in &SCENES[..index] {
            assert!(scene.xml != previous.xml, "duplicate SVG for {key}");
            assert!(
                scene.preview != previous.preview,
                "duplicate poster for {key}"
            );
        }
    }
    for (key, source) in [("still", Source::Still), ("imported", Source::Imported)] {
        assert_eq!(serde_json::to_value(source).unwrap(), key);
        assert_eq!(preset_name(key), None);
    }
    for text in ["", "my.svg", "Starveil.svg", "../Emberfall", "Tide"] {
        assert_eq!(preset_name(text), None);
    }
}

fn wait_for_player(board: &Board) {
    let deadline = Instant::now() + Duration::from_secs(5);
    // The old player remains visible while preparing a replacement. Do not
    // accept the old instance as evidence that a new scene has mounted.
    while board.animation_state().is_none()
        || board.active.borrow().wall.shared.loading.borrow().is_some()
    {
        assert!(Instant::now() < deadline, "wallpaper did not load");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(3));
    }
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn fullscreen_background_widgets_skip_periodic_work_and_catch_up_once() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let current = board.active.borrow();
    let calls = Rc::new(Cell::new(0));
    let clocks = Rc::new(Cell::new(0));
    current.views.borrow_mut()[0].refresh =
        Box::new(glib::clone!(@strong clocks => move |_| clocks.set(clocks.get() + 1)));
    current.views.borrow_mut()[1].refresh =
        Box::new(glib::clone!(@strong calls => move |_| calls.set(calls.get() + 1)));
    current.set_coverage(true, false);
    for _ in 0..10 {
        current.refresh();
    }
    assert_eq!(calls.get(), 0);
    assert_eq!(clocks.get(), 0);
    current.set_coverage(false, true);
    current.refresh();
    assert_eq!(calls.get(), 0);
    assert_eq!(clocks.get(), 1);
    current.set_coverage(false, false);
    current.set_coverage(false, false);
    assert_eq!(calls.get(), 1);
    current.refresh();
    assert_eq!(calls.get(), 2);
    current.set_coverage(false, true);
    current.rebuild();
    assert!(
        crate::widgets::tests::descendants(board.layout.upcast_ref())
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
            .any(|label| label.style_context().has_class("clock-time") && !label.text().is_empty())
    );
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_editor_remaps_after_other_controls_change_the_scene() {
    fn selected(widget: &gtk::Widget) -> Option<glib::GString> {
        if widget.style_context().has_class("wallpaper-selected") {
            return Some(widget.widget_name());
        }
        widget
            .downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(selected)
    }
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    crate::install_styles();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(680, 630);
    let page = board.wallpaper_preferences();
    window.add(&page);
    let show = |expected| {
        window.show_all();
        let deadline = Instant::now() + Duration::from_secs(4);
        while selected(&page).as_deref() != Some(expected) {
            assert!(
                Instant::now() < deadline,
                "expected {expected}, found {:?}",
                selected(&page)
            );
            gtk::main_iteration_do(false);
            std::thread::sleep(Duration::from_millis(3));
        }
        window.hide();
    };
    show("Dusk");
    // Both stills share the same source in wallpaper.json. The specific
    // painting is part of the desktop document.
    board.use_preset("Night").unwrap();
    show("Night");
    // Remap immediately, before GTK can dispatch the load completion.
    board.use_preset("Northlight").unwrap();
    assert!(board.active.borrow().wall.shared.loading.borrow().is_some());
    show("Northlight");
    assert!(board.animation_state().is_some());
    window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_missing_import_restores_still_without_rewriting_preferences() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    config::save(
        "wallpaper",
        &Preferences {
            source: Source::Imported,
            imported: "Missing.svg".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let reported = Rc::new(Cell::new(false));
    let board = Board::new(
        |_| {},
        glib::clone!(@strong reported => move |_| reported.set(true)),
    );
    let temporary = board.canvas.child().unwrap();
    assert_eq!(board.active.borrow().wallpaper_name(), "Missing.svg");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !reported.get() {
        assert!(Instant::now() < deadline, "missing file was not reported");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_ne!(board.canvas.child().unwrap(), temporary);
    assert_eq!(board.active.borrow().wallpaper_name(), "Dusk");
    assert!(board.animation_state().is_none());
    board.flush();
    assert_eq!(
        config::load::<Preferences>("wallpaper").source,
        Source::Imported
    );
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_workspace_round_trip() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(840, 560);
    window.add(&board.canvas);
    window.show_all();

    let choose = |name: &str, xml: &str| {
        let path = home.path().join(name);
        fs::write(&path, xml).unwrap();
        board.active.borrow().load_svg(
            &board.active.borrow().wall.shared,
            Source::Imported,
            Some(path.clone()),
            || {},
        );
        wait_for_player(&board);
        fs::remove_file(path).unwrap();
    };
    let original = include_str!("../../../examples/drift.svg");
    let project = original.replace("<svg ", "<svg id=\"local-art\" ");
    assert_ne!(original, project);
    choose("Home.svg", original);
    let home_svg = config::directory().join("wallpaper.svg");
    let project_svg = config::directory_for(9).join("wallpaper.svg");
    assert_eq!(fs::read_to_string(&home_svg).unwrap(), original);
    // An atomic save replaces the inode. Keep it open to rule out inode
    // reuse when verifying that a plain restore never writes to the profile.
    let home_prefs = config::directory().join("wallpaper.json");
    let existing = fs::File::open(&home_prefs).unwrap();
    let old_player = Rc::downgrade(
        board
            .active
            .borrow()
            .wall
            .shared
            .player
            .borrow()
            .as_ref()
            .unwrap(),
    );

    // Queue another import, then leave before the main loop dispatches it.
    // Its callback must neither write a file nor mount a player on project 9.
    let late = home.path().join("late.svg");
    fs::write(&late, &project).unwrap();
    board.active.borrow().load_svg(
        &board.active.borrow().wall.shared,
        Source::Imported,
        Some(late),
        || panic!("stale import"),
    );
    board.switch_workspace(9);
    assert!(old_player.upgrade().is_none(), "old frame clock must stop");
    assert!(board.animation_state().is_none());
    assert!(!project_svg.exists());
    choose("Project.svg", &project);
    board
        .active
        .borrow()
        .change_playback(&board.active.borrow().wall.shared, |playback| {
            playback.paused = true;
            playback.fit = Fit::Contain;
            playback.fps = 20;
        });
    assert_eq!(fs::read_to_string(&project_svg).unwrap(), project);
    assert_eq!(fs::read_to_string(&home_svg).unwrap(), original);

    // Also invalidate an idle restore by leaving and returning before GTK
    // processes the pending source. Both originals are now gone from disk.
    board.switch_workspace(0);
    board.switch_workspace(9);
    wait_for_player(&board);
    assert_eq!(board.animation_state(), Some((0., false)));
    assert_eq!(board.active.borrow().wallpaper_name(), "Project.svg");
    let playback = board.active.borrow().wall.shared.prefs.borrow().playback;
    assert_eq!(playback.fit, Fit::Contain);
    assert_eq!(playback.fps, 20);
    board.switch_workspace(0);
    wait_for_player(&board);
    assert_eq!(board.active.borrow().wallpaper_name(), "Home.svg");
    assert_eq!(
        board.active.borrow().wall.shared.prefs.borrow().playback,
        Playback::default()
    );
    assert_eq!(fs::read_to_string(home_svg).unwrap(), original);
    assert_eq!(
        existing.metadata().unwrap().ino(),
        fs::metadata(home_prefs).unwrap().ino()
    );

    // A built-in choice must also round-trip by name. It shares the
    // workspace's playback controls and leaves the saved import available.
    board.switch_workspace(9);
    wait_for_player(&board);
    board.use_preset("Emberfall").unwrap();
    wait_for_player(&board);
    assert_eq!(board.active.borrow().wallpaper_name(), "Emberfall");
    board.switch_workspace(0);
    board.switch_workspace(9);
    wait_for_player(&board);
    assert_eq!(board.active.borrow().wallpaper_name(), "Emberfall");
    assert_eq!(board.animation_state(), Some((0., false)));
    assert_eq!(
        board.active.borrow().wall.shared.prefs.borrow().playback,
        playback
    );
    assert_eq!(fs::read_to_string(project_svg).unwrap(), project);
    window.close();
}

#[test]
fn wallpaper_display_profiles_preserve_old_workspaces() {
    let legacy: Document =
        serde_json::from_str(r#"{"source":"northlight","playback":{"fps":20}}"#).unwrap();
    assert_eq!(legacy.shared.source, Source::Northlight);
    assert_eq!(legacy.shared.playback.fps, 20);
    assert!(legacy.displays.is_empty());
    let mut profiles = legacy;
    for (port, (name, source)) in ["HDMI-A-1", "DP-2"].into_iter().zip(DYNAMIC) {
        assert_eq!(preset_name(name), Some(name));
        assert!(PRESET_HELP.contains(name));
        profiles.displays.insert(
            port.to_owned(),
            Preferences {
                source,
                daylight: daylight::Controls {
                    light: daylight::Light::Night,
                    weather: daylight::Weather::Snow,
                },
                ..Default::default()
            },
        );
    }
    let json = serde_json::to_value(&profiles).unwrap();
    assert_eq!(json["source"], "northlight");
    assert_eq!(json["displays"]["DP-2"]["source"], "breakwater");
    assert_eq!(json["displays"]["HDMI-A-1"]["daylight"]["weather"], "snow");
    let restored: Document = serde_json::from_value(json).unwrap();
    assert!(restored.shared == profiles.shared);
    assert!(restored.displays == profiles.displays);
    for bad in [
        "",
        "HDMI\n1",
        " DP-1",
        "DP-\u{202e}1",
        "DP-\u{200b}1",
        &"a".repeat(129),
    ] {
        assert!(!outputs::valid(bad));
    }
}

#[test]
fn imported_wallpaper_labels_are_bounded_and_single_line() {
    let prefs = Preferences {
        imported: format!("壁紙\n\u{202e}{}.svg", "a".repeat(200)),
        ..Default::default()
    }
    .normalized();
    assert!(prefs.imported.starts_with("壁紙��"));
    assert_eq!(prefs.imported.chars().count(), 150);
    assert_eq!(prefs.clone().normalized().imported, prefs.imported);
}

fn isolate(spanish: bool) -> tempfile::TempDir {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    if spanish {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        config::save(
            "accessibility",
            &serde_json::json!({
                "size":"larger","contrast":true,"reduce_motion":true
            }),
        )
        .unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    home
}

fn wait(reason: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(7);
    while !ready() {
        assert!(Instant::now() < deadline, "waiting for {reason}");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn screen_window(canvas: &gtk::Overlay) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(880, 480);
    window.add(canvas);
    window.show_all();
    window
}

fn editor(board: &Board, width: i32, height: i32) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(width, height);
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    let form = board.wallpaper_preferences();
    for margin in [
        WidgetExt::set_margin_start,
        WidgetExt::set_margin_end,
        WidgetExt::set_margin_top,
        WidgetExt::set_margin_bottom,
    ] {
        margin(&form, 12);
    }
    scroll.add(&form);
    window.add(&scroll);
    window.show_all();
    crate::widgets::tests::settle();
    window
}

fn control<T: glib::IsA<gtk::Widget>>(window: &gtk::Window, id: &str) -> T {
    crate::widgets::tests::descendants(window.upcast_ref())
        .into_iter()
        .find(|w| w.is_mapped() && w.widget_name() == id)
        .and_then(|w| w.downcast::<T>().ok())
        .unwrap_or_else(|| panic!("missing {id}"))
}

fn combo(window: &gtk::Window, id: &str) -> gtk::ComboBoxText {
    control(window, id)
}

fn click(window: &gtk::Window, id: &str) {
    let button = control::<gtk::Button>(window, id);
    button.grab_focus();
    button.clicked();
}

const FIRST: &str = "DP-1";
const OTHER: &str = "HDMI-A-2";

fn attach(board: &Board, extra: &gtk::Overlay, swap: bool) {
    let (primary, secondary) = if swap { (OTHER, FIRST) } else { (FIRST, OTHER) };
    board.active.borrow().bind_outputs(
        Some(primary.into()),
        vec![(Some(secondary.into()), extra.clone())],
        false,
    );
    board.update_coverage();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_displays_switch_independently() {
    use crate::widgets::tests::settle;
    let _home = isolate(false);
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let extra = gtk::Overlay::new();
    attach(&board, &extra, false);
    let main = screen_window(&board.canvas);
    let second = screen_window(&extra);
    let settings = editor(&board, 860, 680);
    let saved = || config::load::<Document>("wallpaper");
    assert_eq!(combo(&settings, "wallpaper-output").active(), Some(0));
    click(&settings, "Daybreak");
    assert!(board.wallpaper_pending(&extra) && board.wallpaper_pending(&board.canvas));
    wait("two dynamic renders", || {
        !board.wallpaper_pending(&extra) && !board.wallpaper_pending(&board.canvas)
    });
    // The render workers and GTK's idle callback for the replacement
    // tile complete independently. Wait for both, including on a busy seat.
    wait("focus on the selected Daybreak tile", || {
        control::<gtk::Button>(&settings, "Daybreak").is_focus()
    });
    let shared_view = board.canvas.child().unwrap();
    assert_eq!(shared_view.widget_name(), "daylight-wallpaper");
    combo(&settings, "wallpaper-lighting").set_active(Some(3));
    combo(&settings, "wallpaper-weather").set_active(Some(3));
    assert_eq!(saved().shared.daylight.weather, daylight::Weather::Rain);
    assert_eq!(saved().shared.daylight.light, daylight::Light::Sunset);
    assert!(saved().displays.is_empty());
    combo(&settings, "wallpaper-output").set_active(Some(2));
    settle();
    let output = combo(&settings, "wallpaper-output");
    assert!(
        output.is_focus() || output.focus_child().is_some(),
        "focus left display selector"
    );
    assert!(saved().displays.is_empty(), "browsing is read-only");
    click(&settings, "Breakwater");
    combo(&settings, "wallpaper-lighting").set_active(Some(4));
    combo(&settings, "wallpaper-weather").set_active(Some(4));
    settle();
    assert_eq!(saved().displays[OTHER].source, Source::Breakwater);
    assert_eq!(
        saved().displays[OTHER].daylight.light,
        daylight::Light::Night
    );
    assert_eq!(saved().shared.daylight.weather, daylight::Weather::Rain);
    assert_eq!(board.canvas.child(), Some(shared_view.clone()));
    ui::capture_widget(&settings, "dynamic-wallpaper");
    click(&settings, "Night");
    assert_eq!(saved().displays[OTHER].still, Some(Wallpaper::Night));
    assert_eq!(board.canvas.child(), Some(shared_view));
    click(&settings, "Northlight");
    wait("secondary player", || {
        board.wallpaper_player(&extra).is_some()
    });
    let original = board.wallpaper_player(&extra).unwrap();
    assert!(board.wallpaper_player(&board.canvas).is_none());
    board.use_preset("Emberfall").unwrap();
    wait_for_player(&board);
    assert!(!Rc::ptr_eq(
        &original,
        &board.wallpaper_player(&board.canvas).unwrap()
    ));
    board.set_gaming(true);
    settle();
    assert!(!original.state().1);
    assert!(!board.animation_state().unwrap().1);
    assert!(!saved().displays[OTHER].playback.paused);
    board.set_gaming(false);
    attach(&board, &extra, true);
    assert!(Rc::ptr_eq(
        &original,
        &board.wallpaper_player(&board.canvas).unwrap()
    ));
    let prior = Rc::downgrade(&original);
    drop(original);
    assert!(
        board.wallpaper_player(&extra).is_none(),
        "inherited snapshot"
    );
    assert!(board.wallpaper_pending(&extra));
    assert!(!board.wallpaper_pending(&board.canvas));
    wait("inherited snapshot", || !board.wallpaper_pending(&extra));
    board
        .active
        .borrow()
        .bind_outputs(Some(FIRST.into()), vec![], false);
    settle();
    assert!(prior.upgrade().is_none(), "detached player released");
    assert_eq!(saved().displays[OTHER].source, Source::Northlight);
    attach(&board, &extra, false);
    wait("reconnected display", || {
        board.wallpaper_player(&extra).is_some()
    });
    settings.close();
    board.switch_workspace(42);
    attach(&board, &extra, false);
    assert!(board.wallpaper_player(&extra).is_none());
    assert!(board.wallpaper_player(&board.canvas).is_none());
    assert_eq!(board.current_still(), Some(Wallpaper::Dusk));
    board.switch_workspace(0);
    attach(&board, &extra, false);
    assert!(board.wallpaper_pending(&extra) && board.wallpaper_pending(&board.canvas));
    wait("both restored", || {
        board.wallpaper_player(&extra).is_some() && board.wallpaper_player(&board.canvas).is_some()
    });
    let settings = editor(&board, 700, 570);
    combo(&settings, "wallpaper-output").set_active(Some(2));
    click(&settings, "wallpaper-use-default");
    assert!(saved().displays.is_empty());
    assert!(board.wallpaper_player(&extra).is_none());
    assert!(board.wallpaper_player(&board.canvas).is_some());
    settings.close();
    second.close();
    main.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_displays_compact_spanish() {
    let _home = isolate(true);
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let extra = gtk::Overlay::new();
    attach(&board, &extra, false);
    let settings = editor(&board, 516, 620);
    combo(&settings, "wallpaper-output").set_active(Some(2));
    click(&settings, "Daybreak");
    crate::widgets::tests::settle();
    ui::capture_widget(&settings, "wallpaper-spanish");
    assert!(crate::accessibility::reduce_motion());
    assert_eq!(
        combo(&settings, "wallpaper-lighting")
            .active_text()
            .as_deref(),
        Some("Hora local")
    );
    assert_eq!(
        combo(&settings, "wallpaper-weather")
            .active_text()
            .as_deref(),
        Some("Cielo cambiante")
    );
    assert!(
        settings.allocated_width() <= 516,
        "{}",
        settings.allocated_width()
    );
    for id in [
        "wallpaper-output",
        "wallpaper-lighting",
        "wallpaper-weather",
    ] {
        let combo = combo(&settings, id);
        assert!(!combo.accessible().unwrap().name().unwrap().is_empty());
        let (left, _) = combo.translate_coordinates(&settings, 0, 0).unwrap();
        assert!(
            left > 0 && left + combo.allocated_width() < settings.allocated_width(),
            "{id} cropped"
        );
    }
    settings.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_imports_are_scoped_to_display_and_workspace() {
    use std::io::Read;
    let home = isolate(false);
    let reported = Rc::new(Cell::new(0));
    let board = Board::new(
        |_| {},
        glib::clone!(@strong reported => move |_| reported.set(reported.get()+1)),
    );
    let extra = gtk::Overlay::new();
    attach(&board, &extra, false);
    let first = screen_window(&board.canvas);
    let second = screen_window(&extra);
    let choose = |port: Option<&str>, name: &str, xml: &str| {
        let path = home.path().join(name);
        fs::write(&path, xml).unwrap();
        let active = board.active.borrow().clone();
        let picture = port.map_or_else(
            || active.wall.shared.clone(),
            |port| active.wall.displays.borrow()[port].clone(),
        );
        active.load_svg(&picture, Source::Imported, Some(path), || {});
    };
    let saved = |id, port| {
        let mut text = String::new();
        config::open_wallpaper(id, port)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    let scene = include_str!("../../../examples/drift.svg");
    let alternate = scene.replace("<svg ", "<svg id=\"second\" ");
    assert_ne!(scene, alternate);
    choose(None, "shared.svg", scene);
    choose(Some(OTHER), "second.svg", &alternate);
    wait("independent imports", || {
        board.wallpaper_player(&extra).is_some() && board.wallpaper_player(&board.canvas).is_some()
    });
    assert_eq!(saved(0, None), scene);
    assert_eq!(saved(0, Some(OTHER)), alternate);
    assert!(config::open_wallpaper(0, Some(FIRST)).is_err());
    let previous = extra.child();
    choose(Some(OTHER), "invalid.svg", "<not-an-image/>");
    wait("failed import", || reported.get() == 1);
    assert_eq!(saved(0, Some(OTHER)), alternate);
    assert_eq!(extra.child(), previous);

    // Reconnect before a failed replacement finishes. Its pending job
    // prevents the reconnect handler from restoring the previous player.
    {
        let active = board.active.borrow().clone();
        let other = active.wall.displays.borrow()[OTHER].clone();
        let primary = board.wallpaper_player(&board.canvas).unwrap();
        choose(Some(OTHER), "invalid-again.svg", "<not-an-image/>");
        active.bind_outputs(Some(FIRST.into()), vec![], false);
        assert!(other.player.borrow().is_none());
        attach(&board, &extra, false);
        // Exercise the reconnect request before the next main loop turn
        // regardless of the worker's speed relative to the idle handler.
        active.restore_visible_svg(&other);
        assert!(other.loading.borrow().is_some());
        assert!(board.wallpaper_player(&extra).is_none());
        wait("restore after failed replacement", || {
            reported.get() == 2 && board.wallpaper_player(&extra).is_some()
        });
        assert!(other.error.borrow().is_some());
        assert_eq!(other.prefs.borrow().imported, "second.svg");
        assert_eq!(saved(0, Some(OTHER)), alternate);
        assert!(Rc::ptr_eq(
            &primary,
            &board.wallpaper_player(&board.canvas).unwrap()
        ));
    }

    choose(Some(OTHER), "late.svg", scene);
    board.switch_workspace(19);
    attach(&board, &extra, false);
    crate::widgets::tests::settle();
    assert_eq!(saved(0, Some(OTHER)), alternate);
    assert!(config::open_wallpaper(19, Some(OTHER)).is_err());
    assert!(board.wallpaper_player(&extra).is_none());
    fs::remove_file(home.path().join("second.svg")).unwrap();
    board.switch_workspace(0);
    attach(&board, &extra, false);
    wait("restored private copies", || {
        board.wallpaper_player(&extra).is_some() && board.wallpaper_player(&board.canvas).is_some()
    });
    assert_eq!(board.active.borrow().wallpaper_name(), "shared.svg");
    assert_eq!(
        board.active.borrow().wall.displays.borrow()[OTHER]
            .prefs
            .borrow()
            .imported,
        "second.svg"
    );
    assert_eq!(reported.get(), 2);
    first.close();
    second.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_inherited_fit_and_last_consumer() {
    let _home = isolate(false);
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let extra = gtk::Overlay::new();
    attach(&board, &extra, false);
    let first = screen_window(&board.canvas);
    let second = screen_window(&extra);
    let active = board.active.borrow().clone();
    let main = active.wall.displays.borrow()[FIRST].clone();
    let other = active.wall.displays.borrow()[OTHER].clone();
    active.set_still(&main, Wallpaper::Night);
    board.use_preset("Northlight").unwrap();
    let snapshot_ready =
        || active.wall.shared.player.borrow().is_some() && !board.wallpaper_pending(&extra);
    wait("inherited SVG", snapshot_ready);
    let settings = editor(&board, 800, 600);
    combo(&settings, "wallpaper-output").set_active(Some(0));
    let rate_visible = || {
        crate::widgets::tests::descendants(settings.upcast_ref())
            .iter()
            .any(|w| w.is_mapped() && w.widget_name() == "wallpaper-rate")
    };
    assert!(!rate_visible(), "the default is a still on its only output");
    let frame = || {
        let child = extra.child().unwrap();
        let surface = cairo::ImageSurface::create(
            cairo::Format::Rgb24,
            child.allocated_width(),
            child.allocated_height(),
        )
        .unwrap();
        child.draw(&cairo::Context::new(&surface).unwrap());
        surface.take_data().unwrap().to_vec()
    };
    let cover = frame();
    active.change_playback(&active.wall.shared, |p| p.fit = Fit::Contain);
    // Reconcile this synthetic output the same way Outputs::queue(true)
    // handles actual layer surfaces after an idle-coalesced Fit change.
    active.bind_outputs(
        Some(FIRST.into()),
        vec![(Some(OTHER.into()), extra.clone())],
        true,
    );
    wait("updated inherited fit", snapshot_ready);
    assert!(
        cover != frame(),
        "the inherited snapshot still used the old fit"
    );
    let previous = Rc::downgrade(active.wall.shared.player.borrow().as_ref().unwrap());
    active.set_still(&other, Wallpaper::Plain);
    assert!(
        previous.upgrade().is_none(),
        "unused default kept a renderer"
    );
    assert_eq!(
        config::load::<Document>("wallpaper").shared.source,
        Source::Northlight
    );
    crate::widgets::tests::settle();
    combo(&settings, "wallpaper-output").set_active(Some(2));
    click(&settings, "wallpaper-use-default");
    wait("default reactivated from saved source", snapshot_ready);
    assert_eq!(active.wall.shared.prefs.borrow().playback.fit, Fit::Contain);
    assert!(board.wallpaper_player(&board.canvas).is_none());
    assert!(board.wallpaper_player(&extra).is_none());
    settings.close();
    second.close();
    first.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn wallpaper_duplicate_ids_and_missing_imports_are_isolated() {
    let _home = isolate(false);
    let failures = Rc::new(Cell::new(0));
    let missing = |name: &str| Preferences {
        imported: name.to_owned(),
        source: Source::Imported,
        ..Default::default()
    };
    let document = Document {
        shared: missing("shared.svg"),
        displays: BTreeMap::from([
            (
                FIRST.into(),
                Preferences {
                    still: Some(Wallpaper::Plain),
                    ..Default::default()
                },
            ),
            (OTHER.into(), missing("monitor.svg")),
        ]),
    };
    config::save("wallpaper", &document).unwrap();
    let board = Board::new(
        |_| {},
        glib::clone!(@strong failures => move |_|failures.set(failures.get()+1)),
    );
    let extra = gtk::Overlay::new();
    attach(&board, &extra, false);
    let active = board.active.borrow().clone();
    let shared = active.wall.shared.clone();
    let primary = active.wall.displays.borrow()[FIRST].clone();
    let other = active.wall.displays.borrow()[OTHER].clone();
    wait("missing display import", || other.error.borrow().is_some());
    assert_eq!(
        failures.get(),
        1,
        "unused default should not load at startup"
    );
    assert!(shared.loading.borrow().is_none());
    assert!(shared.error.borrow().is_none());
    assert_eq!(active.wallpaper_name(), "Plain");
    assert_eq!(active.picture_name(&other), "Dusk");
    active.set_still(&primary, Wallpaper::Night);
    let saved = || config::load::<Document>("wallpaper");
    assert_eq!(saved().displays[OTHER].source, Source::Imported);
    // Both monitors now claim FIRST. Neither should get its override.
    active.bind_outputs(
        Some(FIRST.into()),
        vec![(Some(FIRST.into()), extra.clone())],
        false,
    );
    for screen in active.wall.screens.borrow().iter() {
        assert!(screen.port.is_none());
        assert!(Rc::ptr_eq(&active.wall.selected(screen), &shared));
    }
    wait("now-visible default import", || {
        shared.error.borrow().is_some()
    });
    assert_eq!(failures.get(), 2);
    attach(&board, &extra, true);
    active.set_still(&primary, Wallpaper::Plain);
    let after = saved();
    assert_eq!(after.shared.source, Source::Imported);
    assert_eq!(after.shared.imported, "shared.svg");
    assert_eq!(after.displays[OTHER].source, Source::Imported);
    assert_eq!(after.displays[FIRST].still, Some(Wallpaper::Plain));
    // Selecting the already visible fallback is also an explicit choice.
    active.set_still(&other, Wallpaper::Dusk);
    assert_eq!(saved().displays[OTHER].source, Source::Still);
    assert_eq!(saved().shared.source, Source::Imported);
}
