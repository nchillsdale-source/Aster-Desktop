//! The fixture's private HOME lets us exercise persistence, rollback and
//! the full Settings actions without changing a real desktop profile.
use super::*;
use crate::{accessibility, config, landscape::Wallpaper};
use std::fs;

fn active(shell: &Shell, name: &str) -> bool {
    button(shell, name)
        .downcast::<gtk::ToggleButton>()
        .unwrap()
        .is_active()
}

fn check_targets(shell: &Shell) {
    for id in [
        "taskbar",
        "dock",
        "bottom",
        "top",
        "12",
        "24",
        "wallpaper",
        "motion",
        "guide",
        "skip",
        "finish",
    ] {
        let control = named(shell, &format!("welcome-{id}")).unwrap();
        assert!(
            control.allocated_width() >= 44 && control.allocated_height() >= 44,
            "{id}"
        );
        assert!(
            !control.accessible().unwrap().name().unwrap().is_empty(),
            "{id}"
        );
    }
}

#[test]
#[ignore = "scripts/test-wayland [--nested] welcome_setup"]
fn welcome_setup() {
    let shell = private_shell("welcome-setup");
    let config_dir = config::directory();
    let marker = config_dir.join("welcome.json");
    let open = || {
        shell.show(Page::Welcome);
        pump(210);
    };
    let unchanged = || {
        assert!(!shell.taskbar().is_dock());
        assert!(!shell.taskbar().top());
        assert!(!shell.taskbar().hours24());
        assert!(!accessibility::reduce_motion());
        assert_eq!(shell.board.current_still(), Some(Wallpaper::Dusk));
    };
    open();
    assert!(!marker.exists());
    let taskbar = button(&shell, "welcome-taskbar");
    check_targets(&shell);
    let scroll = taskbar
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let height = scroll.vadjustment();
    assert!(
        height.upper() <= height.page_size() + 1.,
        "Standard setup needs scrolling"
    );
    assert!(taskbar.is_focus() && active(&shell, "welcome-taskbar"));
    assert_eq!(
        taskbar.accessible().unwrap().name().as_deref(),
        Some("Taskbar")
    );
    assert_eq!(
        named(&shell, "welcome-wallpaper")
            .unwrap()
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Wallpaper")
    );
    screenshot(&shell, "welcome-setup");

    // Native radio keyboard traversal must change the draft only.
    assert!(taskbar
        .parent()
        .unwrap()
        .child_focus(gtk::DirectionType::Right));
    assert!(button(&shell, "welcome-dock").is_focus());
    assert!(shell.focus_host().activate_focus());
    until("keyboard layout selection", || {
        active(&shell, "welcome-dock")
    });
    assert!(active(&shell, "welcome-dock"));
    click(&shell, "welcome-top");
    click(&shell, "welcome-24");
    click(&shell, "welcome-motion");
    let wallpaper = named(&shell, "welcome-wallpaper")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    wallpaper.set_active(Some(1));
    unchanged();
    click(&shell, "frame-minimize");
    if !shell.nested {
        assert!(opened(&shell).is_none());
    }
    assert!(!marker.exists());
    open();
    assert!(active(&shell, "welcome-dock"));
    assert!(active(&shell, "welcome-motion"));
    assert_eq!(wallpaper.active(), Some(1));
    click(&shell, "welcome-guide");
    screenshot(&shell, "welcome-draft");

    // A failed first write must not update the visible desktop, mark
    // setup complete, or discard the choices required for a retry.
    let documents = || {
        ["taskbar", "accessibility", "desktop", "wallpaper"]
            .map(|key| fs::read(config_dir.join(format!("{key}.json"))).ok())
    };
    let original = documents();
    // Quick Setup stages batches separately from ordinary preference writes.
    let blocked = config_dir.join(format!("taskbar.setup-{}", std::process::id()));
    // New profiles have no config directory until the first successful
    // write. Create the blocked temporary path and its parents together.
    fs::create_dir_all(&blocked).unwrap();
    click(&shell, "welcome-finish");
    assert_eq!(opened(&shell), Some(Page::Welcome));
    let error = named(&shell, "welcome-error")
        .unwrap()
        .accessible()
        .unwrap();
    assert_eq!(error.role(), gtk::atk::Role::Alert);
    assert!(error.name().unwrap().starts_with("Setup is incomplete."));
    assert!(!marker.exists());
    unchanged();
    fs::remove_dir(blocked).unwrap();

    // Even if all four preference files are ready, inability to save the
    // completion marker must leave every one untouched and the draft open.
    let last = config_dir.join(format!("welcome.setup-{}", std::process::id()));
    fs::create_dir(&last).unwrap();
    click(&shell, "welcome-finish");
    assert_eq!(opened(&shell), Some(Page::Welcome));
    assert!(named(&shell, "welcome-error").unwrap().is_visible());
    assert!(!marker.exists());
    unchanged();
    assert_eq!(documents(), original);
    fs::remove_dir(last).unwrap();
    assert!(fs::read_dir(&config_dir).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains(".setup-")));
    click(&shell, "welcome-finish");
    assert_eq!(
        opened(&shell),
        Some(Page::Guide(crate::shell::GuideOrigin::Desktop))
    );
    assert!(config::load::<bool>("welcome"));
    assert!(shell.taskbar().is_dock());
    assert!(shell.taskbar().top() && shell.taskbar().hours24());
    assert!(accessibility::reduce_motion());
    assert_eq!(shell.board.current_still(), Some(Wallpaper::Night));
    let saved = config::load::<serde_json::Value>("taskbar");
    for name in ["dock", "top", "hours24"] {
        assert_eq!(saved[name], true);
    }
    assert_eq!(
        config::load::<serde_json::Value>("desktop")["wallpaper"],
        "night"
    );
    shell.close();

    // Skip, the title-bar action and Escape all count as an explicit
    // dismissal. None of these paths should apply changes in the draft.
    for action in ["welcome-skip", "frame-close", "escape"] {
        fs::remove_file(&marker).unwrap();
        open();
        assert!(active(&shell, "welcome-dock"));
        click(&shell, "welcome-taskbar");
        if action == "escape" {
            press(&shell, Mod::empty(), key::Escape);
        } else {
            click(&shell, action);
        }
        assert!(opened(&shell).is_none());
        assert!(config::load::<bool>("welcome"), "{action}");
        assert!(shell.taskbar().is_dock());
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] welcome_setup"]
fn welcome_setup_compact() {
    let shell = private_shell("welcome-compact");
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.show_setting("language");
    pump(150);
    click(&shell, "Español");
    shell.close();
    let key = Page::Welcome.frame().unwrap().key;
    config::save(key, &serde_json::json!({"width":500,"height":406})).unwrap();
    shell.show(Page::Welcome);
    pump(210);
    let finish = button(&shell, "welcome-finish");
    check_targets(&shell);
    let setup = shell.popup.borrow().as_ref().unwrap().surface.clone();
    let (x, y) = finish.translate_coordinates(&setup, 0, 0).unwrap();
    assert!(x >= 0 && x + finish.allocated_width() <= setup.allocated_width());
    assert!(y >= 0 && y + finish.allocated_height() <= setup.allocated_height());
    screenshot(&shell, "welcome-compact");
    let motion = button(&shell, "welcome-motion");
    motion.grab_focus();
    pump(250);
    let scroll = motion.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let description = motion.accessible().unwrap().description().unwrap();
    assert!(description.starts_with("Pausa los fondos animados"));
    assert!(tree(&motion).iter().any(|child| child
        .downcast_ref::<gtk::Label>()
        .is_some_and(|label| label.text() == description)));
    let (_, top) = motion.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(top >= 0 && top + motion.allocated_height() <= scroll.allocated_height() + 1);
    screenshot(&shell, "welcome-compact-motion");
    let selected = button(&shell, "welcome-bottom");
    selected.grab_focus();
    pump(200);
    assert!(selected.is_focus() && active(&shell, "welcome-bottom"));
    ui::capture_widget(&setup, "welcome-compact-segment");

    // Stress the minimum frame beyond the built-in 125% reading preset.
    // The override is scoped to this guest's Quick Setup content.
    let doubled = gtk::CssProvider::new();
    doubled
        .load_from_data(
            b".quick-setup label {font-size:28px;}
        .quick-setup .setup-title {font-size:44px;}
        .quick-setup .pref-help, .quick-setup .pref-segments label {font-size:26px;}",
        )
        .unwrap();
    let screen = gdk::Screen::default().unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &doubled,
        gtk::STYLE_PROVIDER_PRIORITY_USER,
    );
    pump(190);
    motion.grab_focus();
    pump(220);
    ui::capture_widget(&setup, "welcome-compact-double");
    let (_, top) = motion.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(
        top >= 0 && top + motion.allocated_height() <= scroll.allocated_height() + 1,
        "The motion explanation must stay visible at double text size"
    );
    let (x, y) = finish.translate_coordinates(&setup, 0, 0).unwrap();
    assert!(
        x >= 0 && x + finish.allocated_width() <= 500,
        "Finish is off-screen at {x}"
    );
    assert!(
        y >= 0 && y + finish.allocated_height() <= 406,
        "Finish is off-screen at {y}"
    );
    assert!(setup.allocated_width() <= 500 && setup.allocated_height() <= 406);
    check_targets(&shell);
    gtk::StyleContext::remove_provider_for_screen(&screen, &doubled);
    pump(150);
    click(&shell, "welcome-finish");
    assert!(opened(&shell).is_none());
    assert!(config::load::<bool>("welcome"));
    let prefs = config::load::<serde_json::Value>("accessibility");
    assert_eq!(prefs["size"], "larger");
    assert_eq!(prefs["contrast"], true);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] synchronized_"]
fn synchronized_panel_editors() {
    let shell = private_shell("synchronized-panel");
    let size = || {
        named(&shell, "Icon Size")
            .unwrap()
            .downcast::<gtk::Scale>()
            .unwrap()
    };
    shell.show_setting("panel");
    pump(150);
    let dock = button(&shell, "Dock")
        .downcast::<gtk::ToggleButton>()
        .unwrap();
    let icon_size = size();
    let bar_size = icon_size.value();
    assert!(!dock.is_active());
    assert!(named(&shell, "Screen Gap").is_none());
    shell.show(Page::Taskbar);
    pump(150);
    click(&shell, "Dock");
    click(&shell, "Top");
    size().set_value(33.);
    assert!(dock.is_active());
    assert_eq!(icon_size.value(), 33.);
    click(&shell, "Items");
    let clock = button(&shell, "24-Hour Clock")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    clock.grab_focus();

    // Both forms stay alive. An update in one must not replace the
    // other form, reset the selected tab or clobber a layout's own size.
    shell.show(Page::Settings);
    pump(150);
    assert_eq!(size(), icon_size);
    assert!(active(&shell, "Top"));
    assert!(named(&shell, "Screen Gap").is_some());
    click(&shell, "Taskbar");
    assert_eq!(icon_size.value(), bar_size);
    click(&shell, "Items");
    click(&shell, "24-Hour Clock");
    assert!(clock.is_active());
    shell.show(Page::Taskbar);
    pump(150);
    assert_eq!(
        button(&shell, "24-Hour Clock"),
        clock.upcast::<gtk::Button>()
    );
    click(&shell, "Appearance");
    assert!(active(&shell, "Taskbar"));
    assert_eq!(size().value(), bar_size);
    click(&shell, "Dock");
    assert_eq!(size().value(), 33.);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] synchronized_"]
fn synchronized_setup_draft() {
    let shell = private_shell("synchronized-setup");
    let show_setup = || {
        shell.show(Page::Welcome);
        pump(150);
    };
    show_setup();
    let finish = button(&shell, "welcome-finish");
    let wallpaper = named(&shell, "welcome-wallpaper")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    let clock = button(&shell, "welcome-24")
        .downcast::<gtk::RadioButton>()
        .unwrap();
    let motion = button(&shell, "welcome-motion")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    click(&shell, "welcome-top");
    shell.show_setting("accessibility");
    pump(150);
    finish.clicked();
    assert!(
        !config::load::<bool>("welcome"),
        "background Finish must be inert"
    );
    let policy = button(&shell, "access-motion")
        .downcast::<gtk::CheckButton>()
        .unwrap();
    click(&shell, "access-motion");
    shell.taskbar().set_hours24(true);
    shell.board.use_preset("Night").unwrap();
    assert_eq!(wallpaper.active(), Some(1));
    assert!(clock.is_active() && motion.is_active());
    show_setup();
    assert!(active(&shell, "welcome-top") && !shell.taskbar().top());

    // A deliberate edit back to an original default still counts. The
    // original snapshot cannot be used to decide if a field is untouched.
    click(&shell, "welcome-motion");
    wallpaper.set_active(Some(0));
    shell.board.use_preset("Plain").unwrap();
    assert_eq!(wallpaper.active(), Some(0));
    assert!(policy.is_active());
    click(&shell, "welcome-finish");
    assert!(!policy.is_active());
    assert!(shell.taskbar().top() && shell.taskbar().hours24());
    assert_eq!(shell.board.current_still(), Some(Wallpaper::Dusk));

    shell.show_setting("effects");
    pump(150);
    let wobble = button(&shell, "effects-wobble");
    let opacity = named(&shell, "effects-opacity").unwrap();
    assert!(wobble.is_sensitive());
    show_setup();
    click(&shell, "welcome-motion");
    click(&shell, "welcome-finish");
    assert!(!wobble.is_sensitive() && opacity.is_sensitive());
    shell.show(Page::Settings);
    pump(150);
    assert!(named(&shell, "effects-reduced").is_some());
    assert!(button(&shell, "effects-accessibility").is_mapped());

    shell.show_setting("wallpaper");
    pump(150);
    let dusk = button(&shell, "Dusk");
    assert!(dusk.style_context().has_class("wallpaper-selected"));
    show_setup();
    named(&shell, "welcome-wallpaper")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
        .set_active(Some(1));
    click(&shell, "welcome-finish");
    until("gallery reflects Quick Setup", || !dusk.is_mapped());
    shell.show(Page::Settings);
    pump(150);
    assert!(button(&shell, "Night")
        .style_context()
        .has_class("wallpaper-selected"));
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] synchronized_"]
fn synchronized_shortcut_editors() {
    let shell = private_shell("synchronized-shortcuts");
    let search = || {
        named(&shell, "shortcut-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    shell.show_setting("keyboard");
    pump(150);
    let input = search();
    let capture = button(&shell, "shortcut-capture");
    input.set_text("Ctrl+3");
    shell.show(Page::Keys);
    pump(150);
    let tray = search();
    assert_ne!(input, tray);
    tray.set_text("Alt+F4");
    press(&shell, Mod::CONTROL_MASK, key::f);
    assert!(tray.is_focus());
    press(&shell, Mod::empty(), key::Escape);
    assert!(tray.text().is_empty());
    assert_eq!(input.text(), "Ctrl+3");
    let mods = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, mods, key::k);
    assert!(shell.capture.borrow().is_some());
    assert_eq!(capture.label().as_deref(), Some("Release Shortcuts"));
    shell.show(Page::Settings);
    pump(150);
    press(&shell, Mod::empty(), key::Escape);
    assert!(input.text().is_empty() && input.is_focus());
    press(&shell, mods, key::k);
    assert_eq!(opened(&shell), Some(Page::Settings));
    assert_eq!(capture.label().as_deref(), Some("Capture Shortcuts"));
    shell.window.close();
}
