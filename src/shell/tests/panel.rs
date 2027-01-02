//! Appearance, edge input, window coverage and tooltip stacking.
//! Run in both display modes. Only nested COSMIC places real client
//! windows between the wallpaper and the shell's controls layer.
use super::*;
mod motion;
mod wave;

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

#[test]
#[ignore = "private Wayland desktop, in-memory clipboard only"]
fn clipboard_navigation() {
    env::set_var("ASTER_TEST_MODE", "1");
    let shell = private_shell_at("clipboard-navigation", 760, 500);
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.close();
    shell.show(Page::Clipboard);
    pump(200);
    let root = named(&shell, "clipboard-tray").unwrap();
    let search = named(&shell, "clipboard-search").unwrap();
    let name = |w: &gtk::Widget| w.accessible().unwrap().name().unwrap().to_string();
    assert!(search.is_focus());
    assert_eq!(name(&search), "Buscar en el portapapeles");
    let fits = || {
        let (_, top) = root.translate_coordinates(&shell.stage, 0, 0).unwrap();
        assert!(top >= 0);
        assert!(
            top + root.allocated_height()
                <= shell.stage.allocated_height() - shell.taskbar().height()
        );
        assert!(!tree(&root).iter().any(|w| w.is_mapped()
            && w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.layout().unwrap().is_ellipsized())));
    };
    fits();
    screenshot(&shell, "clipboard-empty-es");
    let empty = root.allocated_height();
    shell.tray.sample_copy("File or link");
    pump(80);
    let remove = button(&shell, "Quitar del historial de Aster");
    remove.grab_focus();
    let original = name(remove.upcast_ref());
    assert!(original.contains("File or link") && original.contains("caracteres"));
    for i in 0..10 {
        shell.tray.sample_copy(&format!("Borrador {i}"));
    }
    pump(150);
    assert!(root.allocated_height() > empty);
    fits();
    let focused = shell.focus_host().focused_widget().unwrap();
    assert_eq!(
        name(&focused),
        original,
        "new copies must keep row identity"
    );
    let viewport = focused
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    let (_, y) = focused.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(y >= 0 && y + focused.allocated_height() <= viewport.allocated_height());
    screenshot(&shell, "clipboard-history-es");
    focused.downcast::<gtk::Button>().unwrap().clicked();
    pump(80);
    assert!(search.is_focus());
    click(&shell, "Borrar solo el historial de Aster");
    assert!(search.is_focus());
    assert_eq!(root.allocated_height(), empty);
    click(&shell, "Pausar el historial del portapapeles");
    assert!(button(&shell, "Reanudar el historial del portapapeles").is_sensitive());
    fits();
    shell.window.close();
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

// An invisible input target must still receive real pointer crossings.
// Draw the widget on clear ARGB so even a translucent line is detected.
#[track_caller]
fn transparent_edge(shell: &Shell) {
    let panel = shell.taskbar();
    let edge = &panel.root;
    assert!(!panel_is_open(shell) && edge.is_mapped());
    let (w, h) = (edge.allocated_width(), edge.allocated_height());
    assert!(w > 0 && (2..=14).contains(&h));
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
    edge.draw(&cairo::Context::new(&image).unwrap());
    let alpha = image
        .data()
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| u32::from_ne_bytes(*pixel) >> 24)
        .max();
    assert_eq!(
        alpha,
        Some(0),
        "hidden {w} × {h} edge painted over the desktop"
    );
}

fn open_panel(shell: &Rc<Shell>) {
    press(shell, Mod::CONTROL_MASK | Mod::MOD1_MASK, key::p);
    assert_eq!(opened(shell), Some(Page::Taskbar));
}

fn tray_boundary(shell: &Shell) {
    let tools = named(shell, "panel-app-tools").expect("App buttons");
    let tray = named(shell, "panel-system-tray").expect("Dock system tray");
    let panel = &shell.taskbar().root;
    let (at, _) = tools.translate_coordinates(panel, 0, 0).unwrap();
    let (start, _) = tray.translate_coordinates(panel, 0, 0).unwrap();
    assert!(tray.style_context().has_class("panel-tray"));
    assert!(
        start - at - tools.allocated_width() >= 7,
        "gap before the tray"
    );
    assert!(start + tray.allocated_width() <= panel.allocated_width());
}

#[test]
#[ignore = "private virtual Wayland display"]
fn tall_dock_on_short_display() {
    let shell = private_shell_at("tall-dock", 700, 450);
    assert_eq!(shell.window.allocated_height(), 450);
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.close();
    let check = |name: &str| {
        let view = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let (_, y) = view.translate_coordinates(&shell.window, 0, 0).unwrap();
        let panel = shell.taskbar();
        let (low, high) = if panel.top() {
            (panel.height(), 450)
        } else {
            (0, 450 - panel.height())
        };
        let height = view.allocated_height();
        assert!(
            low <= y && y + height <= high,
            "{name}: surface {y}+{height} outside {low}..{high}"
        );
        let target = named(&shell, name).unwrap();
        let (_, button_y) = target.translate_coordinates(&view, 0, 0).unwrap();
        assert!(button_y >= 0 && button_y + target.allocated_height() <= height);
    };
    for edge in ["Top", "Bottom"] {
        shell.show_setting("panel");
        pump(130);
        click(&shell, "Dock");
        click(&shell, edge);
        scale(&shell, "Screen Gap", 30.);
        scale(&shell, "Bar Height", 112.);
        shell.close();
        pump(170);
        assert!(shell.taskbar().height() >= 142);
        let strip = named(&shell, "panel-task-scroll")
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let row = strip
            .child()
            .unwrap()
            .downcast::<gtk::Viewport>()
            .unwrap()
            .child()
            .unwrap()
            .downcast::<gtk::Box>()
            .unwrap();
        let mut visible = 0;
        for target in row
            .children()
            .into_iter()
            .filter(|w| w.is_mapped() && !w.is::<gtk::Separator>())
        {
            let (left, _) = target.translate_coordinates(&strip, 0, 0).unwrap();
            let right = left + target.allocated_width();
            let width = strip.allocated_width();
            if left < width && right > 0 {
                assert!(
                    left >= 0 && right <= width,
                    "clipped app {left}..{right} in {width}px strip"
                );
                visible += 1;
            }
        }
        assert!(visible > 0);
        for name in ["Scroll Tasks Left", "Scroll Tasks Right"] {
            assert!(button(&shell, name).allocated_width() >= 24);
        }
        shell.show(Page::Status(false));
        pump(350);
        check("status-device");
        click(&shell, "status-tasks");
        pump(180);
        check("task-end");
        let table = named(&shell, "task-list")
            .unwrap()
            .downcast::<gtk::TreeView>()
            .unwrap();
        let visible = table.visible_rect();
        let row = table.background_area(
            Some(&gtk::TreePath::from_indicesv(&[0])),
            gtk::TreeViewColumn::NONE,
        );
        assert!(
            row.height() > 0 && visible.height() >= row.height(),
            "table {:?} row {:?} allocated height {}",
            visible,
            row,
            table.allocated_height()
        );
        screenshot(&shell, &format!("tall-dock-tasks-{edge}"));
        shell.show(Page::Status(true));
        pump(180);
        check("notification-dnd");
        screenshot(&shell, &format!("tall-dock-notifications-{edge}"));
        shell.close();
        pump(100);
    }
    shell.window.close();
}

#[test]
#[ignore = "scripts/test-wayland [--nested] notification_banner_follows_panel"]
fn notification_banner_follows_panel() {
    use crate::panel::Adjustment;
    let shell = private_shell("banner-edge");
    let panel = shell.taskbar();
    let check = |name| {
        pump(210);
        let banner = named(&shell, "notification-banner").unwrap();
        assert!(shell.stage.is_overlay_pass_through(&banner));
        assert!(!banner.can_focus());
        let (x, y) = banner.translate_coordinates(&shell.stage, 0, 0).unwrap();
        let right = shell.stage.allocated_width() - x - banner.allocated_width();
        let edge = if panel.top() {
            y
        } else {
            shell.stage.allocated_height() - y - banner.allocated_height()
        };
        eprintln!(
            "banner {name} right {right} edge {edge} panel {}",
            panel.height()
        );
        assert_eq!(right, 16, "{name} right edge");
        assert_eq!(edge, panel.height() + 16, "{name} panel clearance");
    };
    shell.banner("Calendar", "The next meeting starts in five minutes.", 8000);
    check("taskbar-bottom");
    // Reposition the same banner without extending its timer, including
    // when a hidden Dock reserves no workspace for maximized apps.
    panel.adjust(Adjustment::Top);
    check("taskbar-top");
    panel.adjust(Adjustment::CenteredDock);
    check("dock-top");
    panel.adjust(Adjustment::Bottom);
    panel.adjust(Adjustment::Covered);
    check("dock-bottom");
    screenshot(&shell, "banner-dock-bottom");
    panel.adjust(Adjustment::AutoHide);
    pump(680);
    assert!(!panel_is_open(&shell));
    shell.banner("Files", "Copy complete", 1200);
    check("dock-hidden");
    until("banner expiry", || {
        named(&shell, "notification-banner").is_none()
    });
    assert!(!panel_is_open(&shell));
}

#[test]
#[ignore = "scripts/test-wayland dock_clock_alignment"]
fn dock_clock_alignment() {
    let shell = private_shell("dock-clock");
    let check = |with_date, name| {
        pump(175);
        let tray = named(&shell, "panel-system-tray").unwrap();
        let clock = button(&shell, "panel-clock");
        let time = named(&shell, "panel-time").unwrap();
        let date = named(&shell, "panel-date");
        assert_eq!(date.is_some(), with_date);
        let last = date.as_ref().unwrap_or(&time);
        let top = time.translate_coordinates(&tray, 0, 0).unwrap().1;
        let bottom = tray.allocated_height()
            - last
                .translate_coordinates(&tray, 0, last.allocated_height())
                .unwrap()
                .1;
        eprintln!("clock offsets {name} top {top} bottom {bottom}");
        ui::capture_widget(&tray.parent().unwrap(), name);
        assert!(
            (top - bottom).abs() <= 1,
            "off-center clock in {name}: {top} vs {bottom}"
        );
        assert!(clock.allocated_height() >= 36);
    };
    open_panel(&shell);
    click(&shell, "Dock");
    check(true, "dock-clock");
    scale(&shell, "Icon Size", 40.);
    click(&shell, "Top");
    click(&shell, "Items");
    click(&shell, "24-Hour Clock");
    check(true, "dock-clock-large");
    click(&shell, "Show Date");
    check(false, "dock-clock-time");
    click(&shell, "Done");
    click(&shell, "panel-clock");
    assert_eq!(opened(&shell), Some(Page::Calendar));
    shell.close();
    shell.show_setting("accessibility");
    pump(125);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.close();
    open_panel(&shell);
    click(&shell, "Items");
    click(&shell, "Show Date");
    check(true, "dock-clock-contrast");
    click(&shell, "Done");
}

#[test]
#[ignore = "scripts/test-wayland [--nested] panel_appearance_and_tray"]
fn panel_appearance_and_tray() {
    let shell = private_shell("panel-appearance");
    let panel = shell.taskbar();
    let font = || {
        named(&shell, "panel-time")
            .unwrap()
            .pango_context()
            .font_description()
            .unwrap()
    };
    let original = font();
    let bar_height = panel.height();
    let monitor = button(&shell, "System Monitor");
    let inbox = button(&shell, "Notifications · Ctrl+Alt+N");
    shell.show_setting("panel");
    pump(160);
    for name in ["Bar Height", "panel-font-family", "Font Size", "Bold"] {
        let w = named(&shell, name).unwrap();
        assert!(w
            .accessible()
            .and_then(|a| a.name())
            .is_some_and(|s| !s.is_empty()));
        w.grab_focus();
        assert!(
            w.is_focus()
                || shell
                    .focus_host()
                    .focused_widget()
                    .is_some_and(|focused| focused.is_ancestor(&w))
        );
    }
    let family = named(&shell, "panel-font-family")
        .unwrap()
        .downcast::<gtk::MenuButton>()
        .unwrap();
    assert_eq!(family.tooltip_text().as_deref(), Some("Aster Default"));
    // Merely passing over the selector while scrolling never edits a font.
    let mut event = gdk::Event::new(gdk::EventType::Scroll);
    event
        .downcast_mut::<gdk::EventScroll>()
        .unwrap()
        .as_mut()
        .direction = gdk::ffi::GDK_SCROLL_DOWN;
    assert!(!family.emit_by_name::<bool>("scroll-event", &[&event]));
    assert_eq!(family.tooltip_text().as_deref(), Some("Aster Default"));
    family.clicked();
    let popover = family.popover().unwrap();
    until("font list", || popover.is_mapped());
    let filter = tree(&popover)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Entry>().ok())
        .unwrap();
    pump(220);
    assert!(filter.is_focus());
    let list = tree(&popover)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TreeView>().ok())
        .unwrap();
    let (width, height) = (popover.allocated_width(), popover.allocated_height());
    assert!(
        (245..450).contains(&width) && (120..410).contains(&height),
        "{width}×{height}"
    );
    let (_, y) = filter.translate_coordinates(&popover, 0, 0).unwrap();
    assert!((0..45).contains(&y), "unused space above font search: {y}");
    assert_eq!(list.visible_range().unwrap().0.indices(), [0]);
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
    popover.draw(&cairo::Context::new(&image).unwrap());
    let mut file = File::create(Path::new("/case/results").join("panel-font-picker.png")).unwrap();
    image.write_to_png(&mut file).unwrap();
    filter.set_text("no such font in aster");
    pump(85);
    assert!(list.selection().selected().is_none());
    filter.emit_activate();
    assert!(popover.is_mapped());
    filter.set_text("monoSPACE");
    pump(90);
    assert_eq!(family.tooltip_text().as_deref(), Some("Aster Default"));
    filter.emit_activate();
    until("close font picker", || !popover.is_mapped());
    assert_eq!(family.tooltip_text().as_deref(), Some("Monospace"));
    family.clicked();
    until("reopen on saved font", || {
        filter.is_focus() && popover.is_mapped()
    });
    pump(190);
    let (model, iter) = list.selection().selected().unwrap();
    let selected = model.path(&iter).unwrap();
    let (first, last) = list.visible_range().unwrap();
    assert!(selected >= first && selected <= last);
    assert_eq!(model.value(&iter, 1).get::<String>().unwrap(), "Monospace");
    filter.set_text("aster");
    send_key(&shell, gdk::keys::constants::Escape);
    until("dismiss font picker", || !popover.is_mapped());
    assert_eq!(family.tooltip_text().as_deref(), Some("Monospace"));
    assert!(family.is_focus());
    click(&shell, "Bold");
    scale(&shell, "Font Size", 20.);
    scale(&shell, "Bar Height", 90.);
    let custom = font();
    assert!(custom.size() > original.size());
    assert_eq!(custom.weight(), pango::Weight::Bold);
    assert!(custom.family().unwrap().contains("Monospace"));
    assert!(
        panel.height() > bar_height && panel.height() >= 90,
        "old {bar_height} new {}",
        panel.height()
    );
    click(&shell, "Dock");
    assert_eq!(family.tooltip_text().as_deref(), Some("Aster Default"));
    assert_eq!(font().size(), original.size());
    scale(&shell, "Bar Height", 78.);
    click(&shell, "Taskbar");
    assert_eq!(family.tooltip_text().as_deref(), Some("Monospace"));
    assert_eq!(font(), custom);
    click(&shell, "Items");
    click(&shell, "System Monitor");
    assert!(!monitor.is_mapped() && inbox.is_mapped());
    click(&shell, "Notifications");
    click(&shell, "Settings Icon");
    click(&shell, "Show App Icons");
    assert!(!monitor.is_mapped() && !inbox.is_mapped());
    shell.close();
    pump(150);
    let saved: serde_json::Value = crate::config::load("taskbar");
    assert_eq!(saved["bar_style"]["font_family"], "Monospace");
    assert_eq!(saved["bar_style"]["font_weight"], "bold");
    assert_eq!(saved["dock_style"]["height"], 78);
    assert_eq!(saved["bar_style"]["height"], 90);
    for name in ["status", "system", "tray_settings", "indicators"] {
        assert_eq!(saved[name], false);
    }
    open_panel(&shell);
    click(&shell, "Reset Defaults");
    pump(120);
    assert!(monitor.is_mapped() && inbox.is_mapped());
    assert_eq!(font(), original);
    assert_eq!(panel.height(), bar_height);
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
    assert_eq!(
        named(&shell, "panel-system-tray").unwrap().margin_start(),
        0
    );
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
    scale(&shell, "Icon Size", 33.);
    scale(&shell, "Screen Gap", 16.);
    click(&shell, "Done");
    screenshot(&shell, "dock");
    tray_boundary(&shell);
    assert!(panel.root.allocated_width() < window.allocated_width());
    let host = shell.layers.as_ref().map_or(&window, |l| &l.panel);
    let (left, _) = panel.root.translate_coordinates(host, 0, 0).unwrap();
    assert!((left * 2 + panel.root.allocated_width() - window.allocated_width()).abs() < 4);
    open_panel(&shell);
    screenshot(&shell, "dock-settings");
    click(&shell, "Top");
    click(&shell, "Right");
    click(&shell, "Items");
    click(&shell, "24-Hour Clock");
    // Only a regular preview lacks its own window list. This switch must
    // never disable real task handles in nested Aster or the login session.
    if nested {
        assert!(named(&shell, "panel-preview-apps").is_none());
    } else {
        let launches = named(&shell, "panel-preview-apps")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        assert!(launches.is_active());
        assert_eq!(launches.label().as_deref(), Some("Show Launched Apps"));
        screenshot(&shell, "taskbar-show-launched-apps");
        launches.clicked();
        assert!(!launches.is_active());
    }
    screenshot(&shell, "taskbar-items");
    click(&shell, "Behavior");
    visibility(&shell, 1);
    scale(&shell, "Hide Delay", 150.);
    scale(&shell, "Reveal Edge", 6.);
    screenshot(&shell, "taskbar-behavior");
    assert!(panel_is_open(&shell), "an open menu prevents hiding");
    click(&shell, "Done");
    pump(500);
    assert!(!panel_is_open(&shell));
    assert_eq!(panel.reserve(), 0);
    assert_eq!(panel.root.allocated_height(), 6);
    transparent_edge(&shell);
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
    assert_eq!(saved["preview_apps"], nested);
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
    tray_boundary(&shell);
    crossing(gdk::EventType::LeaveNotify, "leave-notify-event");
    pump(350);
    assert!(!panel_is_open(&shell));

    open_panel(&shell);
    click(&shell, "Taskbar");
    assert!(!panel.is_dock());
    assert_eq!(
        named(&shell, "panel-system-tray").unwrap().margin_start(),
        0
    );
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
    transparent_edge(&shell);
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
    click(&shell, "Reset Defaults");
    click(&shell, "Done");
    pump(180);
    assert!(!panel.top() && !panel.is_dock());
    if !nested {
        window.resize(760, 560);
        pump(260);
        open_panel(&shell);
        click(&shell, "Dock");
        click(&shell, "Top");
        scale(&shell, "Icon Size", 40.);
        scale(&shell, "Icon Spacing", 12.);
        scale(&shell, "Screen Gap", 30.);
        screenshot(&shell, "taskbar-compact");
        tray_boundary(&shell);
        scale(&shell, "Icon Spacing", 0.);
        tray_boundary(&shell);
        let surface = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let (_, y) = surface.translate_coordinates(&window, 0, 0).unwrap();
        assert!(y >= panel.height() && y + surface.allocated_height() <= window.allocated_height());
        assert!(panel.root.allocated_width() <= window.allocated_width());
        click(&shell, "Reset Defaults");
        click(&shell, "Done");
    }
    assert!(panel.reserve() >= 36);
    window.close();
    pump(100);
    click(&shell, "Close Aster");
    pump(80);
    assert!(!window.is_mapped());
}

/// Binding the private compositor's initially unassigned layers to its
/// single output recreates their Wayland surfaces, just like reconnecting
/// a monitor at the same resolution. No real display settings are changed.
#[test]
#[ignore = "scripts/test-wayland --nested overlay_input_after_rebind"]
fn overlay_input_after_rebind() {
    if env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    let shell = private_shell("overlay-rebind");
    let layers = shell.layers.as_ref().unwrap();
    let app = gtk::Window::new(gtk::WindowType::Toplevel);
    let button = gtk::Button::new();
    let clicks = Rc::new(Cell::new(0));
    button.connect_clicked(glib::clone!(@strong clicks => move |_| clicks.set(clicks.get() + 1)));
    app.add(&button);
    app.set_decorated(false);
    app.maximize();
    app.show_all();
    layers.show_hint();
    pump(500);
    let click_app = || {
        assert!(layers.controls.is_mapped());
        frames::point(800, 500);
        frames::event(b'b');
        frames::event(b'u');
        clicks.get()
    };
    assert_eq!(click_app(), 1, "initially transparent overlay");
    let remapped = Rc::new(Cell::new(false));
    layers
        .controls
        .connect_map(glib::clone!(@strong remapped => move |_| remapped.set(true)));
    layers.watch_outputs(&shell.window, &shell.board);
    until("overlay remap", || remapped.get());
    pump(200);
    assert_eq!(click_app(), 2, "the remapped overlay swallowed a click");
    shell.show(Page::Menu);
    pump(250);
    assert!(shell.menu_open());
    assert_eq!(click_app(), 2, "outside click must dismiss the open menu");
    assert!(!shell.menu_open());
    assert_eq!(click_app(), 3, "closed menu must pass clicks through again");
    app.close();
    shell.window.close();
    pump(100);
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
    transparent_edge(&shell);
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
    transparent_edge(&shell);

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
        .find(|w| w.tooltip_text().as_deref() == Some("Clipboard History · Ctrl+Shift+V"))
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
        assert_eq!(hint.text(), "Clipboard History · Ctrl+Shift+V");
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

/// Sample the straight top edge, away from the glyph and running indicator.
/// Both the peach and high-contrast rings have a bright red channel here.
/// GTK can retain :focus even when no focus feedback should be visible.
fn panel_ring(button: &impl IsA<gtk::Widget>) -> bool {
    let width = button.allocated_width();
    let mut image =
        cairo::ImageSurface::create(cairo::Format::Rgb24, width, button.allocated_height())
            .unwrap();
    button.draw(&cairo::Context::new(&image).unwrap());
    let offset = (width / 2) as usize * 4;
    let data = image.data().unwrap();
    let pixel = u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap());
    pixel.to_be_bytes()[1] > 150
}

/// Drag the actual buttons on the private input seat. Recreate an independent
/// Launcher from disk and switch workspaces so an in-memory order alone cannot
/// pass. The fixture application would leave a marker if a drag became a click.
#[test]
#[ignore = "requires the private Wayland pointer seat"]
fn shortcut_drag() {
    use crate::launcher::{Launcher, Shortcut};
    let pulse = env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok("/case/fixture/runtime")
    );
    assert_eq!(
        env::var("XDG_DATA_HOME").as_deref(),
        Ok("/case/fixture/data")
    );
    let apps = Path::new("/case/fixture/data/applications");
    std::fs::create_dir_all(apps).unwrap();
    std::fs::write(apps.join("aster-drag.desktop"),
        "[Desktop Entry]\nName=Fixture app\nType=Application\nIcon=accessories-text-editor\nExec=/usr/bin/touch /case/fixture/home/should-not-launch\n").unwrap();
    let shell = private_shell("shortcut-drag");
    if !shell.nested {
        shell.window.fullscreen();
    }
    pump(390);
    assert!(shell.launcher.set_pin("aster-drag.desktop", true));
    pump(230);
    let x = |name: &str| {
        let control = button(&shell, name);
        let host = shell.layers.as_ref().map_or(&shell.window, |l| &l.panel);
        control
            .translate_coordinates(host, control.allocated_width() / 2, 0)
            .unwrap()
            .0
    };
    let drag = |a: &str, b: &str| {
        let from = x(a);
        let to = x(b);
        std::fs::write("/case/fixture/runtime/drag-icons", format!("{from} {to}")).unwrap();
        for step in b"[b]u0" {
            std::fs::write(&pulse, [*step]).unwrap();
            pump(105);
            if *step == b'b' {
                assert!(panel_ring(&button(&shell, a)), "missing press ring on {a}");
            }
        }
        pump(200);
        assert!(!panel_ring(&button(&shell, a)), "stale ring on {a}");
        assert_eq!(
            opened(&shell),
            None,
            "no shortcut may activate while dragging"
        );
        assert!(!Path::new("/case/fixture/home/should-not-launch").exists());
    };
    drag("Fixture app", "Projects");
    assert!(x("Fixture app") < x("Projects"));
    drag("Assistant", "Search Apps");
    assert!(x("Assistant") < x("Search Apps"));
    let tools = [
        "start",
        "search",
        "projects",
        "terminal",
        "assistant",
        "agents",
        "widgets",
        "files",
    ];
    let stored = Launcher::new().shortcuts(&tools);
    assert_eq!(stored[1], Shortcut::Tool("assistant".into()));
    assert_eq!(stored[3], Shortcut::App("aster-drag.desktop".into()));
    screenshot(&shell, "shortcut-row");
    open_panel(&shell);
    click(&shell, "Dock");
    click(&shell, "Done");
    pump(180);
    drag("Projects", "Fixture app");
    assert!(x("Projects") < x("Fixture app"));
    let bin = "Recycle Bin";
    let clipboard = "Clipboard History · Ctrl+Shift+V";
    drag(bin, clipboard);
    assert!(x(bin) < x(clipboard));
    let tray: Vec<String> = crate::config::load("tray-order");
    assert_eq!(&tray[2..4], ["trash", "clipboard"]);
    screenshot(&shell, "shortcut-dock");
    // Follow the reordered icon with the real pointer. Both clicks belong
    // to the Recycle Bin, even though its parent handles right-clicks too.
    let center = x(bin);
    std::fs::write(
        "/case/fixture/runtime/drag-icons",
        format!("{center} {center}"),
    )
    .unwrap();
    for steps in ["[s", "[bu"] {
        for step in steps.bytes() {
            std::fs::write(&pulse, [step]).unwrap();
            pump(105);
            if step == b'b' {
                assert!(panel_ring(&button(&shell, bin)));
            }
        }
        assert_eq!(opened(&shell), Some(Page::Trash));
        assert!(button(&shell, "Empty Recycle Bin…").is_mapped());
        assert!(button(&shell, "Open Bin").is_focus());
        shell.close();
        pump(135);
        let icon = button(&shell, bin);
        assert!(
            !panel_ring(&icon),
            "ring after closing tray with {steps}: state {:?}, classes {:?}, keyboard {}",
            icon.state_flags(),
            icon.style_context().list_classes(),
            tree(&shell.taskbar().root)
                .iter()
                .any(|w| w.style_context().has_class("keyboard-focus"))
        );
    }
    if !shell.nested {
        // Escape from a keyboard-opened menu can return focus to Start.
        // Clicking blank wallpaper then changes input mode without
        // necessarily transferring focus to another widget.
        let start = tree(&shell.taskbar().root)
            .into_iter()
            .find(|w| w.style_context().has_class("start"))
            .unwrap();
        start.grab_focus();
        shell.window.set_focus_visible(true);
        pump(100);
        assert!(panel_ring(&start));
        for step in b"0bu" {
            std::fs::write(&pulse, [*step]).unwrap();
            pump(105);
        }
        assert!(
            !panel_ring(&start),
            "wallpaper click left the Start ring visible"
        );

        // A click on empty wallpaper must dismiss the task popover,
        // just like a click elsewhere on the Dock.
        let app = x("Fixture app");
        std::fs::write("/case/fixture/runtime/drag-icons", format!("{app} {app}")).unwrap();
        for step in b"[s" {
            std::fs::write(&pulse, [*step]).unwrap();
            pump(150);
        }
        assert!(shell.taskbar().tasks().menu_open());
        for step in b"0bu" {
            std::fs::write(&pulse, [*step]).unwrap();
            pump(140);
        }
        assert!(
            !shell.taskbar().tasks().menu_open(),
            "wallpaper click did not dismiss the pin menu"
        );
        assert!(opened(&shell).is_none());
    }
    let dir = glib::home_dir().join("Drag project");
    std::fs::create_dir_all(&dir).unwrap();
    shell.open_project(&dir, "").unwrap();
    pump(210);
    assert!(x("Assistant") > x("Search Apps"));
    assert!(shell.launcher.pins().is_empty());
    assert!(x(bin) < x(clipboard));
    shell.switch_workspace(0).unwrap();
    pump(230);
    assert!(x("Assistant") < x("Search Apps"));
    assert!(x("Projects") < x("Fixture app"));
    assert!(x(bin) < x(clipboard));

    // Constrain the actual strip to simulate overflow at a narrow output.
    // A hidden pin remains mapped and still has plausible coordinates over
    // the tray. Dragging a visible tool there must leave the order intact.
    let scroll = button(&shell, "Assistant")
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    scroll.set_width_request(150);
    pump(200);
    let hidden = button(&shell, "Fixture app");
    let center = |button: &gtk::Button| {
        button
            .translate_coordinates(&scroll, button.allocated_width() / 2, 0)
            .unwrap()
            .0
    };
    assert!((0..scroll.allocated_width()).contains(&center(&button(&shell, "Assistant"))));
    assert!(hidden.is_mapped() && center(&hidden) >= scroll.allocated_width());
    assert!((0..1600).contains(&x("Fixture app")));
    let before = shell.launcher.shortcuts(&tools);
    drag("Assistant", "Fixture app");
    assert_eq!(shell.launcher.shortcuts(&tools), before);
    shell.window.close();
}

/// KWin gives a native window a title and shadow. COSMIC uses separate
/// layers for wallpaper and controls. In both cases panel coverage must
/// use the drawer's desktop coordinates, even when its own layer is hidden.
#[test]
#[ignore = "requires an isolated desktop via scripts/test-wayland"]
fn panel_client_area() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/client-area");
    gtk::init().unwrap();
    crate::install_styles();
    let nested = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    crate::config::save(
        "taskbar",
        &serde_json::json!({
            "visibility": "dodge", "hide_ms": 60, "animate": false
        }),
    )
    .unwrap();
    crate::config::save(
        "terminal",
        &serde_json::json!({
            "vertical": 100, "width": 100, "height": 100
        }),
    )
    .unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(980, 670);
    if !nested {
        crate::ui::window::preview_titlebar(&window);
    }
    let shell = Shell::build(&window, nested);
    window.show_all();
    pump(400);
    let area = shell.desktop_area();
    let (w, h) = (area.allocated_width(), area.allocated_height());
    assert!(panel_is_open(&shell));
    assert_eq!(shell.taskbar().root.allocated_width(), w);
    if nested {
        assert_eq!(h, window.allocated_height());
    } else {
        assert!(
            window.allocated_height() > h,
            "native title must be visible"
        );
        assert!(tree(&shell.taskbar().root)
            .iter()
            .any(|w| w.style_context().has_class("narrow")));
    }
    for mode in [2, 4] {
        if mode == 4 {
            open_panel(&shell);
            click(&shell, "Behavior");
            visibility(&shell, mode);
            click(&shell, "Done");
        }
        shell.terminal();
        until("full-size terminal hides the bottom panel", || {
            shell.terminal_rect() == Some((0, 0, w, h)) && !panel_is_open(&shell)
        });
        shell.terminal();
        until("terminal hidden and panel visible again", || {
            shell.terminal_rect().is_none() && panel_is_open(&shell)
        });
    }
    window.close();
}

fn press_in_window(host: &gtk::Window, key: gdk::keys::Key, modifiers: Mod) {
    use glib::translate::ToGlibPtr;
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    // GTK drops events without a realized surface before propagation.
    // The event owns the reference and releases it on drop.
    event.as_mut().window = host.window().unwrap().to_glib_full();
    event.set_device(host.display().default_seat().unwrap().keyboard().as_ref());
    event.as_mut().keyval = *key;
    event.as_mut().hardware_keycode = gdk::Keymap::for_display(&host.display())
        .unwrap()
        .entries_for_keyval(*key)[0]
        .keycode() as u16;
    event.as_mut().state = modifiers.bits();
    // Include the shell's toplevel handler. Dispatching straight to
    // focus would bypass a desktop shortcut stealing the context key.
    assert!(host.emit_by_name::<bool>("key-press-event", &[&*event]));
    pump(85);
}

/// Test the Start route in a preview only. No login action is invoked.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] start_power"]
fn start_power() {
    let shell = private_shell_at("start-power", 720, 510);
    assert!(!crate::session::standalone());
    shell.show(Page::Menu);
    pump(180);
    let browser = named(&shell, "application-browser").unwrap();
    let power = button(&shell, "start-power");
    assert_eq!(power.accessible().unwrap().name().as_deref(), Some("Power"));
    assert!(power.allocated_height() >= 44 && power.allocated_width() >= 44);
    shell.focus_host().set_focus_visible(true);
    for _ in 0..8 {
        if power.is_focus() {
            break;
        }
        assert!(browser.child_focus(gtk::DirectionType::TabForward));
    }
    assert!(power.is_focus());
    screenshot(&shell, "start-power");
    press_in_window(shell.controls(), key::Return, Mod::empty());
    until("Session & Power", || {
        named(&shell, "session-menu").is_some()
    });
    assert_eq!(opened(&shell), Some(Page::Power));
    assert!(named(&shell, "session-power-preview").is_some());
    assert!(button(&shell, "session-cancel").is_focus());
    for (id, label) in [
        ("lock", "Lock Now"),
        ("suspend", "Suspend"),
        ("sign-out", "Sign Out"),
        ("restart", "Restart"),
        ("shut-down", "Shut Down"),
    ] {
        let action = button(&shell, &format!("session-{id}"));
        assert_eq!(action.accessible().unwrap().name().as_deref(), Some(label));
        assert!(
            !action.is_sensitive(),
            "{id} must stay disabled in a preview"
        );
    }
    screenshot(&shell, "start-power-actions");
    press(&shell, Mod::empty(), key::Escape);
    power.clicked();
    assert!(opened(&shell).is_none(), "ignore a dismissed Start button");
    shell.show(Page::Quick);
    pump(100);
    assert!(named(&shell, "start-power").is_none());
    shell.close();

    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    pump(150);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    let search = named(&shell, "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("botón de energía");
    search.emit_activate();
    until("reveal Power preference", || {
        named(&shell, "start-show-power").is_some_and(|w| w.is_focus())
    });
    shell.focus_host().set_focus_visible(true);
    screenshot(&shell, "start-power-setting-es");
    let check = button(&shell, "start-show-power");
    let viewport = check.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let (_, y) = check.translate_coordinates(&viewport, 0, 0).unwrap();
    assert!(y >= 0 && y + check.allocated_height() <= viewport.allocated_height());
    click(&shell, "start-show-power");
    shell.close();
    shell.show(Page::Menu);
    pump(120);
    assert!(named(&shell, "start-power").is_none());
    shell.show(Page::MenuSettings);
    pump(130);
    click(&shell, "start-show-power");
    click(&shell, "Bottom");
    click(&shell, crate::locale::tr("Done"));
    pump(180);
    let power = button(&shell, "start-power");
    assert_eq!(power.label().as_deref(), Some("Energía"));
    power.grab_focus();
    shell.focus_host().set_focus_visible(true);
    screenshot(&shell, "start-power-es");
    let (x, y) = power.translate_coordinates(&shell.stage, 0, 0).unwrap();
    assert!(x >= 0 && x + power.allocated_width() <= shell.stage.allocated_width());
    assert!(
        y >= 0
            && y + power.allocated_height()
                <= shell.stage.allocated_height() - shell.taskbar().height()
    );
    click(&shell, "start-power");
    assert_eq!(
        button(&shell, "session-sign-out")
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Cerrar sesión")
    );
    screenshot(&shell, "start-power-actions-es");
    let menu = named(&shell, "session-menu").unwrap();
    let (_, y) = menu.translate_coordinates(&shell.stage, 0, 0).unwrap();
    assert!(
        y >= 0
            && y + menu.allocated_height()
                <= shell.stage.allocated_height() - shell.taskbar().height()
    );
    click(&shell, "session-cancel");
    assert!(opened(&shell).is_none());
    shell.window.close();
}

/// Use GTK focus traversal in a private shell, never global input. The
/// search field owns selection navigation while the highlight moves.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] keyboard_panel_and_start"]
fn keyboard_panel_and_start() {
    let shell = private_shell("keyboard-panel");
    let forward = gtk::DirectionType::TabForward;
    let back = gtk::DirectionType::TabBackward;
    for page in [Page::Menu, Page::Quick] {
        shell.show(page);
        pump(165);
        let browser = named(&shell, "application-browser").unwrap();
        let entry = tree(&browser)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Entry>().ok())
            .unwrap();
        assert!(entry.is_focus());
        assert!(browser.child_focus(forward));
        let target = if page == Page::Menu {
            "start-user-guide"
        } else {
            "open-command-palette"
        };
        assert!(button(&shell, target).is_focus());
        if page == Page::Menu {
            assert!(browser.child_focus(forward));
            assert!(button(&shell, "open-window-overview").is_focus());
            assert!(browser.child_focus(back));
        }
        assert!(browser.child_focus(back));
        assert!(entry.is_focus());
        entry.set_text("test text");
        assert!(browser.child_focus(forward));
        press_in_window(shell.controls(), key::f, Mod::CONTROL_MASK);
        assert!(entry.is_focus());
        assert_eq!(entry.selection_bounds(), Some((0, 9)));
        entry.set_text("");
        if page == Page::Menu {
            press_in_window(shell.controls(), key::F10, Mod::SHIFT_MASK);
            let action = shell.controls().focused_widget().unwrap();
            assert!(
                action.style_context().has_class("app-action"),
                "focus should enter the selected app's menu"
            );
            let popover = action
                .ancestor(gtk::Popover::static_type())
                .unwrap()
                .downcast::<gtk::Popover>()
                .unwrap();
            popover.popdown();
            pump(220);
            assert!(entry.is_focus());
        }
        shell.close();
    }
    // In nested mode the panel and its popup live on separate surfaces.
    let host = shell.layers.as_ref().map_or(&shell.window, |l| &l.panel);
    for (key, modifiers) in [(key::Menu, Mod::empty()), (key::F10, Mod::SHIFT_MASK)] {
        button(&shell, "Recycle Bin").grab_focus();
        press_in_window(host, key, modifiers);
        assert_eq!(opened(&shell), Some(Page::Trash));
        assert!(button(&shell, "Open Bin").is_focus());
        shell.close();
    }
    open_panel(&shell);
    let dock = button(&shell, "Dock");
    dock.grab_focus();
    click(&shell, "Dock");
    assert!(
        button(&shell, "Dock").is_focus(),
        "layout selector lost focus"
    );
    shell.close();
    shell.show(Page::MenuSettings);
    pump(110);
    button(&shell, "Reset Defaults").grab_focus();
    click(&shell, "Reset Defaults");
    assert!(button(&shell, "List").is_focus());
    shell.close();
    // In nested mode the real layer takes focus only on a seat click.
    // Never fake compositor ownership when testing the auto-hide policy.
    if !shell.nested {
        let panel = shell.taskbar();
        let start = tree(&panel.root)
            .into_iter()
            .find(|w| w.style_context().has_class("start"))
            .unwrap();
        for contrast in [false, true] {
            if contrast {
                shell.show_setting("accessibility");
                pump(120);
                click(&shell, "access-contrast");
                shell.close();
            }
            start.grab_focus();
            shell.window.set_focus_visible(true);
            pump(80);
            assert!(
                panel_ring(&start),
                "missing focus ring, contrast={contrast}"
            );
            shell.window.set_focus_visible(false);
            pump(80);
            assert!(start.is_focus());
            assert!(!panel_ring(&start), "stale focus ring, contrast={contrast}");
        }
        shell.window.set_focus_visible(true);
        panel.adjust(crate::panel::Adjustment::AutoHide);
        pump(620);
        assert!(panel_is_open(&shell));
        // A pointer click can leave the same button focused. GTK hides
        // its keyboard highlight and the panel must be allowed to hide.
        shell.window.set_focus_visible(false);
        until("panel released after keyboard navigation", || {
            !panel_is_open(&shell)
        });
    }
    shell.window.close();
}

/// Exercise the same controls in both hosts. Diagrams must update from
/// real settings even if there are no apps, no terminal and no wallpaper.
#[test]
#[ignore = "scripts/test-wayland [--cosmic] live_settings_previews"]
fn live_settings_previews() {
    let shell = private_shell("live-settings-previews");
    if !shell.nested {
        shell.window.fullscreen();
        pump(265);
    }
    shell.show(Page::MenuSettings);
    pump(175);
    let grid = button(&shell, "Grid");
    let (x, y, _, _) = super::frames::position(&shell, &grid);
    eprintln!(
        "Start Grid target ({x},{y}) {}×{}",
        grid.allocated_width(),
        grid.allocated_height()
    );
    screenshot(&shell, "start-editor");
    click(&shell, "Grid");
    click(&shell, "Compact");
    click(&shell, "Mint");
    screenshot(&shell, "start-editor-grid");
    click(&shell, "Done");
    assert_eq!(opened(&shell), Some(Page::Menu));
    let menu = shell.popup.borrow().as_ref().unwrap().surface.clone();
    let search = tree(&menu)
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk::Entry>().ok())
        .unwrap();
    eprintln!(
        "Start width {}px with {}px search",
        menu.allocated_width(),
        search.allocated_width()
    );
    assert!(search.allocated_width() >= 120);
    for name in [
        "open-window-overview",
        "open-command-palette",
        "start-aster-settings",
    ] {
        let action = button(&shell, name);
        let (x, _) = action.translate_coordinates(&menu, 0, 0).unwrap();
        assert!(x >= 0 && x + action.allocated_width() <= menu.allocated_width());
    }
    screenshot(&shell, "start-overview");
    click(&shell, "open-window-overview");
    assert_eq!(opened(&shell), Some(Page::Overview));
    shell.close();

    let pixels = |name: &str| {
        pump(110);
        let item = named(&shell, name).unwrap();
        let mut image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            item.allocated_width(),
            item.allocated_height(),
        )
        .unwrap();
        item.draw(&cairo::Context::new(&image).unwrap());
        let bytes = image.data().unwrap().to_vec();
        bytes
    };
    for (w, h, suffix) in [(1160, 738, "wide"), (700, 450, "compact")] {
        crate::config::save(
            "settings-window",
            &serde_json::json!({"width":w,"height":h}),
        )
        .unwrap();
        for (id, diagram) in [
            ("panel", "panel-preview"),
            ("start", "start-preview"),
            ("terminal", "terminal-position-preview"),
        ] {
            shell.show_setting(id);
            pump(180);
            let page = named(&shell, &format!("settings-page-{id}")).unwrap();
            let scroll = tree(&page)
                .into_iter()
                .find_map(|child| child.downcast::<gtk::ScrolledWindow>().ok())
                .unwrap();
            let horizontal = scroll.hadjustment();
            let check = || {
                let over = horizontal.upper() - horizontal.page_size();
                eprintln!(
                    "{id} {suffix} · content {}  view {}",
                    horizontal.upper(),
                    horizontal.page_size()
                );
                assert!(
                    over < 1.,
                    "{id} {suffix} needs {over}px of horizontal scrolling"
                );
                assert!(!tree(&page)
                    .iter()
                    .filter_map(|w| w.downcast_ref::<gtk::Button>())
                    .any(|b| b.label().as_deref() == Some("Done")));
            };
            check();
            let before = pixels(diagram);
            match id {
                "panel" => {
                    click(&shell, "Dock");
                    click(&shell, "Top");
                    click(&shell, "Right");
                    scale(&shell, "Screen Gap", 26.);
                }
                "start" => {
                    click(&shell, "List");
                    click(&shell, "Bottom");
                    click(&shell, "Sky");
                }
                _ => {
                    let area = named(&shell, diagram).unwrap();
                    let mut button = gdk::Event::new(gdk::EventType::ButtonPress)
                        .downcast::<gdk::EventButton>()
                        .unwrap();
                    button.as_mut().button = 1;
                    button.as_mut().x = f64::from(area.allocated_width() - 1);
                    button.as_mut().y = f64::from(area.allocated_height() - 1);
                    assert!(area.emit_by_name::<bool>("button-press-event", &[&*button]));
                    for name in ["terminal-horizontal", "terminal-vertical"] {
                        let slider = named(&shell, name)
                            .unwrap()
                            .downcast::<gtk::Scale>()
                            .unwrap();
                        assert_eq!(slider.value(), 100.);
                    }
                    scale(&shell, "terminal-opacity", 64.);
                    scale(&shell, "terminal-font-size", 36.);
                    check();
                    scale(&shell, "terminal-font-size", 14.);
                    assert!(!shell.terminal.has_running_sessions());
                }
            }
            assert!(
                before.as_slice() != pixels(diagram).as_slice(),
                "{id} preview remained unchanged"
            );
            check();
            screenshot(&shell, &format!("preferences-{id}-{suffix}"));
            click(&shell, "Reset Defaults");
            if id == "panel" {
                click(&shell, "Items");
                check();
                click(&shell, "Behavior");
                check();
            }
        }
        shell.close();
    }
    shell.window.close();
}

#[test]
#[ignore = "requires the isolated Aster capture seat"]
fn panel_preview_focus() {
    crate::portals::enable_guest_capture();
    let shell = private_shell("panel-window-previews");
    let preview = || named(&shell, "task-window-previews");
    let source = gtk::Window::new(gtk::WindowType::Toplevel);
    source.set_title("Test window");
    source.set_default_size(480, 300);
    source.show_all();
    until("mapped running task", || {
        shell
            .taskbar()
            .windows()
            .list()
            .iter()
            .any(|w| w.title == "Test window")
    });
    pump(150);
    let tile = || button(&shell, "Test window");
    let hover = |enter| {
        let (kind, signal) = if enter {
            (gdk::EventType::EnterNotify, "enter-notify-event")
        } else {
            (gdk::EventType::LeaveNotify, "leave-notify-event")
        };
        let event = gdk::Event::new(kind)
            .downcast::<gdk::EventCrossing>()
            .unwrap();
        let _ = tile().emit_by_name::<bool>(signal, &[&*event]);
    };
    assert!(!shell.taskbar().live_previews());
    hover(true);
    pump(440);
    assert!(shell.hints.bubble.upgrade().is_some());
    assert!(preview().is_none());
    hover(false);

    open_panel(&shell);
    click(&shell, "Behavior");
    click(&shell, "panel-live-previews");
    assert!(shell.taskbar().live_previews());
    click(&shell, "Done");
    pump(250);
    hover(true);
    hover(false);
    pump(390);
    assert!(preview().is_none());
    hover(true);
    until("thumbnail above taskbar", || preview().is_some());
    pump(300);
    let check = |top| {
        let strip = preview().unwrap();
        assert!(shell.stage.is_overlay_pass_through(&strip));
        let (x, y) = strip.translate_coordinates(&shell.stage, 0, 0).unwrap();
        assert!(x > 0 && x + strip.allocated_width() < shell.stage.allocated_width());
        if top {
            assert!(y > shell.taskbar().height() && y < 200);
        } else {
            assert!(
                y > 200
                    && y + strip.allocated_height()
                        < shell.stage.allocated_height() - shell.taskbar().height()
            );
        }
    };
    check(false);
    hover(false);
    assert!(preview().is_none());
    open_panel(&shell);
    click(&shell, "Dock");
    click(&shell, "Top");
    click(&shell, "Done");
    pump(250);
    let focus = |enter| {
        let event = gdk::Event::new(gdk::EventType::FocusChange)
            .downcast::<gdk::EventFocus>()
            .unwrap();
        let signal = if enter {
            "focus-in-event"
        } else {
            "focus-out-event"
        };
        let _ = tile().emit_by_name::<bool>(signal, &[&*event]);
    };
    focus(true);
    until("thumbnail below Dock", || preview().is_some());
    pump(220);
    check(true);
    focus(false);
    assert!(preview().is_none());
    hover(true);
    crate::portals::stop();
    pump(420);
    assert!(preview().is_none(), "a delayed hover must not survive lock");
    hover(false);
    hover(true);
    until("new live thumbnail", || preview().is_some());
    crate::portals::stop();
    assert!(preview().is_none(), "visible previews are revoked on lock");
    source.close();
    shell.window.close();
}

/// The panel and the keyboard-only fallback should grow live and shrink
/// again. Use only locally simulated reminders, with sound disabled.
#[test]
#[ignore = "private virtual Wayland display"]
fn notification_panel_tracks_contents() {
    let shell = private_shell_at("notification-fit", 760, 560);
    let history = || {
        named(&shell, "notification-history")
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap()
    };
    let height = || {
        let view = shell.popup.borrow().as_ref().unwrap().surface.clone();
        let h = view.allocated_height();
        assert!(
            h <= shell.window.allocated_height() - shell.taskbar().height() - 20,
            "notification pane no longer fits above the panel at {h}px"
        );
        h
    };
    for hidden in [false, true] {
        if hidden {
            shell.show_setting("panel");
            pump(130);
            click(&shell, "Items");
            click(&shell, "Notifications");
            shell.close();
            pump(140);
            assert!(shell.taskbar().anchor_x(Page::Status(true)).is_none());
        }
        press(&shell, Mod::CONTROL_MASK | Mod::MOD1_MASK, key::n);
        pump(120);
        let empty = height();
        assert!(empty <= 300, "empty inbox uses {empty}px");
        assert!(button(&shell, "Close Notifications").is_focus());
        shell
            .notifications
            .calendar("Reminder", "Review draft", false);
        pump(140);
        let one = height();
        assert!(one <= 320, "one reminder uses {one}px");
        assert!(!history().vscrollbar().unwrap().is_mapped());
        if !hidden {
            screenshot(&shell, "notifications-single");
        }
        for i in 1..=15 {
            shell
                .notifications
                .calendar("Reminder", &format!("Agenda item {i}"), false);
        }
        pump(180);
        if !hidden {
            screenshot(&shell, "notifications-full");
        }
        let many = height();
        assert!(many > one, "live inbox did not grow: {one} to {many}");
        assert!(history().vscrollbar().unwrap().is_mapped());
        let clear = button(&shell, "notification-clear");
        clear.grab_focus();
        clear.emit_clicked();
        pump(180);
        assert!(!clear.is_sensitive());
        assert!(button(&shell, "Close Notifications").is_focus());
        assert!(!history().vscrollbar().unwrap().is_mapped());
        assert!((height() - empty).abs() <= 2, "empty inbox did not shrink");
        shell.close();
        pump(90);
    }
    shell.window.close();
}
