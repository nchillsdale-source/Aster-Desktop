use super::*;

/// Use the real divider and the compositor's pointer. A programmatic
/// set_position() alone cannot tell whether GTK delivered the release to
/// GtkPaned's internal drag gesture or to a child (a scrollbar, for example).
#[test]
#[ignore = "scripts/test-wayland preview_user_width"]
fn preview_user_width() {
    fn event(action: u8) {
        let pipe = std::env::var("ASTER_TEST_PULSE").unwrap();
        assert_eq!(pipe, "/case/fixture/runtime/shift");
        fs::write(pipe, [action]).unwrap();
        pump(90);
    }
    fn point(x: i32) {
        assert!((0..1600).contains(&x));
        fs::write(
            "/case/fixture/runtime/aster-window-point",
            format!("{x} 500"),
        )
        .unwrap();
        event(b':');
    }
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
