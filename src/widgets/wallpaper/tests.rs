//! Exercise the asynchronous import path and real player lifetime with a
//! disposable config directory. No user-selected wallpaper is ever touched.
use super::*;
use crate::widgets::Board;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    time::{Duration, Instant},
};

fn wait_for_player(board: &Board) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while board.animation_state().is_none() {
        assert!(Instant::now() < deadline, "wallpaper did not load");
        gtk::main_iteration_do(false);
        std::thread::sleep(Duration::from_millis(3));
    }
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
    window.close();
}
