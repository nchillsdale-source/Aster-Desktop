//! Appearance, edge input, window coverage and tooltip stacking.
//! Run in both display modes. Only nested COSMIC places real client
//! windows between the wallpaper and the shell's controls layer.
use super::*;

fn visibility(shell: &Shell, index: u32) {
    let combo = all_widgets(shell)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk::ComboBoxText>()
                .ok()
                .filter(|c| c.widget_name() == "Taskbar visibility")
        })
        .unwrap();
    combo.set_active(Some(index));
    pump(120);
}

fn scale(shell: &Shell, name: &str, value: f64) {
    let slider = all_widgets(shell)
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk::Scale>()
                .ok()
                .filter(|s| s.widget_name() == name)
        })
        .unwrap();
    slider.set_value(value);
    pump(90);
}

fn panel_is_open(shell: &Shell) -> bool {
    shell
        .taskbar()
        .root
        .child()
        .unwrap()
        .downcast::<gtk::Revealer>()
        .unwrap()
        .reveals_child()
}

fn open_panel(shell: &Rc<Shell>) {
    press(shell, Mod::CONTROL_MASK | Mod::MOD1_MASK, key::p);
    assert_eq!(opened(shell), Some(Page::Taskbar));
}

#[test]
#[ignore = "requires an isolated desktop via scripts/test-wayland"]
fn taskbar_and_dock() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/panel-config");
    gtk::init().unwrap();
    crate::install_styles();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1280, 800);
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let shell = Shell::build(&window, nested);
    window.show_all();
    pump(470);
    let panel = shell.taskbar();
    assert!(panel_is_open(&shell));
    assert!(panel.reserve() >= 36);
    assert_eq!(panel.root.allocated_width(), window.allocated_width());
    if let Some(layers) = &shell.layers {
        assert_eq!(
            layers.panel.allocated_height(),
            panel.height(),
            "Native layer must match the visual bar"
        );
    }

    let mut event = gdk::Event::new(gdk::EventType::ButtonPress)
        .downcast::<gdk::EventButton>()
        .unwrap();
    event.as_mut().button = 3;
    assert!(panel
        .root
        .emit_by_name::<bool>("button-press-event", &[&*event]));
    assert_eq!(opened(&shell), Some(Page::Taskbar));
    screenshot(&shell, "taskbar-settings");
    click(&shell, "Dock");
    assert!(panel.is_dock());
    scale(&shell, "Icon size", 33.);
    scale(&shell, "Screen gap", 16.);
    click(&shell, "Done");
    screenshot(&shell, "dock");
    assert!(panel.root.allocated_width() < window.allocated_width());
    let host = shell.layers.as_ref().map_or(&window, |l| &l.panel);
    let (left, _) = panel.root.translate_coordinates(host, 0, 0).unwrap();
    assert!((left * 2 + panel.root.allocated_width() - window.allocated_width()).abs() < 4);
    open_panel(&shell);
    screenshot(&shell, "dock-settings");
    click(&shell, "Top");
    click(&shell, "Right");
    click(&shell, "Items");
    click(&shell, "24-hour clock");
    screenshot(&shell, "taskbar-items");
    click(&shell, "Behavior");
    visibility(&shell, 1);
    scale(&shell, "Hide delay", 150.);
    scale(&shell, "Reveal edge", 6.);
    screenshot(&shell, "taskbar-behavior");
    assert!(panel_is_open(&shell), "an open menu prevents hiding");
    click(&shell, "Done");
    pump(500);
    assert!(!panel_is_open(&shell));
    assert_eq!(panel.reserve(), 0);
    assert_eq!(panel.root.allocated_height(), 6);
    assert!(panel.root.allocated_width() > 50);
    if let Some(layers) = &shell.layers {
        assert_eq!(
            layers.panel.allocated_height(),
            6,
            "the native edge must shrink too"
        );
    }
    screenshot(&shell, "hidden");
    let saved: serde_json::Value = crate::config::load("taskbar");
    assert_eq!(saved["dock_style"]["size"], 33);
    assert_eq!(saved["hours24"], true);
    assert_eq!(saved["visibility"], "auto");
    // Test the real crossing handlers with a short enter/leave sequence.
    let crossing = |kind, signal| {
        let event = gdk::Event::new(kind)
            .downcast::<gdk::EventCrossing>()
            .unwrap();
        let _ = panel.root.emit_by_name::<bool>(signal, &[&*event]);
    };
    crossing(gdk::EventType::EnterNotify, "enter-notify-event");
    pump(310);
    assert!(panel_is_open(&shell));
    screenshot(&shell, "dock-top");
    crossing(gdk::EventType::LeaveNotify, "leave-notify-event");
    pump(350);
    assert!(!panel_is_open(&shell));

    open_panel(&shell);
    click(&shell, "Taskbar");
    assert!(!panel.is_dock());
    click(&shell, "Behavior");
    visibility(&shell, 2);
    click(&shell, "Done");
    pump(280);
    assert!(panel_is_open(&shell));
    // A top-aligned drawer intersects a top-aligned bar in both modes.
    press(&shell, Mod::empty(), key::F12);
    pump(530);
    assert!(
        !panel_is_open(&shell),
        "drawer covers top bar, got {:?}",
        shell.terminal_rect()
    );
    press(&shell, Mod::empty(), key::F12);
    pump(350);
    assert!(panel_is_open(&shell), "drawer gone, bar should return");
    if nested {
        // No mock window list. A real Wayland toplevel changes from a small
        // nonoverlapping window to a maximized window behind this bar.
        let app = gtk::Window::new(gtk::WindowType::Toplevel);
        app.set_default_size(440, 335);
        app.set_title("Aster editor");
        app.show_all();
        pump(440);
        assert!(panel_is_open(&shell));
        app.maximize();
        pump(700);
        assert!(
            !panel_is_open(&shell),
            "a real maximized window should hide the bar"
        );
        app.iconify();
        pump(520);
        assert!(
            panel_is_open(&shell),
            "minimized windows do not cover the panel"
        );
        app.close();
        pump(100);
    }
    open_panel(&shell);
    click(&shell, "Reset defaults");
    click(&shell, "Done");
    pump(180);
    assert!(!panel.top() && !panel.is_dock());
    if !nested {
        window.resize(760, 560);
        pump(260);
        open_panel(&shell);
        click(&shell, "Dock");
        click(&shell, "Top");
        scale(&shell, "Icon size", 40.);
        scale(&shell, "Icon spacing", 12.);
        scale(&shell, "Screen gap", 30.);
        screenshot(&shell, "taskbar-compact");
        let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let (_, y) = surface.translate_coordinates(&window, 0, 0).unwrap();
        assert!(y >= panel.height() && y + surface.allocated_height() <= window.allocated_height());
        assert!(panel.root.allocated_width() <= window.allocated_width());
        click(&shell, "Reset defaults");
        click(&shell, "Done");
    }
    assert!(panel.reserve() >= 36);
    window.close();
    pump(100);
    click(&shell, "Close Aster");
    pump(80);
    assert!(!window.is_mapped());
}

/// A real pointer must reveal the edge, remain over child buttons without
/// flickering and reach other applications through transparent layer areas.
#[test]
#[ignore = "requires the virtual seat in scripts/test-wayland"]
fn pointer_at_edge() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/edge-config");
    let pulse = env::var("ASTER_TEST_PULSE").unwrap();
    let input = |steps: &str| {
        for step in steps.bytes() {
            std::fs::write(&pulse, [step]).unwrap();
            pump(80);
        }
    };
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    crate::config::save(
        "taskbar",
        &serde_json::json!({"visibility":"auto","hide_ms":150,"reveal_ms":40}),
    )
    .unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    let shell = Shell::build(&window, nested);
    if !nested {
        window.fullscreen();
    }
    window.show_all();
    pump(500);
    input("0");
    pump(400);
    assert!(!panel_is_open(&shell));
    assert_eq!(shell.taskbar().root.allocated_height(), 4);
    input("1");
    pump(350);
    assert!(panel_is_open(&shell), "a real edge enter reveals the panel");
    input("2s");
    pump(140);
    assert_eq!(
        opened(&shell),
        Some(Page::Taskbar),
        "right-click in a blank area"
    );
    click(&shell, "Dock");
    input("0e");
    pump(380);
    assert!(!panel_is_open(&shell));
    input("3");
    pump(160);
    assert!(!panel_is_open(&shell), "empty shoulders are not a dock");
    input("1");
    pump(320);
    assert!(panel_is_open(&shell), "dock reveals at its own edge");
    input("2");
    pump(420);
    assert!(panel_is_open(&shell), "stay visible over a child control");
    input("0");
    pump(450);
    assert!(!panel_is_open(&shell), "hide again after leaving the Dock");

    if nested {
        // No coordinate simulation inside the application. The actual
        // compositor decides which surface receives this pointer click.
        let app = gtk::Window::new(gtk::WindowType::Toplevel);
        app.set_decorated(false);
        app.set_default_size(440, 335);
        let surface = gtk::EventBox::new();
        let clicks = Rc::new(Cell::new(0));
        surface.connect_button_press_event(glib::clone!(@strong clicks=>move |_,_| {
            clicks.set(clicks.get()+1);
            glib::Propagation::Stop
        }));
        app.add(&surface);
        app.maximize();
        app.show_all();
        pump(580);
        input("2bu");
        assert_eq!(clicks.get(), 1, "click inside the folded Dock's old bounds");
        input("1");
        pump(350);
        assert!(panel_is_open(&shell), "edge above a maximized app");
        input("6bu");
        assert_eq!(clicks.get(), 2, "click through a transparent shoulder");
        app.close();
    }
    window.close();
    pump(100);
    assert!(!window.is_mapped());
}

#[test]
#[ignore = "requires the private Wayland test display"]
fn calendar_follows_clock() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/calendar-config");
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1280, 800);
    let shell = Shell::build(&window, nested);
    window.show_all();
    pump(380);
    let clock = all_widgets(&shell)
        .into_iter()
        .find(|w| w.style_context().has_class("panel-clock"))
        .unwrap();
    let panel_surface = shell.layers.as_ref().map_or(&window, |l| &l.panel);
    let verify = || {
        assert_eq!(opened(&shell), Some(Page::Calendar));
        let popup = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let (x, y) = popup.translate_coordinates(shell.controls(), 0, 0).unwrap();
        let (clock_x, _) = clock.translate_coordinates(panel_surface, 0, 0).unwrap();
        let center = clock_x + clock.allocated_width() / 2;
        let (w, h) = (popup.allocated_width(), popup.allocated_height());
        let width = window.allocated_width();
        let height = window.allocated_height();
        assert!(w > 140 && h > 100, "calendar was not measured");
        assert!(x >= 10 && x + w <= width - 10 && y >= 10 && y + h <= height - 10);
        assert!(
            (x - (center - w / 2).clamp(12, width - w - 12)).abs() <= 1,
            "calendar at x={x}, width={w}, clock center={center}, screen={width}"
        );
        let inset = shell.taskbar().root.allocated_height();
        let gap = if shell.taskbar().top() {
            y - inset
        } else {
            height - inset - y - h
        };
        assert!(
            (gap - 12).abs() <= 2,
            "expected a 12 px gap from bar, got {gap}"
        );
        x
    };
    click(&shell, "Calendar");
    verify();
    shell.close();
    for edge in ["Bottom", "Top"] {
        let mut positions = vec![];
        for align in ["Left", "Center", "Right"] {
            open_panel(&shell);
            if !shell.taskbar().is_dock() {
                click(&shell, "Dock");
            }
            click(&shell, edge);
            click(&shell, align);
            click(&shell, "Done");
            pump(120);
            click(&shell, "Calendar");
            pump(150);
            positions.push(verify());
            if align == "Center" {
                screenshot(
                    &shell,
                    if edge == "Top" {
                        "calendar-top"
                    } else {
                        "calendar-dock"
                    },
                );
                if !nested {
                    window.resize(1060, 680);
                    pump(220);
                    verify();
                    window.resize(1280, 800);
                    pump(220);
                    verify();
                }
            }
            shell.close();
        }
        assert!(
            positions[0] < positions[1] && positions[1] < positions[2],
            "{edge} {positions:?}"
        );
    }
    window.close();
    pump(100);
}

#[test]
#[ignore = "private virtual Wayland display via scripts/test-wayland"]
fn panel_hints_above_calendar() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/hints-config");
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_default_size(1280, 800);
    let shell = Shell::build(&window, nested);
    window.show_all();
    pump(350);
    let button = all_widgets(&shell)
        .into_iter()
        .find(|w| w.tooltip_text().as_deref() == Some("Clipboard history · Ctrl+Shift+V"))
        .unwrap();
    assert!(
        !button.has_tooltip(),
        "no second native tooltip below the surface"
    );
    let hover = |enter| {
        let (kind, signal) = if enter {
            (gdk::EventType::EnterNotify, "enter-notify-event")
        } else {
            (gdk::EventType::LeaveNotify, "leave-notify-event")
        };
        let event = gdk::Event::new(kind)
            .downcast::<gdk::EventCrossing>()
            .unwrap();
        let _ = button.emit_by_name::<bool>(signal, &[&*event]);
    };
    // The first pointer pass must not focus the previously idle overlay.
    hover(true);
    pump(460);
    assert!(!shell.has_popup());
    assert!(shell.hints.bubble.upgrade().unwrap().is_mapped());
    if nested {
        assert!(!shell.controls().is_active());
    }
    hover(false);
    hover(true);
    hover(false);
    pump(390);
    assert!(shell.hints.bubble.upgrade().is_none());
    for edge in ["Bottom", "Top"] {
        open_panel(&shell);
        if !shell.taskbar().is_dock() {
            click(&shell, "Dock");
        }
        click(&shell, edge);
        click(&shell, "Left");
        click(&shell, "Done");
        pump(150);
        click(&shell, "Calendar");
        pump(200);
        let focused = shell.controls().focused_widget();
        hover(true);
        pump(460);
        let hint = shell.hints.bubble.upgrade().expect("shown hint");
        let layer = shell.popup.borrow().as_ref().unwrap().layer.clone();
        let calendar = shell.popup.borrow().as_ref().unwrap().surface.clone();
        assert_eq!(opened(&shell), Some(Page::Calendar));
        assert_eq!(focused, shell.controls().focused_widget());
        assert_eq!(hint.text(), "Clipboard history · Ctrl+Shift+V");
        assert!(hint.is_mapped());
        assert!(shell.stage.is_overlay_pass_through(&hint));
        let stack = shell.stage.children();
        let index = |w: &gtk::Widget| stack.iter().position(|c| c == w).unwrap();
        assert!(index(hint.upcast_ref()) > index(layer.upcast_ref()));
        let (x, y) = hint.translate_coordinates(&calendar, 0, 0).unwrap();
        assert!(x < calendar.allocated_width() && x + hint.allocated_width() > 0);
        assert!(y < calendar.allocated_height() && y + hint.allocated_height() > 0);
        screenshot(
            &shell,
            if edge == "Top" {
                "tooltip-top"
            } else {
                "tooltip-dock"
            },
        );
        hover(false);
        pump(65);
        assert!(!hint.is_mapped());
        assert_eq!(opened(&shell), Some(Page::Calendar));
        shell.close();
    }
    window.close();
}
