//! Exercise the real toolbar popover, the shared Settings panel and GTK's
//! file model using only assets generated in the private Wayland fixture.
use super::*;
use crate::lumen::views::Mode;
use gdk::{keys::constants as key, ModifierType as M};

fn choice(root: &impl IsA<gtk::Widget>, name: &str) -> gtk::ComboBoxText {
    named(root, name)
        .unwrap()
        .downcast::<gtk::ComboBoxText>()
        .unwrap()
}

#[track_caller]
fn until(check: impl Fn() -> bool) {
    let stop = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < stop, "view update timed out");
        pump(10);
    }
}

#[test]
#[ignore = "scripts/test-wayland [--nested] lumen_keyboard_cursor"]
fn lumen_keyboard_cursor() {
    // Use real directories, so an Enter dispatched to the wrong row is
    // observable without starting an external desktop application.
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let fixture = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("config"));
    let folder = fixture.path().join("Files");
    fs::create_dir(&folder).unwrap();
    for n in 0..45 {
        fs::create_dir(folder.join(format!("Project {n:02}"))).unwrap();
    }
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, folder);
    ready(&browser);
    let table = &browser.view.table;
    let press = |key| {
        assert!(browser.key(key, M::CONTROL_MASK));
        pump(60);
    };
    let row = gtk::TreePath::from_indicesv(&[33]);
    let project = browser.path_at(&row).unwrap();
    let cursor = || table.cursor().0.and_then(|row| browser.path_at(&row));
    browser.focus_files();
    TreeViewExt::set_cursor(table, &row, gtk::TreeViewColumn::NONE, false);
    assert_eq!(cursor().as_ref(), Some(&project));
    press(key::_4);
    press(key::_1);
    assert_eq!(
        cursor().as_ref(),
        Some(&project),
        "layout lost the Enter target"
    );
    press(key::equal);
    assert_eq!(
        browser.selected().as_slice(),
        std::slice::from_ref(&project)
    );
    assert_eq!(
        cursor().as_ref(),
        Some(&project),
        "zoom lost the Enter target"
    );

    // There is a selected sibling on either side of the cursor. Neither
    // the first item nor the last one in either sort order is the target.
    for n in [2, 40] {
        table
            .selection()
            .select_path(&gtk::TreePath::from_indicesv(&[n]));
    }
    let selection = || {
        let mut paths = browser.selected();
        paths.sort();
        paths
    };
    let selected = selection();
    assert_eq!(selected.len(), 3);
    press(key::_3);
    press(key::minus);
    press(key::_5);
    press(key::_1);
    assert_eq!(
        cursor().as_ref(),
        Some(&project),
        "grid retained the wrong cursor"
    );
    assert_eq!(selection(), selected);
    browser.act(actions::Action::Order(Order::Name));
    ready(&browser);
    assert_ne!(browser.path_at(&row).as_ref(), Some(&project));
    assert_eq!(
        cursor().as_ref(),
        Some(&project),
        "sort lost the Enter target"
    );
    assert_eq!(selection(), selected);

    // A real Return on the private Wayland seat also covers GTK focus
    // transfer after replacing the model and Lumen's key event routing.
    let pipe = std::env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(pipe, "/case/fixture/runtime/shift");
    until(|| table.has_focus());
    fs::write(pipe, b"r").unwrap();
    until(|| browser.folder() == project);
    ready(&browser);
    browser.window.upgrade().unwrap().close();
    pump(80);
}

#[test]
#[ignore = "scripts/test-wayland [--nested] lumen_view_options"]
fn lumen_view_options() {
    let folder = sample_at("/case/fixture/lumen-views", "Alpine");
    fs::write(
        folder.join("A <long> filename & test of ellipsis.txt"),
        "Test",
    )
    .unwrap();
    gtk::init().unwrap();
    styles();
    config::save(
        "lumen",
        &Preferences {
            width: 1180,
            height: 716,
            grid: true,
            preview_width: 326,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, folder.clone());
    let window = browser.window.upgrade().unwrap();
    let view = &browser.view;
    ready(&browser);
    assert!(view.icons.is_mapped(), "existing grid preference");
    let config_path = config::directory().join("lumen-views.json");
    assert!(!config_path.exists());
    let width = browser.preview.root.allocated_width();
    let press = |key| assert!(browser.key(key, M::CONTROL_MASK));
    let picture = "Dusk on the lake.png";
    select(&browser, picture);
    let selected = browser.selected();
    let first = gtk::TreePath::from_indicesv(&[0]);
    for (key, mode, name) in [
        (key::_1, Mode::Details, "details"),
        (key::_2, Mode::Icons, "icons"),
        (key::_3, Mode::Compact, "compact"),
        (key::_4, Mode::Tiles, "tiles"),
        (key::_5, Mode::Gallery, "gallery"),
    ] {
        press(key);
        pump(285);
        assert_eq!(browser.views.get().mode, mode);
        assert_eq!(browser.selected(), selected);
        assert_eq!(browser.preview.root.allocated_width(), width);
        let pixbuf = view
            .model
            .value(&view.model.iter_first().unwrap(), 0)
            .get::<gdk_pixbuf::Pixbuf>()
            .unwrap();
        assert_eq!(pixbuf.width(), browser.views.get().size() as i32);
        if mode != Mode::Details {
            assert!(view.icons.is_focus());
            let row = view
                .icons
                .cell_rect(&first, gtk::CellRenderer::NONE)
                .unwrap();
            assert!(row.width() < view.icons.allocated_width() && row.height() >= 24);
            assert_eq!(
                view.icons.item_orientation() == gtk::Orientation::Horizontal,
                mode == Mode::Compact
            );
            let metadata = view
                .icons
                .cells()
                .into_iter()
                .filter(|cell| cell.is::<gtk::CellRendererText>())
                .nth(1)
                .unwrap();
            assert_eq!(metadata.is_visible(), mode == Mode::Tiles);
        }
        capture(&browser, &format!("view-{name}"));
    }

    // Ctrl++ uses Shift on a US keyboard. The keypad and bare Ctrl+=
    // aliases should land on the same finite set of sizes.
    assert!(browser.key(key::plus, M::CONTROL_MASK | M::SHIFT_MASK));
    assert_eq!(browser.views.get().size(), icons::Size::Gallery);
    press(key::KP_Subtract);
    press(key::minus);
    assert_eq!(browser.views.get().size(), icons::Size::Large);
    press(key::equal);
    press(key::KP_Add);
    assert_eq!(browser.views.get().size(), icons::Size::Gallery);
    press(key::_0);
    assert_eq!(browser.views.get().size(), icons::Size::ExtraLarge);
    view.options.clicked();
    pump(225);
    let popup = window
        .focused_widget()
        .unwrap()
        .ancestor(gtk::Popover::static_type())
        .unwrap()
        .downcast::<gtk::Popover>()
        .unwrap();
    assert!(!browser.key(key::Delete, M::empty()));
    let layout = choice(&popup, "lumen-layout");
    let size = choice(&popup, "lumen-icon-size");
    let spacing = choice(&popup, "lumen-spacing");
    assert_eq!(
        layout.accessible().unwrap().name().as_deref(),
        Some("Layout")
    );
    assert_eq!(
        size.accessible().unwrap().name().as_deref(),
        Some("Icon Size")
    );
    assert_eq!(
        spacing.accessible().unwrap().name().as_deref(),
        Some("Spacing")
    );
    assert_eq!(size.active_text().as_deref(), Some("80 px"));
    size.set_active(Some(3));
    spacing.set_active(Some(0));
    assert_eq!(browser.views.get().size(), icons::Size::Gallery);
    assert_eq!(view.icons.row_spacing(), 2);
    capture(&browser, "view-options");
    popup.popdown();
    pump(220);
    view.icons.select_path(&first);
    let mut selection = browser.selected();
    selection.sort();
    assert_eq!(selection.len(), 2);

    // Aster Settings lives in a different process in production, so only
    // the real file monitor can deliver these changes to the browser.
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    let panel = thumbnail_settings::panel();
    settings.add(&panel);
    settings.show_all();
    let layout = choice(&panel, "lumen-layout");
    let size = choice(&panel, "lumen-icon-size");
    let spacing = choice(&panel, "lumen-spacing");
    until(|| layout.is_mapped() && layout.active() == Some(4));
    layout.set_active(Some(0));
    until(|| view.table.is_mapped());
    assert_eq!(size.active_text().as_deref(), Some("22 px"));
    let mut restored = browser.selected();
    restored.sort();
    assert_eq!(selection, restored);
    spacing.set_active(Some(2));
    size.set_active(Some(2));
    until(|| browser.views.get().size() == icons::Size::Medium);
    layout.set_active(Some(4));
    until(|| view.icons.is_mapped());
    assert_eq!(size.active_text().as_deref(), Some("96 px"));
    assert_eq!(spacing.active(), Some(0));
    assert_eq!(browser.preview.root.allocated_width(), width);

    // A failed atomic save restores the old selection and leaves all
    // windows untouched. A later successful edit clears the alert.
    let blocked = config_path.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir(&blocked).unwrap();
    layout.set_active(Some(2));
    assert_eq!(layout.active(), Some(4));
    assert!(named(&panel, "lumen-view-error").unwrap().is_visible());
    fs::remove_dir(blocked).unwrap();
    named(&panel, "lumen-reset-view")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    until(|| browser.views.get().size() == icons::Size::ExtraLarge);
    assert_eq!(spacing.active(), Some(1));
    assert!(!named(&panel, "lumen-view-error").unwrap().is_visible());
    layout.set_active(Some(0));
    until(|| view.table.is_mapped());
    assert_eq!(size.active_text().as_deref(), Some("32 px"));
    assert_eq!(spacing.active(), Some(2));
    settings.close();
    window.close();
    pump(150);
    let reopened = Browser::open(None, folder);
    ready(&reopened);
    assert_eq!(reopened.views.get(), browser.views.get());
    assert_eq!(reopened.preview.root.allocated_width(), width);
    reopened.window.upgrade().unwrap().close();
}
