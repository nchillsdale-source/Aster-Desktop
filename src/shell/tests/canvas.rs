//! Disposable Wayland clients only. These scenarios exercise the actual
//! shell routes, project registry and compositor seat in a private guest.
use super::*;
use crate::config;
use std::fs;

fn project(shell: &Shell, name: &str) -> u64 {
    let root = glib::home_dir().join(name);
    fs::create_dir_all(&root).unwrap();
    shell.open_project(&root, name).unwrap();
    shell.project().id
}

fn client(shell: &Shell, title: &str) -> (gtk::Window, u32) {
    let windows = shell.taskbar().windows();
    let client = gtk::Window::new(gtk::WindowType::Toplevel);
    client.set_title(title);
    client.set_default_size(370, 235);
    client.show_all();
    until(title, || {
        windows
            .active_id()
            .and_then(|id| windows.title(id))
            .as_deref()
            == Some(title)
    });
    (client, windows.active_id().unwrap())
}

fn check_targets(shell: &Shell) {
    for control in tree(&named(shell, "aster-canvas").unwrap())
        .into_iter()
        .filter(|w| w.is_mapped() && w.can_focus() && w.is::<gtk::Button>())
    {
        let name = control.widget_name();
        let (w, h) = (control.allocated_width(), control.allocated_height());
        assert!(w >= 44 && h >= 44, "{name} only {w} × {h}");
        assert!(
            control
                .accessible()
                .and_then(|a| a.name())
                .is_some_and(|s| !s.is_empty()),
            "{name} has no accessible name"
        );
    }
}

#[test]
#[ignore = "scripts/test-wayland [--nested] canvas_project_navigation"]
fn canvas_project_navigation() {
    let shell = private_shell_at("canvas-project-navigation", 780, 490);
    let studio = project(&shell, "Studio");
    for name in ["Research", "Travel", "Photographs", "Notes", "Weekend"] {
        project(&shell, name);
    }
    shell.switch_workspace(studio).unwrap();
    let studio_name = format!("canvas-desk-{studio}");
    press(&shell, Mod::SUPER_MASK | Mod::SHIFT_MASK, key::space);
    until("current workspace focused", || {
        named(&shell, &studio_name).is_some_and(|w| w.is_focus())
    });
    pump(255);
    check_targets(&shell);
    screenshot(&shell, "canvas-projects");
    press(&shell, Mod::CONTROL_MASK, key::minus);
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("80%")
    );
    press(&shell, Mod::CONTROL_MASK, key::plus);
    click(&shell, "canvas-larger");
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("120%")
    );
    pump(255);
    screenshot(&shell, "canvas-zoomed");
    click(&shell, "canvas-larger");
    click(&shell, "canvas-larger");
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("160%")
    );
    assert!(!button(&shell, "canvas-larger").is_sensitive());
    press(&shell, Mod::empty(), key::Home);
    assert!(button(&shell, "canvas-desk-0").is_focus());
    press(&shell, Mod::empty(), key::Page_Down);
    assert!(named(&shell, "canvas-desk-0").is_none());
    press(&shell, Mod::empty(), key::Page_Up);
    press(&shell, Mod::empty(), key::Right);
    assert!(button(&shell, &studio_name).is_focus());
    press(&shell, Mod::CONTROL_MASK, key::_0);
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("100%")
    );
    press(&shell, Mod::empty(), key::Home);
    let stale = button(&shell, "canvas-desk-0");
    stale.clicked();
    shell.close_page(Page::Canvas);
    pump(290);
    // An abandoned zoom must never switch projects after Escape.
    if crate::effects::effective_switching(false).workspace != crate::effects::SwitchStyle::Off {
        assert_eq!(shell.project().id, studio);
    }
    shell.show_canvas();
    pump(150);
    stale.clicked();
    assert_eq!(opened(&shell), Some(Page::Canvas));
    press(&shell, Mod::empty(), key::Home);
    press(&shell, Mod::empty(), key::Return);
    until("keyboard activation of Home", || {
        shell.project().id == 0 && opened(&shell) != Some(Page::Canvas)
    });
    shell.show(Page::Overview);
    click(&shell, "overview-canvas");
    until("Canvas from Overview", || {
        named(&shell, "canvas-desk-0").is_some()
    });
    click(&shell, "canvas-projects");
    assert_eq!(opened(&shell), Some(Page::Workspaces));
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested canvas_live_window_moves"]
fn canvas_live_window_moves() {
    use super::frames::{event, point, position};
    let shell = private_shell("canvas-live-windows");
    if !shell.nested {
        return;
    }
    let studio = project(&shell, "Editorial");
    let field = project(&shell, "Field notes");
    shell.switch_workspace(studio).unwrap();
    let tasks = shell.taskbar().tasks();
    let windows = shell.taskbar().windows();
    assert!(
        windows.manages_projects(),
        "Use the private project compositor for this test"
    );
    let (editor, first) = client(&shell, "Sketches");
    let (browser, second) = client(&shell, "Travel guide");
    assert!(tasks.assign(first, Some(studio)));
    assert!(tasks.assign(second, None));
    shell.show_canvas();
    pump(350);
    let source = format!("canvas-window-{first}");
    let marker = format!("canvas-marker-{first}");
    let shared = format!("canvas-window-{second}");
    let target = format!("canvas-desk-{field}");
    let destination = format!("canvas-card-{field}");
    if named(&shell, &shared).is_none() {
        press(&shell, Mod::CONTROL_MASK, key::minus);
    }
    check_targets(&shell);
    let mark = button(&shell, &marker);
    assert!(mark.allocated_width() >= 44 && mark.allocated_height() >= 44);
    let map = named(&shell, &format!("canvas-map-{studio}")).unwrap();
    let clients = windows.list();
    let (_, (_, _, width, _)) = clients
        .iter()
        .find(|w| w.id == first)
        .unwrap()
        .canvas_placement()
        .expect("visible window has compositor geometry");
    let monitor = shell.controls().display().monitor(0).unwrap().geometry();
    let projected =
        (width * map.allocated_width() / monitor.width()).clamp(46, map.allocated_width());
    assert!(
        (mark.allocated_width() - projected).abs() <= 2,
        "thumbnail follows the actual window"
    );
    assert!(button(&shell, &shared).is_mapped());
    let desk = button(&shell, &format!("canvas-desk-{studio}"));
    desk.grab_focus();
    let canvas = named(&shell, "aster-canvas").unwrap();
    assert!(canvas.child_focus(gtk::DirectionType::TabForward));
    assert!(button(&shell, &source).is_focus());
    editor.set_title("Mountain sketches");
    until("live title with preserved focus", || {
        let b = button(&shell, &source);
        b.is_focus()
            && b.accessible()
                .unwrap()
                .name()
                .unwrap()
                .contains("Mountain sketches")
    });
    screenshot(&shell, "canvas-live");
    let center = |widget: &gtk::Button| {
        let (x, y, w, h) = position(&shell, widget);
        (x + w / 2, y + h / 2)
    };
    let drag = button(&shell, &source);
    let drop = named(&shell, &destination).unwrap();
    let (x, y) = center(&drag);
    let (tx, ty) = center(&button(&shell, &target));
    point(x - 10, y);
    point(x, y);
    until("pointer over a window", || {
        drag.state_flags().contains(gtk::StateFlags::PRELIGHT)
    });
    event(b'b');
    point(x + 20, y - 10);
    until("drag threshold", || {
        drag.style_context().has_class("task-moving")
    });
    point((x + tx) / 2, (y + ty) / 2);
    point(tx, ty);
    point(tx + 2, ty);
    until("Canvas drop feedback", || {
        drop.style_context().has_class("task-drop")
    });
    event(b'u');
    until("move without switching", || {
        tasks.matches_window(first, Some(field))
            && windows
                .list()
                .iter()
                .any(|w| w.id == first && w.project_hidden)
    });
    assert_eq!(shell.project().id, studio);
    assert_eq!(opened(&shell), Some(Page::Canvas));
    pump(145);
    assert!(button(&shell, &source).is_focus());
    press(&shell, Mod::CONTROL_MASK, key::m);
    press(&shell, Mod::empty(), key::End);
    assert!(button(&shell, "canvas-desk-shared").is_focus());
    screenshot(&shell, "canvas-move");
    press(&shell, Mod::empty(), key::Escape);
    assert_eq!(opened(&shell), Some(Page::Canvas));
    assert!(button(&shell, &format!("canvas-move-{first}")).is_focus());
    assert!(tasks.matches_window(first, Some(field)));
    press(&shell, Mod::CONTROL_MASK, key::m);
    press(&shell, Mod::empty(), key::End);
    press(&shell, Mod::empty(), key::Return);
    until("keyboard move to shared", || {
        tasks.matches_window(first, None)
    });
    // Change ownership while the user is choosing a destination. A stale
    // button must not override the more recent assignment.
    click(&shell, &format!("canvas-move-{first}"));
    let stale = button(&shell, &target);
    assert!(tasks.assign(first, Some(studio)));
    stale.clicked();
    pump(195);
    assert!(tasks.matches_window(first, Some(studio)));
    click(&shell, &format!("canvas-move-{first}"));
    click(&shell, &target);
    until("explicit move to a different desktop", || {
        tasks.matches_window(first, Some(field))
    });
    click(&shell, &source);
    until("activate hidden window in its own project", || {
        shell.project().id == field && windows.active_id() == Some(first)
    });
    windows.minimize(first);
    until("minimized client remains available", || {
        windows.list().iter().any(|w| w.id == first && w.minimized)
    });
    shell.show_canvas();
    pump(270);
    assert!(button(&shell, &marker)
        .style_context()
        .has_class("minimized"));
    click(&shell, &marker);
    until("restored from the map", || {
        windows.active_id() == Some(first)
    });
    shell.show_canvas();
    pump(270);
    let closed = button(&shell, &source);
    editor.close();
    until("removed closed application", || {
        named(&shell, &source).is_none()
    });
    closed.clicked();
    assert_eq!(opened(&shell), Some(Page::Canvas));
    assert!(tasks.matches_window(second, None));
    shell.close();
    browser.close();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] canvas_settings_and_privacy"]
fn canvas_settings_and_privacy() {
    let shell = private_shell("canvas-settings");
    shell.show(Page::Settings);
    pump(190);
    let input = shell.settings_search.upgrade().unwrap();
    input.set_text("canvas zoom");
    input.emit_activate();
    until("search points at the starting zoom control", || {
        named(&shell, "canvas-zoom").is_some_and(|w| {
            w.is_focus()
                || shell
                    .focus_host()
                    .focused_widget()
                    .is_some_and(|focus| focus.is_ancestor(&w))
        })
    });
    input.set_text("canvas minimized");
    input.emit_activate();
    until("search points at Include minimized windows", || {
        named(&shell, "canvas-minimized").is_some_and(|w| w.is_focus())
    });
    for name in ["canvas-titles", "canvas-minimized", "canvas-motion"] {
        let button = named(&shell, name)
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        assert!(button.is_active() && button.allocated_height() >= 44);
        button.clicked();
        assert!(!button.is_active());
    }
    let zoom = named(&shell, "canvas-zoom")
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert!(zoom.set_active_id(Some("120")));
    assert_eq!(
        config::load::<serde_json::Value>("canvas"),
        serde_json::json!({"zoom":120,"titles":false,"minimized":false,"motion":false})
    );
    screenshot(&shell, "canvas-settings");
    click(&shell, "canvas-open");
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("120%")
    );
    assert!(named(&shell, "canvas-zoom-effect").is_none());
    press(&shell, Mod::CONTROL_MASK, key::minus);
    click(&shell, "canvas-close");
    shell.dismiss_all_tools();
    let secret = "Private customer 940";
    let client = shell.nested.then(|| client(&shell, secret));
    shell.show_canvas();
    pump(230);
    assert_eq!(
        button(&shell, "canvas-reset").label().as_deref(),
        Some("120%")
    );
    for widget in tree(&named(&shell, "aster-canvas").unwrap()) {
        let text = widget.downcast_ref::<gtk::Label>().map(|w| w.text());
        let title = widget.accessible().and_then(|a| a.name());
        let tip = widget.tooltip_text();
        let description = widget.accessible().and_then(|a| a.description());
        for value in [text, title, tip, description].into_iter().flatten() {
            assert!(!value.contains(secret), "Leaked a title through Canvas");
        }
    }
    if let Some((_, id)) = &client {
        let row = format!("canvas-window-{id}");
        assert!(named(&shell, &row).is_some());
        shell.taskbar().windows().minimize(*id);
        until("minimized window preference", || {
            named(&shell, &row).is_none()
        });
    }
    let stale = button(&shell, "canvas-preferences");
    shell.toggle_presentation_mode();
    pump(180);
    assert!(shell.presenting());
    assert!(named(&shell, "aster-canvas").is_none());
    stale.clicked();
    shell.show_canvas();
    assert!(named(&shell, "aster-canvas").is_none());
    shell.toggle_presentation_mode();
    // Opening an editor for a newer file must leave it intact.
    let future = serde_json::json!({"newer_schema":7,"titles":false});
    config::save("canvas", &future).unwrap();
    shell.show_setting("canvas");
    pump(220);
    assert!(named(&shell, "canvas-notice").is_some());
    assert!(!named(&shell, "canvas-titles").unwrap().is_sensitive());
    assert_eq!(config::load::<serde_json::Value>("canvas"), future);
    if let Some((window, _)) = client {
        window.close();
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] canvas_scaled_spanish"]
fn canvas_scaled_spanish() {
    let shell = private_shell_at("canvas-scaled-es", 760, 500);
    project(&shell, "Cuaderno de campo y notas de investigación");
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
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
    let input = shell.settings_search.upgrade().unwrap();
    input.set_text("canvas títulos");
    input.emit_activate();
    until("Spanish search to titles", || {
        named(&shell, "canvas-titles").is_some_and(|w| w.is_focus())
    });
    assert_eq!(
        button(&shell, "canvas-open").label().as_deref(),
        Some("Abrir Canvas")
    );
    screenshot(&shell, "canvas-settings-es");
    click(&shell, "canvas-open");
    assert!(named(&shell, "canvas-zoom-effect").is_none());
    pump(160);
    check_targets(&shell);
    let scroll = named(&shell, "canvas-grid")
        .unwrap()
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let h = scroll.hadjustment();
    assert!(h.upper() <= h.page_size() + 1., "cropped desktop cards");
    assert_eq!(
        button(&shell, "canvas-close")
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Cerrar Canvas · Esc")
    );
    screenshot(&shell, "canvas-scaled-es");
    press(&shell, Mod::empty(), key::Home);
    // Reduce Motion should enter immediately with no delayed switch.
    button(&shell, "canvas-desk-0").clicked();
    assert_eq!(shell.project().id, 0);
    assert!(named(&shell, "aster-canvas").is_none());
    shell.window.close();
}
