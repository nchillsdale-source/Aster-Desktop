//! Exercise the real compositor, including xdg_toplevel destruction. A
//! window's reported origin is invisible to a regular Wayland client, so
//! read the same authenticated inventory as the Window Management page.
mod projects;
use super::*;
use crate::shell::settings::windows::test_peer::*;
use std::{fs, os::unix::fs::MetadataExt};

fn exchange(packet: Request) -> Reply {
    let response = Rc::new(RefCell::new(None));
    request(
        packet,
        glib::clone!(@strong response => move |reply| {
            response.replace(Some(reply));
        }),
    );
    until("compositor reply", || response.borrow().is_some());
    response.take().unwrap()
}

fn windows() -> Vec<LiveSlot> {
    let Reply::Windows(windows) = exchange(Request::Inventory) else {
        panic!("Missing live inventory");
    };
    windows
}

fn client() -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(335, 241);
    window.set_title("Never store this test document name");
    window.show_all();
    pump(340);
    window
}

fn arrange(requests: &[[i32; 4]]) -> Vec<[i32; 4]> {
    let mut slots: Vec<_> = windows().into_iter().map(|w| w.slot).collect();
    assert_eq!(slots.len(), requests.len(), "{slots:?}");
    for (slot, rect) in slots.iter_mut().zip(requests) {
        slot.rect = *rect;
    }
    assert!(matches!(exchange(Request::Restore(slots)), Reply::Moved(n) if n == requests.len()));
    pump(370);
    windows().into_iter().map(|w| w.slot.rect).collect()
}

fn similar(old: [i32; 4], new: [i32; 4]) {
    // Rectangles are normalized to ten-thousandths. Permit rounding at
    // the logical pixel boundary, including client-side decorations.
    assert!(
        old.iter().zip(new).all(|(&a, b)| (a - b).abs() <= 23),
        "{old:?} vs {new:?}"
    );
}

fn saved() -> std::path::PathBuf {
    std::path::PathBuf::from(env::var_os("ASTER_WINDOW_STATE_DIR").unwrap())
        .join("window-positions.json")
}

#[test]
#[ignore = "scripts/test-wayland --nested reopen"]
fn closed_positions_and_sizes() {
    let shell = private_shell("reopen-test");
    if !shell.nested {
        return;
    }
    assert!(windows().is_empty());
    let first = client();
    let second = client();
    let rects = arrange(&[[600, 750, 3800, 5550], [5300, 3200, 4100, 6000]]);
    println!("Placed both clients at {rects:?}");
    let app = windows()[0].slot.key.app.clone();
    first.close();
    pump(230);
    second.close();
    pump(230);
    assert!(windows().is_empty());
    until("both placements persisted", || {
        fs::read(saved())
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
            .is_some_and(|v| v.len() == 2)
    });
    assert_eq!(fs::metadata(saved()).unwrap().mode() & 0o777, 0o600);
    let json = fs::read_to_string(saved()).unwrap();
    assert!(!json.contains("document") && !json.contains("instance"));
    println!("Recorded {json}");
    let next = client();
    let other = client();
    let live = windows();
    assert_eq!(live.len(), 2);
    similar(rects[1], live[0].slot.rect);
    similar(rects[0], live[1].slot.rect);
    let newer = arrange(&[[1450, 2000, 3350, 6600], [5500, 570, 4000, 5100]]);
    other.close();
    pump(120);
    next.close();
    pump(230);
    let new = client();
    similar(newer[0], windows()[0].slot.rect);
    new.close();
    pump(200);
    let original = fs::read(saved()).unwrap();
    for options in [
        Options {
            remember: false,
            ..Options::default()
        },
        Options {
            rules: vec![Rule {
                app: app.clone(),
                zone: Zone::Right,
            }],
            ..Options::default()
        },
    ] {
        let rule = !options.rules.is_empty();
        assert!(matches!(
            exchange(Request::Configure(options)),
            Reply::Configured
        ));
        let win = client();
        let rect = windows()[0].slot.rect;
        if rule {
            assert!(
                rect[0] >= 4800 && rect[1] < 400 && rect[3] > 9000,
                "{rect:?}"
            );
        } else {
            assert!(rect[2] < 2700 && rect[3] < 4000, "{rect:?}");
        }
        win.close();
        pump(240);
        assert_eq!(fs::read(saved()).unwrap(), original);
    }
    assert!(matches!(
        exchange(Request::Configure(Options::default())),
        Reply::Configured
    ));
    let win = client();
    similar(newer[0], windows()[0].slot.rect);
    let dialog = gtk::Window::new(gtk::WindowType::Toplevel);
    dialog.set_transient_for(Some(&win));
    dialog.set_modal(true);
    dialog.set_default_size(214, 153);
    dialog.show_all();
    pump(210);
    dialog.close();
    pump(215);
    assert_eq!(fs::read(saved()).unwrap(), original);
    win.close();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested reopen"]
fn native_tools_and_modes() {
    let shell = private_shell("reopen-tools");
    if !shell.nested {
        return;
    }
    shell.show_setting("mouse");
    pump(400);
    let settings = arrange(&[[1630, 1720, 5700, 6600]])[0];
    assert_eq!(windows()[0].slot.key.app, crate::SHELL_ID);
    shell.close();
    pump(340);
    until("Settings remembered", || saved().is_file());
    println!("Saved tool {}", fs::read_to_string(saved()).unwrap());
    shell.show(Page::Assistant);
    pump(400);
    assert_ne!(settings, windows()[0].slot.rect);
    shell.close();
    pump(290);
    shell.show_setting("windows");
    pump(390);
    similar(settings, windows()[0].slot.rect);
    shell.close();
    pump(250);
    let win = client();
    let live = windows().pop().unwrap();
    assert!(matches!(
        exchange(Request::Place(live.instance, live.slot.key, Zone::Right)),
        Reply::Moved(1)
    ));
    pump(380);
    let snapped = windows()[0].slot.rect;
    win.close();
    pump(330);
    let win = client();
    similar(snapped, windows()[0].slot.rect);
    let normal = arrange(&[[1400, 1700, 6350, 5700]])[0];
    win.maximize();
    until("maximize", || win.is_maximized());
    pump(350);
    win.close();
    pump(320);
    println!("Saved maximized {}", fs::read_to_string(saved()).unwrap());
    let win = client();
    until("reopen maximized", || win.is_maximized());
    pump(350);
    win.unmaximize();
    pump(450);
    similar(normal, windows()[0].slot.rect);
    win.close();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested disconnected_display"]
fn disconnected_display() {
    let shell = private_shell("reopen-disconnected");
    if !shell.nested {
        return;
    }
    let window = client();
    let current = windows().pop().unwrap().slot;
    assert_ne!(current.key.output, "Missing-1");
    similar([4850, 3800, 5150, 6200], current.rect);
    window.close();
    pump(230);
    assert!(fs::read_to_string(saved())
        .unwrap()
        .contains(&current.key.output));
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested resized_assistant_snap"]
fn resized_assistant_snap() {
    use super::frames::{event, point, position};
    let shell = private_shell("assistant-snap");
    if !shell.nested {
        return;
    }
    let bounds = || {
        let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
        position(&shell, &surface)
    };
    let place = |zone| {
        let live = windows().pop().unwrap();
        assert!(matches!(
            exchange(Request::Place(live.instance, live.slot.key, zone)),
            Reply::Moved(1)
        ));
        pump(370);
        bounds()
    };
    let app = shell.taskbar().windows();
    let minimize_restore = || {
        let id = app.active_id().unwrap();
        let task = || app.list().into_iter().find(|w| w.id == id).unwrap();
        click(&shell, "frame-minimize");
        until("minimized Assistant", || task().minimized);
        pump(310);
        app.activate(id);
        until("restored Assistant", || {
            !task().minimized && app.active_id() == Some(id)
        });
        pump(380);
    };
    shell.show(Page::Assistant);
    pump(420);
    for zone in [Zone::Right, Zone::Left] {
        let (x, y, w, h) = place(zone);
        let half = gdk::Display::default()
            .unwrap()
            .monitor(0)
            .unwrap()
            .geometry()
            .width()
            / 2;
        assert!(
            (half - 50..half + 10).contains(&w),
            "expected a half-width snap, got {w} at {half}"
        );
        // Grab GTK's exterior resize margin on the edge facing the center.
        // Exercise both a constrained drag at the minimum width and a
        // free resize in the standard 1280-pixel nested test display.
        let minimum = shell
            .popup
            .borrow()
            .as_ref()
            .unwrap()
            .surface
            .width_request();
        let (grip, dx) = if zone == Zone::Right {
            (x - 2, 216)
        } else {
            (x + w + 2, -192)
        };
        let middle = y + h / 2;
        // A private pointer can start outside the nested compositor. Its
        // first event only enters the host surface. Approach the grip from
        // inside the window so the client receives motion before the press.
        point(x + w / 2, middle);
        point(grip, middle);
        event(b'b');
        point(grip + dx / 2, middle);
        point(grip + dx, middle);
        event(b'u');
        pump(300);
        let narrow = bounds();
        let expected = (w - dx.abs()).max(minimum);
        assert!(
            expected < w,
            "fixture needs room to resize the snapped Assistant"
        );
        let left = if zone == Zone::Right {
            x + w - expected
        } else {
            x
        };
        assert_eq!(narrow, (left, y, expected, h));
        minimize_restore();
        assert_eq!(bounds(), narrow, "{zone:?} taskbar restore");
        click(&shell, "frame-maximize");
        pump(350);
        assert!(shell.focus_host().is_maximized());
        minimize_restore();
        assert!(shell.focus_host().is_maximized());
        click(&shell, "frame-maximize");
        pump(410);
        assert_eq!(bounds(), narrow, "{zone:?} unmaximize");
        shell.close();
        pump(330);
        shell.show(Page::Assistant);
        pump(410);
        assert_eq!(bounds(), narrow, "{zone:?} close and reopen");
        // A new, explicit snap chooses the preset again.
        assert_eq!(place(zone), (x, y, w, h));
    }
    shell.close();
    shell.window.close();
}

fn roster() -> Vec<WindowInfo> {
    let Reply::Roster { windows, .. } = exchange(Request::Manage(Tool::List)) else {
        panic!("Missing Window Tools roster");
    };
    windows
}

fn change(tool: Tool) {
    let reply = exchange(Request::Manage(tool.clone()));
    assert!(
        matches!(reply, Reply::Moved(1..)),
        "{tool:?} gave {reply:?}"
    );
    pump(350);
}

#[test]
#[ignore = "scripts/test-wayland --nested reopen"]
fn window_tool_lifetimes() {
    let shell = private_shell("window-tool-lifetimes");
    if !shell.nested {
        return;
    }
    let first = client();
    let second = client();
    let initial = arrange(&[[680, 760, 3800, 5650], [5300, 3240, 4050, 6040]]);
    let list = roster();
    assert_eq!(list.len(), 2);
    let (a, b) = (list[0].instance, list[1].instance);
    change(Tool::Link(a, b));
    let list = roster();
    assert_ne!(list[0].group, 0);
    assert_eq!(list[0].group, list[1].group);
    change(Tool::Pin(a, 65));
    first.fullscreen();
    until("first window entered fullscreen", || roster().len() == 1);
    let remaining = roster();
    assert_eq!(remaining[0].instance, b);
    assert_ne!(remaining[0].group, 0);
    change(Tool::Unlink(b));
    first.unfullscreen();
    until("first window returned", || roster().len() == 2);
    let list = roster();
    assert!(list.iter().all(|w| w.group == 0), "{list:?}");
    assert_eq!(list.iter().find(|w| w.instance == a).unwrap().pin, 65);
    change(Tool::Pin(a, 0));
    change(Tool::AddTab(a, b));
    let tabs = roster();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].tabs, 2);
    change(Tool::Snap(tabs[0].instance, [2500, 0, 5000, 10000]));
    change(Tool::PreviousTab);
    let list = roster();
    assert_ne!(list[0].instance, tabs[0].instance);
    change(Tool::Undo);
    change(Tool::Separate(list[0].instance));
    let returned = windows();
    assert_eq!(returned.len(), 2);
    for (slot, original) in returned.iter().zip(initial) {
        similar(original, slot.slot.rect);
    }
    change(Tool::Link(a, b));
    second.close();
    until("remaining window ungrouped", || {
        let list = roster();
        list.len() == 1 && list[0].instance == a && list[0].group == 0
    });
    assert!(matches!(
        exchange(Request::Manage(Tool::Link(a, b))),
        Reply::Unavailable
    ));
    first.close();
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland --nested reopen"]
fn custom_snap_preserves_the_zone_and_undo_target() {
    let shell = private_shell("custom-snap-memory");
    if !shell.nested {
        return;
    }
    let window = client();
    let normal = arrange(&[[850, 1400, 4400, 5400]])[0];
    let id = roster()[0].instance;
    let right = [7500, 0, 2500, 10000];
    change(Tool::Snap(id, right));
    similar(right, windows()[0].slot.rect);
    change(Tool::Undo);
    similar(normal, windows()[0].slot.rect);
    change(Tool::Snap(id, right));
    window.close();
    pump(420);
    let reopened = client();
    let live = windows().pop().unwrap();
    assert_ne!(live.instance, id);
    similar(right, live.slot.rect);
    assert!(matches!(
        exchange(Request::Manage(Tool::Snap(id, [0, 0, 2500, 10000]))),
        Reply::Unavailable
    ));
    assert!(matches!(
        exchange(Request::Manage(Tool::Undo)),
        Reply::Moved(0)
    ));
    similar(right, windows()[0].slot.rect);
    reopened.close();
    shell.window.close();
}
