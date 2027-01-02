//! Exercise the real GTK theme, focus, workspace player, and smallest
//! Settings frame on the private compositor. No host appearance changes.
use super::*;
use crate::{accessibility, config};
use std::fs;

fn text_size(shell: &Shell) -> i32 {
    named(shell, "access-contrast")
        .unwrap()
        .pango_context()
        .font_description()
        .unwrap()
        .size()
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] reading_and_motion"]
fn reading_and_motion() {
    let shell = private_shell("reading");
    let path = config::directory().join("accessibility.json");
    let wallpaper = config::directory().join("wallpaper.json");
    shell.board.use_preset("Northlight").unwrap();
    until("first wallpaper frame", || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, b)| t > 0. && b)
    });
    let original = fs::read(&wallpaper).unwrap();
    shell.show_setting("accessibility");
    pump(230);
    assert!(!path.exists());
    assert!(!button(&shell, "access-reset").is_sensitive());
    screenshot(&shell, "accessibility");
    let standard = text_size(&shell);
    for name in [
        "access-size-100",
        "access-size-110",
        "access-size-125",
        "access-contrast",
        "access-motion",
    ] {
        let widget = named(&shell, name).unwrap();
        assert!(
            !widget
                .accessible()
                .and_then(|info| info.name())
                .unwrap_or_default()
                .is_empty(),
            "{name} has no accessible name"
        );
        widget.grab_focus();
        assert!(widget.is_focus(), "Cannot reach {name}");
    }
    click(&shell, "access-size-110");
    pump(160);
    let large = text_size(&shell);
    click(&shell, "access-size-125");
    pump(180);
    let larger = text_size(&shell);
    assert!(
        standard < large && large < larger,
        "Font sizes {standard}, {large}, {larger}"
    );
    click(&shell, "access-contrast");
    let old = gtk::Settings::default().unwrap().is_gtk_enable_animations();
    click(&shell, "access-motion");
    assert!(!gtk::Settings::default().unwrap().is_gtk_enable_animations());
    assert!(accessibility::reduce_motion());
    until("player to stop", || {
        shell.board.animation_state().is_some_and(|(_, b)| !b)
    });
    let frozen = shell.board.animation_state();
    screenshot(&shell, "accessibility-contrast");
    assert_eq!(shell.board.animation_state(), frozen);
    assert_eq!(fs::read(&wallpaper).unwrap(), original);
    assert_eq!(
        config::load::<serde_json::Value>("accessibility"),
        serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true})
    );
    // Failed atomic writes must not leave a toggle claiming a change.
    let blocked = path.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    click(&shell, "access-motion");
    assert!(accessibility::reduce_motion());
    assert!(named(&shell, "access-error").is_some());
    click(&shell, "access-size-100");
    pump(100);
    assert_eq!(text_size(&shell), larger);
    let selected = named(&shell, "access-size-125")
        .unwrap()
        .downcast::<gtk::RadioButton>()
        .unwrap();
    assert!(selected.is_active());
    fs::remove_dir(&blocked).unwrap();

    shell.show_setting("wallpaper");
    pump(210);
    assert!(named(&shell, "wallpaper-rate").is_some());
    assert!(!all_widgets(&shell).iter().any(|w| w.is_mapped()
        && w.downcast_ref::<gtk::Button>()
            .is_some_and(|b| b.label().as_deref() == Some("Resume Animation"))));
    shell.show_setting("accessibility");
    pump(140);
    click(&shell, "access-reset");
    pump(140);
    assert_eq!(text_size(&shell), standard);
    assert_eq!(
        gtk::Settings::default().unwrap().is_gtk_enable_animations(),
        old
    );
    until("animation resumption", || {
        shell
            .board
            .animation_state()
            .is_some_and(|(t, active)| t > frozen.unwrap().0 && active)
    });
    assert_eq!(fs::read(&wallpaper).unwrap(), original);
    // A pause already selected by the user must survive a policy cycle.
    shell.show_setting("wallpaper");
    pump(180);
    click(&shell, "Pause Animation");
    let saved_pause = fs::read(&wallpaper).unwrap();
    shell.show_setting("accessibility");
    pump(120);
    click(&shell, "access-motion");
    click(&shell, "access-motion");
    pump(140);
    assert!(!shell.board.animation_state().unwrap().1);
    assert_ne!(original, saved_pause);
    assert_eq!(fs::read(wallpaper).unwrap(), saved_pause);
    shell.close();
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] scaled_preferences"]
fn scaled_preferences() {
    check_scaled_preferences(false);
}

#[test]
#[ignore = "scripts/test-wayland [--nested] scaled_preferences_spanish"]
fn scaled_preferences_spanish() {
    check_scaled_preferences(true);
}

fn check_compact_navigation(shell: &Rc<Shell>, prefix: &str) {
    let index = named(shell, "settings-index").unwrap();
    for link in tree(&index)
        .into_iter()
        .filter(|w| w.widget_name().starts_with("settings-nav-"))
    {
        assert!(
            link.allocated_height() >= 44,
            "{} has a cramped target",
            link.widget_name()
        );
        for label in tree(&link)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
        {
            assert!(
                !label.layout().unwrap().is_ellipsized(),
                "Truncated index label {}",
                label.text()
            );
        }
    }
    press(shell, Mod::CONTROL_MASK, key::f);
    let query = named(shell, "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    query.set_text("power");
    pump(100);
    let keys = named(shell, "settings-result-keys").unwrap();
    let row = button(shell, "settings-nav-power");
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert!(query.is_focus() && keys.is_mapped());
    row.grab_focus();
    pump(120);
    ui::capture_widget(&frame, &format!("{prefix}-results"));
    let doubled = gtk::CssProvider::new();
    doubled
        .load_from_data(
            b"#aster-settings label {font-size:28px;}
        #aster-settings .settings-title {font-size:38px;}
        #aster-settings .pref-help, #aster-settings .settings-scope {font-size:26px;}",
        )
        .unwrap();
    let screen = gdk::Screen::default().unwrap();
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &doubled,
        gtk::STYLE_PROVIDER_PRIORITY_USER,
    );
    pump(210);
    ui::capture_widget(&frame, &format!("{prefix}-results-double"));
    assert!(frame.allocated_width() <= 700 && frame.allocated_height() <= 450);
    assert!(row.is_focus());
    let scroll = row.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (x, y) = row.translate_coordinates(&scroll, 0, 0).unwrap();
    assert!(x >= 0 && x + row.allocated_width() <= scroll.allocated_width());
    assert!(y >= 0 && y + row.allocated_height() <= scroll.allocated_height() + 1);
    gtk::StyleContext::remove_provider_for_screen(&screen, &doubled);
    pump(140);
    press(shell, Mod::empty(), key::Escape);
    assert!(query.text().is_empty() && query.is_focus());
}

fn check_scaled_preferences(spanish: bool) {
    // Both languages can run on one disposable display. Keep their
    // contrast and motion toggles independent when the runner reuses HOME.
    let shell = private_shell(if spanish {
        "readable-settings-es"
    } else {
        "readable-settings"
    });
    let prefix = if spanish {
        config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
        crate::locale::initialize();
        "scaled-es"
    } else {
        "scaled"
    };
    if !shell.nested {
        shell.window.resize(760, 560);
        pump(180);
    }
    config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    shell.show_setting("accessibility");
    pump(140);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    assert!(accessibility::reduce_motion());
    click(&shell, "settings-home");
    pump(100);
    super::settings::check_index_order(&shell, spanish);
    screenshot(&shell, &format!("{prefix}-home"));
    check_compact_navigation(&shell, prefix);
    let mut clipped = Vec::new();
    for entry in crate::shell::settings::ENTRIES {
        shell.show_setting(entry.id);
        pump(90);
        let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let page = named(&shell, &format!("settings-page-{}", entry.id)).unwrap();
        let overflow = tree(&page)
            .into_iter()
            .filter(|w| w.is_mapped())
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .any(|s| {
                let h = s.hadjustment();
                h.upper() > h.page_size() + 1. && s.hscrollbar().is_some_and(|w| w.is_mapped())
            });
        if overflow || frame.allocated_width() > 700 || frame.allocated_height() > 450 {
            clipped.push((
                entry.id,
                frame.allocated_width(),
                frame.allocated_height(),
                overflow,
            ));
        }
        if !shell.nested || matches!(entry.id, "accessibility" | "panel" | "network" | "effects") {
            screenshot(&shell, &format!("{prefix}-{}", entry.id));
        }
        if entry.id == "keyboard" {
            let choice = named(&shell, "shortcut-super-a")
                .unwrap()
                .downcast::<gtk::ComboBoxText>()
                .unwrap();
            let (name, title) = if spanish {
                ("Super+A abre", "Paleta de comandos")
            } else {
                ("Super+A opens", "Command Palette")
            };
            assert_eq!(choice.accessible().unwrap().name().as_deref(), Some(name));
            assert_eq!(choice.active_text().as_deref(), Some(title));
            let query = named(&shell, "shortcut-search")
                .unwrap()
                .downcast::<gtk::SearchEntry>()
                .unwrap();
            for term in [title, "Win+A"] {
                query.set_text(term);
                pump(65);
                assert!(tree(&page).into_iter().any(|row| {
                    row.is_mapped()
                        && row.style_context().has_class("shortcut-label")
                        && row
                            .downcast::<gtk::Label>()
                            .is_ok_and(|label| label.text() == title)
                }));
            }
            choice.grab_focus();
            assert!(
                choice.is_focus()
                    || shell
                        .focus_host()
                        .focused_widget()
                        .is_some_and(|w| w.is_ancestor(&choice))
            );
            screenshot(&shell, &format!("{prefix}-super-a"));
        }
        if entry.id == "effects" {
            let scroll = tree(&page)
                .into_iter()
                .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .unwrap();
            let a = scroll.vadjustment();
            a.set_value(a.upper() - a.page_size());
            screenshot(&shell, &format!("{prefix}-animations"));
        }
        if entry.id == "windows" {
            for name in ["Saved Layouts", "App Rules"] {
                click(&shell, crate::locale::tr(name));
                pump(95);
                assert!(frame.allocated_width() <= 700, "{name}");
                for scroll in tree(&page)
                    .into_iter()
                    .filter(|w| w.is_mapped())
                    .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                {
                    let h = scroll.hadjustment();
                    assert!(
                        !scroll.hscrollbar().is_some_and(|w| w.is_mapped())
                            || h.upper() <= h.page_size() + 1.,
                        "{name} overflows"
                    );
                }
            }
        }
    }
    shell.close();
    assert!(clipped.is_empty(), "Oversized settings pages {clipped:?}");
}
