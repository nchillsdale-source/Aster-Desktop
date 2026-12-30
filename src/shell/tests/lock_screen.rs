//! Disposable Settings UI only. Login, screen locking and authentication
//! never run in this test, even when it is hosted by a nested Aster.
use super::*;
use crate::{config, session::lock_screen::Preferences};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
#[ignore = "requires scripts/test-wayland and a disposable session"]
fn wallpaper_and_unlock_preferences() {
    let shell = private_shell_at("lock-screen", 1024, 720);
    let root = config::directory();
    let file = root.join("lock-screen.png");
    let layout = root.join("lock-screen.json");
    let desktop = fs::read(root.join("wallpaper.json")).ok();
    let idle = fs::read(root.join("idle.json")).ok();
    assert!(!file.exists() && !layout.exists());
    shell.show_setting("lock-screen");
    until("lock screen page", || {
        named(&shell, "lock-screen-preferences").is_some()
    });
    screenshot(&shell, "lock-screen");
    for id in [
        "prismflow",
        "jellylight",
        "overtone",
        "umbra",
        "default",
        "solid",
        "choose",
    ] {
        let b = button(&shell, &format!("lock-wallpaper-{id}"));
        assert!(
            b.is_sensitive() && b.can_focus() && b.allocated_height() >= 44,
            "{id}"
        );
        assert!(b.accessible().and_then(|a| a.name()).is_some());
    }

    click(&shell, "lock-wallpaper-choose");
    until("embedded picture chooser", || {
        named(&shell, "aster-file-picker").is_some()
    });
    click(&shell, "picker-cancel");
    assert!(!file.exists());
    let select = |id| {
        click(&shell, &format!("lock-wallpaper-{id}"));
        until("wallpaper write", || {
            button(&shell, "lock-wallpaper-default").is_sensitive()
        });
    };
    select("solid");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let solid = fs::read(&file).unwrap();
    assert!(solid.starts_with(b"\x89PNG"));
    select("prismflow");
    let scene = fs::read(&file).unwrap();
    assert!(scene.len() > solid.len());
    let toggle = || {
        named(&shell, "lock-show-layout")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    assert!(toggle().is_active());
    toggle().clicked();
    assert!(!config::load::<Preferences>("lock-screen").show_layout);
    click(&shell, "lock-screen-sleep");
    until("idle settings", || {
        named(&shell, "session-preview").is_some()
    });
    assert!(named(&shell, "session-lock-now").is_none());
    click(&shell, "session-lock-appearance");
    until("reopened appearance", || {
        named(&shell, "lock-show-layout").is_some()
    });
    assert!(!toggle().is_active());
    assert_eq!(fs::read(&file).unwrap(), scene);
    screenshot(&shell, "lock-screen-saved");

    // A failed picture write must not block the independent layout control.
    let suffix = format!("{}.tmp", std::process::id());
    let busy_image = file.with_added_extension(&suffix);
    fs::create_dir(&busy_image).unwrap();
    select("solid");
    assert_eq!(fs::read(&file).unwrap(), scene);
    toggle().clicked();
    assert!(toggle().is_active());
    assert!(config::load::<Preferences>("lock-screen").show_layout);
    fs::remove_dir(&busy_image).unwrap();

    // Force the opposite failure. The checkbox must revert and still allow
    // a picture to be replaced while the preference file is unavailable.
    let busy_layout = layout.with_added_extension(&suffix);
    fs::create_dir(&busy_layout).unwrap();
    toggle().clicked();
    assert!(toggle().is_active());
    assert!(config::load::<Preferences>("lock-screen").show_layout);
    select("solid");
    assert_eq!(fs::read(&file).unwrap(), solid);
    fs::remove_dir(&busy_layout).unwrap();
    select("default");
    assert!(!file.exists());
    assert_eq!(desktop, fs::read(root.join("wallpaper.json")).ok());
    assert_eq!(idle, fs::read(root.join("idle.json")).ok());
    shell.close();
    compact_keyboard(&shell);
}

fn compact_keyboard(shell: &Rc<Shell>) {
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(180);
    }
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("lock-screen");
    until("compact lock preferences", || {
        named(shell, "lock-wallpaper-choose").is_some()
    });
    pump(160);
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert!(frame.allocated_width() <= 700 && frame.allocated_height() <= 450);
    let page = named(shell, "settings-page-lock-screen").unwrap();
    let scroll = tree(&page)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        .unwrap();
    let horizontal = scroll.hadjustment();
    assert!(horizontal.upper() <= horizontal.page_size() + 1.);
    let status = named(shell, "lock-wallpaper-status").unwrap();
    assert_eq!(
        status.accessible().unwrap().role(),
        gtk::atk::Role::Statusbar
    );

    // Traverse real controls, including the two groups of FlowBox children.
    let gallery = named(shell, "lock-wallpapers").unwrap();
    assert!(gallery.child_focus(gtk::DirectionType::TabForward));
    assert!(button(shell, "lock-wallpaper-prismflow").is_focus());
    for id in [
        "jellylight",
        "overtone",
        "umbra",
        "default",
        "solid",
        "choose",
    ] {
        assert!(page.child_focus(gtk::DirectionType::TabForward), "{id}");
        assert!(
            button(shell, &format!("lock-wallpaper-{id}")).is_focus(),
            "{id}"
        );
    }
    assert!(shell.focus_host().activate_focus());
    until("keyboard picture chooser", || {
        named(shell, "aster-file-picker").is_some()
    });
    click(shell, "picker-cancel");
    assert!(button(shell, "lock-wallpaper-choose").is_focus());
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    let layout = named(shell, "lock-show-layout").unwrap();
    assert!(layout.is_focus());
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    let sleep = button(shell, "lock-screen-sleep");
    assert!(sleep.is_focus());
    until("focused action scrolled into view", || {
        let y = sleep.translate_coordinates(&scroll, 0, 0).unwrap().1;
        y >= 0 && y + sleep.allocated_height() <= scroll.allocated_height()
    });
    screenshot(shell, "lock-screen-compact");
    assert!(page.child_focus(gtk::DirectionType::TabBackward));
    assert!(layout.is_focus());
    shell.close();
}
