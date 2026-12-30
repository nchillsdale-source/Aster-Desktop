use super::*;
use crate::lumen::operations::TrashPaths;
use std::{
    ffi::OsStr,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{symlink, MetadataExt},
        net::UnixListener,
    },
    path::Path,
    time::Instant,
};

const ABC256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const ABC512: &str = concat!(
    "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
    "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
);

fn choose(path: &Path) -> files::Selected {
    files::Selected {
        path: path.to_owned(),
        stamp: Stamp::new(&fs::symlink_metadata(path).unwrap()),
    }
}

#[test]
fn both_sums_in_one_pass_and_verify_exact_hex_values() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("file");
    let empty = tmp.path().join("empty");
    fs::write(&path, b"abc").unwrap();
    fs::write(&empty, b"").unwrap();
    let progress = Progress::default();
    let values = files::checksums(vec![choose(&path), choose(&empty)], &progress).unwrap();
    assert_eq!(progress.bytes(), 3);
    let sums = values[0].result.as_ref().unwrap();
    assert_eq!(sums.bytes, 3);
    assert_eq!(sums.sha256, ABC256);
    assert_eq!(sums.sha512, ABC512);
    assert_eq!(
        values[1].result.as_ref().unwrap().sha256,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let verdict = |s: &str| results::verify(s, &sums.sha256, &sums.sha512);
    assert_eq!(verdict("  ").1, "muted");
    assert_eq!(
        verdict(&format!(" {}\n", ABC256.to_uppercase())).0,
        "SHA-256 matches."
    );
    assert_eq!(verdict(ABC512).0, "SHA-512 matches.");
    assert_eq!(verdict(&"0".repeat(64)).0, "Checksums do not match.");
    for bad in [
        String::from("12"),
        "x".repeat(64),
        format!("{ABC256}  filename"),
        format!("{ABC512}{}", " ".repeat(500)),
    ] {
        assert_eq!(verdict(&bad).1, "warning");
    }
}

#[test]
fn unreadable_or_replaced_selections_cannot_substitute_another_file() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let regular = root.join("one");
    let replaced = root.join("two");
    let link = root.join("link");
    let socket = root.join("socket");
    let _listener = UnixListener::bind(&socket).unwrap();
    fs::write(&regular, b"123").unwrap();
    fs::write(&replaced, b"123").unwrap();
    symlink(&regular, &link).unwrap();
    let selection = vec![
        choose(&replaced),
        choose(&socket),
        choose(&link),
        choose(root),
        choose(&regular),
    ];
    let replacement = root.join("new");
    fs::write(&replacement, b"123").unwrap();
    fs::rename(&replacement, &replaced).unwrap();
    let progress = Progress::default();
    let sums = files::checksums(selection, &progress).unwrap();
    assert!(sums[..4].iter().all(|v| v.result.is_err()));
    assert_eq!(sums[4].result.as_ref().unwrap().bytes, 3);
    assert_eq!(progress.bytes(), 3);
    assert!(files::checksums(vec![], &progress).is_err());
    assert!(files::checksums((0..401).map(|_| choose(&regular)).collect(), &progress).is_err());
}

#[test]
fn duplicates_are_independent_byte_matches_even_across_chunk_boundaries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("other")).unwrap();
    let raw = root.join(OsStr::from_bytes(b"name-\xff"));
    let mut data = vec![42u8; 256 * 1024 + 17];
    fs::write(&raw, &data).unwrap();
    fs::write(root.join("other/copy"), &data).unwrap();
    fs::hard_link(&raw, root.join("other/link")).unwrap();
    *data.last_mut().unwrap() += 1;
    fs::write(root.join("other/distinct"), &data).unwrap();
    for (name, contents) in [
        ("one", "hello"),
        ("two", "hello"),
        ("a", ""),
        ("b", ""),
        ("c", ""),
        ("unique", "unique"),
        ("red", "red"),
        ("tan", "tan"),
    ] {
        fs::write(root.join(name), contents).unwrap();
    }
    let progress = Progress::default();
    let (root, tree) = walk::collect(root.to_owned(), None, true, &progress).unwrap();
    let found = files::duplicates(root, tree, &progress, files::READ_LIMIT).unwrap();
    assert_eq!(found.counts.aliases, 1);
    assert_eq!(found.counts.skipped, 0);
    assert!(!found.counts.limited);
    assert_eq!(found.groups.len(), 3);
    assert_eq!(
        found.groups[0]
            .members
            .iter()
            .map(|m| m.path.clone())
            .collect::<Vec<_>>(),
        [raw, found.root.join("other/copy")]
    );
    assert_eq!(found.groups[0].repeated(), data.len() as u64);
    assert_eq!(found.groups[1].repeated(), 5);
    assert_eq!(found.groups[2].size, 0);
    assert_eq!(found.groups[2].members.len(), 3);
    // Three candidates hashed, two compared, two direct pair checks.
    // Empty files, aliases and unique lengths issue no data reads.
    assert_eq!(progress.bytes(), 5 * data.len() as u64 + 2 * (5 + 3));
}

#[test]
fn usage_rolls_up_sparse_allocations_and_honors_visibility_and_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let one = root.join("a/b/one");
    let sparse = root.join("sparse");
    fs::create_dir_all(one.parent().unwrap()).unwrap();
    fs::write(&one, b"small").unwrap();
    fs::hard_link(&one, root.join("a/b/link")).unwrap();
    fs::File::create(&sparse)
        .unwrap()
        .set_len(128 * 1024 * 1024)
        .unwrap();
    fs::write(root.join(".hidden"), b"secret").unwrap();
    fs::create_dir(root.join(".Trash-1000")).unwrap();
    fs::write(root.join(".Trash-1000/item"), b"secret").unwrap();
    let _socket = UnixListener::bind(root.join("socket")).unwrap();
    symlink(root, root.join("loop")).unwrap();
    let progress = Progress::default();
    let scan = |show| {
        walk::collect(root.to_owned(), None, show, &progress)
            .unwrap()
            .1
            .measure(&progress)
            .unwrap()
    };
    let visible = scan(false);
    assert_eq!(visible.counts.files, 2);
    assert_eq!(visible.counts.skipped, 2);
    assert_eq!(visible.counts.aliases, 1);
    assert_eq!(visible.nodes[0].logical, 128 * 1024 * 1024 + 5);
    let used = |p: &Path| fs::metadata(p).unwrap().blocks() * 512;
    assert_eq!(visible.nodes[0].allocated, used(&one) + used(&sparse));
    let folder = &visible.nodes[visible.nodes[0].children[0]];
    assert_eq!(folder.allocated, used(&one).max(used(&sparse)));
    assert!(visible
        .nodes
        .iter()
        .any(|n| n.path == root.join("a") && n.logical == 5 && n.allocated == used(&one)));
    let all = scan(true);
    assert_eq!(all.counts.files, 3);
    assert_eq!(all.counts.skipped, 3);
    assert_eq!(all.nodes[0].logical, visible.nodes[0].logical + 6);
    assert_eq!(progress.bytes(), 0);
}

#[test]
fn directory_and_file_replacements_links_and_escape_paths_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root");
    let dir = root.join("folder");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("target"), b"aaa").unwrap();
    fs::write(dir.join("target"), b"aaa").unwrap();
    fs::write(root.join("candidate"), b"aaa").unwrap();
    let progress = Progress::default();
    let (pin, tree) = walk::collect(root.clone(), None, true, &progress).unwrap();
    assert!(pin.entry(&outside.join("target")).is_err());
    assert!(pin.entry(&root.join("../outside/target")).is_err());
    fs::rename(&dir, root.join("old")).unwrap();
    symlink(&outside, &dir).unwrap();
    assert!(pin.entry(&dir.join("target")).is_err());
    assert!(walk::collect(dir, None, true, &progress).is_err());
    let found = files::duplicates(pin, tree, &progress, files::READ_LIMIT).unwrap();
    assert!(found.groups.is_empty());
    assert_eq!(found.counts.skipped, 1);
    let (pin, _) = walk::collect(root.clone(), None, true, &progress).unwrap();
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(pin.check().is_err());
    let bin = TrashPaths {
        configured: root.join("Trash/files"),
        physical: root.join("physical/Trash/files"),
    };
    fs::create_dir_all(root.join("Trash/info")).unwrap();
    assert!(walk::pin(&root.join("Trash/info"), &bin).is_err());
    assert!(walk::pin(Path::new("/proc/version"), &bin).is_err());
}

#[test]
fn scan_limits_are_explicit_and_cancellation_does_not_publish_a_partial_result() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("first");
    fs::write(&path, b"copy").unwrap();
    fs::write(tmp.path().join("second"), b"copy").unwrap();
    let progress = Progress::default();
    let (root, tree) = walk::collect(tmp.path().to_owned(), None, true, &progress).unwrap();
    for (entries, budget) in [(1, usize::MAX), (200, 1)] {
        let result =
            walk::walk(&root, &TrashPaths::load(), true, &progress, entries, budget).unwrap();
        assert!(result.counts.limited);
        assert!(result.counts.files <= 1);
    }
    let result = files::duplicates(root, tree, &progress, 7).unwrap();
    assert!(result.counts.limited);
    assert!(result.groups.is_empty());
    assert_eq!(progress.bytes(), 0);
    progress.stopped.store(true, Relaxed);
    assert!(files::checksums(vec![choose(&path)], &progress).is_err());
    assert!(walk::collect(tmp.path().to_owned(), None, true, &progress).is_err());
    assert!(Job::Usage(tmp.path().to_owned(), None)
        .run(false, &progress)
        .is_err());
}

#[test]
fn stale_downloads_and_replaced_scan_roots_are_not_presented() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Project");
    fs::create_dir(&root).unwrap();
    let stamp = choose(&root).stamp;
    let first = root.join("example");
    let other = root.join("copy");
    fs::write(&first, b"abc").unwrap();
    fs::write(&other, b"abc").unwrap();
    let seen = choose(&first).stamp;
    let progress = Progress::default();
    let (pin, tree) = walk::collect(root.clone(), Some(stamp), true, &progress).unwrap();
    let group = tree
        .nodes
        .iter()
        .filter(|n| !n.directory)
        .collect::<Vec<_>>();
    assert!(walk::current(&first, seen, false));
    fs::rename(&first, root.join("old")).unwrap();
    fs::write(&first, b"abc").unwrap();
    assert!(!walk::current(&first, seen, false));
    assert!(walk::current(&root, stamp, true));
    let results = files::finish_groups(pin, vec![(3, group)], tree.counts, &progress).unwrap();
    assert_eq!(results.counts.skipped, 1);
    assert!(results.groups.is_empty());
    fs::rename(&root, tmp.path().join("previous")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(!walk::current(&root, stamp, true));
    assert!(walk::collect(root, Some(stamp), true, &progress).is_err());
}

fn pump(ms: u64) {
    let deadline = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < deadline {
        if gtk::events_pending() {
            gtk::main_iteration_do(false);
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

#[track_caller]
fn wait_until(done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !done() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the Lumen dialog"
        );
        pump(10);
    }
    pump(120);
}

fn named(parent: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let widget = parent.as_ref();
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    widget
        .downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|child| named(&child, name))
}

fn report(parent: &gtk::Window, id: &str) -> gtk::Dialog {
    let visible = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
            .find(|d| {
                d.is_mapped()
                    && d.widget_name() == id
                    && named(d, "lumen-inspection-results").is_some()
            })
    };
    wait_until(|| visible().is_some());
    let dialog = visible().unwrap();
    view::check_header(dialog.upcast_ref(), Some(parent));
    assert!(named(&dialog, "lumen-inspect-working").is_none());
    dialog
}

#[track_caller]
fn click(dialog: &gtk::Dialog, id: &str) {
    let button = named(dialog, id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .downcast::<gtk::Button>()
        .unwrap();
    assert!(
        button.is_sensitive() && button.can_focus(),
        "{id} must be keyboard reachable"
    );
    button.clicked();
    pump(100);
}

#[test]
#[ignore = "scripts/test-wayland lumen_file_inspection"]
fn lumen_file_inspection() {
    use crate::lumen::tests::capture_window;
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let tmp = tempfile::tempdir_in("/case/fixture").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("profile"));
    let root = tmp.path().join("Studio");
    let work = root.join("Field notes");
    let original = work.join("Map legend.txt");
    let copy = work.join("Map legend copy.txt");
    fs::create_dir_all(&work).unwrap();
    fs::write(&original, b"abc").unwrap();
    fs::write(&copy, b"abc").unwrap();
    for index in 1..=26 {
        fs::write(
            work.join(format!("Survey {index:02}.txt")),
            vec![b'S'; index * 1000],
        )
        .unwrap();
    }
    gtk::init().unwrap();
    crate::lumen::styles();
    let browser = Browser::open(None, root.clone());
    let parent = browser.window.upgrade().unwrap();
    wait_until(|| browser.current.borrow().is_none());
    usage(&browser, root.clone());
    let chart = report(&parent, "lumen-disk-usage");
    click(&chart, "lumen-usage-row-0");
    assert!(named(&chart, "lumen-usage-row-23").is_some());
    assert!(named(&chart, "lumen-usage-row-24").is_none());
    capture_window(chart.upcast_ref(), "disk-usage");
    click(&chart, "lumen-inspect-next");
    assert!(named(&chart, "lumen-usage-row-3").is_some());
    assert!(named(&chart, "lumen-usage-row-4").is_none());
    click(&chart, "lumen-usage-up");
    assert!(named(&chart, "lumen-usage-up").is_none());
    chart.response(gtk::ResponseType::Close);
    wait_until(|| !chart.is_mapped());

    duplicates(&browser, root.clone());
    let matches = report(&parent, "lumen-duplicates");
    matches.resize(470, 390);
    pump(180);
    capture_window(matches.upcast_ref(), "duplicates");
    click(&matches, "lumen-duplicate-0");
    wait_until(|| {
        !matches.is_mapped() && browser.current.borrow().is_none() && browser.folder() == work
    });
    assert_eq!(browser.selected().as_slice(), std::slice::from_ref(&copy));

    checksum(&browser, vec![original, copy]);
    let hashes = report(&parent, "lumen-checksums");
    let input = named(&hashes, "lumen-checksum-expected")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    let verdict = named(&hashes, "lumen-checksum-verdict").unwrap();
    input.grab_focus();
    input.set_text(&"0".repeat(64));
    assert!(verdict.style_context().has_class("warning"));
    input.set_text(ABC256);
    assert!(verdict.style_context().has_class("accent"));
    assert!(!verdict.style_context().has_class("warning"));
    pump(220);
    capture_window(hashes.upcast_ref(), "checksums");
    click(&hashes, "lumen-sha256-copy");
    click(&hashes, "lumen-inspect-next");
    let next = named(&hashes, "lumen-checksum-expected")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    assert!(next.text().is_empty());
    hashes.response(gtk::ResponseType::Close);
    wait_until(|| !hashes.is_mapped());

    // A modal GtkDialog owns the grab. Cancel it while the progress view is
    // still present, then close the parent after GTK releases the grab.
    usage(&browser, work);
    let pending = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
        .find(|d| d.widget_name() == "lumen-disk-usage" && d.is_visible())
        .unwrap();
    assert!(named(&pending, "lumen-inspect-working").is_some());
    pending.response(gtk::ResponseType::Close);
    wait_until(|| !pending.is_visible());
    parent.close();
    wait_until(|| browser.closed.get());
    assert!(!gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.is_mapped() && w.widget_name() == "lumen-disk-usage"));
}
