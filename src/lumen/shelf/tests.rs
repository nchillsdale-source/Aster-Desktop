use super::*;
use std::fs;

fn stamp(path: &Path) -> Stamp {
    Stamp::new(&fs::symlink_metadata(path).unwrap())
}

#[test]
fn collecting_keeps_order_and_refreshes_only_explicitly_readded_paths() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    fs::write(&a, "first").unwrap();
    fs::write(&b, "second").unwrap();
    let mut items = Vec::new();
    assert!(collect(
        &mut items,
        vec![(a.clone(), stamp(&a)), (b.clone(), stamp(&b))]
    ));
    let original = items[0].1;
    fs::rename(&a, dir.path().join("old")).unwrap();
    fs::write(&a, "replacement").unwrap();
    assert_ne!(stamp(&a), original);
    assert!(collect(&mut items, vec![(b.clone(), stamp(&b))]));
    assert_eq!(items[0].1, original);
    assert!(collect(&mut items, vec![(a.clone(), stamp(&a))]));
    assert_eq!(items, vec![(a.clone(), stamp(&a)), (b.clone(), stamp(&b))]);
}

#[test]
fn full_shelf_rejects_an_entire_gesture_without_partial_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let old = stamp(dir.path());
    let file = dir.path().join("item");
    fs::write(&file, "sample").unwrap();
    let mut items = (0..LIMIT)
        .map(|n| (dir.path().join(n.to_string()), old))
        .collect::<Vec<_>>();
    let original = items.clone();
    let update = (dir.path().join("0"), stamp(&file));
    assert!(!collect(
        &mut items,
        vec![update.clone(), (file.clone(), stamp(&file))]
    ));
    assert_eq!(items, original);
    assert!(collect(&mut items, vec![update.clone()]));
    assert_eq!(items[0], update);
    assert_eq!(items.len(), LIMIT);
}

#[test]
fn successful_moves_retire_matching_shelf_entries_and_nested_paths_only() {
    let dir = tempfile::tempdir().unwrap();
    let id = stamp(dir.path());
    let paths = ["Photo", "Photo/Frame", "Photos/Frame", "Notes"];
    ITEMS.with_borrow_mut(|items| {
        *items = paths.iter().map(|s| (dir.path().join(s), id)).collect();
    });
    retire([dir.path().join("Photo")].iter());
    assert_eq!(count(), 2);
    ITEMS.with_borrow_mut(|items| {
        assert_eq!(items[0].0, dir.path().join("Photos/Frame"));
        assert_eq!(items[1].0, dir.path().join("Notes"));
        items.clear();
    });
}

#[test]
#[ignore = "scripts/test-wayland lumen::shelf::tests::lumen_file_shelf"]
fn lumen_file_shelf() {
    use batch::fixture::*;
    use gtk::ResponseType;
    let shelf_dialog = |browser: &Browser| {
        let modal = dialog(browser, "lumen-shelf");
        until(|| named(&modal, "lumen-shelf-copy").is_sensitive());
        modal
    };
    let root = init();
    let folder = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        path
    };
    let docs = folder("Documents");
    let photos = folder("Pictures");
    let destination = folder("Trip");
    let later = folder("Backup");
    let a = docs.join("Itinerary.md");
    let b = photos.join("North Shore.jpg");
    fs::write(&a, "Day 1").unwrap();
    fs::write(&b, "Beach").unwrap();
    let left = open(&docs);
    let right = open(&photos);
    add(&left, vec![a.clone()]);
    add(&right, vec![b.clone()]);
    add(&right, vec![b.clone()]);
    assert_eq!(count(), 2);
    let target = open(&destination);
    show(&target);
    let shelf = shelf_dialog(&target);
    let table = named(&shelf, "lumen-shelf-items")
        .downcast::<gtk::TreeView>()
        .unwrap();
    assert!(table.is_mapped());
    assert_eq!(table.selection().count_selected_rows(), 2);
    crate::lumen::tests::capture_window(shelf.upcast_ref(), "file-shelf");
    table.selection().unselect_all();
    assert!(!named(&shelf, "lumen-shelf-copy").is_sensitive());
    table
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[0]));
    named(&shelf, "lumen-shelf-remove")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    assert_eq!(count(), 1);
    assert!(a.exists() && b.exists());
    close(&target, &shelf, ResponseType::Close);
    add(&left, vec![a.clone()]);
    show(&target);
    close(&target, &shelf_dialog(&target), ResponseType::Accept);
    assert_eq!(
        fs::read_to_string(destination.join("Itinerary.md")).unwrap(),
        "Day 1"
    );
    assert_eq!(
        fs::read_to_string(destination.join("North Shore.jpg")).unwrap(),
        "Beach"
    );
    assert_eq!(count(), 2);
    let backup = open(&later);
    show(&backup);
    shelf_dialog(&backup).response(ResponseType::Apply);
    close(
        &backup,
        &dialog(&backup, "lumen-move"),
        ResponseType::Cancel,
    );
    assert!(a.exists() && b.exists() && later.read_dir().unwrap().next().is_none());
    // A replacement at the same path cannot inherit an earlier shelf choice.
    fs::rename(&a, docs.join("original")).unwrap();
    fs::write(&a, "unrelated").unwrap();
    show(&backup);
    close(&backup, &shelf_dialog(&backup), ResponseType::Accept);
    assert!(later.read_dir().unwrap().next().is_none());
    assert_eq!(count(), 2);
    show(&backup);
    let shelf = shelf_dialog(&backup);
    let table = named(&shelf, "lumen-shelf-items")
        .downcast::<gtk::TreeView>()
        .unwrap();
    table.selection().unselect_all();
    table
        .selection()
        .select_path(&gtk::TreePath::from_indicesv(&[0]));
    shelf.response(ResponseType::Apply);
    close(
        &backup,
        &dialog(&backup, "lumen-move"),
        ResponseType::Accept,
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), "unrelated");
    assert!(!b.exists());
    assert_eq!(
        fs::read_to_string(later.join("North Shore.jpg")).unwrap(),
        "Beach"
    );
    assert_eq!(count(), 1);
    show(&backup);
    let shelf = shelf_dialog(&backup);
    named(&shelf, "lumen-shelf-remove")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    assert_eq!(count(), 0);
    assert!(!named(&shelf, "lumen-shelf-move").is_sensitive());
    assert!(!named(&shelf, "lumen-shelf-items").is_mapped());
    close(&backup, &shelf, ResponseType::Close);
    for browser in [left, right, target, backup] {
        browser.window.upgrade().unwrap().close();
    }
}

#[test]
#[ignore = "requires the private Wayland compositor"]
fn lumen_shelf_dismissal() {
    use batch::fixture::*;
    let root = init();
    let item = root.path().join("Original");
    fs::write(&item, b"unsaved shelf").unwrap();
    let browser = open(root.path());
    for populated in [false, true] {
        if populated {
            add(&browser, vec![item.clone()]);
        }
        show(&browser);
        let modal = dialog(&browser, "lumen-shelf");
        // The native close path, including Escape, destroys GTK children
        // before the future sees DeleteEvent. A synthetic Cancel is different.
        modal.close();
        until(|| !modal.is_mapped());
        settle();
        assert_eq!(count(), usize::from(populated));
        assert_eq!(fs::read(&item).unwrap(), b"unsaved shelf");
        assert!(!browser.operations.busy() && !browser.closed.get());
    }
    browser.window.upgrade().unwrap().close();
    settle();
}
