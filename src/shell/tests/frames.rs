//! Real pointer events on the private compositor must move the visible
//! window, not its parent desktop, and the restored view must stay usable.
use super::*;
use std::fs;

fn position(shell: &Shell, widget: &impl IsA<gtk::Widget>) -> (i32, i32, i32, i32) {
    let (x, y) = widget
        .translate_coordinates(shell.controls(), 0, 0)
        .unwrap();
    (x, y, widget.allocated_width(), widget.allocated_height())
}

fn surface(shell: &Shell) -> gtk::Box {
    shell.popup.borrow().as_ref().unwrap().surface.clone()
}

fn event(action: u8) {
    fs::write(env::var("ASTER_TEST_PULSE").unwrap(), [action]).unwrap();
    pump(96);
}

fn point(x: i32, y: i32) {
    assert!((0..1600).contains(&x) && (0..1000).contains(&y));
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
        (Page::Guide(false), "Aster guide", "frame-guide"),
        (Page::MenuSettings, "Start menu", "frame-start"),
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
