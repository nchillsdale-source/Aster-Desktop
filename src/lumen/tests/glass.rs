//! Sample the composited window. A transparent title and a valid Wayland
//! blur region alone cannot catch an opaque file view covering the glass.
use super::*;
use crate::appearance::blur;
use views::{Change, Mode};

fn design(enabled: bool, transparency: u8, blur: u8) {
    config::save(
        "appearance",
        &serde_json::json!({
            "current": {
                "tone": "ocean", "accent": [125, 208, 255], "decorations": {},
                "glass": { "enabled": enabled, "transparency": transparency,
                           "blur": blur, "reflection": 40, "shadow": 40 }
            }
        }),
    )
    .unwrap();
}

fn alpha(window: &gtk::Window, (x, y): (i32, i32)) -> u8 {
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
    {
        let cr = cairo::Context::new(&image).unwrap();
        cr.translate(-f64::from(x), -f64::from(y));
        window.draw(&cr);
    }
    let data = image.data().unwrap();
    (u32::from_ne_bytes(data[..4].try_into().unwrap()) >> 24) as u8
}

/// Look inside the padding so icons, selection and other opaque controls
/// do not mask the background. Use the window's coordinates for every view.
#[track_caller]
fn check(window: &gtk::Window, widget: &impl IsA<gtk::Widget>, glass: bool) {
    assert!(widget.is_mapped());
    let point = widget
        .translate_coordinates(window, 4, widget.allocated_height() - 5)
        .unwrap();
    let alpha = alpha(window, point);
    let expected = if glass { 178..=211 } else { 255..=255 };
    assert!(
        expected.contains(&alpha),
        "{} {point:?} alpha {alpha}",
        widget.widget_name()
    );
}

#[test]
#[ignore = "scripts/test-wayland lumen_glass_effects"]
fn lumen_glass_effects() {
    let folder = sample_at("/case/fixture/lumen-glass", "Northlight");
    for n in 0..25 {
        fs::write(folder.join(format!("Report {n:02}.txt")), "").unwrap();
    }
    design(true, 30, 9);
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, folder);
    ready(&browser);
    let window = browser.window.upgrade().unwrap();
    let view = &browser.view;
    let metadata = view.table.column(1).unwrap().cells()[0]
        .clone()
        .downcast::<gtk::CellRendererText>()
        .unwrap();
    let footer = view.status.parent().unwrap();
    let panes = |glass| {
        check(&window, &window.titlebar().unwrap(), glass);
        check(&window, &view.table, glass);
        check(&window, &view.bar, glass);
        check(&window, &view.sidebar, glass);
        check(&window, &browser.preview.root, glass);
        check(&window, &footer, glass);
        let color = view.body.style_context().color(gtk::StateFlags::NORMAL);
        assert_eq!(metadata.foreground_rgba(), Some(color));
        if glass {
            assert!(color.green() > 0.88);
        }
    };
    capture(&browser, "glass-details");
    panes(true);
    continuous_header(&view.details);
    let cosmic = std::env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    if cosmic {
        assert!(blur::frame(&window).is_some());
    }
    browser.find();
    pump(160);
    check(&window, &view.search_row, true);
    assert!(view.search.is_focus());
    browser.end_search();
    ready(&browser);
    for mode in [Mode::Icons, Mode::Compact, Mode::Tiles, Mode::Gallery] {
        browser.change_view(Change::Layout(mode));
        pump(180);
        assert_eq!(browser.views.get().mode, mode);
        check(&window, &view.icons, true);
        if matches!(mode, Mode::Tiles | Mode::Gallery) {
            let first = gtk::TreePath::from_indicesv(&[0]);
            let rect = view
                .icons
                .cell_rect(&first, gtk::CellRenderer::NONE)
                .unwrap();
            let point = view
                .icons
                .translate_coordinates(&window, rect.x() + 5, rect.y() + rect.height() / 2)
                .unwrap();
            assert!(
                (190..=211).contains(&alpha(&window, point)),
                "{mode:?} card"
            );
        }
        if mode == Mode::Tiles {
            let tile = view
                .icons
                .cells()
                .pop()
                .unwrap()
                .downcast::<gtk::CellRendererText>()
                .unwrap();
            assert_eq!(tile.foreground_rgba(), metadata.foreground_rgba());
        }
    }
    capture(&browser, "glass-gallery");
    browser.change_view(Change::Layout(Mode::Details));
    browser.focus_files();
    select(&browser, "README.md");
    let selected = browser.selected();

    // Persist the same settings Theme Studio writes while Lumen stays open.
    for (enabled, transparency, blur_level) in
        [(true, 30, 0), (true, 0, 9), (false, 30, 9), (true, 30, 9)]
    {
        design(enabled, transparency, blur_level);
        pump(300);
        let glass = enabled && transparency != 0;
        panes(glass);
        if cosmic {
            assert_eq!(blur::frame(&window).is_some(), glass && blur_level > 0);
        }
        assert!(view.table.is_focus());
        assert_eq!(browser.selected(), selected);
    }
    for contrast in [true, false] {
        config::save(
            "accessibility",
            &serde_json::json!({"contrast":contrast,"size":"larger"}),
        )
        .unwrap();
        pump(300);
        assert_eq!(crate::accessibility::high_contrast(), contrast);
        panes(!contrast);
        if cosmic {
            assert_eq!(blur::frame(&window).is_some(), !contrast);
        }
    }
    browser.toggle_split();
    let right = browser.peer().unwrap();
    ready(&right);
    check(&window, &view.body, true);
    check(&window, &right.view.body, true);
    let dialog = view::dialog(&window, "Details", "folder", (400, 260), &[]);
    dialog.show_all();
    pump(180);
    check(dialog.upcast_ref(), &dialog.content_area(), true);
    if cosmic {
        assert!(blur::frame(dialog.upcast_ref()).is_some());
    }
    dialog.close();
    window.close();
    pump(100);
}
