//! Exercise real pointer delivery and the transparent overflow area in
//! both the preview and the separate Wayland panel layer.
use super::*;

fn ink(canvas: &gtk::Widget) -> Option<(i32, i32, i32, i32)> {
    let (w, h) = (canvas.allocated_width(), canvas.allocated_height());
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
    canvas.draw(&cairo::Context::new(&image).unwrap());
    let (mut x1, mut y1, mut x2, mut y2) = (w, h, 0, 0);
    for (i, p) in image.data().unwrap().as_chunks::<4>().0.iter().enumerate() {
        if u32::from_ne_bytes(*p) >> 24 > 16 {
            let (x, y) = (i as i32 % w, i as i32 / w);
            x1 = x1.min(x);
            x2 = x2.max(x);
            y1 = y1.min(y);
            y2 = y2.max(y);
        }
    }
    (x2 > x1).then_some((x1, y1, x2, y2))
}

#[test]
#[ignore = "scripts/test-wayland [--nested] dock_wave"]
fn dock_wave() {
    let data = env::var("XDG_DATA_HOME").unwrap();
    assert_eq!(data, "/case/fixture/data");
    let apps = Path::new(&data).join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(
        apps.join("aster-wave.desktop"),
        "[Desktop Entry]\nName=Fixture Wave App\nType=Application\nIcon=folder\nExec=/usr/bin/true\n",
    ).unwrap();
    let shell = private_shell("dock-wave");
    assert!(shell.launcher.set_pin("aster-wave.desktop", true));
    if !shell.nested {
        shell.window.fullscreen();
        pump(350);
    }
    let panel = shell.taskbar();
    let host = shell.layers.as_ref().map_or(&shell.window, |l| &l.panel);
    let center = |button: &gtk::Button| {
        let (x, mut y) = button.translate_coordinates(host, 0, 0).unwrap();
        if !panel.top() {
            y += shell.window.allocated_height() - host.allocated_height();
        }
        (
            x + button.allocated_width() / 2,
            y + button.allocated_height() / 2,
        )
    };
    shell.show_setting("panel");
    pump(200);
    assert!(named(&shell, "Wave").is_none());
    click(&shell, "Dock");
    assert!(button(&shell, "Single Icon")
        .downcast::<gtk::RadioButton>()
        .unwrap()
        .is_active());
    assert!(named(&shell, "Wave Size").is_none());
    click(&shell, "Wave");
    let slider = named(&shell, "Wave Size").unwrap();
    assert_eq!(
        slider.accessible().unwrap().name().as_deref(),
        Some("Wave Size")
    );
    slider.grab_focus();
    pump(120);
    assert!(slider.is_focus());
    screenshot(&shell, "dock-wave-settings");
    shell.close();
    pump(250);
    let canvas = named(&shell, "dock-wave").unwrap();
    let overlay = canvas.parent().unwrap().downcast::<gtk::Overlay>().unwrap();
    assert!(overlay.is_overlay_pass_through(&canvas));
    let saved: serde_json::Value = crate::config::load("taskbar");
    assert_eq!(saved["dock_style"]["wave"], true);
    assert_eq!(saved["dock_style"]["wave_size"], 185);
    let assistant = button(&shell, "Assistant");
    let position = center(&assistant);
    let height = panel.height();
    assert_eq!(height, panel.reserve());
    let width = panel.root.allocated_width();
    let (_, inside) = panel.root.translate_coordinates(&canvas, 0, 0).unwrap();
    frames::point(position.0, position.1);
    pump(210);
    screenshot(&shell, "dock-wave-bottom");
    assert_eq!(position, center(&assistant));
    assert_eq!(
        (height, width),
        (panel.height(), panel.root.allocated_width())
    );
    let bounds = ink(&canvas).expect("wave visible over a built-in button");
    assert!(
        bounds.1 < inside - 8 && bounds.1 > 0,
        "{bounds:?} at {inside}"
    );
    assert!(bounds.2 - bounds.0 > 92, "neighbors lift too: {bounds:?}");
    assert!((bounds.0..bounds.2).contains(&position.0));
    let hint = shell.hints.bubble.upgrade().expect("delayed hint");
    assert!(hint.margin_bottom() > panel.height() + inside - bounds.1);
    let app = center(&button(&shell, "Fixture Wave App"));
    frames::point(app.0, app.1);
    pump(235);
    let pin = ink(&canvas).expect("a pinned app joins the wave");
    assert!((pin.0..pin.2).contains(&app.0) && pin.1 < inside - 8);
    screenshot(&shell, "dock-wave-pin");
    let project = center(&button(&shell, "Projects"));
    frames::event(b'b');
    frames::point(project.0, project.1);
    frames::event(b'u');
    pump(180);
    assert_eq!(opened(&shell), None);
    assert!(center(&button(&shell, "Fixture Wave App")).0 < center(&button(&shell, "Projects")).0);
    let start = center(&button(&shell, "Aster"));
    frames::point(start.0, start.1);
    pump(230);
    let first = ink(&canvas).expect("wave follows the pointer");
    assert!(first.0 < bounds.0 && (first.0..first.2).contains(&start.0));
    frames::event(b'b');
    frames::event(b'u');
    assert_eq!(opened(&shell), Some(Page::Menu));
    shell.close();
    frames::point(200, 200);
    pump(300);
    assert_eq!(ink(&canvas), None, "no leftover icons");

    open_panel(&shell);
    click(&shell, "Top");
    click(&shell, "Right");
    scale(&shell, "Wave Size", 220.);
    click(&shell, "Done");
    pump(240);
    let (x, y) = center(&assistant);
    frames::point(x, y);
    pump(230);
    screenshot(&shell, "dock-wave-top");
    let bounds = ink(&canvas).expect("wave on top");
    assert!(bounds.3 > panel.height() + 8 && bounds.3 < canvas.allocated_height() - 1);
    assert!(shell.hints.bubble.upgrade().unwrap().margin_top() > bounds.3);
    frames::point(200, 200);
    pump(300);
    assert_eq!(ink(&canvas), None);

    if shell.nested {
        // The extra transparent part of the layer must leave the top of
        // a maximized client both usable and inside its normal work area.
        let client = gtk::Window::new(gtk::WindowType::Toplevel);
        client.set_decorated(false);
        client.set_default_size(420, 340);
        let surface = gtk::EventBox::new();
        let clicks = Rc::new(std::cell::Cell::new(0));
        surface.connect_button_press_event(glib::clone!(@strong clicks => move |_, _| {
            clicks.set(clicks.get() + 1);
            glib::Propagation::Stop
        }));
        client.add(&surface);
        client.maximize();
        client.show_all();
        pump(590);
        // A compositor may still put its own titlebar above the content
        // of an undecorated client. Aim just inside the client surface.
        let content = shell.window.allocated_height() - surface.allocated_height();
        assert!(content >= panel.height() && content + 4 < host.allocated_height());
        frames::point(x, content + 4);
        frames::event(b'b');
        frames::event(b'u');
        assert_eq!(clicks.get(), 1, "pass the click through the wave margin");
        client.close();
        pump(190);
    }

    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-motion");
    assert!(!canvas.is_mapped(), "Reduce Motion stops magnification");
    click(&shell, "access-motion");
    assert!(canvas.is_mapped());
    click(&shell, "access-contrast");
    shell.close();
    open_panel(&shell);
    scale(&shell, "Icon Size", 40.);
    scale(&shell, "Icon Spacing", 0.);
    click(&shell, "Done");
    pump(200);
    let (x, y) = center(&assistant);
    frames::point(x, y);
    pump(215);
    screenshot(&shell, "dock-wave-contrast");
    let bounds = ink(&canvas).expect("wave with high contrast");
    assert!(bounds.3 > panel.height() && bounds.3 < canvas.allocated_height());
    frames::point(200, 200);
    open_panel(&shell);
    click(&shell, "Taskbar");
    assert!(!canvas.is_mapped());
    click(&shell, "Dock");
    assert!(canvas.is_mapped());
    click(&shell, "Off");
    assert!(!canvas.is_mapped());
    click(&shell, "Done");
    pump(200);
    if let Some(layers) = &shell.layers {
        assert_eq!(layers.panel.allocated_height(), panel.height());
    }
    shell.window.close();
}

#[test]
#[ignore = "private windowed Wayland desktop"]
fn dock_wave_compact() {
    let shell = private_shell_at("wave-compact", 760, 520);
    crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    shell.show_setting("accessibility");
    pump(160);
    click(&shell, "access-size-125");
    click(&shell, "access-contrast");
    shell.close();
    shell.show_setting("panel");
    pump(160);
    click(&shell, "Dock");
    click(&shell, "Wave");
    let mode = button(&shell, "Wave");
    mode.grab_focus();
    pump(200);
    screenshot(&shell, "dock-wave-compact");
    assert!(mode.is_focus());
    assert_eq!(
        mode.accessible().unwrap().name().as_deref(),
        Some("Ampliar al apuntar, Onda")
    );
    let slider = named(&shell, "Wave Size").unwrap();
    assert_eq!(
        slider.accessible().unwrap().name().as_deref(),
        Some("Tamaño de la onda")
    );
    let host = shell.focus_host();
    for id in ["Off", "Single Icon", "Wave", "Wave Size"] {
        let control = named(&shell, id).unwrap();
        let (x, _) = control.translate_coordinates(&host, 0, 0).unwrap();
        assert!(
            x >= 0 && x + control.allocated_width() <= host.allocated_width(),
            "{id}"
        );
    }
    slider.grab_focus();
    pump(200);
    assert!(slider.is_focus());
    send_key(&shell, gdk::keys::constants::Right);
    shell.close();
    pump(160);
    let saved: serde_json::Value = crate::config::load("taskbar");
    assert_eq!(saved["dock_style"]["wave_size"], 190);
    shell.window.close();
}
