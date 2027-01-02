//! Exercise the real revealer, both editors and the native layer's input
//! target. Only run on the private compositor, never in the user's session.
use super::*;
use gtk::RevealerTransitionType::{Crossfade, SlideDown, SlideUp};
use std::cell::Cell;

fn view(shell: &Shell) -> gtk::Revealer {
    shell.taskbar().root.child().unwrap().downcast().unwrap()
}

fn selector(shell: &Shell) -> gtk::ComboBoxText {
    named(shell, "panel-hide-animation")
        .unwrap()
        .downcast()
        .unwrap()
}

fn crossing(shell: &Shell, inside: bool) {
    let (kind, signal) = if inside {
        (gdk::EventType::EnterNotify, "enter-notify-event")
    } else {
        (gdk::EventType::LeaveNotify, "leave-notify-event")
    };
    let event = gdk::Event::new(kind)
        .downcast::<gdk::EventCrossing>()
        .unwrap();
    shell
        .taskbar()
        .root
        .emit_by_name::<bool>(signal, &[&*event]);
}

fn hidden(shell: &Shell) {
    let panel = shell.taskbar();
    until("release the panel's visible and input area", || {
        !view(shell).reveals_child()
            && !view(shell).is_child_revealed()
            && panel.root.allocated_height() == 4
            && shell.layers.as_ref().is_none_or(|l| {
                l.panel.allocated_height()
                    == 4 + panel.root.margin_top() + panel.root.margin_bottom()
            })
    });
    // The last frame can queue a GTK resize even when the edge already
    // reports its final height. Let it complete before drawing offscreen.
    pump(70);
    assert_eq!(panel.reserve(), 0);
    transparent_edge(shell);
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] panel_hide_animations"]
fn panel_hide_animations() {
    let shell = private_shell("panel-motion");
    let panel = shell.taskbar();
    let view = view(&shell);
    let faded = Rc::new(Cell::new(false));
    view.connect_opacity_notify(glib::clone!(@strong faded => move |w| {
        if w.opacity() > 0. && w.opacity() < 1. {
            faded.set(true);
        }
    }));

    for (layout, edge, choice, effect, direction) in [
        ("Taskbar", "Bottom", 0, "slide", SlideUp),
        ("Taskbar", "Bottom", 1, "fade", Crossfade),
        ("Dock", "Top", 3, "instant", SlideDown),
        ("Dock", "Bottom", 1, "fade", Crossfade),
        ("Dock", "Top", 2, "slide_fade", SlideDown),
    ] {
        open_panel(&shell);
        pump(200);
        click(&shell, layout);
        click(&shell, edge);
        if choice == 2 {
            click(&shell, "Wave");
        }
        click(&shell, "Behavior");
        let combo = selector(&shell);
        let sample = named(&shell, "panel-motion-revealer")
            .unwrap()
            .downcast::<gtk::Revealer>()
            .unwrap();
        if choice == 0 {
            visibility(&shell, 1);
            scale(&shell, "Hide Delay", 0.);
            scale(&shell, "Reveal Delay", 0.);
        }
        combo.set_active(Some(choice));
        click(&shell, "panel-motion-play");
        assert!(!sample.reveals_child() && view.reveals_child());
        until("sample returns to rest", || {
            sample.reveals_child() && sample.is_child_revealed()
        });
        if choice == 2 {
            screenshot(&shell, "dock-motion-preview");
        }
        click(&shell, "Done");
        hidden(&shell);
        // Closing the editor removes its task. Compare the edge with
        // the visible Dock containing the same set of app buttons.
        let width = panel.root.allocated_width();
        let prefs: serde_json::Value = crate::config::load("taskbar");
        let style = if layout == "Dock" {
            "dock_style"
        } else {
            "bar_style"
        };
        assert_eq!(prefs[style]["hide_animation"], effect);
        if layout == "Dock" {
            assert_eq!(prefs["bar_style"]["hide_animation"], "fade");
        }

        // A fast retreat and return must reverse from the current frame.
        faded.set(false);
        crossing(&shell, true);
        assert!(view.reveals_child());
        assert_eq!(view.transition_type(), direction);
        assert_eq!(view.is_child_revealed(), choice == 3);
        pump(45);
        crossing(&shell, false);
        assert!(!view.reveals_child());
        pump(24);
        crossing(&shell, true);
        until("panel completely visible again", || {
            view.is_child_revealed()
                && view.reveals_child()
                && panel.root.allocated_height() == panel.height()
        });
        assert_eq!(view.opacity(), 1.);
        assert_eq!(
            panel.root.allocated_width(),
            width,
            "edge width for {effect}"
        );
        assert_eq!(
            faded.get(),
            matches!(choice, 1 | 2),
            "intermediate opacity for {effect}"
        );
        crossing(&shell, false);
        hidden(&shell);
    }
    // The same animation also follows window coverage, independent of
    // pointer crossings. Keep Wave enabled with its transparent headroom.
    open_panel(&shell);
    click(&shell, "Behavior");
    visibility(&shell, 2);
    assert_eq!(selector(&shell).active(), Some(2));
    click(&shell, "Done");
    until("uncovered Dock", || {
        view.reveals_child() && view.is_child_revealed()
    });
    shell.terminal();
    hidden(&shell);
    shell.terminal();
    until("Dock after the drawer closes", || {
        view.reveals_child() && view.is_child_revealed()
    });
    assert_eq!(view.opacity(), 1.);
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland panel_motion_settings"]
fn panel_motion_settings() {
    let shell = private_shell_at("motion-settings", 760, 560);
    crate::config::save(
        "settings-window",
        &serde_json::json!({"width":700,"height":450}),
    )
    .unwrap();
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    pump(170);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    click(&shell, "access-motion");
    let search = |query: &str| {
        let entry = named(&shell, "settings-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap();
        entry.set_text(query);
        entry.emit_activate();
        pump(150);
        assert!(named(&shell, "settings-page-panel").is_some());
    };
    search("onda del dock");
    assert!(!shell.taskbar().is_dock());
    assert!(button(&shell, "Taskbar").is_focus());
    search("animaciones del dock");
    let combo = selector(&shell);
    let focus = || {
        combo.is_focus()
            || shell
                .focus_host()
                .focused_widget()
                .is_some_and(|w| w.is_ancestor(&combo))
    };
    assert!(focus());
    assert_eq!(combo.active_text().as_deref(), Some("Deslizar"));
    assert_eq!(
        combo.accessible().unwrap().name().as_deref(),
        Some("Animación de la barra")
    );
    assert!(combo.allocated_height() >= 44);
    assert!(!button(&shell, "panel-motion-play").is_sensitive());
    assert!(!crate::config::directory().join("taskbar.json").exists());
    let page = named(&shell, "settings-page-panel").unwrap();
    let frame = shell.popup.borrow().as_ref().unwrap().surface.clone();
    assert!(frame.allocated_width() <= 700 && frame.allocated_height() <= 450);
    for scroll in tree(&page)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
    {
        let h = scroll.hadjustment();
        assert!(h.upper() <= h.page_size() + 1.);
    }
    combo.set_active(Some(2));
    assert!(focus());
    assert_eq!(combo.active_text().as_deref(), Some("Deslizar y fundir"));
    screenshot(&shell, "panel-motion-contrast-es");
    visibility(&shell, 1);
    scale(&shell, "Hide Delay", 0.);
    scale(&shell, "Reveal Delay", 0.);
    shell.close();
    hidden(&shell);
    crossing(&shell, true);
    assert!(view(&shell).is_child_revealed());
    assert_eq!(view(&shell).transition_duration(), 0);
    let saved: serde_json::Value = crate::config::load("taskbar");
    assert_eq!(saved["bar_style"]["hide_animation"], "slide_fade");
    crossing(&shell, false);
    hidden(&shell);
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-motion");
    search("hide and reveal");
    assert!(button(&shell, "panel-motion-play").is_sensitive());
    assert_eq!(selector(&shell).active(), Some(2));
    let play = button(&shell, "panel-motion-play");
    let viewport = play.ancestor(gtk::Viewport::static_type()).unwrap();
    screenshot(&shell, "panel-motion-active-es");
    let (_, y) = play.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(
        y >= 0 && y + play.allocated_height() <= viewport.allocated_height(),
        "preview button at {y}..{} of {}",
        y + play.allocated_height(),
        viewport.allocated_height()
    );
    shell.close();
    hidden(&shell);
    crossing(&shell, true);
    assert!(view(&shell).transition_duration() > 0);
    shell.show_setting("panel");
    pump(160);
    click(&shell, "Dock");
    search("onda del dock");
    assert!(shell.taskbar().is_dock());
    assert!(button(&shell, "Single Icon").is_focus());
    assert!(named(&shell, "Wave Size").is_none());
    shell.window.close();
}
