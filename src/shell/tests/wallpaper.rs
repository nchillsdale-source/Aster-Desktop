//! End-to-end gallery, import and playback checks.
use super::*;

pub(super) fn readout(shell: &Shell) -> String {
    all_widgets(shell)
        .into_iter()
        .find(|w| w.widget_name() == "wallpaper-rate" && w.is_mapped())
        .expect("live wallpaper readout")
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .to_string()
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn svg_wallpaper() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/svg-profile");
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1280, 800);
    let shell = Shell::build(&window, nested);
    window.show_all();
    pump(360);
    assert!(shell.board.animation_state().is_none());
    click(&shell, "Widgets");
    click(&shell, "Change wallpaper");
    click(&shell, "Northlight");
    pump(1550);
    let state = || {
        shell
            .board
            .animation_state()
            .expect("animation player mounted")
    };
    assert!(state().0 > 0.15 && state().1);
    let rate = readout(&shell);
    assert!(
        rate.contains(" fps · "),
        "expected live measurement, got {rate}"
    );
    screenshot(&shell, "wallpaper-settings");
    click(&shell, "20 fps");
    click(&shell, "Contain");
    click(&shell, "Pause animation");
    pump(220);
    let paused = state();
    assert_eq!(readout(&shell), "Paused");
    assert!(!paused.1, "paused wallpaper has no pending ticks");
    pump(300);
    assert_eq!(paused, state());
    click(&shell, "Cover");
    click(&shell, "Resume animation");
    pump(350);
    assert!(state().0 > paused.0);
    click(&shell, "Done");
    assert!(!shell.has_popup());
    screenshot(&shell, "northlight");
    if !nested {
        window.resize(790, 570);
        pump(380);
        assert!(state().0 > paused.0);
        window.resize(1280, 800);
        pump(210);
    }
    let home = glib::home_dir();
    let path = home.join("Drift.svg");
    let invalid = home.join("Invalid.svg");
    let example = include_str!("../../../examples/drift.svg");
    std::fs::write(&path, example).unwrap();
    std::fs::write(&invalid, "<svg><script>window.close()</script></svg>").unwrap();
    click(&shell, "Widgets");
    click(&shell, "Change wallpaper");
    click(&shell, "Choose SVG…");
    assert!(named(&shell, "aster-file-picker").is_some());
    press(&shell, Mod::empty(), key::Escape);
    assert!(named(&shell, "aster-file-picker").is_none());
    assert!(shell.controls().action_group("aster-picker").is_none());
    let choose = |path: &Path, inspect: bool| {
        click(&shell, "Choose SVG…");
        pump(240);
        let picker = all_widgets(&shell)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
            .expect("embedded picker");
        assert_eq!(picker.toplevel(), Some(shell.controls().clone().upcast()));
        assert!(picker.set_filename(path));
        pump(320);
        assert_eq!(picker.filename().as_deref(), Some(path));
        if inspect {
            screenshot(&shell, "wallpaper-import");
        }
        click(&shell, "Use wallpaper");
        pump(320);
    };
    choose(&path, true);
    let saved_path = crate::config::directory().join("wallpaper.svg");
    assert_eq!(std::fs::read_to_string(&saved_path).unwrap(), example);
    std::fs::remove_file(&path).unwrap();
    assert!(state().0 > 0.);
    let saved = || crate::config::load::<serde_json::Value>("wallpaper");
    assert_eq!(saved()["playback"]["fps"], 20);
    assert_eq!(saved()["source"], "imported");
    choose(&invalid, false);
    assert_eq!(std::fs::read_to_string(&saved_path).unwrap(), example);
    assert_eq!(saved()["source"], "imported");
    assert!(state().0 > 0.);
    click(&shell, "Night");
    assert!(shell.board.animation_state().is_none());
    click(&shell, "Use saved SVG");
    pump(340);
    assert!(state().0 > 0.);
    click(&shell, "Pause animation");
    click(&shell, "Done");
    assert_eq!(saved()["playback"]["paused"], true);
    let board = Board::new(|_| {}, |msg| panic!("startup failed: {msg}"));
    pump(330);
    assert_eq!(board.animation_state(), Some((0., false)));
    window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn vector_interpolation_and_finite_stop() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/shape-wallpaper");
    gtk::init().unwrap();
    crate::install_styles();
    // Shape and color changes exercise the general renderer. Keep the old
    // 12 fps profile format, predating the optional smoothing preference.
    crate::config::save(
        "wallpaper",
        &serde_json::json!({
            "source":"imported","imported":"Sky.svg","playback":{"fps":12}
        }),
    )
    .unwrap();
    crate::config::write_bytes(
        &crate::config::directory().join("wallpaper.svg"),
        br##"
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360">
      <rect width="640" height="360" fill="#0c1425">
        <animate attributeName="fill" values="#10223e;#2577aa" dur="2s" fill="freeze"/>
      </rect>
      <path fill="#57ccbc" d="M0 300 Q200 120 640 180 L640 360 H0 Z">
        <animate attributeName="d" dur="2s" fill="freeze"
          values="M0 300 Q200 120 640 180 L640 360 H0 Z;M0 150 Q300 300 640 125 L640 360 H0 Z"/>
      </path>
    </svg>"##,
    )
    .unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(960, 640);
    let shell = Shell::build(
        &window,
        env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic"),
    );
    window.show_all();
    pump(400);
    let mut steps = Vec::new();
    for _ in 0..75 {
        pump(12);
        let (time, running) = shell.board.animation_state().unwrap();
        if running && steps.last() != Some(&time) {
            steps.push(time);
        }
    }
    assert!(steps.len() > 13, "smooth steps at 12 fps: {steps:?}");
    assert!(steps.windows(2).all(|s| s[1] > s[0]));
    pump(1150);
    let (last, running) = shell.board.animation_state().unwrap();
    assert!(
        last == 2. && !running,
        "finite animation must stop after its last frame (time {last:?}, running {running})"
    );
    click(&shell, "Widgets");
    click(&shell, "Change wallpaper");
    pump(120);
    assert_eq!(readout(&shell), "Finished");
    assert_eq!(shell.board.animation_state(), Some((2., false)));
    window.close();
}
