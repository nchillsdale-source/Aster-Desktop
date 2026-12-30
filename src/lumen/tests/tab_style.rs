//! Check the actual tab layout and theme pixels on a private Wayland display.
use super::*;

/// A mapped button can still be empty. Inspect the paint in the center,
/// excluding focus rings and the outline of the hit target.
fn title_glyph(button: &gtk::Button, name: &str) -> Vec<bool> {
    let (w, h) = (button.allocated_width(), button.allocated_height());
    assert!(w >= 24 && h >= 24);
    let mut image = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
    button.draw(&cairo::Context::new(&image).unwrap());
    let stride = image.stride() as usize;
    let data = image.data().unwrap();
    let mut mask = Vec::new();
    for y in h / 2 - 9..h / 2 + 9 {
        for x in w / 2 - 9..w / 2 + 9 {
            let i = y as usize * stride + x as usize * 4;
            mask.push(data[i + 1] >= 100);
        }
    }
    let lit = mask.iter().filter(|&&pixel| pixel).count();
    eprintln!("title glyph {name} {lit} pixels, button {w} × {h}");
    assert!((6..220).contains(&lit), "missing or solid {name} symbol");
    mask
}

pub(super) fn pane_glyphs(browser: &Browser) {
    let split = title_glyph(&browser.frame.dual, "Split View");
    let preview = title_glyph(&browser.view.preview, "Preview");
    // Tinting the same symbol can change a few antialiased edge pixels.
    // Require a different silhouette even when only Preview is selected.
    let different = split.iter().zip(&preview).filter(|(a, b)| a != b).count();
    assert!(different > 24, "Split View and Preview need distinct icons");
}

#[test]
#[ignore = "scripts/test-wayland lumen_title_controls"]
fn lumen_title_controls() {
    let folder = sample_at("/case/fixture/lumen-title", "Northlight");
    // Breeze draws its own background glyph and hides the native image.
    // Aster resets GTK button backgrounds, so check that combination too.
    let breeze = Path::new("/usr/share/themes/Breeze/gtk-3.0/gtk.css").is_file();
    if breeze {
        std::env::set_var("GTK_THEME", "Breeze:dark");
    }
    gtk::init().unwrap();
    if breeze && Path::new("/usr/share/icons/breeze-dark/index.theme").is_file() {
        gtk::Settings::default()
            .unwrap()
            .set_gtk_icon_theme_name(Some("breeze-dark"));
    }
    styles();
    let browser = Browser::open(None, folder);
    ready(&browser);
    pane_glyphs(&browser);
    let window = browser.window.upgrade().unwrap();
    let buttons = || {
        ["minimize", "maximize", "close"]
            .map(|name| title_glyph(&view::title_button(&window, name), name))
    };
    ui::capture_widget(&window.titlebar().unwrap(), "lumen-title");
    let [minimize, maximize, close] = buttons();
    assert!(minimize != maximize && maximize != close && minimize != close);
    for button in [&browser.view.preview, &browser.frame.dual] {
        button.grab_focus();
        button.set_state_flags(gtk::StateFlags::PRELIGHT, false);
        pump(160);
        assert!(button.is_focus());
        pane_glyphs(&browser);
        button.unset_state_flags(gtk::StateFlags::PRELIGHT);
    }
    browser.focus_files();
    view::title_button(&window, "maximize").emit_clicked();
    pump(450);
    assert!(window.is_maximized());
    ui::capture_widget(&window.titlebar().unwrap(), "lumen-title-maximized");
    assert_ne!(buttons()[1], maximize, "Restore should replace Maximize");
    view::title_button(&window, "maximize").emit_clicked();
    pump(450);
    assert!(!window.is_maximized());
    let dialog = view::dialog(&window, "Details", "folder", (400, 260), &[]);
    dialog.show_all();
    pump(200);
    let dismiss = view::check_header(dialog.upcast_ref(), Some(&window));
    title_glyph(&dismiss, "dialog close");
    dismiss.emit_clicked();
    pump(150);
    assert!(!dialog.is_mapped());
    view::check_header(&window, None).emit_clicked();
    pump(150);
    assert!(!window.is_mapped());
}

/// Compare positions in the header, not in the scrollable tab content.
/// The last tab should sit beside + both at rest and after scrolling to it.
#[track_caller]
fn check_new_tab_position(browser: &Browser) {
    let header = browser.window.upgrade().unwrap().titlebar().unwrap();
    let last = browser.view.tabs.children().pop().unwrap();
    let add = &browser.view.new_tab;
    let (right, _) = last
        .translate_coordinates(&header, last.allocated_width(), 0)
        .unwrap();
    let (left, _) = add.translate_coordinates(&header, 0, 0).unwrap();
    let (menu, _) = browser
        .view
        .more
        .translate_coordinates(&header, 0, 0)
        .unwrap();
    assert!(
        (3..=8).contains(&(left - right)),
        "last tab ends at {right}, + starts at {left}"
    );
    assert!(add.is_mapped() && left + add.allocated_width() <= menu);
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn new_tab_button_stays_visible_on_overflow() {
    let folder = sample_at("/case/fixture/lumen-tab-overflow", "Northlight");
    gtk::init().unwrap();
    styles();
    config::save(
        "lumen",
        &Preferences {
            width: 530,
            height: 390,
            ..Preferences::default()
        },
    )
    .unwrap();
    // A short name exposes unwanted minimum width on the tab scroller.
    let browser = Browser::open(None, folder.join("src"));
    ready(&browser);
    check_new_tab_position(&browser);
    let window = browser.window.upgrade().unwrap();
    let add = &browser.view.new_tab;
    let position = || add.translate_coordinates(&window, 0, 0).unwrap();
    let single = position();
    let tab_width = browser.view.tabs.children()[0].allocated_width();
    assert!(add.can_focus());
    for _ in 1..8 {
        add.emit_clicked();
    }
    ready(&browser);
    assert_eq!(browser.active.get(), 7);
    assert!(window.size().0 <= 600);
    check_new_tab_position(&browser);
    assert_eq!(
        browser.view.tabs.children()[7].allocated_width(),
        tab_width,
        "overflow should scroll, not collapse a short name into an ellipsis"
    );
    let crowded = position();
    assert!(crowded.0 > single.0);
    capture(&browser, "tab-overflow");

    // Scrolling to the first tab must never scroll the + button away.
    browser.switch(0);
    ready(&browser);
    assert_eq!(position(), crowded);
    for index in (1..8).rev() {
        browser.close_tab(index);
    }
    ready(&browser);
    check_new_tab_position(&browser);
    assert_eq!(position(), single);
    window.close();
    pump(120);
}

/// Measure against the title bar, including its one-pixel bottom border.
/// Padding inside the tab would shrink the buttons without adding any gap.
fn check_tab_insets(browser: &Browser) {
    let header = browser.window.upgrade().unwrap().titlebar().unwrap();
    let height = header.allocated_height();
    assert!((50..=52).contains(&height), "title bar grew to {height}px");
    for row in browser.view.tabs.children() {
        let (_, top) = row.translate_coordinates(&header, 0, 0).unwrap();
        let bottom = height - top - row.allocated_height();
        assert!(
            (7..=8).contains(&top) && (top - bottom).abs() <= 1,
            "tab insets are {top}px above and {bottom}px below"
        );
        assert!(row.allocated_height() >= row.preferred_height().0);
        let close = row.downcast::<gtk::Box>().unwrap().children()[1].clone();
        assert!(close.allocated_width() >= 24 && close.allocated_height() >= 32);
    }
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn tab_hover_is_one_surface() {
    // Each test is a new process on the same private Wayland seat. Use a
    // separate first-run profile from the walkthrough, which also writes
    // a workspace index and the last viewed folder.
    let folder = sample_at("/case/fixture/lumen-tabs", "Northlight");
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, folder.clone());
    ready(&browser);
    check_new_tab_position(&browser);
    browser.new_tab(folder.join("src"));
    ready(&browser);
    check_new_tab_position(&browser);
    check_tab_insets(&browser);
    for (index, tab) in browser.view.tabs.children().into_iter().enumerate() {
        let row = tab.downcast::<gtk::Box>().unwrap();
        let target = row.children()[0].clone();
        assert_eq!(row.style_context().has_class("selected"), index == 1);
        target.set_state_flags(gtk::StateFlags::PRELIGHT, false);
        pump(180);
        assert!(row.style_context().has_class("pointed"));
        let (w, h) = (row.allocated_width(), row.allocated_height());
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&image).unwrap();
            row.draw(&cr);
        }
        let stride = image.stride() as usize;
        let pixels = image.data().unwrap();
        // The text button has horizontal padding. Its leftmost padding
        // pixel and the outer box's matching pixel must have one fill.
        let middle = (h / 2) as usize * stride;
        let (left, _) = target.translate_coordinates(&row, 0, 0).unwrap();
        let inside = middle + (left as usize + 5) * 4;
        let outside = middle + 4;
        assert_eq!(&pixels[inside..inside + 4], &pixels[outside..outside + 4]);
        assert!(pixels[inside + 3] > 200);
        if index == 1 {
            capture(&browser, "tab-hover");
        }
        target.unset_state_flags(gtk::StateFlags::PRELIGHT);
    }
    // Exercise Lumen's live profile monitor in this test's disposable HOME.
    config::save("accessibility", &serde_json::json!({"size":"larger"})).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while crate::accessibility::reading_width(125) != 100 {
        assert!(
            Instant::now() < deadline,
            "125% text setting was not applied"
        );
        pump(20);
    }
    pump(150);
    check_tab_insets(&browser);
    check_new_tab_position(&browser);
    capture(&browser, "tab-large");
    browser.window.upgrade().unwrap().close();
    pump(120);
}
