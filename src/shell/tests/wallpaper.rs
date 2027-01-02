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

fn compact_gallery(shell: &Shell) {
    crate::config::save(
        "widgets-window",
        &serde_json::json!({"width": 484, "height": 548}),
    )
    .unwrap();
    click(shell, "Widgets");
    click(shell, "Change Wallpaper");
    pump(100);
}

#[test]
#[ignore = "scripts/test-wayland [--nested] synchronized_wallpaper_editors"]
fn synchronized_wallpaper_editors() {
    let shell = private_shell("synchronized-wallpaper");
    shell.show(Page::Widgets(None));
    pump(150);
    let name = named(&shell, "widget-wallpaper-name")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(name.text(), "Dusk");
    shell.show_setting("wallpaper");
    pump(150);
    click(&shell, "Night");
    assert_eq!(name.text(), "Night");
    click(&shell, "Northlight");
    until("scene and library label", || {
        name.text() == "Northlight" && named(&shell, "wallpaper-rate").is_some()
    });

    let toggle = |title| {
        button(&shell, title)
            .downcast::<gtk::ToggleButton>()
            .unwrap()
    };
    let fit = toggle("Contain");
    let rate = toggle("20 fps");
    let smooth = toggle("Smooth Motion Between Frames");
    let pause = button(&shell, "Pause Animation");
    assert!(!fit.is_active() && !rate.is_active() && smooth.is_active());
    shell.show(Page::Widgets(None));
    pump(150);
    click(&shell, "Change Wallpaper");
    let other = button(&shell, "Pause Animation");
    assert_ne!(pause, other);
    click(&shell, "Contain");
    click(&shell, "20 fps");
    click(&shell, "Smooth Motion Between Frames");
    other.grab_focus();
    click(&shell, "Pause Animation");
    // Inspect the same controls before reactivating Settings. A rebuild
    // or a refresh on remap alone would leave these references stale.
    assert!(fit.is_active() && rate.is_active() && !smooth.is_active());
    assert_eq!(pause.label().as_deref(), Some("Resume Animation"));
    assert!(other.is_mapped() && other.is_focus());

    shell.show(Page::Settings);
    pump(150);
    assert_eq!(button(&shell, "Resume Animation"), pause);
    click(&shell, "Resume Animation");
    assert_eq!(other.label().as_deref(), Some("Pause Animation"));
    assert_eq!(
        crate::config::load::<serde_json::Value>("wallpaper")["playback"]["paused"],
        false
    );
    shell.show(Page::Widgets(None));
    pump(150);
    let old = other.downgrade();
    drop(other);
    click(&shell, "wallpaper-back");
    until("old playback controls released", || old.upgrade().is_none());
    shell.window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn gallery_resizes() {
    let shell = private_shell("scene-layout");
    let rows = || {
        let view = named(&shell, "wallpaper-scenes").unwrap();
        let y = |name| {
            let tile = button(&shell, name);
            let (x, y) = tile.translate_coordinates(&view, 0, 0).unwrap();
            assert!(x >= 0 && x + tile.allocated_width() <= view.allocated_width());
            assert!(y >= 0 && y + tile.allocated_height() <= view.allocated_height());
            let art = tree(&tile)
                .into_iter()
                .find(|w| w.is::<gtk::DrawingArea>())
                .unwrap();
            let expected_height = art.allocated_width() * 144 / 344;
            assert!((art.allocated_height() - expected_height).abs() <= 1);
            y
        };
        let first = y("Northlight");
        assert_eq!(first, y("Emberfall"));
        let last = y("Starveil");
        assert_eq!(last, y("Tidelight"));
        if first == last {
            1
        } else {
            2
        }
    };

    // Visiting the page needs no player or user-profile SVG. The narrow
    // Widgets window reflows the same tiles when maximized and restored.
    compact_gallery(&shell);
    assert_eq!(rows(), 2);
    assert!(shell.board.animation_state().is_none());
    click(&shell, "frame-maximize");
    pump(120);
    assert_eq!(rows(), 1);
    click(&shell, "frame-maximize");
    pump(120);
    assert_eq!(rows(), 2);

    assert!(shell.board.animation_state().is_none());
    shell.window.close();
}

#[test]
#[ignore = "private virtual Wayland display"]
fn maximized_gallery_uses_native_posters() {
    let shell = private_shell_at("maximized-gallery", 3440, 1440);
    shell.show_setting("wallpaper");
    pump(180);
    let art_size = |name| {
        let art = tree(&button(&shell, name))
            .into_iter()
            .find(|w| w.is::<gtk::DrawingArea>())
            .unwrap();
        (art.allocated_width(), art.allocated_height())
    };
    // Gallery heights are requested from an idle callback after the
    // column width is known. Never compare the placeholder allocation
    // with a fully rendered poster after restoring the window.
    until("initial poster aspect ratio", || {
        let (w, h) = art_size("Sunspoke");
        w > 1 && h > 1 && (h - w * 144 / 344).abs() <= 1
    });
    let before = art_size("Sunspoke");
    click(&shell, "frame-maximize");
    pump(240);
    for name in [
        "Jellylight",
        "Cindergrove",
        "Prismflow",
        "Sunspoke",
        "Overtone",
        "Umbra",
    ] {
        let (w, h) = art_size(name);
        let scale = button(&shell, name).scale_factor();
        assert!(
            w > 0 && w * scale <= 688 && h > 0 && h * scale <= 288,
            "{name} poster is {w} × {h} at {scale}×"
        );
        assert!((h - w * 144 / 344).abs() <= 1);
    }
    assert!(shell.board.animation_state().is_none());
    screenshot(&shell, "maximized-gallery");
    click(&shell, "frame-maximize");
    until("restored gallery allocation", || {
        art_size("Sunspoke") == before
    });
    assert_eq!(before, art_size("Sunspoke"));
    shell.window.close();
}

#[test]
#[ignore = "private virtual Wayland display"]
fn ultrawide_gallery() {
    let shell = private_shell("ultrawide-gallery");
    shell.show_setting("wallpaper");
    pump(150);
    for (name, animated) in [
        ("Jellylight", true),
        ("Sunspoke", false),
        ("Cindergrove", true),
        ("Umbra", false),
        ("Prismflow", true),
        ("Overtone", false),
    ] {
        let section = if animated {
            "wallpaper-scenes"
        } else {
            "wallpaper-stills"
        };
        assert!(button(&shell, name).is_ancestor(&named(&shell, section).unwrap()));
        button(&shell, name).grab_focus();
        click(&shell, name);
        until(name, || {
            named(&shell, name)
                .is_some_and(|tile| tile.style_context().has_class("wallpaper-selected"))
        });
        until("selected wallpaper has focus", || {
            button(&shell, name).is_focus()
        });
        let saved = crate::config::load::<serde_json::Value>("wallpaper");
        assert_eq!(saved["source"], name.to_ascii_lowercase());
        assert_eq!(named(&shell, "wallpaper-rate").is_some(), animated);
        assert!(button(&shell, "Contain").is_sensitive());
        if animated {
            assert!(button(&shell, "Pause Animation").is_sensitive());
        }
        if name == "Jellylight" || name == "Umbra" {
            pump(150);
            screenshot(&shell, &format!("gallery-{}", name.to_ascii_lowercase()));
        }
    }
    shell.window.close();
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn gallery_scenes() {
    use crate::config;
    let shell = private_shell("scene-gallery");
    let saved = || config::load::<serde_json::Value>("wallpaper");
    let select = |name: &str| {
        click(&shell, name);
        until(name, || {
            named(&shell, name)
                .is_some_and(|button| button.style_context().has_class("wallpaper-selected"))
        });
        assert_eq!(saved()["source"], name.to_ascii_lowercase());
        assert!(shell.board.animation_state().is_some());
    };
    compact_gallery(&shell);
    screenshot(&shell, "wallpaper-gallery-compact");
    select("Emberfall");
    click(&shell, "Done");
    screenshot(&shell, "emberfall");
    click(&shell, "Widgets");
    click(&shell, "Change Wallpaper");
    click(&shell, "Contain");
    click(&shell, "20 fps");
    click(&shell, "Pause Animation");
    select("Tidelight");
    assert_eq!(shell.board.animation_state(), Some((0., false)));
    assert_eq!(saved()["playback"]["fit"], "contain");
    assert_eq!(saved()["playback"]["fps"], 20);
    click(&shell, "Cover");
    click(&shell, "Done");
    screenshot(&shell, "tidelight");

    // The Settings search suggests the same gallery from a scene name.
    // Its current selection and playback controls survive a change of page.
    shell.show(Page::Settings);
    pump(140);
    let search = named(&shell, "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("Starveil");
    assert!(named(&shell, "settings-nav-wallpaper").is_some());
    search.emit_activate();
    search.set_text("");
    pump(150);
    assert!(button(&shell, "Tidelight")
        .style_context()
        .has_class("wallpaper-selected"));
    select("Starveil");
    until("paused readout", || readout(&shell) == "Paused");
    click(&shell, "Sync");
    click(&shell, "Resume Animation");
    until("scene playing", || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, running)| running && t > 0.)
    });
    until("live frame rate", || readout(&shell).contains(" fps · "));
    screenshot(&shell, "wallpaper-gallery");
    click(&shell, "settings-close");
    screenshot(&shell, "starveil");
    assert!(!config::directory().join("wallpaper.svg").exists());
    shell.window.close();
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
    click(&shell, "Change Wallpaper");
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
    click(&shell, "Pause Animation");
    pump(220);
    let paused = state();
    assert_eq!(readout(&shell), "Paused");
    assert!(!paused.1, "paused wallpaper has no pending ticks");
    pump(300);
    assert_eq!(paused, state());
    click(&shell, "Cover");
    click(&shell, "Resume Animation");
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
    click(&shell, "Change Wallpaper");
    click(&shell, "Choose SVG…");
    assert!(named(&shell, "aster-file-picker").is_some());
    press(&shell, Mod::empty(), key::Escape);
    assert!(named(&shell, "aster-file-picker").is_none());
    assert!(shell.picker_actions().is_none());
    let choose = |path: &Path, inspect: bool| {
        click(&shell, "Choose SVG…");
        pump(240);
        let picker = all_widgets(&shell)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::FileChooserWidget>().ok())
            .expect("embedded picker");
        assert_eq!(picker.toplevel(), Some(shell.focus_host().upcast()));
        assert!(picker.set_filename(path));
        pump(320);
        assert_eq!(picker.filename().as_deref(), Some(path));
        if inspect {
            screenshot(&shell, "wallpaper-import");
        }
        click(&shell, "Use Wallpaper");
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
    let original = button(&shell, "Emberfall");
    original.clicked();
    assert!(original.is_mapped() && !original.is_sensitive());
    assert!(button(&shell, "wallpaper-back").is_sensitive());
    assert!(button(&shell, "wallpaper-done").is_sensitive());
    until("built-in scene", || !original.is_mapped());
    assert_eq!(saved()["source"], "emberfall");
    assert_eq!(std::fs::read_to_string(&saved_path).unwrap(), example);
    click(&shell, "Night");
    assert!(shell.board.animation_state().is_none());
    click(&shell, "Use Saved SVG");
    pump(340);
    assert!(state().0 > 0.);
    click(&shell, "Pause Animation");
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
    click(&shell, "Change Wallpaper");
    pump(120);
    assert_eq!(readout(&shell), "Finished");
    assert_eq!(shell.board.animation_state(), Some((2., false)));
    window.close();
}

#[test]
#[ignore = "scripts/test-wayland --cosmic fullscreen_background"]
fn fullscreen_background() {
    let shell = private_shell("fullscreen-wallpaper");
    shell.board.use_preset("Northlight").unwrap();
    let playing = || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, active)| t > 0. && active)
    };
    until("initial playback", playing);
    let file = crate::config::directory().join("wallpaper.json");
    let original = std::fs::read(&file).unwrap();
    let app = gtk::Window::new(gtk::WindowType::Toplevel);
    app.set_default_size(650, 380);
    app.set_title("Fullscreen test client");
    app.show_all();
    app.maximize();
    pump(280);
    assert!(playing(), "a maximized window can still show wallpaper");
    app.fullscreen();
    if !shell.nested {
        pump(300);
        assert!(
            playing(),
            "never inspect host windows in the Plasma preview"
        );
        app.close();
        return;
    }
    until("background tick removed", || !playing());
    let still = shell.board.animation_state().unwrap();
    pump(320);
    assert_eq!(shell.board.animation_state(), Some(still));
    app.unfullscreen();
    until("continuous resume", || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, on)| on && t > still.0)
    });
    assert_eq!(original, std::fs::read(&file).unwrap());

    // Closing the covering window and changing scenes while it is up
    // exercise different paths from an ordinary fullscreen toggle.
    app.fullscreen();
    until("second automatic pause", || !playing());
    shell.board.use_preset("Tidelight").unwrap();
    until("new wallpaper loaded behind app", || {
        let prefs: serde_json::Value = crate::config::load("wallpaper");
        prefs["source"] == "tidelight" && shell.board.animation_state().is_some_and(|(_, on)| !on)
    });
    app.close();
    until("new scene resumes after window closes", playing);
}
