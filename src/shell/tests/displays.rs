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

fn prompt(shell: &Shell) -> Option<gtk::Window> {
    let parent = shell.focus_host();
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| {
            w.is_mapped()
                && w.is_sensitive()
                && w.widget_name() == "display-confirm"
                && w.transient_for().as_ref() == Some(&parent)
        })
}

#[track_caller]
fn action(dialog: &gtk::Window, name: &str) -> gtk::Button {
    tree(dialog)
        .into_iter()
        .find(|w| w.widget_name() == name && w.is_mapped())
        .and_then(|w| w.downcast().ok())
        .unwrap_or_else(|| panic!("Missing {name} in confirmation dialog"))
}

fn preview_scale(shell: &Shell, percent: &str) -> gtk::Window {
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
    // The selection is applied in an idle callback after GTK closes the
    // combo menu. A software-rendered scale change can occupy several
    // frames before that callback runs. Wait for this exact draft.
    until(&format!("enable Apply for {percent}"), || {
        named(shell, "display-scale")
            .and_then(|w| w.downcast::<gtk::ComboBoxText>().ok())
            .and_then(|c| c.active_text())
            .as_deref()
            == Some(percent)
            && named(shell, "display-apply").is_some_and(|b| b.is_sensitive())
    });
    click(shell, "display-apply");
    until("confirmation", || prompt(shell).is_some());
    pump(175);
    let dialog = prompt(shell).unwrap();
    assert!(dialog.is_modal() && dialog.must_destroy_with_parent());
    assert!(dialog.has_group() && dialog.group() == shell.focus_host().group());
    assert_eq!(dialog.accessible().unwrap().role(), gtk::atk::Role::Dialog);
    assert!(!named(shell, "display-scale").unwrap().is_sensitive());
    dialog
}

fn confirmed(shell: &Shell, percent: &str) {
    until(&format!("effective scale {percent}"), || {
        prompt(shell).is_none()
            && named(shell, "display-scale")
                .filter(|w| w.is_sensitive())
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
    assert!(named(&shell, "display-adaptive-sync").is_none());
    assert!(named(&shell, "display-adaptive-sync-info").is_some());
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
    // Query output color descriptions from an independent client. The final
    // info.done event destroys a resource, so it must follow initialization
    // of the new object. A second client also checks that the server survived.
    if Path::new("/usr/bin/wayland-info").is_file() {
        for _ in 0..2 {
            let query = std::process::Command::new("/usr/bin/wayland-info")
                .output()
                .unwrap();
            assert!(
                query.status.success(),
                "Output query failed: {}",
                String::from_utf8_lossy(&query.stderr)
            );
        }
    }
    assert!(named(&shell, "display-resolution").is_none());
    assert!(named(&shell, "display-enabled").is_none());
    let dialog = preview_scale(&shell, "125%");
    let preview = tree(&dialog)
        .into_iter()
        .find(|w| w.widget_name() == "display-preview-mode")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(preview.text().contains("Hz") && preview.text().contains("125%"));
    eprintln!(
        "dialog size {} × {}",
        dialog.allocated_width(),
        dialog.allocated_height()
    );
    ui::capture_widget(&dialog, "display-confirm");
    assert!(dialog.allocated_width() <= 500 && dialog.allocated_height() <= 320);
    assert!(action(&dialog, "display-revert").has_focus());
    for name in ["display-revert", "display-keep"] {
        assert!(action(&dialog, name).allocated_height() >= 44);
    }
    assert!(dialog.child_focus(gtk::DirectionType::TabForward));
    assert!(action(&dialog, "display-keep").has_focus());
    crate::displays::announce_virtual_layout(None);
    pump(150);
    action(&dialog, "display-revert").clicked();
    confirmed(&shell, "100%");
    assert!(!dialog.is_mapped());
    let precise = named(&shell, "display-scale-value")
        .unwrap()
        .downcast::<gtk::SpinButton>()
        .unwrap();
    precise.set_value(127.5);
    click(&shell, "display-apply");
    until("fractional scale preview", || prompt(&shell).is_some());
    action(&prompt(&shell).unwrap(), "display-keep").clicked();
    confirmed(&shell, "127.5%");
    let dialog = preview_scale(&shell, "100%");
    action(&dialog, "display-keep").clicked();
    confirmed(&shell, "100%");
    let dialog = preview_scale(&shell, "125%");
    // Some physical drivers send another display event during a successful
    // modeset. A new serial alone must not dismiss the original Keep prompt.
    crate::displays::announce_virtual_layout(None);
    pump(350);
    assert_eq!(prompt(&shell), Some(dialog.clone()));
    action(&dialog, "display-keep").clicked();
    confirmed(&shell, "125%");
    // Confirm through a different helper connection, then close the page
    // while a new preview is live. This must cause an immediate rollback.
    shell.close();
    pump(140);
    shell.show_setting("displays");
    confirmed(&shell, "125%");
    let dialog = preview_scale(&shell, "100%");
    dialog.close();
    confirmed(&shell, "125%");
    // A real change from another client must invalidate Keep and survive
    // rollback, even though all the output names are unchanged.
    let dialog = preview_scale(&shell, "100%");
    crate::displays::announce_virtual_layout(Some(1100));
    confirmed(&shell, "110%");
    assert!(!dialog.is_mapped());
    let dialog = preview_scale(&shell, "100%");
    shell.close();
    pump(450);
    assert!(!dialog.is_mapped());
    shell.show_setting("displays");
    confirmed(&shell, "110%");
    let dialog = preview_scale(&shell, "100%");
    action(&dialog, "display-keep").clicked();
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
    let dialog = preview_scale(&shell, "125%");
    // Deliberately block GLib longer than the timer. The independent
    // helper must have reverted before an overdue Keep could take effect.
    std::thread::sleep(Duration::from_secs(3));
    crate::displays::announce_virtual_layout(None);
    std::thread::sleep(Duration::from_millis(12_500));
    action(&dialog, "display-keep").clicked();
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
    assert_eq!(combo("display-adaptive-sync").active(), Some(0));
    combo("display-adaptive-sync").set_active(Some(1));
    pump(60);
    assert!(!combo("display-primary").is_sensitive());
    assert!(button(&shell, "display-apply").is_sensitive());
    combo("display-rotation").set_active(Some(1));
    pump(100);
    let changes = named(&shell, "display-changes")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(changes.text().contains("60 Hz") && changes.text().contains("90° Left"));
    assert!(changes.text().contains("Off → Automatic"));
    assert!(changes.text().contains("DP-2") && changes.text().contains("Position 1080, 0"));
    assert!(button(&shell, "display-apply").is_sensitive());
    screenshot(&shell, "display-multiple-fixture");
    click(&shell, "display-reset");
    assert!(named(&shell, "display-changes").is_none());
    assert_eq!(combo("display-adaptive-sync").active(), Some(0));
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
    assert_eq!(
        combo("display-adaptive-sync").active_text().as_deref(),
        Some("On")
    );
    let enable = || {
        named(&shell, "display-enabled")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    enable().set_active(false);
    pump(60);
    assert!(named(&shell, "display-scale").is_none());
    assert!(named(&shell, "display-adaptive-sync").is_none());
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
    let (left, top, w, h) = super::frames::position(&shell, &combo);
    let (x, y) = (left + w / 2, top + h / 2);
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
            .focus_host()
            .focused_widget()
            .is_some_and(|w| w == *scale.upcast_ref::<gtk::Widget>() || w.is_ancestor(&scale)),
        "Scale dropdown lost focus after selection"
    );
    assert!(button(&shell, "display-apply").is_sensitive());
    click(&shell, "display-reset");
    confirmed(&shell, "100%");
    if !cosmic {
        let diagram = named(&shell, "display-diagram").unwrap();
        diagram.grab_focus();
        pump(100);
        event(b'+');
        until("moved selected display with Right", || !diagram.is_mapped());
        let shifted = named(&shell, "display-diagram").unwrap();
        assert!(shifted.has_focus());
        assert!(shifted
            .accessible()
            .unwrap()
            .name()
            .unwrap()
            .contains("1920, 0"));
        assert!(button(&shell, "display-apply").is_sensitive());
        event(b'-');
        until("restored display order with Left", || !shifted.is_mapped());
        assert!(!button(&shell, "display-apply").is_sensitive());
    }
    if cosmic {
        let dialog = preview_scale(&shell, "125%");
        event(b'e');
        confirmed(&shell, "100%");
        assert!(!dialog.is_mapped());
        let dialog = preview_scale(&shell, "125%");
        assert!(action(&dialog, "display-revert").has_focus());
        event(b'r');
        confirmed(&shell, "100%");
        let dialog = preview_scale(&shell, "125%");
        assert!(dialog.child_focus(gtk::DirectionType::TabForward));
        event(b'r');
        confirmed(&shell, "125%");
        // The next test launches its own compositor on the same private
        // seat. Restore the virtual output before leaving this case.
        let dialog = preview_scale(&shell, "100%");
        action(&dialog, "display-keep").clicked();
        confirmed(&shell, "100%");
    }
    shell.close();
    crate::displays::shutdown();
}
