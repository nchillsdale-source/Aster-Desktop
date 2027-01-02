//! Popovers are children of the GTK window. A monitor-sized test alone
//! misses clipping inside a shorter, floating Lumen window.
use super::*;
use batch::fixture::{init, open, until};

fn popup(browser: &Browser) -> gtk::Popover {
    until(|| browser.frame.popup.upgrade().is_some_and(|p| p.is_mapped()));
    pump(200);
    browser.frame.popup.upgrade().unwrap()
}

#[track_caller]
fn contained(window: &gtk::Window, menu: &gtk::Popover, id: &str) {
    let (x, y) = menu.translate_coordinates(window, 0, 0).unwrap();
    let (width, height) = (menu.allocated_width(), menu.allocated_height());
    let (w, h) = (window.allocated_width(), window.allocated_height());
    eprintln!("{id} popover ({x},{y}) {width}x{height}, window {w}x{h}");
    assert!(
        x >= 0 && y >= 0 && x + width <= w && y + height <= h,
        "{id} outside Lumen"
    );
}

#[test]
#[ignore = "scripts/test-wayland lumen_menu_edges"]
fn lumen_menu_edges() {
    let root = init();
    let folder = root.path().join("files");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("example.txt"), b"Text").unwrap();
    config::save(
        "lumen",
        &Preferences {
            width: 790,
            height: 510,
            grid: true,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = open(&folder);
    let window = browser.window.upgrade().unwrap();
    let icons = &browser.view.icons;
    assert!(icons.is_mapped());
    let (w, h) = (icons.allocated_width(), icons.allocated_height());
    let point = (w - 26, h - 18);
    assert!(browser.press(icons.upcast_ref(), 3, point.0, point.1));
    let menu = popup(&browser);
    capture_window(&window, "menu-bottom");
    contained(&window, &menu, "bottom right");
    let view = scroll(&menu);
    assert!(
        !view.vscrollbar().unwrap().is_mapped(),
        "short menu must fit without scrolling"
    );
    navigation(&window, &menu);
    menu.popdown();
    until(|| !menu.is_mapped());
    window.close();
}

pub(super) fn keypress(window: &gtk::Window, key: gdk::keys::Key) {
    modified_keypress(window, key, gdk::ModifierType::empty());
}

pub(super) fn modified_keypress(
    window: &gtk::Window,
    key: gdk::keys::Key,
    modifiers: gdk::ModifierType,
) {
    use glib::translate::ToGlibPtr;
    let mut event = gdk::Event::new(gdk::EventType::KeyPress)
        .downcast::<gdk::EventKey>()
        .unwrap();
    event.as_mut().window = gtk::prelude::WidgetExt::window(window)
        .unwrap()
        .to_glib_full();
    let display = gtk::prelude::WidgetExt::display(window);
    event.set_device(display.default_seat().unwrap().keyboard().as_ref());
    event.as_mut().keyval = *key;
    event.as_mut().state = modifiers.bits();
    event.as_mut().hardware_keycode = gdk::Keymap::for_display(&display)
        .unwrap()
        .entries_for_keyval(*key)[0]
        .keycode() as u16;
    assert!(window.propagate_key_event(&event), "{key:?}");
    pump(100);
}

fn dismiss(menu: &gtk::Popover) {
    menu.popdown();
    until(|| !menu.is_mapped());
    pump(25);
}

fn scroll(menu: &gtk::Popover) -> gtk::ScrolledWindow {
    menu.child().unwrap().downcast().unwrap()
}

#[track_caller]
pub(super) fn compact_options(menu: &gtk::Popover) {
    let last = named(menu, "lumen-reset-view").unwrap();
    let (_, bottom) = last
        .translate_coordinates(menu, 0, last.allocated_height())
        .unwrap();
    let gap = menu.allocated_height() - bottom;
    let view = scroll(menu);
    assert!(
        (0..=36).contains(&gap) && !view.vscrollbar().unwrap().is_mapped(),
        "view options leave {gap}px below the last row"
    );
}

fn navigation(window: &gtk::Window, menu: &gtk::Popover) {
    use gdk::keys::constants as key;
    let scroll = scroll(menu);
    let visible = || {
        let target = window.focused_widget().unwrap();
        assert!(target.is_sensitive() && target.is_ancestor(menu));
        let y = target.translate_coordinates(&scroll, 0, 0).unwrap().1;
        assert!(
            y >= -1 && y + target.allocated_height() <= scroll.allocated_height() + 1,
            "focus at {y} outside viewport {}",
            scroll.allocated_height()
        );
        target
    };
    keypress(window, key::Home);
    let first = visible();
    keypress(window, key::Page_Down);
    let later = visible();
    assert_ne!(first, later);
    keypress(window, key::Page_Up);
    assert_ne!(visible(), later);
    keypress(window, key::End);
    let last = visible();
    assert_ne!(first, last);
    keypress(window, key::Down);
    assert_eq!(visible(), first);
    keypress(window, key::Up);
    assert_eq!(visible(), last);
    keypress(window, key::Home);
    assert_eq!(visible(), first);
}

#[test]
#[ignore = "scripts/test-wayland lumen_menu_pages"]
fn lumen_menu_pages() {
    let root = init();
    let folder = root.path().join("files");
    fs::create_dir(&folder).unwrap();
    for n in 0..listing::PAGE {
        fs::write(folder.join(format!("Note {n:03}.txt")), b"text").unwrap();
    }
    let image = folder.join("Viewer.AppImage");
    fs::write(&image, b"placeholder").unwrap();
    let browser = open(&folder);
    browser.act(actions::Action::Layout(views::Mode::Details));
    ready(&browser);
    let first = folder.join("Note 000.txt");
    assert!(browser.visible_entry(&first).is_some());
    assert!(browser.visible_entry(&image).is_none());
    browser.page_by(true);
    ready(&browser);
    assert!(browser.visible_entry(&first).is_none());
    assert!(browser.visible_entry(&image).is_some());
    let row = gtk::TreePath::from_indicesv(&[0]);
    assert_eq!(browser.entry_at(&row).unwrap().path, image);
    let table = &browser.view.table;
    table.selection().select_path(&row);
    assert_eq!(browser.selected(), [image]);
    browser.menu(table, None, false);
    let menu = popup(&browser);
    assert!(named(&menu, "lumen-menu-run-appimage").is_some());
    let window = browser.window.upgrade().unwrap();
    contained(&window, &menu, "second page");
    dismiss(&menu);
    window.close();
}

#[test]
#[ignore = "scripts/test-wayland lumen_scrolled_menu"]
fn lumen_scrolled_menu() {
    let root = init();
    let folder = root.path().join("Files");
    fs::create_dir(&folder).unwrap();
    for n in 0..160 {
        fs::write(folder.join(format!("Photo {n:03}.png")), b"test").unwrap();
    }
    config::save(
        "lumen",
        &Preferences {
            width: 780,
            height: 535,
            preview: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = open(&folder);
    let window = browser.window.upgrade().unwrap();
    for grid in [false, true] {
        use views::Mode;
        browser.act(actions::Action::Layout(if grid {
            Mode::Icons
        } else {
            Mode::Details
        }));
        ready(&browser);
        let (widget, adjustment): (gtk::Widget, _) = if grid {
            (
                browser.view.icons.clone().upcast(),
                browser.view.icons.vadjustment().unwrap(),
            )
        } else {
            (
                browser.view.table.clone().upcast(),
                browser.view.table.vadjustment().unwrap(),
            )
        };
        assert!(widget.is_mapped());
        adjustment.set_value(adjustment.upper() - adjustment.page_size());
        pump(240);
        assert!(adjustment.value() > 300.);
        let w = widget.allocated_width();
        let h = widget.allocated_height();
        for (x, y) in [
            (18, 38),
            (w - 16, 32),
            (w - 16, h - 10),
            (16, h - 10),
            (w / 2, h / 2),
        ] {
            let (bx, by) = if grid {
                browser.view.icons.convert_widget_to_bin_window_coords(x, y)
            } else {
                browser.view.table.convert_widget_to_bin_window_coords(x, y)
            };
            assert!(browser.press(&widget, 3, bx, by));
            let menu = popup(&browser);
            let point = menu.pointing_to().unwrap();
            assert_eq!((point.x(), point.y()), (x, y));
            contained(&window, &menu, "scrolled pane");
            dismiss(&menu);
        }
        select(&browser, "Photo 159.png");
        browser.focus_files();
        browser.menu(&widget, None, false);
        let menu = popup(&browser);
        contained(&window, &menu, "keyboard");
        let point = menu.pointing_to().unwrap();
        assert!((0..w).contains(&point.x()) && (0..h).contains(&point.y()));
        assert!(
            point.y() > h / 2,
            "expected last visible row at bottom, got {point:?}"
        );
        navigation(&window, &menu);
        dismiss(&menu);
    }
    window.close();
}

#[test]
#[ignore = "scripts/test-wayland lumen_menus_spanish"]
fn lumen_menus_spanish() {
    let root = init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true}),
    )
    .unwrap();
    crate::locale::initialize();
    crate::install_styles();
    assert_eq!(tr("File Tools"), "Herramientas de archivos");
    config::save(
        "lumen",
        &Preferences {
            width: 560,
            height: 390,
            preview: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = open(root.path());
    let window = browser.window.upgrade().unwrap();
    for page in ["main", "tools", "options", "files"] {
        match page {
            "main" => browser.menu(&browser.frame.more, None, true),
            "tools" => browser.file_tools(),
            "options" => browser.act(actions::Action::ViewOptions),
            _ => {
                select(&browser, "config");
                browser.menu(&browser.view.table, None, false);
            }
        }
        let menu = popup(&browser);
        contained(&window, &menu, page);
        let scroll = scroll(&menu);
        let x = scroll.hadjustment();
        assert!(x.upper() <= x.page_size() + 1., "{page} overflow");
        ui::capture_widget(&menu, &format!("lumen-{page}-es"));
        if page != "options" {
            navigation(&window, &menu);
        } else {
            compact_options(&menu);
        }
        dismiss(&menu);
    }
    window.close();
}
