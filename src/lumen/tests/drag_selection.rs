//! Use the compositor's seat, not synthetic widget signals. GTK's generic
//! drag source competes for the same mouse sequence as range selection.
use super::*;
use batch::fixture::{init, open};
use gdk::{keys::constants as key, ModifierType as M};
use pointer::{event, point_at};

fn sample() -> (tempfile::TempDir, Rc<Browser>, gtk::Window) {
    let root = init();
    let dir = root.path().join("Clips");
    fs::create_dir(&dir).unwrap();
    for n in 0..6 {
        fs::write(dir.join(format!("Take {n}.txt")), b"Title cards").unwrap();
    }
    let browser = open(&dir);
    let window = browser.window.upgrade().unwrap();
    window.fullscreen();
    pump(440);
    assert_eq!(
        (window.allocated_width(), window.allocated_height()),
        (1600, 1000)
    );
    (root, browser, window)
}

fn row(index: i32) -> gtk::TreePath {
    gtk::TreePath::from_indicesv(&[index])
}

fn drag(from: (i32, i32), to: (i32, i32)) {
    point_at(from.0, from.1);
    event(b'b');
    for step in 1..=4 {
        point_at(
            from.0 + (to.0 - from.0) * step / 4,
            from.1 + (to.1 - from.1) * step / 4,
        );
    }
}

fn table_point(browser: &Browser, index: i32, x: i32) -> (i32, i32) {
    let table = &browser.view.table;
    let rect = table.background_area(Some(&row(index)), gtk::TreeViewColumn::NONE);
    let (x, y) = table.convert_bin_window_to_widget_coords(x, rect.y() + rect.height() / 2);
    table
        .translate_coordinates(&browser.window.upgrade().unwrap(), x, y)
        .unwrap()
}

fn chosen(browser: &Browser) -> Vec<String> {
    let mut selected: Vec<_> = browser.selected().iter().map(|p| basename(p)).collect();
    selected.sort();
    selected
}

#[test]
#[ignore = "scripts/test-wayland lumen_drag_selection"]
fn lumen_drag_selection() {
    let (_root, browser, window) = sample();
    let v = &browser.view;
    let transfers = Rc::new(Cell::new(0));
    for w in [v.table.upcast_ref::<gtk::Widget>(), v.icons.upcast_ref()] {
        w.connect_drag_begin(
            glib::clone!(@strong transfers => move |_, _| transfers.set(transfers.get()+1)),
        );
    }
    let mut results = Vec::new();
    let last = table_point(&browser, 5, 330);
    drag((last.0, last.1 + 125), table_point(&browser, 3, 60));
    capture(&browser, "select-rows");
    event(b'u');
    pump(160);
    results.push(chosen(&browser));
    eprintln!("Details {:?}, transfers {}", results[0], transfers.get());
    for (key, name) in [
        (key::_2, "icons"),
        (key::_3, "compact"),
        (key::_4, "tiles"),
        (key::_5, "gallery"),
    ] {
        assert!(browser.key(key, M::CONTROL_MASK));
        pump(280);
        v.icons.unselect_all();
        let rect = |n| v.icons.cell_rect(&row(n), gtk::CellRenderer::NONE).unwrap();
        let (first, second) = (rect(0), rect(1));
        assert_eq!(first.y(), second.y());
        let point = |x, y| v.icons.translate_coordinates(&window, x, y).unwrap();
        drag(
            point(2, first.y() + first.height() / 2),
            point(
                second.x() + second.width() / 2,
                second.y() + second.height() * 3 / 4,
            ),
        );
        capture(&browser, &format!("select-{name}"));
        event(b'u');
        pump(150);
        results.push(chosen(&browser));
        eprintln!("{name} {:?}, transfers {}", results.last(), transfers.get());
    }
    assert_eq!(transfers.get(), 0, "empty-space drag began a file transfer");
    assert_eq!(results[0], ["Take 3.txt", "Take 4.txt", "Take 5.txt"]);
    for result in &results[1..] {
        assert_eq!(result, &["Take 0.txt", "Take 1.txt"]);
    }
    // A full list may have no blank rows to start in. Empty space
    // after a short file name must work in either direction too.
    assert!(browser.key(key::_1, M::CONTROL_MASK));
    pump(260);
    v.table.selection().unselect_all();
    drag(table_point(&browser, 1, 380), table_point(&browser, 3, 222));
    event(b'u');
    pump(100);
    assert_eq!(transfers.get(), 0);
    assert_eq!(chosen(&browser), ["Take 1.txt", "Take 2.txt", "Take 3.txt"]);
    // A click on one member, without a drag, still selects just that file.
    let (x, y) = table_point(&browser, 2, 46);
    point_at(x, y);
    event(b'b');
    event(b'u');
    assert_eq!(chosen(&browser), ["Take 2.txt"]);
    let mut prefs = settings::options();
    prefs.drag_select = false;
    config::save(settings::KEY, &prefs).unwrap();
    batch::fixture::until(|| !v.table.is_rubber_banding());
    drag((last.0, last.1 + 125), table_point(&browser, 3, 60));
    event(b'u');
    assert!(browser.selected().len() < 2);
    assert!(browser.key(key::_2, M::CONTROL_MASK));
    pump(260);
    let rect = v.icons.cell_rect(&row(1), gtk::CellRenderer::NONE).unwrap();
    let point = |x, y| v.icons.translate_coordinates(&window, x, y).unwrap();
    let band = || {
        drag(
            point(2, rect.y() + rect.height() / 2),
            point(
                rect.x() + rect.width() / 2,
                rect.y() + rect.height() * 3 / 4,
            ),
        );
        event(b'u');
    };
    band();
    assert!(browser.selected().is_empty());
    prefs.drag_select = true;
    config::save(settings::KEY, &prefs).unwrap();
    batch::fixture::until(|| v.table.is_rubber_banding());
    band();
    assert_eq!(chosen(&browser), ["Take 0.txt", "Take 1.txt"]);
    let (x, y) = point(rect.x() + rect.width() / 2, rect.y() + rect.height() / 2);
    point_at(x, y);
    event(b'b');
    event(b'u');
    assert_eq!(chosen(&browser), ["Take 1.txt"]);
    assert_eq!(transfers.get(), 0);
    window.close();
    pump(100);
}

#[test]
#[ignore = "scripts/test-wayland lumen_drag_files"]
fn lumen_drag_files() {
    use batch::fixture::until;
    let (_root, browser, window) = sample();
    let v = &browser.view;
    let folder = browser.folder();
    let output = folder.join("Copies");
    fs::create_dir(&output).unwrap();
    browser.refresh();
    ready(&browser);
    let transfers = Rc::new(RefCell::new(Vec::new()));
    for widget in [v.table.upcast_ref::<gtk::Widget>(), v.icons.upcast_ref()] {
        widget.connect_drag_begin(
            glib::clone!(@weak browser, @strong transfers => move |_, _| {
                transfers.borrow_mut().push(chosen(&browser));
            }),
        );
    }
    for grid in [false, true] {
        let (first, second) = if grid { (3, 4) } else { (1, 2) };
        let point = |n| {
            if grid {
                let rect = v.icons.cell_rect(&row(n), gtk::CellRenderer::NONE).unwrap();
                v.icons
                    .translate_coordinates(
                        &window,
                        rect.x() + rect.width() / 2,
                        rect.y() + rect.height() / 2,
                    )
                    .unwrap()
            } else {
                table_point(&browser, n, 24)
            }
        };
        if grid {
            assert!(browser.key(key::_2, M::CONTROL_MASK));
            pump(300);
            v.icons.unselect_all();
            v.icons.select_path(&row(first));
            v.icons.select_path(&row(second));
        } else {
            v.table.selection().select_path(&row(first));
            v.table.selection().select_path(&row(second));
        }
        let expected = chosen(&browser);
        assert_eq!(expected.len(), 2);
        assert_eq!(browser.path_at(&row(0)).as_ref(), Some(&output));
        // Exercise GTK's actual text/uri-list transfer. Landing on the
        // folder must offer the entire group, preserving the originals.
        drag(point(second), point(0));
        event(b'u');
        pump(400);
        assert_eq!(
            transfers.borrow().as_slice(),
            std::slice::from_ref(&expected)
        );
        transfers.borrow_mut().clear();
        until(|| expected.iter().all(|name| output.join(name).is_file()));
        for name in &expected {
            assert_eq!(fs::read(output.join(name)).unwrap(), b"Title cards");
            assert_eq!(fs::read(folder.join(name)).unwrap(), b"Title cards");
        }
        until(|| !browser.operations.busy());
        // Starting on an unselected file's icon must still drag that file.
        let index = if grid { 6 } else { 5 };
        let file = format!("Take {}.txt", index - 1);
        drag(point(index), point(0));
        event(b'u');
        pump(400);
        assert_eq!(*transfers.borrow(), [vec![file.clone()]]);
        transfers.borrow_mut().clear();
        until(|| output.join(&file).is_file() && !browser.operations.busy());
        assert_eq!(fs::read(folder.join(file)).unwrap(), b"Title cards");
    }

    // Replace the source and then the folder in separate gestures, after
    // GTK has started the drag but before its real URI reply is requested.
    assert!(browser.key(key::_1, M::CONTROL_MASK));
    pump(300);
    let status = named(&window, "lumen-operation-status")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    let source = folder.join("Take 0.txt");
    let copied = output.join("Take 0.txt");
    fs::remove_file(&copied).unwrap();
    let begin = || {
        v.table.selection().unselect_all();
        assert_eq!(browser.path_at(&row(1)).as_ref(), Some(&source));
        drag(table_point(&browser, 1, 24), table_point(&browser, 0, 24));
    };
    begin();
    let previous = folder.parent().unwrap().join("previous");
    fs::rename(&source, &previous).unwrap();
    fs::write(&source, b"replacement").unwrap();
    event(b'u');
    until(|| {
        !browser.operations.busy()
            && status.text() == tr("An item changed. Select it again before transferring.")
    });
    assert!(!copied.exists());
    assert_eq!(fs::read(&source).unwrap(), b"replacement");
    assert_eq!(fs::read(previous).unwrap(), b"Title cards");
    pump(500);
    ready(&browser);
    begin();
    fs::rename(&output, folder.parent().unwrap().join("old copies")).unwrap();
    fs::create_dir(&output).unwrap();
    event(b'u');
    until(|| {
        !browser.operations.busy()
            && status.text() == tr("The destination changed. Choose the folder again.")
    });
    assert!(!copied.exists());
    assert_eq!(fs::read(source).unwrap(), b"replacement");
    window.close();
    pump(100);
}
