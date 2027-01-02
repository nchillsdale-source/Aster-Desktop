use super::*;
use pointer::{event, point_at, send};

fn point(x: i32) {
    point_at(x, 500);
}

/// Use the real divider and the compositor's pointer. A programmatic
/// set_position() alone cannot tell whether GTK delivered the release to
/// GtkPaned's internal drag gesture or to a child (a scrollbar, for example).
#[test]
#[ignore = "scripts/test-wayland preview_user_width"]
fn preview_user_width() {
    fn drag(browser: &Browser, grow: i32) {
        let window = browser.window.upgrade().unwrap();
        window.fullscreen();
        pump(480);
        assert_eq!(
            (window.allocated_width(), window.allocated_height()),
            (1600, 1000)
        );
        let pane = &browser.preview.root;
        let initial = pane.allocated_width();
        let split = &browser.view.split;
        let divider = split.allocated_width() - initial - split.position();
        let (x, _) = pane.translate_coordinates(&window, 0, 0).unwrap();
        let handle = x - (divider + 1) / 2;
        point(handle);
        event(b'b');
        point(handle - grow / 2);
        point(handle - grow);
        event(b'u');
        pump(250);
        assert_eq!(
            pane.allocated_width(),
            initial + grow,
            "divider {divider} px, at x={handle}"
        );
        assert_eq!(Preferences::load().preview_width, initial + grow);
        window.unfullscreen();
        pump(450);
    }
    let fixture = sample_at("/case/fixture/lumen-divider", "Field studies");
    let csv = "Region,Month,Department,Entry,Status,Notes\n".to_owned()
        + &(1..=150)
            .map(|n| {
                format!(
                    "Northern,December,Research,{n:03},Archived,{}\n",
                    "LongUnbrokenField".repeat(8)
                )
            })
            .collect::<String>();
    fs::write(fixture.join("Observations.csv"), csv).unwrap();
    fs::write(fixture.join("Long text.txt"), "A".repeat(32768)).unwrap();
    fs::write(fixture.join("Empty.txt"), "").unwrap();
    for i in 1..=18 {
        fs::write(fixture.join(format!("Sample {i:02}.csv")), "Column,Value\n").unwrap();
    }
    gtk::init().unwrap();
    styles();
    let prefs = Preferences {
        width: 1390,
        height: 725,
        grid: true,
        ..Preferences::default()
    };
    config::save("lumen", &prefs).unwrap();
    let browser = Browser::open(None, fixture.clone());
    let window = browser.window.upgrade().unwrap();
    ready(&browser);
    let width = || browser.preview.root.allocated_width();
    let before = width();
    let allocations = Rc::new(RefCell::new(Vec::new()));
    browser.preview.root.connect_size_allocate(
        glib::clone!(@strong allocations => move |_, rect| {
            allocations.borrow_mut().push(rect.width());
        }),
    );
    select(&browser, "Observations.csv");
    assert_eq!(width(), before, "CSV changed the preview width");
    assert_eq!(width(), prefs.preview_width);
    assert!(allocations.borrow().iter().all(|&w| w == before));
    assert!(named(&browser.preview.root, "lumen-preview-text").is_some());
    drag(&browser, 66);
    let target = prefs.preview_width + 66;
    assert_eq!(width(), target);
    capture(&browser, "wide-csv");
    allocations.borrow_mut().clear();
    for item in [
        "Long text.txt",
        "Dusk on the lake.png",
        "Lake study.webm",
        "Empty.txt",
        "src",
    ] {
        select(&browser, item);
        assert_eq!(width(), target, "{item}");
        if item.ends_with(".png") || item.ends_with(".webm") {
            assert!(named(&browser.preview.root, "lumen-preview-image").is_some());
        }
    }
    browser.view.icons.unselect_all();
    pump(160);
    assert_eq!(width(), target);
    assert!(allocations.borrow().iter().all(|&w| w == target));
    browser.new_tab(fixture.join("docs"));
    ready(&browser);
    assert_eq!(width(), target);
    browser.switch(0);
    ready(&browser);
    browser.view.preview.clicked();
    pump(90);
    browser.view.preview.clicked();
    pump(150);
    assert_eq!(width(), target);
    browser.view.list.clicked();
    pump(150);
    assert_eq!(width(), target);
    drag(&browser, 200);
    let large = target + 200;
    assert_eq!(width(), large);
    window.close();
    pump(150);
    assert!(browser.closed.get());

    // At a narrow width the saved target cannot fit alongside the list.
    // Restoring the available space must restore the exact user choice.
    let mut prefs = Preferences::load();
    assert_eq!(prefs.preview_width, large);
    prefs.width = 670;
    prefs.sidebar = false;
    config::save("lumen", &prefs).unwrap();
    let compact = Browser::open(None, fixture);
    ready(&compact);
    let window = compact.window.upgrade().unwrap();
    assert!(compact.preview.root.is_visible());
    assert!(compact.preview.root.allocated_width() < large);
    select(&compact, "Observations.csv");
    assert_eq!(Preferences::load().preview_width, large);
    window.fullscreen();
    pump(450);
    assert_eq!(compact.preview.root.allocated_width(), large);
    window.close();
    pump(150);
    assert_eq!(Preferences::load().preview_width, large);
}

#[test]
#[ignore = "scripts/test-wayland sidebar_user_width"]
fn sidebar_user_width() {
    let folder = sample_at("/case/fixture/lumen-places-divider", "Photos");
    gtk::init().unwrap();
    styles();
    let bookmark = folder.join("Recording sessions and camera originals");
    fs::create_dir(&bookmark).unwrap();
    let prefs = Preferences {
        width: 1340,
        height: 725,
        favorites: vec![bookmark.clone()],
        ..Preferences::default()
    };
    config::save("lumen", &prefs).unwrap();
    let browser = Browser::open(None, folder.clone());
    ready(&browser);
    let window = browser.window.upgrade().unwrap();
    window.fullscreen();
    pump(480);
    assert_eq!(
        (window.allocated_width(), window.allocated_height()),
        (1600, 1000)
    );
    let side = &browser.view.sidebar;
    let initial = side.allocated_width();
    let preview = browser.preview.root.allocated_width();
    let drag_to = |desired| {
        let (edge, _) = side
            .translate_coordinates(&window, side.allocated_width(), 0)
            .unwrap();
        let (files, _) = browser
            .view
            .body
            .translate_coordinates(&window, 0, 0)
            .unwrap();
        let x = (edge + files) / 2;
        let delta = desired - side.allocated_width();
        point(x);
        event(b'b');
        point(x + delta / 2);
        pointer::move_to(x + delta, 500);
        batch::fixture::until(|| side.allocated_width() == desired);
        send(b'u');
        pump(20);
    };
    let wide = initial + 158;
    drag_to(wide);
    pump(200);
    assert_eq!(browser.preview.root.allocated_width(), preview);
    capture(&browser, "places-expanded");
    browser.new_tab(folder.join("docs"));
    ready(&browser);
    browser.switch(0);
    ready(&browser);
    assert_eq!(side.allocated_width(), wide);
    browser.view.toggle.clicked();
    pump(100);
    assert!(!side.is_visible());
    browser.view.toggle.clicked();
    pump(200);
    assert_eq!(side.allocated_width(), wide);
    browser.view.grid.clicked();
    pump(150);
    assert_eq!(side.allocated_width(), wide);
    // Closing during the final drag's debounce must not lose the change.
    let saved = wide - 60;
    drag_to(saved);
    assert_eq!(config::load::<Option<i32>>("lumen-sidebar"), Some(wide));
    window.close();
    pump(100);
    assert!(browser.closed.get());
    assert_eq!(config::load::<Option<i32>>("lumen-sidebar"), Some(saved));
    let reopened = Browser::open(None, folder);
    ready(&reopened);
    assert_eq!(reopened.view.sidebar.allocated_width(), saved);
    assert_eq!(reopened.preview.root.allocated_width(), preview);
    assert_eq!(Preferences::load().favorites, [bookmark]);
    // Enter resize mode from a hidden sidebar and use the real keyboard.
    reopened.view.toggle.clicked();
    pump(150);
    assert!(!reopened.view.sidebar.is_visible());
    event(b'?');
    assert!(reopened.view.sidebar.is_mapped());
    assert!(reopened.view.places_split.has_focus());
    capture(&reopened, "places-keyboard");
    event(b'+');
    let wider = reopened.view.sidebar.allocated_width();
    assert!(wider > saved);
    event(b'-');
    assert_eq!(reopened.view.sidebar.allocated_width(), saved);
    event(b'+');
    event(b'r');
    pump(180);
    assert!(!reopened.view.places_split.has_focus());
    assert_eq!(config::load::<Option<i32>>("lumen-sidebar"), Some(wider));
    assert_eq!(reopened.preview.root.allocated_width(), preview);
    reopened.window.upgrade().unwrap().close();
    pump(100);
}

/// GTK also sets :focus on the entry and both buttons. A second frame
/// around any of them breaks the solid band above the centered dividers.
fn check_width_control(
    window: &gtk::Window,
    spin: &gtk::SpinButton,
    reset: &gtk::Button,
    mode: &str,
) {
    let group = window.child().unwrap();
    for focused in [false, true] {
        if focused {
            spin.grab_focus();
        } else {
            reset.grab_focus();
        }
        spin.select_region(-1, -1);
        pump(200);
        assert_eq!(spin.has_focus(), focused);
        let (w, h) = (spin.allocated_width(), spin.allocated_height());
        assert!(w >= 3 * 44 && h >= 44);
        let mut image = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
        spin.draw(&cairo::Context::new(&image).unwrap());
        let stride = image.stride();
        let data = image.data().unwrap();
        let pixel = |x: i32, y: i32| {
            let index = (y * stride + 4 * x) as usize;
            &data[index..index + 3]
        };
        for y in [5, h - 6] {
            for x in 8..w - 8 {
                assert_eq!(pixel(x, y), pixel(8, y), "inner border at {x}, {y}");
            }
        }
        if focused {
            // During a GTK theme transition the border and inset can
            // differ slightly. Both pixels must stand out from the fill.
            for y in [0, 1, h - 2, h - 1] {
                assert!(pixel(w / 2, y)[1].abs_diff(pixel(w / 2, 5)[1]) > 90);
            }
        }
        // Both marks need a visible horizontal stroke. Only + extends up.
        let increase = w - 2 - 44 / 2;
        for (x, plus) in [(increase - 44, false), (increase, true)] {
            let lit = |y| (x - 8..x + 8).filter(|&x| pixel(x, y)[1] > 150).count();
            assert!(lit(h / 2) >= 8);
            assert_eq!(lit(h / 2 - 4) >= 1, plus);
        }
        let state = if focused { "focus" } else { "idle" };
        ui::capture_widget(&group, &format!("lumen-width-{mode}-{state}"));
    }
    menus::modified_keypress(
        window,
        gdk::keys::constants::a,
        gdk::ModifierType::CONTROL_MASK,
    );
    assert_eq!(spin.selection_bounds(), Some((0, 3)));
    ui::capture_widget(&group, &format!("lumen-width-{mode}-selected"));
}

#[test]
#[ignore = "scripts/test-wayland sidebar_width_settings"]
fn sidebar_width_settings() {
    use batch::fixture::{init, open, until};
    use gdk::{keys::constants as key, ModifierType as M};
    let root = init();
    let path = config::directory().join("lumen-sidebar.json");
    let saved = || config::load::<Option<i32>>("lumen-sidebar");
    let mut prefs = Preferences {
        width: 1360,
        height: 725,
        preview_width: 333,
        ..Preferences::default()
    };
    config::save("lumen", &prefs).unwrap();
    let full = open(root.path());
    let places = &full.view.sidebar;
    let preview = &full.preview.root;
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    settings.style_context().add_class("aster-settings");
    // Leave room for the help text to wrap when the type size changes.
    settings.set_default_size(500, 220);
    let group = dividers::panel();
    group.set_valign(gtk::Align::Start);
    settings.add(&group);
    settings.show_all();
    pump(170);
    let spin: gtk::SpinButton = named(&settings, "lumen-sidebar-width")
        .unwrap()
        .downcast()
        .unwrap();
    let reset: gtk::Button = named(&settings, "lumen-sidebar-reset")
        .unwrap()
        .downcast()
        .unwrap();
    let error = named(&settings, "lumen-sidebar-error").unwrap();
    check_width_control(&settings, &spin, &reset, "standard");
    assert!(!path.exists(), "opening Settings must not save a width");
    assert_eq!(places.allocated_width(), 188);
    assert_eq!(spin.value_as_int(), 188);
    menus::keypress(&settings, key::Up);
    until(|| places.allocated_width() == 189);
    menus::keypress(&settings, key::Down);
    until(|| places.allocated_width() == 188);
    spin.set_value(680.);
    until(|| places.allocated_width() == 680);
    assert_eq!(preview.allocated_width(), 333);
    assert_eq!(saved(), Some(680));

    // Both windows use the same preference but keep their own usable file area.
    prefs.width = 615;
    config::save("lumen", &prefs).unwrap();
    let compact = open(root.path());
    let narrow = &compact.view.sidebar;
    let window = compact.window.upgrade().unwrap();
    assert!(narrow.is_mapped() && !compact.preview.root.is_visible());
    assert!((dividers::MIN..680).contains(&narrow.allocated_width()));
    assert!(compact.view.body.allocated_width() >= 238);
    compact.view.toggle.clicked();
    pump(120);
    assert!(!narrow.is_visible());
    config::save("lumen-sidebar", &720).unwrap();
    until(|| spin.value_as_int() == 720 && places.allocated_width() == 720);
    compact.view.toggle.clicked();
    pump(200);
    assert!(narrow.allocated_width() < 720);
    assert_eq!(saved(), Some(720));
    window.fullscreen();
    until(|| narrow.allocated_width() == 720);
    assert!(compact.key(key::F3, M::empty()));
    ready(&compact.peer().unwrap());
    assert!(compact.key(key::F9, M::empty()));
    pump(240);
    assert!(narrow.is_mapped() && narrow.allocated_width() < 720);
    assert!(compact.view.body.allocated_width() >= 238);
    assert!(compact.key(key::F9, M::SHIFT_MASK));
    assert!(compact.view.places_split.is_focus());
    assert!(!compact.key(key::Delete, M::empty()));
    compact.frame.columns.set_position(350);
    until(|| !narrow.is_visible());
    assert!(!compact.view.places_split.is_focus());
    compact.frame.columns.set_position(750);
    until(|| narrow.is_mapped() && narrow.allocated_width() > 400);
    assert!(compact.key(key::F9, M::SHIFT_MASK));
    assert!(compact.view.places_split.is_focus());
    assert!(compact.key(key::F3, M::empty()));
    until(|| narrow.allocated_width() == 720);
    window.unfullscreen();
    pump(440);
    assert!(narrow.allocated_width() < 720);
    window.close();
    until(|| compact.closed.get());
    assert_eq!(saved(), Some(720));

    // Fail one atomic save. Both open controls must keep the last good value.
    let blocked = path.with_added_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    spin.set_value(300.);
    assert!(error.is_visible());
    assert_eq!(spin.value_as_int(), 720);
    assert_eq!(saved(), Some(720));
    fs::remove_dir(blocked).unwrap();
    reset.clicked();
    until(|| places.allocated_width() == 188);
    assert!(!error.is_visible());
    assert_eq!(saved(), Some(188));
    assert_eq!(preview.allocated_width(), 333);
    full.window.upgrade().unwrap().close();
    config::save(
        "accessibility",
        &serde_json::json!({"contrast":true, "size":"larger"}),
    )
    .unwrap();
    until(crate::accessibility::high_contrast);
    check_width_control(&settings, &spin, &reset, "contrast");
    settings.close();
    pump(120);
}
