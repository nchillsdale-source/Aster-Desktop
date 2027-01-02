//! Navigate the shared Settings window through the same buttons and key
//! handler as the user, including compact-screen and draft ownership cases.
use super::*;
use crate::config;

pub(super) fn visit(shell: &Shell, id: &str) {
    let entry = format!("settings-nav-{id}");
    if named(shell, &entry).is_none() {
        click(shell, "settings-home");
    }
    click(shell, &entry);
    assert!(
        named(shell, &format!("settings-page-{id}")).is_some(),
        "{id}"
    );
}

fn search(shell: &Shell) -> gtk::SearchEntry {
    named(shell, "settings-search").unwrap().downcast().unwrap()
}

fn fits(shell: &Shell) {
    let popup = shell.popup.borrow();
    let surface = &popup.as_ref().unwrap().surface;
    let host = shell.focus_host();
    let parent = &host;
    let (x, y) = surface.translate_coordinates(parent, 0, 0).unwrap();
    assert!(x >= 0 && x + surface.allocated_width() <= parent.allocated_width());
    let inset = if shell.nested {
        0
    } else {
        shell.taskbar().height()
    };
    assert!(y >= if shell.taskbar().top() { inset } else { 0 });
    assert!(
        y + surface.allocated_height()
            <= parent.allocated_height() - if shell.taskbar().top() { 0 } else { inset }
    );
}

fn navigation_fits(shell: &Shell) {
    let Some(last) = named(shell, "settings-group-system") else {
        return;
    };
    let view = last.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (_, y) = last.translate_coordinates(&view, 0, 0).unwrap();
    assert!(y >= 0 && y + last.allocated_height() <= view.allocated_height());
}

#[test]
#[ignore = "scripts/test-wayland [--nested] desktop_effect_preferences_compact"]
fn desktop_effect_preferences_compact() {
    let shell = private_shell("renderer-compact");
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    assert!(crate::accessibility::reduce_motion());

    press(&shell, Mod::CONTROL_MASK, key::f);
    let input = search(&shell);
    input.set_text("window renderer");
    input.emit_activate();
    let label = named(&shell, "effects-renderer")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until("readable rendering path", || label.text().contains(" · "));
    pump(135);
    assert!(!label.text().contains("Unavailable"), "{}", label.text());
    assert_eq!(
        label.accessible().unwrap().name().as_deref(),
        Some(label.text().as_str())
    );
    // The last controls can be disabled by Reduce Motion, leaving no
    // keyboard path to scroll to information below them. The renderer
    // must be visible when arriving from search, even at 125% text size.
    let viewport = label.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (x, y) = label.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(x >= 0 && x + label.allocated_width() <= viewport.allocated_width());
    assert!(y >= 0 && y + label.allocated_height() <= viewport.allocated_height());
    assert!(button(&shell, "effects-enabled").is_focus());
    fits(&shell);
    screenshot(&shell, "settings-renderer-compact");
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] desktop_effect_preferences"]
fn desktop_effect_preferences() {
    use crate::effects::{self, Effects, Maximize, Minimize, SwitchStyle, Switching};
    use std::fs;

    let shell = private_shell("desktop-effects");
    let file = config::directory().join("desktop-effects.json");
    let switching = config::directory().join("switching-effects.json");
    shell.show(Page::Settings);
    pump(150);
    press(&shell, Mod::CONTROL_MASK, key::f);
    let input = search(&shell);
    input.set_text("wobbly windows");
    input.emit_activate();
    pump(130);
    let slider = |id| named(&shell, id).unwrap().downcast::<gtk::Scale>().unwrap();
    let enabled = button(&shell, "effects-enabled");
    let renderer = named(&shell, "effects-renderer")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until("window renderer reply", || renderer.text() != "Loading…");
    let path = renderer.text();
    println!("Reported {path}");
    if shell.nested {
        // An OpenGL context exists with Mesa software rendering too.
        // Distinguish the two paths without depending on a GPU vendor.
        let hardware = env::var("ASTER_TEST_GPU").as_deref() == Ok("1");
        let prefix = if hardware {
            "Window Renderer · OpenGL ES · "
        } else {
            "Window Renderer · Software Rendering · "
        };
        assert!(
            path.starts_with(prefix) && path.len() > prefix.len(),
            "{path}"
        );
        assert!(effects::synced());
    } else {
        assert_eq!(path, "Window Renderer · Cairo · Software Rendering");
    }
    assert!(enabled.is_focus());
    assert!(!file.exists(), "Opening Effects must not write defaults");
    assert!(!switching.exists());
    assert!(!button(&shell, "effects-reset").is_sensitive());
    for (id, name) in [
        ("effects-enabled", "Enable Desktop Effects"),
        ("effects-opacity", "Drag Opacity"),
        ("effects-wobble", "Wobbly Windows"),
        ("effects-strength", "Strength"),
        ("effects-damping", "Damping"),
        ("effects-minimize-zoom", "Minimize, Zoom"),
        ("effects-maximize-zoom", "Maximize, Zoom"),
        ("effects-duration", "Duration"),
        ("effects-workspace-slide", "Workspace, Slide"),
        ("effects-alt-tab-zoom", "Alt+Tab, Zoom"),
        ("effects-switch-duration", "Switching duration"),
    ] {
        let w = named(&shell, id).unwrap();
        assert!(w.can_focus() && w.is_sensitive(), "{id}");
        assert!(w.allocated_height() >= 44, "{id} {}", w.allocated_height());
        assert_eq!(w.accessible().unwrap().name().as_deref(), Some(name));
    }
    for style in ["off", "zoom", "fade", "spring"] {
        let control = button(&shell, &format!("effects-maximize-{style}"));
        assert_eq!(
            control.accessible().unwrap().description().as_deref(),
            Some("Restoring from the taskbar or Dock uses the Maximize effect.")
        );
    }
    fits(&shell);
    screenshot(&shell, "settings-effects");

    assert!(shell.focus_host().activate_focus());
    until("master switch", || !effects::preferences().enabled);
    assert!(!slider("effects-opacity").is_sensitive());
    assert!(!button(&shell, "effects-alt-tab-zoom").is_sensitive());
    assert!(!effects::effective_switching(false).animated());
    assert_eq!(effects::current().opacity, 100);
    click(&shell, "effects-enabled");
    click(&shell, "effects-wobble");
    assert!(!slider("effects-damping").is_sensitive());
    assert!(slider("effects-opacity").is_sensitive());
    click(&shell, "effects-wobble");
    let opacity = slider("effects-opacity");
    opacity.grab_focus();
    send_key(&shell, key::Left);
    until("keyboard drag opacity", || {
        effects::preferences().opacity == Effects::default().opacity - 1
    });
    let zoom = button(&shell, "effects-minimize-zoom");
    zoom.grab_focus();
    assert!(zoom
        .parent()
        .unwrap()
        .child_focus(gtk::DirectionType::Right));
    assert!(button(&shell, "effects-minimize-fade").is_focus());
    assert_eq!(effects::preferences().minimize, Minimize::Zoom);
    assert!(shell.focus_host().activate_focus());
    until("keyboard animation style", || {
        effects::preferences().minimize == Minimize::Fade
    });

    // A flurry of pointer changes should cause one deferred commit. A style
    // selection before the deadline commits all the current values at once.
    let before = effects::preferences();
    opacity.set_value(70.);
    opacity.set_value(80.);
    slider("effects-strength").set_value(76.);
    slider("effects-damping").set_value(50.);
    slider("effects-duration").set_value(320.);
    assert_eq!(effects::preferences(), before);
    click(&shell, "effects-minimize-off");
    click(&shell, "effects-maximize-off");
    assert!(!slider("effects-duration").is_sensitive());
    click(&shell, "effects-minimize-slide");
    click(&shell, "effects-maximize-spring");
    button(&shell, "effects-maximize-spring").grab_focus();
    assert!(slider("effects-duration").is_sensitive());
    let saved = Effects {
        opacity: 80,
        strength: 76,
        damping: 50,
        duration_ms: 320,
        minimize: Minimize::Slide,
        maximize: Maximize::Spring,
        ..Effects::default()
    };
    assert_eq!(effects::preferences(), saved);
    assert_eq!(config::load::<Effects>("desktop-effects"), saved);
    screenshot(&shell, "settings-effects-custom");
    click(&shell, "effects-workspace-off");
    click(&shell, "effects-alt-tab-off");
    let timing = slider("effects-switch-duration");
    assert!(!timing.is_sensitive());
    click(&shell, "effects-workspace-fade");
    assert!(timing.is_sensitive());
    timing.set_value(420.);
    let slide = button(&shell, "effects-alt-tab-slide");
    slide.grab_focus();
    assert!(shell.focus_host().activate_focus());
    let choices = Switching {
        workspace: SwitchStyle::Fade,
        alt_tab: SwitchStyle::Slide,
        duration_ms: 420,
    };
    until("keyboard Alt+Tab style", || effects::switching() == choices);
    assert_eq!(config::load::<Switching>("switching-effects"), choices);
    assert_eq!(config::load::<Effects>("desktop-effects"), saved);
    effects::install();
    assert_eq!(effects::switching(), choices);
    assert_eq!(effects::preferences(), saved);
    timing.grab_focus();
    screenshot(&shell, "settings-effects-switching");

    // Don't let a failed write claim success, drop keyboard focus or
    // leave a stale timer that overwrites the next successful change.
    let blocked = file.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    opacity.grab_focus();
    opacity.set_value(40.);
    until("blocked write reverted", || opacity.value() == 80.);
    assert!(opacity.is_focus());
    assert_eq!(effects::preferences(), saved);
    assert!(named(&shell, "effects-warning").is_some());
    fs::remove_dir(blocked).unwrap();
    opacity.set_value(75.);
    // Retain the detached form as a whole. GTK disposes the adjustment
    // of a scale when the surrounding container is destroyed.
    let detached = opacity
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    shell.show_setting("accessibility");
    assert_eq!(effects::preferences().opacity, 75, "flush on navigation");
    assert!(!detached.is_mapped());
    opacity.set_value(35.);
    drop(detached);
    click(&shell, "access-motion");
    shell.show_setting("effects");
    pump(150);
    assert!(named(&shell, "effects-reduced").is_some());
    assert!(!button(&shell, "effects-wobble").is_sensitive());
    assert!(!button(&shell, "effects-maximize-spring").is_sensitive());
    assert!(!button(&shell, "effects-workspace-slide").is_sensitive());
    assert!(!effects::effective_switching(false).animated());
    assert_eq!(effects::switching(), choices);
    assert!(slider("effects-opacity").is_sensitive());
    assert_eq!(effects::current().opacity, 75);
    assert_eq!(effects::current().maximize, Maximize::Off);
    assert_eq!(effects::preferences().maximize, Maximize::Spring);
    screenshot(&shell, "settings-effects-reduced");
    click(&shell, "effects-accessibility");
    click(&shell, "access-motion");
    click(&shell, "settings-back");
    assert_eq!(effects::current().maximize, Maximize::Spring);
    assert_eq!(effects::current().minimize, Minimize::Slide);
    assert_eq!(effects::effective_switching(false), choices);
    // A failed combined Reset leaves both preference documents intact.
    let blocker = switching.with_extension(format!("setup-{}", std::process::id()));
    fs::create_dir(&blocker).unwrap();
    click(&shell, "effects-reset");
    assert!(named(&shell, "effects-warning").is_some());
    assert_eq!(effects::preferences().opacity, 75);
    assert_eq!(
        config::load::<Effects>("desktop-effects"),
        effects::preferences()
    );
    assert_eq!(effects::switching(), choices);
    assert_eq!(config::load::<Switching>("switching-effects"), choices);
    fs::remove_dir(blocker).unwrap();
    click(&shell, "effects-reset");
    assert!(!button(&shell, "effects-reset").is_sensitive());
    assert_eq!(effects::current(), Effects::default());
    assert_eq!(effects::switching(), Switching::default());
    assert_eq!(
        config::load::<Switching>("switching-effects"),
        Switching::default()
    );
    assert_eq!(
        config::load::<Effects>("desktop-effects"),
        Effects::default()
    );
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] lumen_thumbnail_preferences"]
fn lumen_thumbnail_preferences() {
    use crate::lumen::thumbnail_settings;
    use std::{fs, os::unix::fs::MetadataExt};

    let shell = private_shell("lumen-thumbnail-settings");
    let path = config::directory().join("lumen-thumbnails.json");
    let window = serde_json::json!({"preview_width": 321, "unrelated": "keep"});
    config::save("lumen", &window).unwrap();
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(130);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    press(&shell, Mod::CONTROL_MASK, key::f);
    let input = search(&shell);
    input.set_text("miniaturas de archivos");
    assert!(named(&shell, "settings-nav-lumen").is_some());
    input.emit_activate();
    pump(140);
    let toggle = named(&shell, "settings-lumen-thumbnails")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    assert!(toggle.is_focus() && toggle.is_active());
    assert!(!path.exists(), "Opening the page must not save defaults");
    let info = toggle.accessible().unwrap();
    assert_eq!(info.name().as_deref(), Some("Show File Thumbnails"));
    assert!(info.description().unwrap().contains("visible local"));
    fits(&shell);
    screenshot(&shell, "settings-lumen-compact");

    // Activate the focused checkbox, then simulate Lumen's F10 menu
    // replacing the same file while this Settings page remains open.
    assert!(shell.focus_host().activate_focus());
    until("thumbnail setting saved", || !toggle.is_active());
    assert!(!thumbnail_settings::enabled());
    thumbnail_settings::set_enabled(true).unwrap();
    let saved = File::open(&path).unwrap();
    until("F10 reflected in Settings", || toggle.is_active());
    assert_eq!(
        saved.metadata().unwrap().ino(),
        fs::metadata(&path).unwrap().ino()
    );

    // Force an atomic write failure in the fixture. Restoring the check
    // must keep focus, report the error and avoid writing a second time.
    let blocked = path.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    toggle.set_active(false);
    assert!(toggle.is_active() && toggle.is_focus());
    assert!(named(&shell, "settings-lumen-error").is_some());
    fs::remove_dir(blocked).unwrap();
    toggle.set_active(false);
    assert!(named(&shell, "settings-lumen-error").is_none());
    click(&shell, "frame-minimize");
    if shell.nested {
        // Wayland can leave a minimized window mapped. Check the
        // compositor's actual state instead of a GTK implementation detail.
        until("Settings iconified", || {
            shell
                .taskbar()
                .windows()
                .list()
                .iter()
                .any(|w| w.title == "Aster Settings" && w.minimized)
        });
    } else {
        assert!(!toggle.is_mapped());
    }
    thumbnail_settings::set_enabled(true).unwrap();
    shell.show(Page::Settings);
    until("saved choice on remap", || {
        toggle.is_mapped() && toggle.is_active()
    });
    // Layout, size and spacing remain reachable below the thumbnails card
    // on a small screen. Their writes must leave window geometry alone.
    let combo = |name| {
        named(&shell, name)
            .unwrap()
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    let layout = combo("lumen-layout");
    let size = combo("lumen-icon-size");
    let spacing = combo("lumen-spacing");
    assert!(!config::directory().join("lumen-views.json").exists());
    assert_eq!(layout.active_text().as_deref(), Some("Details"));
    layout.set_active(Some(2));
    assert_eq!(layout.active_text().as_deref(), Some("Compact"));
    size.set_active(Some(0));
    spacing.set_active(Some(2));
    assert_eq!(size.active_text().as_deref(), Some("16 px"));
    assert_eq!(spacing.active_text().as_deref(), Some("Roomy"));
    let reset = button(&shell, "lumen-reset-view");
    reset.grab_focus();
    pump(300);
    screenshot(&shell, "settings-lumen-views");
    assert!(shell.focus_host().activate_focus());
    until("reset layout options", || size.active() == Some(1));
    assert_eq!(spacing.active(), Some(1));
    assert_eq!(layout.active(), Some(2));
    let width: gtk::SpinButton = named(&shell, "lumen-sidebar-width")
        .unwrap()
        .downcast()
        .unwrap();
    let reset_width = button(&shell, "lumen-sidebar-reset");
    assert!(!config::directory().join("lumen-sidebar.json").exists());
    assert_eq!(
        width.accessible().unwrap().name().as_deref(),
        Some("Places Sidebar Width in Pixels")
    );
    assert!(width.allocated_height() >= 44 && reset_width.allocated_height() >= 44);
    width.grab_focus();
    pump(320);
    assert!(width.is_focus());
    width.set_value(320.);
    assert_eq!(config::load::<Option<i32>>("lumen-sidebar"), Some(320));
    screenshot(&shell, "settings-lumen-width");
    reset_width.grab_focus();
    assert!(shell.focus_host().activate_focus());
    until("reset Places width", || width.value_as_int() == 188);
    fits(&shell);
    // Re-open the same page from search. Focus the matching checkbox
    // even when scrolled down, without changing the value on navigation.
    for query in ["folder size", "tamaño de carpeta"] {
        press(&shell, Mod::CONTROL_MASK, key::f);
        let input = search(&shell);
        input.set_text(query);
        input.emit_activate();
        let sizes = named(&shell, "settings-lumen-folder-sizes")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        until("focused Folder Sizes search result", || sizes.is_focus());
        assert!(sizes.is_active() && sizes.allocated_height() >= 44);
        assert_eq!(
            sizes.accessible().unwrap().name().as_deref(),
            Some("Show Folder Sizes")
        );
        assert!(!config::directory().join("lumen-tools.json").exists());
        pump(260);
        fits(&shell);
        screenshot(&shell, "settings-lumen-folder-sizes");
    }
    assert_eq!(config::load::<serde_json::Value>("lumen"), window);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] shortcut_capture_lifecycle"]
fn shortcut_capture_lifecycle() {
    let shell = private_shell("shortcuts-surface");
    let key_mods = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, key_mods, key::k);
    let tray = shell.capture_button.upgrade().unwrap();
    assert!(shell.capture.borrow().is_some());
    assert!(tray.style_context().has_class("capturing"));
    shell.show_setting("keyboard");
    pump(130);
    let action = button(&shell, "shortcut-capture");
    assert_eq!(action.label().as_deref(), Some("Release Shortcuts"));
    // Replace just the private test surface, never a monitor or user setting.
    shell.window.hide();
    shell.window.unrealize();
    assert!(!shell.window.is_realized());
    assert!(shell.capture.borrow().is_none());
    assert!(!tray.style_context().has_class("capturing"));
    shell.window.show();
    pump(180);
    assert!(shell.window.is_mapped() && action.is_mapped());
    assert_eq!(action.label().as_deref(), Some("Capture Shortcuts"));
    assert!(shell.capture.borrow().is_none());
    click(&shell, "shortcut-capture");
    assert!(shell.capture.borrow().is_some());
    press(&shell, key_mods, key::k);
    assert!(shell.capture.borrow().is_none());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] preferences_keyboard"]
fn preferences_keyboard() {
    let shell = private_shell("preferences-keyboard");
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("keyboard");
    pump(125);
    assert!(button(&shell, "settings-back").is_sensitive());
    let shortcut = named(&shell, "shortcut-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    let action = button(&shell, "shortcut-capture");
    let shortcuts = named(&shell, "shortcut-results")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let page = named(&shell, "settings-page-keyboard").unwrap();
    action.grab_focus();
    assert!(page.child_focus(gtk::DirectionType::TabForward));
    assert!(shortcuts.is_focus());
    send_key(&shell, key::Page_Down);
    until("keyboard scroll", || shortcuts.vadjustment().value() > 0.);

    // A minimized editor can survive an independent capture and release.
    // The hidden action must do nothing, even with a retained reference.
    shortcut.grab_focus();
    shortcut.set_text("Ctrl+Shift+V");
    shortcut.select_region(11, 12);
    press(&shell, Mod::MOD1_MASK, key::F9);
    action.clicked();
    assert!(shell.capture.borrow().is_none());
    let shortcut_mods = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    press(&shell, shortcut_mods, key::k);
    assert!(shell.capture.borrow().is_some());
    press(&shell, shortcut_mods, key::s);
    assert_eq!(action.label().as_deref(), Some("Release Shortcuts"));
    assert!(shortcut.is_focus());
    assert_eq!(shortcut.selection_bounds(), Some((11, 12)));
    // The GTK clipboard here belongs to the disposable Wayland seat.
    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text("P");
    shortcut.emit_by_name::<()>("paste-clipboard", &[]);
    until("paste into restored selection", || {
        shortcut.text() == "Ctrl+Shift+P"
    });
    press(&shell, Mod::MOD1_MASK, key::F9);
    press(&shell, shortcut_mods, key::k);
    press(&shell, shortcut_mods, key::s);
    assert!(shell.capture.borrow().is_none());
    assert_eq!(action.label().as_deref(), Some("Capture Shortcuts"));
    press(&shell, Mod::empty(), key::Escape);
    assert!(shortcut.text().is_empty() && shortcut.is_focus());

    // Down goes straight to the first match. Up returns to the query.
    // A successful navigation must not briefly remap the hidden old page.
    press(&shell, Mod::CONTROL_MASK, key::f);
    let field = search(&shell);
    field.set_text("power");
    pump(95);
    let counter = named(&shell, "settings-result-count").unwrap();
    let status = counter.accessible().unwrap();
    assert_eq!(status.role(), gtk::atk::Role::Statusbar);
    assert!(status.name().unwrap().ends_with("matching settings"));
    let reset = button(&shell, "settings-clear");
    assert!(reset.allocated_height() >= 44);
    assert!(field
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Esc"));
    field.set_text("unrecognized-term");
    pump(100);
    assert_eq!(named(&shell, "settings-result-count").unwrap(), counter);
    assert_eq!(status.name().as_deref(), Some("No matching settings"));
    assert!(named(&shell, "settings-empty").is_some());
    assert!(named(&shell, "settings-result-keys").is_none());
    field.set_text("power");
    pump(95);
    assert_eq!(button(&shell, "settings-clear"), reset);
    assert!(field.is_focus());
    assert!(named(&shell, "settings-result-keys").is_some());
    send_key(&shell, key::Down);
    assert!(button(&shell, "settings-nav-power").is_focus());
    send_key(&shell, key::Up);
    assert!(field.is_focus());
    send_key(&shell, key::Down);
    let remaps = Rc::new(Cell::new(0));
    shortcut.connect_map(glib::clone!(@strong remaps => move |_| remaps.set(remaps.get()+1)));
    assert!(shell.focus_host().activate_focus());
    until("open first matched setting", || {
        named(&shell, "settings-page-power").is_some()
    });
    assert_eq!(remaps.get(), 0);
    assert!(field.text().is_empty());
    press(&shell, Mod::MOD1_MASK, key::Home);
    assert!(field.is_focus(), "Home removed the focused page");
    press(&shell, Mod::MOD1_MASK, key::Left);
    assert!(field.is_focus(), "Back must leave a stable keyboard target");
    press(&shell, Mod::MOD1_MASK, key::Right);
    assert!(
        field.is_focus(),
        "Forward must leave a stable keyboard target"
    );
    // Home can already be the current page under the results. The action
    // still removes every result, including the one with keyboard focus.
    for action in [key::Home, key::Right] {
        field.set_text("power");
        pump(90);
        send_key(&shell, key::Down);
        assert!(button(&shell, "settings-nav-power").is_focus());
        press(&shell, Mod::MOD1_MASK, action);
        assert!(field.text().is_empty() && field.is_focus());
    }
    // A preview shares a GtkWindow with the panel, widgets and terminal.
    // Cross both ends of the focus chain without reaching those controls.
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    for direction in [
        gtk::DirectionType::TabBackward,
        gtk::DirectionType::TabForward,
    ] {
        let mut visited_link = false;
        for _ in 0..100 {
            assert!(shell.focus_host().child_focus(direction));
            let focused = shell.focus_host().focused_widget().unwrap();
            assert!(
                focused.is_mapped() && focused.is_ancestor(&frame),
                "focus escaped to {}",
                focused.widget_name()
            );
            if field.is_focus() {
                break;
            }
            visited_link |= focused.widget_name().starts_with("settings-nav-");
        }
        assert!(
            visited_link && field.is_focus(),
            "incomplete {direction:?} traversal"
        );
    }
    // Moving the links into a different number of columns must preserve
    // left-to-right traversal across rows and into the next category.
    button(&shell, "settings-nav-compatibility").grab_focus();
    for id in [
        "clipboard",
        "default-apps",
        "file-search",
        "lumen",
        "startup-insights",
        "startup-apps",
        "terminal",
        "transfers",
        "bluetooth",
    ] {
        assert!(shell
            .focus_host()
            .child_focus(gtk::DirectionType::TabForward));
        assert!(
            button(&shell, &format!("settings-nav-{id}")).is_focus(),
            "expected {id} in alphabetical tab order"
        );
    }
    let home = button(&shell, "settings-nav-audio");
    home.grab_focus();
    for _ in 0..2 {
        press(&shell, Mod::MOD1_MASK, key::F10);
        pump(110);
        assert_eq!(home, button(&shell, "settings-nav-audio"));
        assert!(home.is_focus(), "resizing dropped the focused link");
    }
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland settings_scrollbars on a private test device"]
fn settings_scrollbars() {
    // The surrounding desktop can provide a different GTK theme. Keep
    // the ordinary central_preferences test on the default test theme.
    env::set_var("GTK_THEME", "Breeze-Dark");
    let shell = private_shell("settings-scroll-test");
    // Match the reported System frame, then repeat at the smallest
    // supported Settings size. On COSMIC only the inner frame is resizable.
    for (width, height, shot) in [
        (1136, 789, "settings-system"),
        (700, 450, "settings-system-compact"),
    ] {
        if !shell.nested {
            let (w, h) = if width > 700 { (1196, 896) } else { (760, 560) };
            shell.window.resize(w, h);
            pump(250);
        }
        config::save(
            "settings-window",
            &serde_json::json!({"width":width,"height":height}),
        )
        .unwrap();
        shell.show_setting("system");
        until("system fixture", || {
            named(&shell, "system-ollama").is_some()
        });
        pump(140);
        fits(&shell);
        let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
        assert_eq!(
            (frame.allocated_width(), frame.allocated_height()),
            (width, height)
        );
        let edge = |item: &gtk::Widget| {
            item.translate_coordinates(&frame, 0, 0).unwrap().0 + item.allocated_width()
        };
        let scroller = |page: &str| {
            tree(&named(&shell, &format!("settings-page-{page}")).unwrap())
                .into_iter()
                .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .unwrap()
        };
        let check = |view: &gtk::ScrolledWindow, item: &gtk::Widget| {
            assert!(!view.is_overlay_scrolling());
            let bar = view.vscrollbar().unwrap();
            assert!(bar.is_mapped());
            let size = bar.allocated_width();
            let end = edge(&bar);
            let gap = end - size - edge(item);
            if item.widget_name() != "GtkLabel" {
                eprintln!(
                    "{shot} {} · bar {size}px, outer inset {}px, content gap {gap}px",
                    item.widget_name(),
                    width - end
                );
            }
            assert_eq!(size, 12);
            assert!((6..=8).contains(&(width - end)));
            assert!((8..=12).contains(&gap));
        };

        // Expand the synthetic process list on both displays so the
        // scrollbar appears even in a desktop-sized Settings frame.
        let view = scroller("system");
        click(&shell, "system-more");
        pump(140);
        screenshot(&shell, shot);
        navigation_fits(&shell);
        let refresh = named(&shell, "system-refresh").unwrap();
        check(&view, &refresh);
        let (_, y) = refresh.translate_coordinates(&view, 0, 0).unwrap();
        assert!(y >= 0 && y + refresh.allocated_height() <= view.allocated_height());
        let mut checked_heading = false;
        let mut count = 0;
        for label in tree(&view)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
        {
            if label.text() == "Resident RAM" {
                check(&view, label.upcast_ref());
                checked_heading = true;
            } else if label.width_chars() == 11 && label.is_mapped() {
                check(&view, label.upcast_ref());
                count += 1;
            }
        }
        assert!(checked_heading);
        assert!(count >= 6);
        click(&shell, "system-refresh");
        until("manual refresh", || refresh.is_sensitive());
        // Workspace and MCP keep separate action rows outside their
        // scrolling bodies. Require the same gutter there on overflow.
        for (page, target) in [("workspace", "workspace-name"), ("mcp", "mcp-permissions")] {
            visit(&shell, page);
            pump(120);
            let view = scroller(page);
            if !view.vscrollbar().unwrap().is_mapped() {
                // Keep MCP off. Exercise GTK's scrollbar column without
                // opening a socket just to reveal additional settings.
                view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Always);
                pump(70);
            }
            check(&view, &named(&shell, target).unwrap());
        }
        shell.close();
        pump(100);
    }
    shell.window.close();
}

/// Read allocated positions. A sorted backing list can still produce a
/// reordered home grid when a user changes window width or text size.
pub(super) fn check_index_order(shell: &Shell, spanish: bool) {
    let order = |id: &str, prefix: &str| {
        let container = named(shell, id).unwrap();
        let mut items = tree(&container)
            .into_iter()
            .filter(|w| w.is_mapped() && w.widget_name().starts_with(prefix))
            .map(|w| {
                let (x, y) = w.translate_coordinates(&container, 0, 0).unwrap();
                ((y, x), w.widget_name()[prefix.len()..].to_owned())
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|(position, _)| *position);
        items
            .into_iter()
            .map(|(_, id)| id)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let expected = if spanish {
        ["apps connections devices input desktop projects system",
         "canvas panel effects theme-studio wallpaper windows window-tools start lock-screen widgets snap-zones",
         "startup-insights startup-apps default-apps file-search compatibility clipboard transfers lumen terminal",
         "updates help session backups support gaming time-machine presentation system",
         "power graphics displays audio-profiles display-profiles audio"]
    } else {
        ["apps connections desktop devices input projects system",
         "canvas effects lock-screen snap-zones start panel theme-studio wallpaper widgets windows window-tools",
         "compatibility clipboard default-apps file-search lumen startup-insights startup-apps terminal transfers",
         "backups time-machine gaming help session presentation support system updates",
         "audio-profiles display-profiles displays graphics power audio"]
    };
    assert_eq!(order("settings-page-home", "settings-card-"), expected[0]);
    assert_eq!(order("settings-card-desktop", "settings-nav-"), expected[1]);
    assert_eq!(order("settings-card-apps", "settings-nav-"), expected[2]);
    assert_eq!(order("settings-card-system", "settings-nav-"), expected[3]);
    assert_eq!(order("settings-card-devices", "settings-nav-"), expected[4]);
    let window_page = button(shell, "settings-nav-windows");
    assert_eq!(
        window_page.accessible().unwrap().name().as_deref(),
        Some(if spanish {
            "Gestión de ventanas"
        } else {
            "Window Management"
        })
    );
}

fn check_sidebar_order(shell: &Shell) {
    for (id, visible, destination) in [
        ("windows", "Windows", "Window Management"),
        ("effects", "Effects", "Desktop Effects"),
    ] {
        let info = button(shell, &format!("settings-nav-{id}"))
            .accessible()
            .unwrap();
        assert_eq!(info.name().as_deref(), Some(visible));
        assert!(info.description().unwrap().contains(destination));
    }
    let sidebar = named(shell, "settings-group-apps")
        .unwrap()
        .parent()
        .unwrap()
        .downcast::<gtk::Box>()
        .unwrap();
    let rows = sidebar
        .children()
        .into_iter()
        .map(|w| w.widget_name().to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            "settings-group-apps",
            "settings-group-connections",
            "settings-group-desktop",
            "settings-nav-canvas",
            "settings-nav-effects",
            "settings-nav-lock-screen",
            "settings-nav-snap-zones",
            "settings-nav-start",
            "settings-nav-panel",
            "settings-nav-theme-studio",
            "settings-nav-wallpaper",
            "settings-nav-widgets",
            "settings-nav-window-tools",
            "settings-nav-windows",
            "settings-group-devices",
            "settings-group-input",
            "settings-group-projects",
            "settings-group-system"
        ]
    );
}

#[test]
#[ignore = "requires scripts/test-wayland and private settings"]
fn central_preferences() {
    let shell = private_shell("settings-test");
    let ctrl_alt = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    let no_mod = Mod::empty();
    press(&shell, ctrl_alt, key::s);
    assert_eq!(opened(&shell), Some(Page::Settings));
    assert!(named(&shell, "settings-page-home").is_some());
    for item in crate::shell::settings::ENTRIES {
        assert!(named(&shell, &format!("settings-nav-{}", item.id)).is_some());
    }
    assert!(named(&shell, "terminal-preferences").is_none());
    assert!(!shell.bridge.enabled());
    check_index_order(&shell, false);
    screenshot(&shell, "aster-settings");
    let index = named(&shell, "settings-index")
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    // Every home link should be visible on the default laptop-size fixture.
    // Smaller or scaled sessions deliberately scroll without clipping.
    if index.allocated_width() >= 1040 && index.allocated_height() >= 560 {
        let a = index.vadjustment();
        assert!(
            a.upper() <= a.page_size() + 1.,
            "settings home {} > {}",
            a.upper(),
            a.page_size()
        );
    }
    fits(&shell);
    navigation_fits(&shell);
    visit(&shell, "panel");
    screenshot(&shell, "settings-taskbar");
    click(&shell, "Dock");
    assert!(shell.taskbar().is_dock());
    click(&shell, "Taskbar");
    assert!(!shell.taskbar().is_dock());

    // Searching stays in Settings and never invokes Quick Launcher or a model.
    press(&shell, Mod::CONTROL_MASK, key::f);
    assert!(search(&shell).has_focus() || search(&shell).is_focus());
    search(&shell).set_text("terminal opacity");
    assert!(named(&shell, "settings-nav-terminal").is_some());
    assert!(named(&shell, "settings-nav-panel").is_none());
    search(&shell).emit_activate();
    pump(120);
    assert!(!shell.terminal.has_running_sessions());
    assert!(named(&shell, "terminal-opacity").is_some());
    search(&shell).set_text("unrecognized-term");
    assert!(named(&shell, "settings-empty").is_some());
    press(&shell, no_mod, key::Escape);
    assert!(search(&shell).text().is_empty());
    screenshot(&shell, "settings-terminal");

    visit(&shell, "start");
    click(&shell, "Grid");
    visit(&shell, "widgets");
    assert!(button(&shell, "Create Widget").is_sensitive());
    visit(&shell, "wallpaper");
    click(&shell, "Choose SVG…");
    assert!(shell.picker_actions().is_some());
    press(&shell, no_mod, key::Escape);
    assert!(shell.picker_actions().is_none());
    assert!(named(&shell, "wallpaper-done").is_none());
    assert!(button(&shell, "settings-back").is_sensitive());
    click(&shell, "Choose SVG…");
    visit(&shell, "keyboard");
    assert!(shell.picker_actions().is_none());
    assert!(button(&shell, "Capture Shortcuts").is_sensitive());
    visit(&shell, "graphics");
    let status = named(&shell, "graphics-backend")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    click(&shell, "frame-minimize");
    pump(810);
    status.set_text("Stale while hidden");
    if shell.nested {
        shell.show(Page::Settings);
    } else {
        click(&shell, "panel-restore-windows");
    }
    assert!(status.is_mapped());
    until("graphics status resumed", || {
        status.text() != "Stale while hidden"
    });
    status.set_text("Awaiting next update");
    until("restored graphics observer", || {
        status.text() != "Awaiting next update"
    });
    assert!(!config::load::<bool>("software-rendering"));
    click(&shell, "graphics-acceleration");
    assert!(config::load::<bool>("software-rendering"));
    click(&shell, "graphics-acceleration");
    assert!(!config::load::<bool>("software-rendering"));
    click(&shell, "graphics-check");
    let device = named(&shell, "graphics-device")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(!device.text().is_empty());
    screenshot(&shell, "settings-graphics");
    visit(&shell, "clipboard");
    click(&shell, "settings-clipboard-history");
    let prefs: serde_json::Value = config::load("tray");
    assert_eq!(prefs["paused"], true);
    visit(&shell, "workspace");
    click(&shell, "workspace-external-ai");
    assert!(!shell.project().access.external_ai);
    visit(&shell, "mcp");
    assert!(!shell.bridge.enabled());
    assert!(named(&shell, "settings-mcp").is_some());
    visit(&shell, "workspace");
    assert!(named(&shell, "workspace-external-ai")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap()
        .is_active());
    click(&shell, "workspace-save");
    assert!(shell.project().access.external_ai);
    assert_eq!(opened(&shell), Some(Page::Settings));
    if let Some(toast) = shell.toast.upgrade() {
        toast.hide();
    }
    screenshot(&shell, "settings-workspace");
    let stale = button(&shell, "workspace-save");
    click(&shell, "workspace-external-ai");
    press(&shell, no_mod, key::Escape);
    stale.clicked();
    assert!(shell.project().access.external_ai);
    assert_eq!(opened(&shell), None);
    assert!(!shell.terminal.has_running_sessions());

    // The old contextual entry points still share the same stored values.
    shell.show(Page::Clipboard);
    pump(100);
    assert!(button(&shell, "Resume Clipboard History").is_sensitive());
    shell.show(Page::Menu);
    pump(150);
    click(&shell, "start-aster-settings");
    assert_eq!(opened(&shell), Some(Page::Settings));
    click(&shell, "settings-close");
    press(&shell, ctrl_alt, key::p);
    assert_eq!(opened(&shell), Some(Page::Taskbar));
    shell.close();
    shell.present("settings");
    pump(120);
    assert!(named(&shell, "aster-settings").is_some());
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(240);
        assert_eq!(shell.window.allocated_width(), 760);
        for entry in [
            "panel",
            "start",
            "terminal",
            "workspace",
            "mcp",
            "wallpaper",
            "graphics",
            "project-apps",
            "system",
            "keyboard",
            "widgets",
            "effects",
            "lumen",
            "clipboard",
        ] {
            visit(&shell, entry);
            fits(&shell);
            if matches!(
                entry,
                "workspace" | "terminal" | "mcp" | "wallpaper" | "panel"
            ) {
                screenshot(&shell, &format!("settings-small-{entry}"));
            }
        }
    }
    click(&shell, "settings-close");
    assert!(
        shell.settings_search.upgrade().is_none(),
        "closing settings released the view"
    );
    shell.window.close();
}

#[test]
#[ignore = "requires the private Wayland display"]
fn tray_system_status() {
    let shell = private_shell("status-config");
    let shortcut = Mod::CONTROL_MASK | Mod::MOD1_MASK;
    // A quiet inbox must still open the bell, never the device page.
    press(&shell, shortcut, key::n);
    assert_eq!(opened(&shell), Some(Page::Status(true)));
    assert!(named(&shell, "system-page").is_none());
    assert!(named(&shell, "notification-dnd").is_some());
    assert!(button(&shell, "Close Notifications").is_focus());
    click(&shell, "tray-system");
    assert_eq!(opened(&shell), Some(Page::Status(false)));
    assert!(named(&shell, "notification-dnd").is_none());
    until("system summary", || {
        named(&shell, "system-ollama").is_some()
    });
    fits(&shell);
    screenshot(&shell, "system-tray");
    assert!(named(&shell, "task-list").is_none());
    click(&shell, "status-tasks");
    until("running tasks", || named(&shell, "task-list").is_some());
    assert!(named(&shell, "system-page").is_none());
    assert!(named(&shell, "task-confirm").is_none());
    assert!(!button(&shell, "task-end").is_sensitive());
    fits(&shell);
    let check_performance_tabs = || {
        for (tab, content) in [
            ("status-history", "history-cpu"),
            ("status-diagnostics", "diagnostics-run"),
        ] {
            click(&shell, tab);
            until(content, || {
                named(&shell, content).is_some_and(|w| w.allocated_width() > 1)
            });
            assert!(named(&shell, "task-list").is_none());
            let scroll = named(&shell, content)
                .unwrap()
                .ancestor(gtk::ScrolledWindow::static_type())
                .unwrap()
                .downcast::<gtk::ScrolledWindow>()
                .unwrap();
            let x = scroll.hadjustment();
            assert!(x.upper() <= x.page_size() + 1., "{tab} overflows");
            fits(&shell);
        }
        assert!(named(&shell, "history-cpu").is_none());
        assert!(named(&shell, "diagnostics-clear").is_none());
    };
    check_performance_tabs();
    shell
        .notifications
        .calendar("Reminder", "Focus regression", false);
    click(&shell, "tray-notifications");
    assert_eq!(opened(&shell), Some(Page::Status(true)));
    assert!(button(&shell, "notification-clear").is_sensitive());
    assert!(button(&shell, "Close Notifications").is_focus());
    click(&shell, "notification-dnd");
    fits(&shell);
    screenshot(&shell, "notification-tray");
    shell.banner("Message", "sensitive approval surface", 2000);
    assert!(named(&shell, "notification-banner").is_none());
    press(&shell, shortcut, key::n);
    assert_eq!(opened(&shell), None);
    shell.banner("Plain Text", "<b>This must not be markup</b>", 1600);
    pump(120);
    assert!(named(&shell, "notification-banner").is_some());
    shell.banner("", "", 0);
    pump(20);
    assert!(named(&shell, "notification-banner").is_none());
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(200);
        click(&shell, "tray-system");
        fits(&shell);
        click(&shell, "status-tasks");
        fits(&shell);
        check_performance_tabs();
        press(&shell, shortcut, key::n);
        fits(&shell);
        screenshot(&shell, "notification-small");
    }
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn shortcut_reference() {
    let shell = private_shell("key-reference");
    let search_keys = || {
        named(&shell, "shortcut-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    let labels = || {
        tree(&named(&shell, "shortcut-results").unwrap())
            .into_iter()
            .filter(|w| w.is_mapped() && w.style_context().has_class("shortcut-label"))
            .map(|w| w.downcast::<gtk::Label>().unwrap().text().to_string())
            .collect::<Vec<_>>()
    };
    click(&shell, "Keyboard Shortcuts · Capture with Ctrl+Alt+K");
    let input = search_keys();
    assert!(input.has_focus() || input.is_focus());
    let height = shell
        .popup
        .borrow()
        .as_ref()
        .unwrap()
        .surface
        .allocated_height();
    assert!(labels().len() > 50);
    screenshot(&shell, "shortcut-reference");
    fits(&shell);
    input.set_text("start+a");
    pump(80);
    assert_eq!(labels(), ["Command Palette"]);
    assert_eq!(
        height,
        shell
            .popup
            .borrow()
            .as_ref()
            .unwrap()
            .surface
            .allocated_height()
    );
    input.set_text("ctrl shift v");
    pump(80);
    assert_eq!(labels(), ["Clipboard History", "Paste Clipboard"]);
    input.set_text("Ctrl+A");
    pump(80);
    assert_eq!(labels(), ["Select All on This Page"]);
    for (key, name) in [
        ("F3", "Split View"),
        ("F6", "Switch Pane"),
        ("Shift+F9", "Resize Places"),
        ("Ctrl+Shift+T", "Color Tag"),
    ] {
        input.set_text(key);
        pump(80);
        assert!(labels().iter().any(|label| label == name), "{key}");
    }
    input.set_text("Super+Shift+Left");
    pump(80);
    assert_eq!(
        labels().as_slice(),
        if shell.nested {
            &["Move Left"][..]
        } else {
            &[]
        }
    );
    input.set_text("zznoaction");
    pump(80);
    assert!(named(&shell, "shortcut-empty").is_some());
    press(&shell, Mod::empty(), key::Escape);
    assert!(input.text().is_empty());
    assert!(labels().len() > 50);
    press(&shell, Mod::empty(), key::Escape);
    assert!(opened(&shell).is_none());

    shell.show(Page::Settings);
    pump(100);
    visit(&shell, "keyboard");
    let field = search_keys();
    let choice = named(&shell, "shortcut-super-a")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(choice.active_text().as_deref(), Some("Command Palette"));
    assert_eq!(
        choice.accessible().unwrap().name().as_deref(),
        Some("Super+A opens")
    );
    let file = config::directory().join("super-a.json");
    assert!(
        !file.exists(),
        "visiting Keyboard Shortcuts never writes a default"
    );
    field.set_text("Win+A");
    pump(80);
    assert_eq!(labels(), ["Command Palette"]);
    // A failed write must keep the UI, index and live binding in agreement.
    std::fs::create_dir_all(&file).unwrap();
    choice.set_active(Some(1));
    pump(80);
    assert_eq!(choice.active_text().as_deref(), Some("Command Palette"));
    assert_eq!(labels(), ["Command Palette"]);
    assert_eq!(shell.super_a.get(), keyboard::SuperA::Palette);
    std::fs::remove_dir(&file).unwrap();
    choice.grab_focus();
    send_key(&shell, key::Down);
    assert_eq!(choice.active_text().as_deref(), Some("Quick Launcher"));
    assert_eq!(labels(), ["Quick Launcher"]);
    assert_eq!(
        config::load::<keyboard::SuperA>("super-a"),
        keyboard::SuperA::Quick
    );
    screenshot(&shell, "shortcut-super-a");
    shell.show(Page::Keys);
    pump(80);
    let tray = search_keys();
    tray.set_text("Windows+A");
    pump(80);
    assert_eq!(labels(), ["Quick Launcher"]);
    press(&shell, Mod::MOD4_MASK, key::a);
    assert_eq!(opened(&shell), Some(Page::Quick));
    press(&shell, Mod::MOD4_MASK, key::a);
    assert!(!shell.menu_open());
    press(&shell, Mod::SUPER_MASK | Mod::SHIFT_MASK, key::p);
    assert_eq!(opened(&shell), Some(Page::Palette));
    press(&shell, Mod::empty(), key::Escape);
    shell.show_setting("keyboard");
    pump(90);
    assert_eq!(field, search_keys());
    choice.set_active(Some(0));
    pump(80);
    assert_eq!(labels(), ["Command Palette"]);
    assert_eq!(
        config::load::<keyboard::SuperA>("super-a"),
        keyboard::SuperA::Palette
    );
    assert!(!tray.is_mapped());
    field.set_text("Ctrl+Space");
    pump(80);
    assert_eq!(labels(), ["Quick Launcher"]);
    field.set_text("lumen");
    pump(100);
    assert!(labels().iter().any(|label| label == "New File"));
    screenshot(&shell, "shortcut-lumen");
    fits(&shell);
    click(&shell, "frame-minimize");
    shell.show(Page::Keys);
    pump(80);
    assert!(search_keys().text().is_empty());
    search_keys().set_text("Meta+A");
    pump(80);
    assert_eq!(labels(), ["Command Palette"]);
    shell.show(Page::Settings);
    pump(90);
    assert_eq!(field, search_keys());
    assert_eq!(field.text(), "lumen");
    press(&shell, Mod::empty(), key::Escape);
    assert!(field.text().is_empty());
    assert!(shell.capture.borrow().is_none());
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland preferences_navigation on a private display"]
fn preferences_navigation() {
    let shell = private_shell("settings-navigation");
    shell.show(Page::Settings);
    pump(130);
    let visit = |id| visit(&shell, id);
    let here = |id| {
        assert!(
            named(&shell, &format!("settings-page-{id}")).is_some(),
            "{id}"
        );
        fits(&shell);
    };
    here("home");
    assert!(!button(&shell, "settings-back").is_sensitive());
    visit("panel");
    check_sidebar_order(&shell);
    click(&shell, "settings-group-connections");
    assert!(named(&shell, "settings-nav-bluetooth").is_some());
    // Revealing a group must not activate hardware or disturb a draft.
    here("panel");
    click(&shell, "settings-nav-bluetooth");
    here("bluetooth");
    press(&shell, Mod::MOD1_MASK, key::Left);
    here("panel");
    press(&shell, Mod::MOD1_MASK, key::Right);
    here("bluetooth");
    press(&shell, Mod::MOD1_MASK, key::Home);
    here("home");
    search(&shell).set_text("power");
    pump(90);
    assert!(named(&shell, "settings-nav-power").is_some());
    assert!(named(&shell, "settings-page-power").is_none());
    screenshot(&shell, "settings-search");
    click(&shell, "settings-clear");
    here("home");
    visit("session");
    assert!(named(&shell, "session-preview").is_some());
    assert!(named(&shell, "session-timeout").is_none());
    assert!(named(&shell, "session-lock-now").is_none());
    screenshot(&shell, "settings-lock-preview");
    visit("clipboard");
    screenshot(&shell, "settings-clipboard");
    visit("widgets");
    screenshot(&shell, "settings-widgets");
    click(&shell, "Create Widget");
    click(&shell, "Cancel");
    here("widgets");
    assert!(button(&shell, "Create Widget").is_sensitive());
    visit("workspace");
    click(&shell, "workspace-external-ai");
    let draft = named(&shell, "workspace-external-ai").unwrap();
    click(&shell, "frame-minimize");
    let remaps = Rc::new(Cell::new(0));
    draft.connect_map(glib::clone!(@strong remaps => move |_| remaps.set(remaps.get() + 1)));
    shell.show(Page::Status(false));
    pump(100);
    click(&shell, "status-network");
    here("network");
    assert_eq!(remaps.get(), 0, "a deep link briefly mapped the old page");
    press(&shell, Mod::MOD1_MASK, key::Left);
    here("workspace");
    assert_eq!(remaps.get(), 1);
    assert_eq!(draft, named(&shell, "workspace-external-ai").unwrap());
    assert!(!shell.project().access.external_ai);
    // Searching for a destructive action should only show its Settings
    // page. Even the management button opens the normal bin, without
    // beginning a review or granting permission to remove anything.
    search(&shell).set_text("empty recycle bin");
    pump(100);
    assert_eq!(opened(&shell), Some(Page::Settings));
    assert!(named(&shell, "settings-page-clipboard").is_none());
    click(&shell, "settings-nav-clipboard");
    here("clipboard");
    click(&shell, "Manage Bin");
    assert_eq!(opened(&shell), Some(Page::Trash));
    assert!(button(&shell, "Open Bin").is_mapped());
    assert!(button(&shell, "Empty Recycle Bin…").is_mapped());
    shell.close();
    shell.show(Page::Settings);
    pump(130);
    click(&shell, "settings-close");
    shell.window.close();
}

#[test]
#[ignore = "requires the private Wayland fixture"]
fn startup_and_window_preferences() {
    // Use the real client, including a connected datagram and an abstract
    // reply address. A fake peer supplies known rectangles in this GTK
    // test. The packaged KMS exercise covers actual compositor geometry.
    use std::os::unix::net::UnixDatagram;
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let directory = tempfile::tempdir().unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let peer = UnixDatagram::bind(directory.path().join("windows")).unwrap();
    env::set_var("ASTER_SESSION_DIR", directory.path());
    env::set_var("ASTER_NESTED", "1");
    let thread = std::thread::spawn(move || {
        peer.set_read_timeout(Some(Duration::from_secs(12)))
            .unwrap();
        let mut requests = vec![];
        loop {
            let mut data = [0u8; 32768];
            let (len, addr) = peer.recv_from(&mut data).unwrap();
            let req = serde_json::from_slice::<serde_json::Value>(&data[..len]).unwrap();
            if req == "finish" {
                break;
            }
            let answer = if req == "inventory" {
                serde_json::json!({"windows":[
                    {"instance":41,"slot":{"key":{"app":"io.asterdesktop.Lumen","ordinal":0,"output":"DP-1"},
                       "rect":[0,0,5000,10000]}},
                    {"instance":42,"slot":{"key":{"app":"io.asterdesktop.Lumen","ordinal":1,"output":"DP-1"},
                       "rect":[5000,0,5000,10000]}}
                ]})
            } else if req.get("restore").is_some() {
                serde_json::json!({"moved":2})
            } else if req.get("place").is_some() {
                serde_json::json!({"moved":1})
            } else {
                requests.push(req);
                continue;
            };
            peer.send_to_addr(&serde_json::to_vec(&answer).unwrap(), &addr)
                .unwrap();
            requests.push(req);
        }
        requests
    });
    let shell = private_shell("window-controls-test");
    let check = |id: &str| {
        named(&shell, id)
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let field = |id: &str| named(&shell, id).unwrap().downcast::<gtk::Entry>().unwrap();
    shell.show_setting("windows");
    until("window list", || {
        named(&shell, "window-move").is_some_and(|b| b.is_sensitive())
    });
    let remember = check("windows-remember");
    assert!(remember.is_active());
    assert_eq!(
        remember.accessible().unwrap().name().as_deref(),
        Some("Remember Window Positions and Sizes")
    );
    assert!(crate::shell::settings::windows::remember_enabled());
    remember.grab_focus();
    assert!(shell.focus_host().activate_focus());
    pump(290);
    assert!(!crate::shell::settings::windows::remember_enabled());
    assert!(check("windows-snap").is_active());
    assert!(crate::shell::settings::windows::snap_enabled());
    let zone = button(&shell, "window-position-5");
    assert_eq!(
        zone.accessible().unwrap().name().as_deref(),
        Some("Right Half")
    );
    zone.grab_focus();
    assert!(shell
        .focus_host()
        .focused_widget()
        .is_some_and(|w| w.widget_name() == "window-position-5"));
    send_key(&shell, key::space);
    send_key(&shell, key::Up);
    assert!(button(&shell, "window-position-2")
        .downcast::<gtk::RadioButton>()
        .unwrap()
        .is_active());
    send_key(&shell, key::Down);
    click(&shell, "window-move");
    screenshot(&shell, "settings-windows");
    click(&shell, "window-remember");
    check("windows-snap").set_active(false);
    assert!(!crate::shell::settings::windows::snap_enabled());
    click(&shell, "Saved Layouts");
    field("window-layout-name").set_text("Development");
    click(&shell, "window-save");
    until("saved layout", || named(&shell, "window-restore").is_some());
    click(&shell, "window-restore");
    until("restore count", || {
        named(&shell, "windows-status")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .ends_with("2 / 2")
    });
    screenshot(&shell, "settings-saved-layouts");
    click(&shell, "window-remove-layout");
    assert!(button(&shell, "window-cancel-remove").has_focus());
    click(&shell, "window-cancel-remove");
    click(&shell, "App Rules");
    let state: serde_json::Value = config::load("window-management");
    assert_eq!(state["options"]["rules"][0]["zone"], "right");
    assert_eq!(state["layouts"][0]["name"], "Development");
    assert!(!state["layouts"].to_string().contains("instance"));
    assert_eq!(state["layouts"][0]["slots"][1]["rect"][0], 5000);
    assert_eq!(state["options"]["snap"], false);
    field("window-rule-app").set_text("org.example.Editor");
    click(&shell, "window-save-rule");
    screenshot(&shell, "settings-app-rules");
    click(&shell, "window-remove-rule");
    assert!(field("window-rule-app").has_focus());
    visit(&shell, "compatibility");
    let x11 = check("settings-xwayland");
    assert!(!x11.is_active());
    assert!(x11
        .accessible()
        .unwrap()
        .description()
        .unwrap()
        .contains("Sign out and back in"));
    x11.grab_focus();
    assert!(x11.has_focus());
    assert!(shell.focus_host().activate_focus());
    pump(290);
    assert!(x11.has_focus() && x11.is_active());
    if shell.nested
        && std::path::Path::new("/usr/bin/Xwayland").is_file()
        && env::var_os("DISPLAY").is_none()
    {
        let hint = named(&shell, "settings-wayland-only-hint")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap();
        assert!(hint.text().contains("may have failed to start"));
        x11.set_active(false);
        assert!(hint.text().contains("currently off"));
        x11.set_active(true);
        assert!(hint.text().contains("Sign in again"));
    }
    assert_eq!(crate::session::startup_mode(), "xwayland");
    screenshot(&shell, "settings-compatibility");
    visit(&shell, "updates");
    let once = check("settings-safe-start");
    once.set_active(true);
    screenshot(&shell, "settings-updates");
    let current = crate::lock_profile(&config::directory()).unwrap();
    assert_eq!(crate::session::startup_mode(), "wayland");
    assert!(config::load::<bool>("safe-start"));
    drop(current);
    assert_eq!(crate::session::startup_mode(), "safe");
    assert_eq!(crate::session::startup_mode(), "xwayland");
    visit(&shell, "agent-activity");
    screenshot(&shell, "settings-agent-activity");
    visit(&shell, "windows");
    until("refreshed live list", || {
        named(&shell, "window-move").is_some_and(|b| b.is_sensitive())
    });
    assert!(!check("windows-snap").is_active());
    assert!(!check("windows-remember").is_active());
    assert!(!crate::shell::remember_app_windows());
    check("windows-remember").set_active(true);
    assert!(crate::shell::remember_app_windows());
    click(&shell, "Saved Layouts");
    click(&shell, "window-remove-layout");
    click(&shell, "window-confirm-remove");
    assert!(field("window-layout-name").has_focus());
    assert!(named(&shell, "window-restore").is_none());
    let state: serde_json::Value = config::load("window-management");
    assert_eq!(state["layouts"], serde_json::json!([]));
    assert_eq!(state["options"]["rules"].as_array().unwrap().len(), 1);
    shell.window.close();
    let stop = UnixDatagram::unbound().unwrap();
    stop.send_to(br#""finish""#, directory.path().join("windows"))
        .unwrap();
    let requests = thread.join().unwrap();
    assert!(requests.iter().any(|r| r["configure"]["snap"] == false));
    assert!(requests.iter().any(|r| r["configure"]["remember"] == false));
    assert!(requests
        .iter()
        .any(|r| r["place"][0] == 41 && r["place"][2] == "right"));
    assert!(requests
        .iter()
        .any(|r| r["restore"][0]["key"]["output"] == "DP-1"));
}

#[test]
#[ignore = "scripts/test-wayland [--nested] mouse_preferences"]
fn mouse_preferences() {
    let shell = private_shell("mouse-settings");
    let file = config::directory().join("mouse.json");
    shell.show(Page::Settings);
    pump(150);
    press(&shell, Mod::CONTROL_MASK, key::f);
    let input = search(&shell);
    input.set_text("mouse smoothing");
    input.emit_activate();
    pump(130);
    let scale = |id| named(&shell, id).unwrap().downcast::<gtk::Scale>().unwrap();
    let toggle = |id| {
        named(&shell, id)
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let status = || {
        named(&shell, "mouse-status")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    let state = || config::load::<serde_json::Value>("mouse");
    assert!(!file.exists());
    assert!(status().contains("preview"));
    assert_eq!(scale("mouse-speed").value(), 0.);
    assert_eq!(scale("mouse-smoothing").value(), 0.);
    assert_eq!(scale("mouse-scroll").value(), 100.);
    assert!(toggle("mouse-acceleration").is_active());
    assert!(!toggle("mouse-swap").is_active() && !toggle("mouse-natural").is_active());
    for (id, name) in [
        ("mouse-speed", "Pointer Speed"),
        ("mouse-acceleration", "Pointer Acceleration"),
        ("mouse-smoothing", "Mouse Smoothing"),
        ("mouse-swap", "Swap Left and Right Buttons"),
        ("mouse-natural", "Reverse Scrolling"),
        ("mouse-scroll", "Scroll Speed"),
    ] {
        let widget = named(&shell, id).unwrap();
        assert!(widget.can_focus());
        assert_eq!(widget.accessible().unwrap().name().as_deref(), Some(name));
        assert!(widget.allocated_height() >= 36);
    }
    let speed = scale("mouse-speed");
    speed.grab_focus();
    send_key(&shell, key::Right);
    until("keyboard mouse speed", || state()["speed"] == 1);
    scale("mouse-smoothing").set_value(38.);
    toggle("mouse-acceleration").set_active(false);
    let swap = toggle("mouse-swap");
    swap.grab_focus();
    assert!(shell.focus_host().activate_focus());
    pump(290);
    assert!(state()["swap_buttons"] == true);
    screenshot(&shell, "settings-mouse");
    assert!(shell.focus_host().activate_focus());
    pump(290);
    assert!(state()["swap_buttons"] == false);
    toggle("mouse-natural").set_active(true);
    scale("mouse-scroll").set_value(165.);
    // Navigate away immediately, before the last slider timer fires.
    shell.close();
    pump(140);
    assert_eq!(
        state(),
        serde_json::json!({
            "speed":1,"acceleration":false,"smoothing":38,
            "swap_buttons":false,"natural_scroll":true,"scroll_speed":165
        })
    );
    shell.show_setting("mouse");
    pump(150);
    assert!(toggle("mouse-natural").is_active());
    assert_eq!(scale("mouse-scroll").value(), 165.);
    click(&shell, "mouse-reset");
    assert!(scale("mouse-speed").is_focus());
    assert_eq!(state()["scroll_speed"], 100);
    assert_eq!(state()["smoothing"], 0);
    assert_eq!(state()["speed"], 0);
    assert!(!button(&shell, "mouse-reset").is_sensitive());
    // A failed save restores the old controls and never changes a device.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    toggle("mouse-swap").set_active(true);
    assert!(!toggle("mouse-swap").is_active());
    assert!(status().contains("Could not save"));
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] mouse_preferences_compact"]
fn mouse_preferences_compact() {
    let shell = private_shell("mouse-compact");
    config::save(
        "settings-window",
        &serde_json::json!({"width":660,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    visit(&shell, "mouse");
    pump(180);
    for id in [
        "mouse-speed",
        "mouse-acceleration",
        "mouse-smoothing",
        "mouse-swap",
        "mouse-natural",
        "mouse-scroll",
    ] {
        let w = named(&shell, id).unwrap();
        w.grab_focus();
        pump(100);
        assert!(w.is_focus(), "{id}");
        let view = w.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
        let (x, y) = w.translate_coordinates(&view, 0, 0).unwrap();
        assert!(
            x >= 0 && x + w.allocated_width() <= view.allocated_width(),
            "{id}"
        );
        assert!(
            y >= 0 && y + w.allocated_height() <= view.allocated_height(),
            "{id} y={y} height={} view={}",
            w.allocated_height(),
            view.allocated_height()
        );
    }
    fits(&shell);
    screenshot(&shell, "settings-mouse-compact");
    visit(&shell, "windows");
    pump(150);
    let w = named(&shell, "windows-remember").unwrap();
    w.grab_focus();
    fits(&shell);
    screenshot(&shell, "settings-memory-compact");
    shell.window.close();
}
