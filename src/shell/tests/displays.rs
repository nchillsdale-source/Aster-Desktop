//! These tests never target a user's display. The only writable compositor
//! is the private winit instance inside scripts/test-wayland's namespace.
use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

fn runtime() -> tempfile::TempDir {
    let outer = Path::new("/case/fixture/runtime");
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok(outer.to_str().unwrap())
    );
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(env::var("COSMIC_BACKEND").as_deref(), Ok("winit"));
    let display = env::var("WAYLAND_DISPLAY").unwrap();
    assert!(display.starts_with("wayland-") && !display.contains('/'));
    // The fixture starts COSMIC directly. Give the *same* local socket a
    // private runtime matching the packaged launcher, before GTK connects.
    let inner = tempfile::Builder::new()
        .prefix("aster.")
        .rand_bytes(8)
        .tempdir_in(outer)
        .unwrap();
    fs::set_permissions(inner.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::hard_link(outer.join(&display), inner.path().join(display)).unwrap();
    env::set_var("ASTER_HOST_RUNTIME_DIR", outer);
    env::set_var("XDG_RUNTIME_DIR", inner.path());
    env::set_var("ASTER_NESTED", "1");
    inner
}

fn scale(shell: &Shell, percent: &str) {
    let combo = named(shell, "display-scale")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    let index = match percent {
        "100%" => 0,
        "125%" => 3,
        _ => panic!("unknown scale"),
    };
    combo.set_active(Some(index));
    pump(85);
    assert!(button(shell, "display-apply").is_sensitive());
    click(shell, "display-apply");
    until("confirmation", || named(shell, "display-keep").is_some());
}

fn confirmed(shell: &Shell, percent: &str) {
    until("effective scale", || {
        named(shell, "display-scale")
            .and_then(|w| w.downcast::<gtk::ComboBoxText>().ok())
            .and_then(|c| c.active_text())
            .as_deref()
            == Some(percent)
    });
    assert!(!button(shell, "display-apply").is_sensitive());
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] display_controls_layout"]
fn display_controls_layout() {
    let cosmic = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let _private = cosmic.then(runtime);
    let shell = private_shell("display-controls");
    shell.show_setting("displays");
    pump(400);
    screenshot(&shell, "displays");
    if !cosmic {
        assert!(named(&shell, "display-readonly").is_some());
        assert!(named(&shell, "display-geometry").is_some());
        assert!(named(&shell, "display-apply").is_none());
        click(&shell, "display-refresh");
        assert!(named(&shell, "display-apply").is_none());
        return;
    }
    confirmed(&shell, "100%");
    assert_eq!(crate::displays::connector(0).as_deref(), Some("WINIT-0"));
    assert!(named(&shell, "display-resolution").is_none());
    assert!(named(&shell, "display-enabled").is_none());
    scale(&shell, "125%");
    screenshot(&shell, "display-confirm");
    click(&shell, "display-revert");
    confirmed(&shell, "100%");
    scale(&shell, "125%");
    click(&shell, "display-keep");
    confirmed(&shell, "125%");
    // Confirm through a different helper connection, then close the page
    // while a new preview is live. This must cause an immediate rollback.
    shell.close();
    pump(140);
    shell.show_setting("displays");
    confirmed(&shell, "125%");
    scale(&shell, "100%");
    shell.close();
    pump(450);
    shell.show_setting("displays");
    confirmed(&shell, "125%");
    scale(&shell, "100%");
    click(&shell, "display-keep");
    confirmed(&shell, "100%");
    shell.close();
    crate::displays::shutdown();
}

#[test]
#[ignore = "scripts/test-wayland --cosmic display_controls_timeout"]
fn display_controls_timeout() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    let _private = runtime();
    let shell = private_shell("display-timeout");
    shell.show_setting("displays");
    confirmed(&shell, "100%");
    scale(&shell, "125%");
    // Deliberately block GLib longer than the timer. The independent
    // helper must have reverted before an overdue Keep could take effect.
    std::thread::sleep(Duration::from_millis(15_500));
    button(&shell, "display-keep").clicked();
    confirmed(&shell, "100%");
    shell.close();
    pump(250);
    shell.show_setting("displays");
    confirmed(&shell, "100%");
    shell.close();
    crate::displays::shutdown();
}

#[test]
#[ignore = "scripts/test-wayland display_controls_multiple"]
fn display_controls_multiple() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("kwin") {
        return;
    }
    let shell = private_shell("display-multiple");
    shell.show_setting("displays");
    pump(200);
    let detail = named(&shell, "settings-page-displays")
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    for child in detail.children() {
        detail.remove(&child);
    }
    let sample = crate::displays::sample_panel();
    detail.pack_start(&sample, true, true, 0);
    detail.show_all();
    pump(200);
    let combo = |id| {
        named(&shell, id)
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    assert_eq!(
        combo("display-primary").active_text().as_deref(),
        Some("Automatic")
    );
    assert_eq!(
        combo("display-refresh-rate").active_text().as_deref(),
        Some("59.94 Hz")
    );
    combo("display-refresh-rate").set_active(Some(1));
    pump(50);
    assert_eq!(
        combo("display-refresh-rate").active_text().as_deref(),
        Some("60 Hz")
    );
    assert!(!combo("display-primary").is_sensitive());
    assert!(button(&shell, "display-apply").is_sensitive());
    combo("display-rotation").set_active(Some(1));
    pump(100);
    let changes = named(&shell, "display-changes")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(changes.text().contains("60 Hz") && changes.text().contains("90° left"));
    assert!(changes.text().contains("DP-2") && changes.text().contains("Position 1080, 0"));
    assert!(button(&shell, "display-apply").is_sensitive());
    screenshot(&shell, "display-multiple-fixture");
    click(&shell, "display-reset");
    assert!(named(&shell, "display-changes").is_none());
    assert!(!button(&shell, "display-apply").is_sensitive());
    assert_eq!(
        combo("display-rotation").active_text().as_deref(),
        Some("Normal")
    );
    combo("display-resolution").set_active(Some(1));
    pump(60);
    assert_eq!(
        combo("display-resolution").active_text().as_deref(),
        Some("1280 × 720")
    );
    combo("display-select").set_active(Some(1));
    pump(60);
    let enable = || {
        named(&shell, "display-enabled")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    enable().set_active(false);
    pump(60);
    assert!(named(&shell, "display-scale").is_none());
    enable().set_active(true);
    pump(60);
    assert!(named(&shell, "display-scale").is_some());
    click(&shell, "display-reset");
    assert!(!button(&shell, "display-apply").is_sensitive());
    assert!(combo("display-primary").is_sensitive());
    shell.close();

    // At the minimum Settings frame, scrolling a rotated two-monitor
    // diagram should move the diagram alone. Actions stay on screen.
    pump(80);
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.window.resize(760, 560);
    pump(160);
    shell.show_setting("displays");
    pump(180);
    let detail = named(&shell, "settings-page-displays")
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    for child in detail.children() {
        detail.remove(&child);
    }
    let sample = crate::displays::sample_panel();
    detail.pack_start(&sample, true, true, 0);
    detail.show_all();
    pump(175);
    combo("display-rotation").set_active(Some(1));
    pump(130);
    let scroller = named(&shell, "display-content")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let before = button(&shell, "display-apply")
        .translate_coordinates(&detail, 0, 0)
        .unwrap();
    let adjustment = scroller.vadjustment();
    adjustment.set_value(adjustment.upper());
    pump(100);
    screenshot(&shell, "display-compact-fixture");
    assert!(!scroller.hscrollbar().unwrap().is_mapped());
    let apply = button(&shell, "display-apply");
    let (x, y) = apply.translate_coordinates(&detail, 0, 0).unwrap();
    assert_eq!((x, y), before, "Scrolling moved the display actions");
    assert!(x > 0 && x + apply.allocated_width() <= detail.allocated_width());
    assert!(y > 0 && y + apply.allocated_height() <= detail.allocated_height());
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] display_controls_keyboard"]
fn display_controls_keyboard() {
    // A set_active() unit test doesn't traverse GTK's popup menu. Use a
    // real seat to reproduce Down + Return during a native dropdown.
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    env::set_var("G_DEBUG", "fatal-criticals");
    let cosmic = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let _private = cosmic.then(runtime);
    let shell = private_shell("display-keyboard");
    if !cosmic {
        shell.window.fullscreen();
        pump(330);
    }
    shell.show_setting("displays");
    pump(280);
    if !cosmic {
        let detail = named(&shell, "settings-page-displays")
            .unwrap()
            .downcast::<gtk::Box>()
            .unwrap();
        for child in detail.children() {
            detail.remove(&child);
        }
        let sample = crate::displays::sample_panel();
        detail.pack_start(&sample, true, true, 0);
        detail.show_all();
    }
    confirmed(&shell, "100%");
    pump(165);
    let combo = named(&shell, "display-scale")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    let (x, y) = combo
        .translate_coordinates(
            shell.controls(),
            combo.allocated_width() / 2,
            combo.allocated_height() / 2,
        )
        .unwrap();
    assert!((0..1600).contains(&x) && (0..1000).contains(&y));
    fs::write(
        "/case/fixture/runtime/aster-window-point",
        format!("{x} {y}"),
    )
    .unwrap();
    let event = |action: u8| {
        fs::write(env::var("ASTER_TEST_PULSE").unwrap(), [action]).unwrap();
    };
    // A quick click opens the menu. Holding the button over a popup
    // starts drag-selection instead, particularly under software rendering.
    event(b':');
    pump(160);
    event(b'b');
    pump(35);
    event(b'u');
    until("visible native scale menu", || combo.is_popup_shown());
    pump(200);
    event(b'd');
    pump(125);
    event(b'r');
    until("committed scale selection", || !combo.is_mapped());
    let scale = named(&shell, "display-scale")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(scale.active_text().as_deref(), Some("110%"));
    pump(80);
    assert!(
        shell
            .controls()
            .focused_widget()
            .is_some_and(|w| w == *scale.upcast_ref::<gtk::Widget>() || w.is_ancestor(&scale)),
        "Scale dropdown lost focus after selection"
    );
    assert!(button(&shell, "display-apply").is_sensitive());
    click(&shell, "display-reset");
    confirmed(&shell, "100%");
    shell.close();
    crate::displays::shutdown();
}
