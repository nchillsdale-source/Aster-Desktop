//! Run only inside a disposable display with the fixture's fake sensors.
use super::*;
use crate::config;

fn check(shell: &Shell, name: &str) -> gtk::CheckButton {
    named(shell, name).unwrap().downcast().unwrap()
}

fn hud() -> Option<gtk::Widget> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter(|w| w.is_mapped())
        .flat_map(|w| tree(&w))
        .find(|w| w.is_mapped() && w.widget_name() == "performance-overlay")
}

fn value(root: &gtk::Widget, name: &str) -> String {
    tree(root)
        .into_iter()
        .filter(|w| w.is_mapped() && w.widget_name() == name)
        .find_map(|w| w.downcast::<gtk::Label>().ok())
        .map_or_else(String::new, |l| l.text().into())
}

fn snapshot(root: &gtk::Widget, name: &str) {
    pump(180);
    let width = root.allocated_width();
    let height = root.allocated_height();
    assert!(
        (100..450).contains(&width) && (50..350).contains(&height),
        "{width}×{height}"
    );
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    root.draw(&cr);
    drop(cr);
    let mut file = File::create(Path::new("/case/results").join(format!("{name}.png"))).unwrap();
    image.write_to_png(&mut file).unwrap();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] gaming_controls"]
fn gaming_controls() {
    let shell = private_shell("gaming-controls");
    shell.board.use_preset("Northlight").unwrap();
    let running = || {
        shell
            .board
            .animation_state()
            .is_some_and(|(_, playing)| playing)
    };
    until("animated wallpaper", running);
    let wall = config::directory().join("wallpaper.json");
    let original = std::fs::read(&wall).unwrap();
    let file = config::directory().join("gaming.json");
    shell.show_setting("gaming");
    pump(220);
    let mode = check(&shell, "gaming-mode");
    let overlay = check(&shell, "gaming-overlay");
    assert!(!file.exists() && !mode.is_active() && !overlay.is_active() && hud().is_none());
    assert!(mode
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Super+Shift+G"));
    assert!(overlay
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Super+Shift+O"));
    assert_eq!(
        check(&shell, "gaming-fullscreen").is_sensitive(),
        shell.taskbar().windows().supported()
    );
    mode.grab_focus();
    assert!(mode.is_focus());
    screenshot(&shell, "gaming-settings");
    let chord = Mod::SUPER_MASK | Mod::SHIFT_MASK;
    press(&shell, chord, key::g);
    assert!(mode.is_active() && !running());
    assert!(!shell.notifications.silent());
    shell.notifications.set_silent(true);
    press(&shell, chord, key::o);
    until("non-interactive overlay", || hud().is_some());
    let root = hud().unwrap();
    assert!(overlay.is_active());
    assert!(!root.can_focus());
    if shell.nested {
        let host = root.toplevel().unwrap().downcast::<gtk::Window>().unwrap();
        assert!(!host.accepts_focus());
    } else {
        assert!(shell.stage.is_overlay_pass_through(&root));
    }
    until("hardware fixture", || {
        value(&root, "gaming-value-cpu").contains("23%")
    });
    assert!(value(&root, "gaming-value-gpu").contains("42 °C"));
    assert_eq!(value(&root, "gaming-value-vram"), "3.0 / 8.0 GiB");
    snapshot(&root, "gaming-detailed");
    let detailed = root.allocated_height();
    assert!(!file.exists(), "session toggles must not persist");
    click(&shell, "gaming-compact");
    assert!(value(&root, "gaming-value-cpu").is_empty());
    let corner = named(&shell, "gaming-corner")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    corner.set_active(Some(3));
    snapshot(&root, "gaming-compact");
    assert!(
        root.allocated_height() + 45 < detailed,
        "the layer must shrink with its contents"
    );
    let prefs: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(prefs["corner"], "bottom_right");
    assert_eq!(prefs["compact"], true);
    // A hidden reading may be minutes old. Before dispatching another
    // GTK event the expanded panel must already show blank readings.
    let compact = check(&shell, "gaming-compact");
    compact.set_active(false);
    for sensor in ["cpu", "gpu", "vram"] {
        assert!(value(&root, &format!("gaming-value-{sensor}")).starts_with('—'));
    }
    until("fresh reading after expansion", || {
        value(&root, "gaming-value-vram") == "3.0 / 8.0 GiB"
    });
    compact.set_active(true);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    click(&shell, "gaming-compact");
    assert!(check(&shell, "gaming-compact").is_active());
    assert!(value(&root, "gaming-value-cpu").is_empty());
    corner.set_active(Some(0));
    assert_eq!(
        corner.active(),
        Some(3),
        "a failed save must restore the corner"
    );
    shell.hide_performance_overlay();
    pump(120);
    assert!(!overlay.is_active() && hud().is_none());

    shell.close();
    pump(170);
    shell.notifications.set_silent(false);
    shell.notifications.calendar("Playing", "Reminder", false);
    pump(160);
    assert!(shell.unread.get() > 0);
    assert!(named(&shell, "notification-banner").is_none());
    shell.notifications.set_silent(true);
    press(&shell, chord, key::g);
    until("wallpaper resumed", running);
    assert!(shell.notifications.silent());
    shell.notifications.set_silent(false);
    shell.notifications.calendar("Finished", "Reminder", false);
    until("new banner after gaming", || {
        named(&shell, "notification-banner").is_some()
    });
    assert_eq!(original, std::fs::read(wall).unwrap());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested gaming_fullscreen"]
fn gaming_fullscreen() {
    let shell = private_shell("gaming-fullscreen");
    shell.show_setting("gaming");
    pump(180);
    let automatic = check(&shell, "gaming-fullscreen");
    if !shell.nested {
        assert!(!automatic.is_sensitive());
        shell.window.close();
        return;
    }
    assert!(automatic.is_sensitive());
    automatic.set_active(true);
    shell.close();
    pump(200);
    let game = gtk::Window::new(gtk::WindowType::Toplevel);
    game.set_title("Fullscreen trigger fixture");
    game.set_default_size(640, 400);
    game.show_all();
    game.maximize();
    pump(325);
    assert!(!shell.gaming_active());
    game.fullscreen();
    until("focused fullscreen trigger", || shell.gaming_active());
    shell.toggle_performance_overlay();
    until("overlay without focus change", || {
        hud().is_some() && game.is_active()
    });
    assert!(shell.gaming_active());
    shell.toggle_gaming_mode();
    pump(240);
    assert!(game.is_active() && shell.toast.upgrade().is_some_and(|w| w.is_mapped()));
    assert!(
        !shell.gaming_active(),
        "manual Off must override automatic activation"
    );
    game.unfullscreen();
    pump(300);
    game.fullscreen();
    until("automatic activation on reentry", || shell.gaming_active());
    game.close();
    until("automatic release after close", || !shell.gaming_active());
    shell.window.close();
    pump(110);
    assert!(hud().is_none());
}

#[test]
#[ignore = "requires the isolated Aster capture seat"]
fn gaming_capture_lifecycle() {
    use crate::portals::{self, Mode};
    portals::enable_guest_capture();
    let shell = private_shell("gaming-capture");
    shell.toggle_performance_overlay();
    until("overlay before capture", || hud().is_some());
    for mode in [Mode::Photo, Mode::Video, Mode::Picture] {
        portals::open_capture(mode, |_| {}).unwrap();
        pump(160);
        assert!(hud().is_none());
        portals::stop();
        until("restore after cancelling the chooser", || hud().is_some());
    }
    portals::open_capture(Mode::Photo, |_| {}).unwrap();
    // The session-lock handler disables the overlay before revoking
    // capture. The observer must not bring it back during lock.
    shell.hide_performance_overlay();
    portals::stop();
    pump(250);
    assert!(hud().is_none());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] gaming_spanish"]
fn gaming_spanish() {
    let shell = private_shell("gaming-es");
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.show_setting("gaming");
    pump(210);
    let mode = check(&shell, "gaming-mode");
    assert_eq!(
        mode.accessible().unwrap().name().as_deref(),
        Some("Modo de juego")
    );
    mode.grab_focus();
    screenshot(&shell, "gaming-es-compact");
    let corner = named(&shell, "gaming-corner").unwrap();
    corner.grab_focus();
    pump(200);
    assert!(
        corner.is_focus()
            || shell
                .focus_host()
                .focused_widget()
                .is_some_and(|f| f.is_ancestor(&corner))
    );
    screenshot(&shell, "gaming-es-corner");
    shell.toggle_performance_overlay();
    until("Spanish overlay", || hud().is_some());
    let root = hud().unwrap();
    until("warm overlay", || {
        !value(&root, "gaming-value-gpu").starts_with('—')
    });
    snapshot(&root, "gaming-es-hud");
    shell.toggle_performance_overlay();
    shell.window.close();
}
