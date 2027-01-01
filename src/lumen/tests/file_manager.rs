use super::*;
use crate::lumen::file_manager::locations;
use std::os::unix::ffi::OsStrExt;

#[test]
fn show_items_groups_by_parent_and_preserves_requested_names() {
    let files = [
        "file:///Downloads/First%20%23%25.AppImage",
        "file:///Documents/other",
        "file://localhost/Downloads/First%20%23%25.AppImage",
        "file:///Downloads/.private",
        "file:///Downloads/%FF.bin",
    ]
    .map(String::from);
    let groups = locations("ShowItems", &files).unwrap();
    assert_eq!(groups.len(), 2);
    let downloads = &groups[0];
    assert_eq!(downloads.folder, Path::new("/Downloads"));
    assert_eq!(downloads.selected.len(), 3);
    assert_eq!(
        downloads.selected[0],
        Path::new("/Downloads/First #%.AppImage")
    );
    assert_eq!(downloads.selected[1], Path::new("/Downloads/.private"));
    assert_eq!(
        downloads.selected[2].as_os_str().as_bytes(),
        b"/Downloads/\xff.bin"
    );
    assert_eq!(downloads.revealed, [Path::new("/Downloads/.private")]);
    assert_eq!(groups[1].selected, [Path::new("/Documents/other")]);
}

#[test]
fn opening_a_folder_and_revealing_a_folder_have_distinct_targets() {
    let folders = ["file:///Projects/One", "file:///Projects/Two"].map(String::from);
    let show = locations("ShowItems", &folders).unwrap();
    assert_eq!(show.len(), 1);
    assert_eq!(show[0].folder, Path::new("/Projects"));
    assert_eq!(show[0].selected.len(), 2);
    let open = locations("ShowFolders", &folders).unwrap();
    assert_eq!(open[0].folder, Path::new("/Projects/One"));
    assert!(open[0].selected.is_empty());
    assert_eq!(open.len(), 2);
    let properties = locations("ShowItemProperties", &folders).unwrap();
    assert_eq!(properties.len(), 2);
    assert_eq!(properties[1].selected, [Path::new("/Projects/Two")]);
    let root = locations("ShowItems", &["file:///".into()]).unwrap();
    assert_eq!(root[0].folder, Path::new("/"));
    assert!(root[0].selected.is_empty());
}

#[test]
fn reject_unsafe_or_excessive_requests_as_a_whole() {
    for bad in [
        "https://invalid/item",
        "file://remote/something",
        "file:relative",
        "file:///tmp/%00bad",
        "file:///tmp/a%2Fb",
        "file:///tmp/bad%",
        "file:///tmp/../etc/passwd",
        "file:///tmp/abc#frag",
        "file:///tmp/abc?query",
        "--help",
        "aster-lumen://open/shelf",
        "file:///tmp/\0",
    ] {
        assert!(
            locations("ShowItems", &["file:///tmp/ok".into(), bad.into()]).is_none(),
            "{bad:?}"
        );
    }
    assert!(locations("ShowItems", &[]).is_none());
    assert!(locations("Open", &["file:///tmp".into()]).is_none());
    let many = (0..17)
        .map(|i| format!("file:///tmp/{i}/item"))
        .collect::<Vec<_>>();
    assert!(locations("ShowItems", &many).is_none());
    assert!(locations(
        "ShowItems",
        &vec!["file:///tmp/foo".into(); navigation::MAX_TABS + 1]
    )
    .is_none());
}

#[test]
fn revealing_one_dotfile_does_not_expose_other_hidden_files() {
    let dir = tempfile::tempdir().unwrap();
    let dot = dir.path().join(".download");
    fs::write(&dot, b"x").unwrap();
    fs::write(dir.path().join(".other"), b"y").unwrap();
    let uri = gio::File::for_path(&dot).uri().to_string();
    let place = locations("ShowItems", &[uri]).unwrap().remove(0);
    let mut plan = scan(&place.folder);
    let cancel = AtomicBool::new(false);
    assert!(plan.run(&cancel).unwrap().entries.is_empty());
    plan.revealed = place.revealed;
    let listing = plan.run(&cancel).unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].path, dot);
    assert!(!plan.hidden);
}

#[test]
fn reveal_through_a_folder_alias_is_scoped_to_the_requested_child() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    let alias = dir.path().join("alias");
    fs::create_dir_all(real.join("nested")).unwrap();
    std::os::unix::fs::symlink(&real, &alias).unwrap();
    for name in [".download", ".download-other", "nested/.download"] {
        fs::write(real.join(name), b"x").unwrap();
    }
    let dot = alias.join(".download");
    let uri = gio::File::for_path(&dot).uri().to_string();
    let place = locations("ShowItems", &[uri]).unwrap().remove(0);
    let mut plan = scan(&place.folder);
    plan.revealed = place.revealed;
    plan.query = "download".into();
    plan.recursive = true;
    let listing = plan.run(&AtomicBool::new(false)).unwrap();
    assert_eq!(listing.resolved, Some(real));
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].path, dot);
}

#[test]
#[ignore = "requires the private scripts/test-wayland seat"]
fn lumen_show_in_folder() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let fixture = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("config"));
    let downloads = fixture.path().join("Downloads");
    fs::create_dir(&downloads).unwrap();
    for i in 0..525 {
        fs::write(downloads.join(format!("Item-{i:03}.txt")), b"").unwrap();
    }
    let target = downloads.join("zz #50%.txt");
    fs::write(&target, b"").unwrap();
    let uri = gio::File::for_path(&target).uri().to_string();
    // The second requested file is on page one. The initial window
    // must still show the first URI, which sorts to the end of page two.
    let other = downloads.join("Item-003.txt");
    let other_uri = gio::File::for_path(&other).uri().to_string();
    let place = locations("ShowItems", &[uri, other_uri]).unwrap().remove(0);
    gtk::init().unwrap();
    styles();
    use views::{Change, Mode};
    let modes = [
        Mode::Details,
        Mode::Icons,
        Mode::Compact,
        Mode::Tiles,
        Mode::Gallery,
    ];
    for (index, &mode) in modes.iter().enumerate() {
        let split = mode == Mode::Compact;
        config::save(
            settings::KEY,
            &settings::Options {
                split,
                ..settings::Options::default()
            },
        )
        .unwrap();
        if mode == Mode::Tiles {
            config::save(
                "lumen",
                &Preferences {
                    width: 780,
                    height: 480,
                    ..Preferences::default()
                },
            )
            .unwrap();
        }
        let browser = Browser::open_at(None, place.clone());
        ready(&browser);
        assert_eq!(browser.views.get().mode, mode);
        assert_eq!(browser.is_split(), split);
        assert_eq!(browser.page.get(), 1);
        assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&target));
        let deadline = Instant::now() + Duration::from_secs(3);
        while !browser
            .visible_rows()
            .is_some_and(|rows| rows.contains(&125))
        {
            assert!(
                Instant::now() < deadline,
                "revealed row outside {:?} in {mode:?}",
                browser.visible_rows()
            );
            pump(30);
        }
        assert!(if mode == Mode::Details {
            browser.view.table.is_focus()
        } else {
            browser.view.icons.is_focus()
        });
        assert_eq!(browser.tabs.borrow().len(), 2);
        browser.cycle(true);
        ready(&browser);
        assert_eq!(browser.page.get(), 0);
        assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&other));
        browser.cycle(false);
        ready(&browser);
        assert_eq!(browser.tabs.borrow().len(), 2);
        assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&target));
        if let Some(next) = modes.get(index + 1) {
            // The next external reveal must honor this folder's saved view.
            browser.change_view(Change::Layout(*next));
        }
        browser.window.upgrade().unwrap().close();
        pump(100);
    }
}
