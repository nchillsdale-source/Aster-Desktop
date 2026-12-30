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
    while board.animation_state().is_none() || board.active.borrow().wall.loading.borrow().is_some()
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
    assert!(board.active.borrow().wall.loading.borrow().is_some());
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
        board
            .active
            .borrow()
            .load_svg(Source::Imported, Some(path.clone()), || {});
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
    let old_player = Rc::downgrade(board.active.borrow().wall.player.borrow().as_ref().unwrap());

    // Queue another import, then leave before the main loop dispatches it.
    // Its callback must neither write a file nor mount a player on project 9.
    let late = home.path().join("late.svg");
    fs::write(&late, &project).unwrap();
    board
        .active
        .borrow()
        .load_svg(Source::Imported, Some(late), || panic!("stale import"));
    board.switch_workspace(9);
    assert!(old_player.upgrade().is_none(), "old frame clock must stop");
    assert!(board.animation_state().is_none());
    assert!(!project_svg.exists());
    choose("Project.svg", &project);
    board.active.borrow().change_playback(|playback| {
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
    let playback = board.active.borrow().wall.prefs.borrow().playback;
    assert_eq!(playback.fit, Fit::Contain);
    assert_eq!(playback.fps, 20);
    board.switch_workspace(0);
    wait_for_player(&board);
    assert_eq!(board.active.borrow().wallpaper_name(), "Home.svg");
    assert_eq!(
        board.active.borrow().wall.prefs.borrow().playback,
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
    assert_eq!(board.active.borrow().wall.prefs.borrow().playback, playback);
    assert_eq!(fs::read_to_string(project_svg).unwrap(), project);
    window.close();
}
