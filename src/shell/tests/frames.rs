//! Real pointer events on the private compositor must move the visible
//! window, not its parent desktop, and the restored view must stay usable.
use super::*;
use std::fs;

pub(super) fn position(shell: &Shell, widget: &impl IsA<gtk::Widget>) -> (i32, i32, i32, i32) {
    let host = shell.focus_host();
    let (mut x, mut y) = widget.translate_coordinates(&host, 0, 0).unwrap();
    if shell.nested && host != *shell.controls() {
        let rect = || {
            shell
                .taskbar()
                .windows()
                .list()
                .iter()
                .find(|w| w.app_id == crate::SHELL_ID && w.title == host.title().unwrap())
                .and_then(|w| w.rect)
        };
        until("the compositor to report the tool geometry", || {
            rect().is_some()
        });
        let rect = rect().unwrap();
        // xdg_window_geometry excludes GTK's transparent CSD shadows.
        // Coordinates relative to the GtkWindow itself include those.
        let root = host.child().unwrap();
        let (border_x, border_y) = root.translate_coordinates(&host, 0, 0).unwrap();
        x += rect.0 - border_x;
        y += rect.1 - border_y;
    }
    (x, y, widget.allocated_width(), widget.allocated_height())
}

fn surface(shell: &Shell) -> gtk::Box {
    shell.popup.borrow().as_ref().unwrap().surface.clone()
}

pub(super) fn event(action: u8) {
    fs::write(env::var("ASTER_TEST_PULSE").unwrap(), [action]).unwrap();
    pump(96);
}

pub(super) fn point(x: i32, y: i32) {
    let display = gdk::Display::default().unwrap();
    let screen = display.monitor(0).unwrap().geometry();
    assert!((0..screen.width()).contains(&x) && (0..screen.height()).contains(&y));
    fs::write(
        "/case/fixture/runtime/aster-window-point",
        format!("{x} {y}"),
    )
    .unwrap();
    event(b':');
}

fn drag(x: i32, y: i32, dx: i32, dy: i32) {
    point(x, y);
    event(b'b');
    point(x + dx / 2, y + dy / 2);
    point(x + dx, y + dy);
    event(b'u');
}

/// The same controls must work on native tools and the preview, even
/// when an unrelated header action and keyboard focus are both present.
#[test]
#[ignore = "requires the private Wayland seat"]
fn window_decorations() {
    use crate::appearance::decorations::{Decorations, Side, Style};
    let shell = private_shell("window-decorations");
    shell.show_setting("theme-studio");
    until("Theme Studio", || {
        named(&shell, "theme-tab-windows").is_some()
    });
    click(&shell, "theme-tab-windows");
    pump(250);
    let title = named(&shell, "aster-titlebar").unwrap();
    let search = named(&shell, "settings-search").unwrap();
    let close = button(&shell, "settings-close");
    let minimize = button(&shell, "frame-minimize");
    let maximize = button(&shell, "frame-maximize");
    let path = crate::config::directory().join("appearance.json");
    let apply = button(&shell, "theme-apply");
    let slider = |id| named(&shell, id).unwrap().downcast::<gtk::Scale>().unwrap();
    assert!(!apply.is_sensitive());
    let x = |widget: &gtk::Button| widget.translate_coordinates(&title, 0, 0).unwrap().0;
    for (side, style, height, radius, shot) in [
        (Side::Left, Style::Color, 64, 20, "decorations-left"),
        (Side::Right, Style::Round, 42, 0, "decorations-right"),
        (Side::Left, Style::Classic, 51, 12, "decorations-classic"),
    ] {
        let value = Decorations {
            height,
            radius,
            side,
            style,
        };
        let previous = fs::read(&path).ok();
        search.grab_focus();
        slider("decoration-height").set_value(height.into());
        slider("decoration-radius").set_value(radius.into());
        click(
            &shell,
            match side {
                Side::Left => "decoration-left",
                Side::Right => "decoration-right",
            },
        );
        click(
            &shell,
            match style {
                Style::Classic => "decoration-classic",
                Style::Round => "decoration-round",
                Style::Color => "decoration-color",
            },
        );
        assert_eq!(fs::read(&path).ok(), previous, "draft saved before Apply");
        assert!(apply.is_sensitive());
        apply.emit_clicked();
        pump(250);
        let saved: serde_json::Value = crate::config::read(&path).unwrap();
        assert_eq!(saved["current"]["decorations"], serde_json::json!(value));
        assert!(!apply.is_sensitive());
        assert!(search.is_focus());
        assert!(close.is_sensitive() && minimize.is_sensitive() && maximize.is_sensitive());
        assert_eq!(title.allocated_height(), i32::from(height));
        let drag = named(&shell, "aster-title-drag").unwrap();
        let handle = drag.translate_coordinates(&title, 0, 0).unwrap().0;
        assert!(drag.allocated_width() > 32);
        match side {
            Side::Left => assert!(
                x(&close) < x(&minimize) && x(&minimize) < x(&maximize) && x(&maximize) < handle
            ),
            Side::Right => assert!(
                handle < x(&minimize) && x(&minimize) < x(&maximize) && x(&maximize) < x(&close)
            ),
        }
        ui::capture_widget(&title, shot);
        if style == Style::Color {
            screenshot(&shell, "decorations-studio");
        }
    }
    // A hidden tool can miss a settings update. It must use the new
    // placement on its next map without rebuilding the window.
    title.hide();
    click(&shell, "decoration-right");
    apply.emit_clicked();
    title.show();
    pump(160);
    assert!(title.is_mapped());
    assert!(x(&minimize) < x(&maximize) && x(&maximize) < x(&close));
    maximize.grab_focus();
    click(&shell, "decoration-left");
    apply.emit_clicked();
    pump(160);
    assert!(maximize.is_focus() && x(&close) < x(&maximize));
    close.emit_clicked();
    until("decorated tool should close", || !title.is_mapped());
}

#[test]
#[ignore = "requires scripts/test-wayland with the private pointer seat"]
fn window_frames() {
    let shell = private_shell("window-frames");
    if !shell.nested {
        shell.window.fullscreen();
        pump(320);
    }
    assert_eq!(
        (
            shell.window.allocated_width(),
            shell.window.allocated_height()
        ),
        (1600, 1000)
    );
    let mut heights = Vec::new();
    for (page, name, shot) in [
        (Page::Agents, "Agent Center", "frame-agents"),
        (Page::Workspaces, "Project Workspaces", "frame-projects"),
        (Page::Widgets(None), "Widgets", "frame-widgets"),
        (Page::Settings, "Aster Settings", "frame-settings"),
        (Page::Assistant, "Assistant", "frame-assistant"),
        (Page::LocalMcp, "Local MCP", "frame-local"),
        (Page::Taskbar, "Taskbar & Dock", "frame-taskbar"),
        (
            Page::Guide(crate::shell::GuideOrigin::Desktop),
            "Aster User Guide",
            "frame-guide",
        ),
        (Page::MenuSettings, "Start Menu", "frame-start"),
    ] {
        shell.show(page);
        pump(280);
        let frame = surface(&shell);
        let widget =
            named(&shell, "aster-titlebar").unwrap_or_else(|| panic!("no header on {page:?}"));
        let labels = tree(&widget)
            .into_iter()
            .filter_map(|child| child.downcast::<gtk::Label>().ok())
            .map(|label| label.text().to_string())
            .collect::<Vec<_>>();
        assert!(
            labels.iter().any(|label| label == name),
            "{page:?} title {labels:?}"
        );
        let height = widget.allocated_height();
        heights.push(height);
        let (x, y, w, h) = position(&shell, &frame);
        eprintln!("{page:?} {w}×{h} at ({x}, {y}) with {height} px header");
        assert!(x >= 0 && y >= 0 && x + w <= 1600 && y + h <= 1000 - shell.taskbar().height());
        assert_eq!(
            position(&shell, &widget).2,
            w - 2,
            "title bar must fill the frame"
        );
        assert!(button(&shell, "frame-minimize").is_sensitive());
        screenshot(&shell, shot);
        if page == Page::Widgets(None) {
            let mark = tree(&named(&shell, "aster-title-drag").unwrap())
                .into_iter()
                .find_map(|w| w.downcast::<gtk::Image>().ok())
                .unwrap();
            assert!(mark.surface().is_some(), "Widgets must use the bundled SVG");
        }

        // Use the real seat so the click goes through the preview overlay
        // or the nested layer's input region. Reopening a fresh form would
        // look similar, but would lose the user's in-progress work.
        if page == Page::Agents {
            text_buffer(&shell, "agent-prompt").set_text("Draft to keep");
        }
        point(x / 2, 550);
        event(b'b');
        event(b'u');
        assert_eq!(opened(&shell), Some(page), "desktop click closed {name}");
        assert_eq!(surface(&shell), frame);
        assert!(frame.is_mapped());
        if page == Page::Agents {
            assert_eq!(text_content(&shell, "agent-prompt"), "Draft to keep");
            text_buffer(&shell, "agent-prompt").set_text("");
        }
        if matches!(page, Page::Agents | Page::Workspaces | Page::Widgets(_)) {
            let handle = named(&shell, "aster-title-drag").unwrap();
            let (a, b, ww, hh) = position(&shell, &handle);
            assert!(ww > 52 && hh > 28);
            drag(a + 35, b + hh / 2, 114, 49);
            assert_eq!(
                position(&shell, &frame),
                (x + 114, y + 49, w, h),
                "title drag for {page:?}"
            );
            if shell.nested {
                // No preview inset or second animation layer belongs on a
                // maximized xdg_toplevel. Inspect the compositor's state
                // in addition to the live widgets, without recreating them.
                let host = shell.focus_host();
                let windows = shell.taskbar().windows();
                let id = windows
                    .active_id()
                    .expect("title drag activated native tool");
                let task = || windows.list().into_iter().find(|w| w.id == id);
                click(&shell, "frame-maximize");
                until("native tool maximized", || {
                    host.is_maximized() && task().is_some_and(|w| w.maximized)
                });
                pump(180);
                assert_eq!(
                    position(&shell, &frame),
                    (0, 0, 1600, 1000 - shell.taskbar().height())
                );
                click(&shell, "frame-maximize");
                until("native tool restored", || {
                    !host.is_maximized() && task().is_some_and(|w| !w.maximized)
                });
                pump(180);
                assert_eq!(position(&shell, &frame), (x + 114, y + 49, w, h));
                click(&shell, "frame-minimize");
                until("native tool minimized", || {
                    task().is_some_and(|w| w.minimized)
                });
                assert!(shell.minimized.borrow().is_empty());
                shell.show(page);
                until("native tool reactivated", || {
                    host.is_active() && task().is_some_and(|w| !w.minimized)
                });
                assert_eq!(surface(&shell), frame);
                click(&shell, "frame-close");
                until("closed native tool released", || {
                    task().is_none() && !frame.is_mapped()
                });
                continue;
            }
            click(&shell, "frame-maximize");
            pump(120);
            assert_eq!(
                position(&shell, &frame),
                (12, 12, 1576, 976 - shell.taskbar().height())
            );
            click(&shell, "frame-maximize");
            pump(120);
            assert_eq!(position(&shell, &frame), (x + 114, y + 49, w, h));
            click(&shell, "frame-minimize");
            assert_eq!(opened(&shell), None);
            assert_eq!(shell.minimized.borrow().len(), 1);
            click(&shell, "panel-restore-windows");
            pump(115);
            assert_eq!(opened(&shell), Some(page));
            assert_eq!(
                surface(&shell),
                frame,
                "restore must preserve the original tool"
            );
            assert_eq!(position(&shell, &frame), (x + 114, y + 49, w, h));
            click(&shell, "frame-close");
            assert!(!shell.has_popup());
            shell.show(page);
            pump(170);
            let reopened = surface(&shell);
            let rect = position(&shell, &reopened);
            assert_eq!(rect, (x + 114, y + 49, w, h), "saved position for {page:?}");
            let grip = named(&shell, "frame-se").unwrap();
            let (a, b, ww, hh) = position(&shell, &grip);
            drag(a + ww / 2, b + hh / 2, -42, -31);
            assert_eq!(
                position(&shell, &reopened),
                (rect.0, rect.1, w - 42, h - 31),
                "resize for {page:?}"
            );
            // Reaching the actual edge and releasing should tile, then
            // restore the last floating size and location, even after a drag.
            let (a, b, _, hh) = position(&shell, &named(&shell, "aster-title-drag").unwrap());
            drag(a + 32, b + hh / 2, 3 - a - 32, 0);
            assert_eq!(
                position(&shell, &reopened),
                (12, 12, 782, 976 - shell.taskbar().height()),
                "pointer tiling for {page:?}"
            );
            press(&shell, Mod::SUPER_MASK, key::Down);
            assert_eq!(
                position(&shell, &reopened),
                (rect.0, rect.1, w - 42, h - 31)
            );
            press(&shell, Mod::SUPER_MASK, key::Left);
            assert_eq!(position(&shell, &reopened).0, 12);
            press(&shell, Mod::SUPER_MASK, key::Right);
            assert_eq!(
                position(&shell, &reopened).0 + position(&shell, &reopened).2,
                1588
            );
            press(&shell, Mod::SUPER_MASK, key::Down);
            assert_eq!(
                position(&shell, &reopened),
                (rect.0, rect.1, w - 42, h - 31)
            );
        }
        shell.close();
        pump(65);
    }
    assert!(
        heights.iter().all(|h| *h == heights[0]),
        "header heights {heights:?}"
    );
    // Temporary surfaces still dismiss on the same outside gesture.
    for page in [Page::Menu, Page::Quick, Page::Calendar] {
        shell.show(page);
        pump(150);
        point(800, 75);
        event(b'b');
        event(b'u');
        assert_eq!(opened(&shell), None, "{page:?} stayed open");
    }
    if !shell.nested {
        shell.window.unfullscreen();
        pump(240);
        shell.window.resize(1149, 715);
        pump(220);
        shell.show(Page::Agents);
        pump(265);
        screenshot(&shell, "frame-agents-laptop");
        shell.window.resize(760, 560);
        pump(270);
        for page in [
            Page::Agents,
            Page::Workspaces,
            Page::Widgets(None),
            Page::Settings,
            Page::LocalMcp,
            Page::Taskbar,
        ] {
            shell.show(page);
            pump(220);
            let (x, y, w, h) = position(&shell, &surface(&shell));
            assert!(
                x >= 0 && y >= 0 && x + w <= 760 && y + h <= 560 - shell.taskbar().height(),
                "{page:?}: {w}×{h} at {x},{y}"
            );
            let (a, b, c, d) = position(
                &shell,
                &button(
                    &shell,
                    if page == Page::Settings {
                        "settings-close"
                    } else {
                        "frame-close"
                    },
                ),
            );
            assert!(
                a >= 0 && b >= 0 && a + c <= 760 && b + d <= 560,
                "{page:?} close out of reach"
            );
            screenshot(
                &shell,
                &format!("frame-small-{}", page.frame().unwrap().key),
            );
        }
    }
    shell.window.close();
    pump(160);
}

/// The terminal moves relative to its host. Sample an off-center real click,
/// then move and resize the drawer while the popover is still open.
#[test]
#[ignore = "requires scripts/test-wayland with the private pointer seat"]
fn terminal_anchor() {
    let shell = private_shell("terminal-anchor");
    if !shell.nested {
        shell.window.fullscreen();
        pump(320);
    }
    shell.terminal();
    pump(560);
    let gear = shell.terminal.test_gear();
    let drawer = shell.terminal.widget().downcast::<gtk::Notebook>().unwrap();
    let page = drawer.nth_page(Some(0)).unwrap();
    let title = drawer.action_widget(gtk::PackType::Start).unwrap();
    let (left, top, width, height) = position(&shell, &drawer);
    let (x, y, w, h) = position(&shell, &title);
    assert_eq!(drawer.tab_pos(), gtk::PositionType::Bottom);
    assert!(y > top + height - 70, "attached strip is at the bottom");
    assert!(drawer.tab_is_reorderable(&page));
    drag(x + w / 2, y + h / 2, 50, 146);
    pump(155);
    let (fx, fy, fw, fh) = position(&shell, &drawer);
    assert_eq!(drawer.tab_pos(), gtk::PositionType::Top);
    assert!((fx - left - 50).abs() <= 4 && (fy - top - 146).abs() <= 4);
    assert_eq!((width, height), (fw, fh));
    assert_eq!(drawer.opacity(), 1.);
    assert!(gtk::grab_get_current().is_none());
    screenshot(&shell, "terminal-detached");
    // Reattach using blank strip space instead of the icon. The original
    // PTY and its reorderable tab must survive both changes of orientation.
    let (_, y, _, h) = position(&shell, &title);
    assert!(y < fy + 30, "detached strip is at the top");
    drag(fx + fw / 2, y + h / 2, left - fx, top - fy + 4);
    pump(155);
    assert_eq!(drawer.tab_pos(), gtk::PositionType::Bottom);
    assert_eq!(position(&shell, &drawer).1, top);
    assert_eq!(drawer.nth_page(Some(0)), Some(page.clone()));
    assert!(drawer.tab_is_reorderable(&page));
    assert_eq!(drawer.opacity(), 1.);
    assert!(gtk::grab_get_current().is_none());
    screenshot(&shell, "terminal-attached");
    for side in ["top", "bottom"] {
        let (x, y, w, h) = position(&shell, &gear);
        let px = x + w / 2 + 6;
        point(px, y + h / 2);
        event(b'b');
        event(b'u');
        pump(300);
        let popup = shell
            .terminal
            .test_popover()
            .expect("settings opened by gear");
        let anchor = popup.pointing_to().unwrap();
        let relative = popup.relative_to().unwrap();
        let (mx, my) = relative
            .translate_coordinates(shell.controls(), anchor.x(), anchor.y())
            .unwrap();
        let bounds = position(&shell, &popup);
        let (a, b, pw, ph) = bounds;
        eprintln!("terminal {side}: click {px} {} button {x} {y} {w} {h}, tip {mx} {my}, panel {bounds:?}",y+h/2);
        assert!(
            (mx - px).abs() <= 1 && my == y,
            "anchor should follow the click"
        );
        assert!(a <= px && a + pw >= px && a >= 0 && a + pw <= 1600);
        assert!(b >= 0 && b + ph <= 1000);
        if side == "top" {
            assert!((b - y - h).abs() <= 12, "top drawer opens below the button");
        } else {
            assert!(
                (b + ph - y).abs() <= 12,
                "bottom drawer opens above the button"
            );
        }
        // The popover is a separate child of the GTK window, outside the
        // shell stage drawn by draw_shell. Capture both at real coordinates.
        let image = draw_shell(&shell);
        let cr = cairo::Context::new(&image).unwrap();
        cr.translate(a as f64, b as f64);
        popup.draw(&cr);
        drop(cr);
        let filename = format!(
            "{}-terminal-settings-{side}.png",
            env::var("ASTER_TEST_COMPOSITOR").unwrap()
        );
        let mut file =
            File::create(Path::new(&env::var("ASTER_TEST_OUTPUT").unwrap()).join(filename))
                .unwrap();
        image.write_to_png(&mut file).unwrap();
        if side == "top" {
            for (name, value) in [
                ("terminal-width", 28.0),
                ("terminal-height", 22.0),
                ("terminal-horizontal", 100.0),
                ("terminal-vertical", 100.0),
            ] {
                let slider = tree(&popup)
                    .into_iter()
                    .find(|w| w.widget_name() == name)
                    .unwrap()
                    .downcast::<gtk::Scale>()
                    .unwrap();
                slider.set_value(value);
            }
            pump(280);
            assert_eq!(
                bounds,
                position(&shell, &popup),
                "sliders stay stationary during a live move"
            );
        }
        popup.popdown();
        pump(300);
    }
    shell.window.close();
}

/// Several local tools can be minimized at the same time. On a nested
/// desktop the panel is its own thin surface, so a popup must extend
/// beyond it without clipping the second restore action.
#[test]
#[ignore = "requires scripts/test-wayland"]
fn multiple_minimized_tools() {
    let shell = private_shell("multi-restore");
    shell.show(Page::Agents);
    pump(100);
    let agents = surface(&shell);
    click(&shell, "frame-minimize");
    shell.show(Page::Widgets(None));
    pump(100);
    let widgets = surface(&shell);
    click(&shell, "frame-minimize");
    if shell.nested {
        let windows = shell.taskbar().windows();
        until("independent native minimize", || {
            windows
                .list()
                .iter()
                .filter(|w| w.app_id == crate::SHELL_ID && w.minimized)
                .count()
                == 2
        });
        assert!(shell.minimized.borrow().is_empty());
        assert!(named(&shell, "panel-restore-windows").is_none());
        // Both native tools use the taskbar's ordinary activation path.
        for (title, frame) in [("Widgets", widgets), ("Agent Center", agents)] {
            let task = windows
                .list()
                .into_iter()
                .find(|w| w.title == title)
                .unwrap();
            windows.activate(task.id);
            until("unminimize original tool", || {
                windows.active_id() == Some(task.id)
                    && shell
                        .popup
                        .borrow()
                        .as_ref()
                        .is_some_and(|p| p.surface == frame)
            });
        }
        assert_eq!(windows.unminimized_ids().len(), 2);
        let project = glib::home_dir().join("Second workspace");
        fs::create_dir_all(&project).unwrap();
        shell.open_project(&project, "Second workspace").unwrap();
        until("old workspace tools released", || windows.list().is_empty());
        shell.window.close();
        return;
    }
    assert_eq!(shell.minimized.borrow().len(), 2);
    click(&shell, "panel-restore-windows");
    pump(225);
    let menu = gtk::grab_get_current().expect("visible restore menu");
    let items: Vec<_> = tree(&menu)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .filter(|b| b.is_mapped() && b.style_context().has_class("restore-task"))
        .collect();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].label().as_deref(), Some("Agent Center"));
    assert_eq!(items[1].label().as_deref(), Some("Widgets"));
    assert!(menu.allocated_height() >= menu.preferred_height().0);
    items[1].clicked();
    pump(220);
    assert_eq!(surface(&shell), widgets);
    assert_eq!(shell.minimized.borrow().len(), 1);
    click(&shell, "panel-restore-windows");
    assert_eq!(surface(&shell), agents);
    assert!(shell.minimized.borrow().is_empty());
    assert!(named(&shell, "panel-restore-windows").is_none());
    click(&shell, "frame-minimize");
    let project = glib::home_dir().join("Second workspace");
    fs::create_dir_all(&project).unwrap();
    shell.open_project(&project, "Second workspace").unwrap();
    pump(100);
    assert!(shell.minimized.borrow().is_empty());
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland with the private pointer seat"]
fn tool_window_effects() {
    use crate::effects::{self, Effects, Maximize, Minimize};
    let shell = private_shell("tool-window-effects");
    if !shell.nested {
        shell.window.fullscreen();
        pump(250);
    }
    let mut prefs = Effects {
        strength: 100,
        damping: 12,
        opacity: 64,
        minimize: Minimize::Slide,
        maximize: Maximize::Spring,
        duration_ms: 500,
        ..Default::default()
    };
    assert!(effects::save(prefs));
    shell.show(Page::Widgets(None));
    pump(280);
    let tool = surface(&shell);
    let start = position(&shell, &tool);
    let (x, y, _, h) = position(&shell, &named(&shell, "aster-title-drag").unwrap());
    let (x, y) = (x + 70, y + h / 2);
    let running = || shell.flight.borrow().is_some();
    let capture = |tag: &str| {
        let image = draw_shell(&shell);
        let file = format!("{}-{tag}.png", env::var("ASTER_TEST_COMPOSITOR").unwrap());
        let mut file =
            File::create(Path::new(&env::var("ASTER_TEST_OUTPUT").unwrap()).join(file)).unwrap();
        image.write_to_png(&mut file).unwrap();
    };
    point(x, y);
    event(b'b');
    assert!(!running(), "a click without motion is not a drag");
    point(x + 46, y + 8);
    point(x + 142, y + 30);
    if shell.nested {
        // aster-comp deforms the GL texture. The client stays opaque and
        // must never start the preview's Cairo animation simultaneously.
        // tests/wayland/windows.py samples the pixels after composition.
        let windows = shell.taskbar().windows();
        let id = windows.active_id().expect("moving window");
        assert!(!running() && tool.opacity() == 1.);
        event(b'u');
        pump(200);
        assert_eq!(
            position(&shell, &tool),
            (start.0 + 142, start.1 + 30, start.2, start.3)
        );
        for (control, maximized, minimized) in [
            ("frame-maximize", true, false),
            ("frame-maximize", false, false),
            ("frame-minimize", false, true),
        ] {
            click(&shell, control);
            until("compositor acknowledged transition", || {
                windows
                    .list()
                    .iter()
                    .any(|w| w.id == id && w.maximized == maximized && w.minimized == minimized)
            });
            assert!(!running() && tool.opacity() == 1.);
        }
        windows.activate(id);
        until("tool restored from taskbar", || {
            windows.active_id() == Some(id)
        });
        assert_eq!(surface(&shell), tool);
        shell.close();
        shell.window.close();
        return;
    }
    assert!(running());
    capture("effects-drag");
    assert_eq!(position(&shell, &tool).0, start.0 + 142);
    until("settled drag yields the live window", || !running());
    assert!((tool.opacity() - 0.64).abs() < 0.01);
    capture("effects-held");
    event(b'u');
    assert_eq!(tool.opacity(), 1.);
    let moved = position(&shell, &tool);
    assert_eq!(moved, (start.0 + 142, start.1 + 30, start.2, start.3));
    capture("effects-drop");

    click(&shell, "frame-maximize");
    assert!(running());
    capture("effects-maximize");
    // A fast click on the destination of the as-yet invisible Close
    // button should finish the transition, never close the tool.
    let (cx, cy, cw, ch) = position(&shell, &button(&shell, "frame-close"));
    point(cx + cw / 2, cy + ch / 2);
    assert!(running(), "press must occur during the transition");
    event(b'b');
    assert!(!running() && tool.opacity() == 1.);
    event(b'u');
    assert!(tool.is_mapped());
    assert_eq!(surface(&shell), tool);
    // Interrupting a transition never commits transient coordinates.
    click(&shell, "frame-maximize");
    until("full-opacity unmaximize", || !running());
    assert_eq!(tool.opacity(), 1.);
    assert_eq!(position(&shell, &tool), moved);
    click(&shell, "frame-minimize");
    assert!(running());
    assert!(!tool.is_mapped(), "minimized forms must retire immediately");
    capture("effects-minimize");
    click(&shell, "panel-restore-windows");
    assert!(running());
    assert_eq!(surface(&shell), tool);
    until("full-opacity restore", || !running());
    assert_eq!(position(&shell, &tool), moved);
    assert_eq!(tool.opacity(), 1.);

    // The two Off choices have different jobs. Exercise the actual
    // preview canvas, including a restore while a Fade is still active.
    for (min, max) in [
        (Minimize::Fade, Maximize::Off),
        (Minimize::Off, Maximize::Spring),
        (Minimize::Off, Maximize::Zoom),
        (Minimize::Off, Maximize::Fade),
    ] {
        prefs.minimize = min;
        prefs.maximize = max;
        assert!(effects::save(prefs));
        click(&shell, "frame-minimize");
        assert_eq!(running(), min != Minimize::Off);
        click(&shell, "panel-restore-windows");
        assert_eq!(running(), max != Maximize::Off);
        until("restore animation completes", || !running());
        assert_eq!(tool.opacity(), 1.);
        assert_eq!(position(&shell, &tool), moved);
    }

    // No animation canvas, tick or screenshot should exist when disabled.
    prefs.enabled = false;
    assert!(effects::save(prefs));
    point(x + 142, y + 30);
    event(b'b');
    point(x + 92, y + 15);
    assert!(!running());
    assert_eq!(tool.opacity(), 1.);
    event(b'u');
    for control in [
        "frame-maximize",
        "frame-maximize",
        "frame-minimize",
        "panel-restore-windows",
    ] {
        click(&shell, control);
        assert!(!running());
        assert!(named(&shell, "aster-window-effect").is_none());
    }
    prefs.enabled = true;
    prefs.wobble = false;
    prefs.maximize = Maximize::Fade;
    prefs.minimize = Minimize::Zoom;
    assert!(effects::save(prefs));
    point(x + 92, y + 15);
    event(b'b');
    point(x + 50, y + 30);
    assert!(!running());
    assert!((tool.opacity() - 0.64).abs() < 0.01);
    event(b'u');
    assert_eq!(tool.opacity(), 1.);
    click(&shell, "frame-maximize");
    assert!(running());
    shell.close();
    assert!(!running() && !tool.is_mapped());
    assert_eq!(tool.opacity(), 1.);
    shell.window.close();
}

#[test]
#[ignore = "requires scripts/test-wayland with the private pointer seat"]
fn desktop_menu_stack() {
    let shell = private_shell("desktop-menu-stack");
    if !shell.nested {
        shell.window.fullscreen();
        pump(320);
    }
    let context = |x, y| {
        point(x, y);
        event(b's');
        until("desktop context menu", || {
            matches!(opened(&shell), Some(Page::Desktop(..)))
        });
        pump(120);
        let menu = named(&shell, "desktop-menu").unwrap();
        let (a, b, w, h) = position(&shell, &menu);
        assert!(
            a >= 0 && b >= 0 && a + w <= 1600 && b + h <= 1000 - shell.taskbar().height(),
            "menu {a} {b} {w} {h}"
        );
        assert!(
            (a - x).abs() <= 16 || (a + w - x).abs() <= 16,
            "wrong x at {a} {x}"
        );
        assert!(
            (b - y).abs() <= 16 || (b + h - y).abs() <= 16,
            "wrong y at {b} {y}"
        );
        assert!(button(&shell, "desktop-menu-files").is_focus());
    };
    context(1588, 899);
    screenshot(&shell, "desktop-menu-bottom");
    send_key(&shell, key::End);
    assert!(button(&shell, "desktop-menu-guide").is_focus());
    send_key(&shell, key::Down);
    assert!(button(&shell, "desktop-menu-files").is_focus());
    press(&shell, Mod::empty(), key::Escape);
    assert!(!shell.has_popup());
    press(&shell, Mod::SHIFT_MASK, key::F10);
    assert!(matches!(opened(&shell), Some(Page::Desktop(..))));
    click(&shell, "desktop-menu-guide");
    until("direct guide", || {
        named(&shell, "guide-search").is_some_and(|s| s.is_mapped())
    });
    assert!(all_widgets(&shell)
        .iter()
        .all(|w| w.tooltip_text().as_deref() != Some("Back from Aster User Guide")));
    press(&shell, Mod::empty(), key::F1);
    assert_eq!(opened(&shell), None);
    shell.show(Page::Agents);
    pump(350);
    let agent = surface(&shell);
    let draft = text_buffer(&shell, "agent-prompt");
    draft.set_text("Keep this in-progress task");
    let title = named(&shell, "aster-title-drag").unwrap();
    let (ax, ay, _, ah) = position(&shell, &title);
    context(24, 520);
    assert!(agent.is_mapped());
    screenshot(&shell, "desktop-menu");
    click(&shell, "desktop-menu-widgets");
    pump(330);
    assert_eq!(opened(&shell), Some(Page::Widgets(None)));
    let widgets = surface(&shell);
    let (wx, wy, ww, wh) = position(&shell, &widgets);
    assert!(agent.is_mapped() && widgets.is_mapped());
    assert!(shell.minimized.borrow().is_empty());
    if shell.nested {
        assert_eq!(shell.taskbar().windows().unminimized_ids().len(), 2);
    }
    screenshot(&shell, "stacked-tools");
    let (x, y) = (ax + 35, ay + ah / 2);
    assert!(
        x < wx || x > wx + ww || y < wy || y > wy + wh,
        "exposed title expected"
    );
    point(x, y);
    event(b'b');
    event(b'u');
    until("exposed Agent Center came forward", || {
        opened(&shell) == Some(Page::Agents)
    });
    assert_eq!(surface(&shell), agent);
    assert!(widgets.is_mapped());
    assert_eq!(
        text_content(&shell, "agent-prompt"),
        "Keep this in-progress task"
    );
    shell.show(Page::Settings);
    pump(225);
    let settings = surface(&shell);
    assert!(widgets.is_mapped() && settings.is_mapped() && agent.is_mapped());
    let search = shell.settings_search.upgrade().unwrap();
    search.set_text("effects");
    search.grab_focus_without_selecting();
    if !shell.nested {
        // Reproduce the grab_focus a covered async reply used to perform.
        let prompt = tree(&agent)
            .into_iter()
            .find(|w| w.widget_name() == "agent-prompt")
            .unwrap();
        prompt.grab_focus();
        assert!(search.is_focus(), "a background editor took the keyboard");
    }
    shell.show(Page::Quick);
    pump(140);
    press(&shell, Mod::empty(), key::Escape);
    pump(140);
    assert_ne!(opened(&shell), Some(Page::Quick));
    assert_eq!(search.text(), "effects");
    shell.show(Page::Settings);
    pump(140);
    shell.show(Page::Agents);
    until("Agent Center focus", || {
        shell.has_popup() && opened(&shell) == Some(Page::Agents)
    });
    assert_eq!(surface(&shell), agent);
    assert_eq!(
        text_content(&shell, "agent-prompt"),
        "Keep this in-progress task"
    );
    assert!(widgets.is_mapped() && settings.is_mapped());
    if !shell.nested {
        let prompt = named(&shell, "agent-prompt").unwrap();
        prompt.grab_focus();
        shell.minimize();
        pump(300);
        assert!(search.is_focus());
        shell.show(Page::Agents);
        pump(300);
        assert!(prompt.is_focus(), "minimized editor did not reclaim focus");
    }
    shell.dismiss_all_tools();
    shell.window.close();
}
