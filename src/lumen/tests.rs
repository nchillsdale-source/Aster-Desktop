//! Render the actual GTK hierarchy in a private Wayland session. The sample
//! project, document and media all belong to this test's disposable HOME.
use super::*;
use std::{fs, time::Instant};
mod advanced;
mod associations;
mod drag_selection;
mod drive_startup;
mod file_manager;
mod glass;
mod menus;
pub(super) mod pointer;
mod tab_style;
mod view_options;
mod workbench;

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

fn ready(browser: &Browser) {
    let stop = Instant::now() + Duration::from_secs(5);
    while browser.current.borrow().is_some() {
        assert!(Instant::now() < stop, "folder load timed out");
        pump(10);
    }
    pump(150);
}

fn capture(browser: &Browser, name: &str) {
    pump(150);
    capture_window(&browser.window.upgrade().unwrap(), name);
}

/// Measure both right edges in the same coordinate space. The 4 px painted
/// slider sits inside a wider drag target, all of which belongs outside the
/// file cells. A visible but overlapping scrollbar still fails this test.
#[track_caller]
fn separate_scrollbar(scroll: &gtk::ScrolledWindow, files: &impl IsA<gtk::Widget>) {
    assert!(!scroll.is_overlay_scrolling());
    let bar = scroll.vscrollbar().unwrap();
    assert!(bar.is_mapped() && (1..=14).contains(&bar.allocated_width()));
    let (right, _) = files
        .translate_coordinates(scroll, files.allocated_width(), 0)
        .unwrap();
    let (left, _) = bar.translate_coordinates(scroll, 0, 0).unwrap();
    assert!(
        left >= right,
        "file cells end at {right}, scrollbar starts at {left}"
    );
    eprintln!(
        "File cells end at {right}, scrollbar starts at {left}, width {} px",
        bar.allocated_width()
    );
}

/// The last column ends at the cell area. Its neutral background and
/// bottom rule must continue across the space above the vertical bar.
fn continuous_header(scroll: &gtk::ScrolledWindow) {
    let bar = scroll.vscrollbar().unwrap();
    let (x, height) = bar.translate_coordinates(scroll, 0, 0).unwrap();
    assert!(bar.is_mapped() && x > 20 && height > 2);
    let mut image = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        scroll.allocated_width(),
        scroll.allocated_height(),
    )
    .unwrap();
    scroll.draw(&cairo::Context::new(&image).unwrap());
    let stride = image.stride();
    let bytes = image.data().unwrap();
    let pixel = |column: i32, row: i32| {
        let start = (row * stride + column * 4) as usize;
        &bytes[start..start + 4]
    };
    for y in [height / 2, height - 1] {
        assert_eq!(
            pixel(x - 5, y),
            pixel(x + bar.allocated_width() / 2, y),
            "header gap at y={y}"
        );
    }
}

pub(super) fn capture_window(window: &gtk::Window, name: &str) {
    window.check_resize();
    ui::capture_widget(window, &format!("lumen-{name}"));
}

fn sample() -> PathBuf {
    sample_at("/case/fixture/lumen-ui", "Northlight")
}

fn sample_at(profile: &str, project: &str) -> PathBuf {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    std::env::set_var("XDG_CONFIG_HOME", profile);
    let home = Path::new("/case/fixture/home");
    let path = home.join("Projects").join(project);
    for folder in [
        "Documents",
        "Music",
        "Pictures",
        "Videos",
        "Downloads",
        "Projects/Weather station",
        "Projects/Studio notes",
    ] {
        fs::create_dir_all(home.join(folder)).unwrap();
    }
    for dir in ["assets", "docs", "examples", "src", "tests"] {
        fs::create_dir_all(path.join(dir)).unwrap();
    }
    fs::write(
        path.join("Cargo.toml"),
        "[package]\nname = \"northlight\"\nversion = \"0.3.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(path.join("README.md"),"# Northlight\n\nAn animated landscape for Aster Desktop.\n\n## Artwork\n\nThe distant mountains and forest are drawn in layers. Change the palette to move from dusk to night.\n\n## Quick start\n\nChoose a scene in the gallery, then select Preview.\n").unwrap();
    fs::write(
        path.join("Palette.json"),
        "{\"sky\":\"#333858\",\"sun\":\"#ffe297\"}\n",
    )
    .unwrap();
    fs::write(
        path.join("Northlight.svg"),
        include_bytes!("../../assets/wallpapers/aurora.svg"),
    )
    .unwrap();
    fs::write(
        path.join("src/main.rs"),
        "fn main() { println!(\"Northlight\"); }\n",
    )
    .unwrap();
    fs::write(path.join(".settings"), "hidden").unwrap();
    let cover = path.join("Dusk on the lake.png");
    for (name, style) in [
        ("Dusk on the lake.png", crate::landscape::Wallpaper::Dusk),
        ("Midnight.png", crate::landscape::Wallpaper::Night),
    ] {
        let surface = crate::landscape::render(1200, 705, style).unwrap();
        surface
            .write_to_png(&mut fs::File::create(path.join(name)).unwrap())
            .unwrap();
    }
    let status = std::process::Command::new("/usr/bin/ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-y", "-loop", "1", "-i"])
        .arg(cover)
        .args([
            "-vf",
            "scale=560:330,zoompan=z='min(zoom+0.001,1.4)':d=1:s=480x270:fps=24",
            "-t",
            "4",
            "-an",
            "-c:v",
            "libvpx",
            "-deadline",
            "realtime",
            "-threads",
            "2",
        ])
        .arg(path.join("Lake study.webm"))
        .status()
        .unwrap();
    assert!(status.success());
    let mut registry = crate::workspaces::Registry::default();
    for name in ["Weather station", "Studio notes", project] {
        registry
            .open(&home.join("Projects").join(name), "")
            .unwrap();
    }
    registry
        .save(&crate::workspaces::Registry::default())
        .unwrap();
    path
}

pub(super) fn select(browser: &Browser, name: &str) {
    let id = browser
        .listing
        .borrow()
        .entries
        .iter()
        .position(|e| e.name == name)
        .unwrap();
    let row = gtk::TreePath::from_indicesv(&[id as i32]);
    if browser.prefs.borrow().grid {
        browser.view.icons.unselect_all();
        browser.view.icons.select_path(&row);
    } else {
        browser.view.table.selection().unselect_all();
        browser.view.table.selection().select_path(&row);
    }
    pump(680);
    assert_eq!(browser.selected(), [browser.folder().join(name)]);
}

#[test]
#[ignore = "requires the private scripts/test-wayland seat"]
fn browser_walkthrough() {
    let project = sample();
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, project.join("src"));
    ready(&browser);
    browser.toggle_bookmark();
    browser.new_tab(project.clone());
    ready(&browser);
    select(&browser, "Dusk on the lake.png");
    capture(&browser, "details");
    browser.view.grid.clicked();
    select(&browser, "Lake study.webm");
    capture(&browser, "grid");
    browser.view.list.clicked();
    select(&browser, "README.md");
    capture(&browser, "source");
    let window = browser.window.upgrade().unwrap();
    window.close();
    pump(110);
    assert!(browser.closed.get());
}

/// A real file grid with deterministic names and no thumbnail reads. All
/// sample files are inert strings, and only the disposable seat may run it.
#[test]
#[ignore = "scripts/test-wayland icon_gallery"]
fn icon_gallery() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/lumen-icons");
    // This gallery exercises the fallback artwork, even on hosts with codecs.
    thumbnail_settings::set_enabled(false).unwrap();
    gtk::init().unwrap();
    styles();
    config::save(
        "lumen",
        &Preferences {
            grid: true,
            preview: false,
            sidebar: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let examples = [
        (
            "Studio",
            "file-icons",
            [
                "Assets/",
                "Downloads/",
                "Projects/",
                "Research/",
                "Album.flac",
                "Archive.zip",
                "Aurora.png",
                "Budget.xlsx",
                "Catalog.db",
                "Concert.mid",
                "Cover.psd",
                "Demo.webm",
                "Design.svg",
                "Draft.docx",
                "Events.ics",
                "Family.jpg",
                "Field.dng",
                "Film.srt",
                "Fixture.glb",
                "Guide.pdf",
                "Inbox.eml",
                "Intro.gif",
                "Notes.txt",
                "Novel.epub",
                "Pitch.pptx",
                "Report.odt",
                "Sample.wav",
                "Source.iso",
                "Studio.otf",
                "Survey.csv",
                "Trailer.mp4",
                "Weights.gguf",
            ],
        ),
        (
            "Development",
            "code-icons",
            [
                "docs/",
                "src/",
                "tests/",
                "vendor/",
                "App.tsx",
                "Cargo.toml",
                "CHANGELOG",
                "Clock.kt",
                "Colors.css",
                "Dockerfile",
                "Editor.vue",
                "Game.lua",
                "Index.html",
                "Job.sh",
                "Kernel.cpp",
                "LICENSE",
                "Main.java",
                "Map.go",
                "Model.py",
                "Notes.ipynb",
                "Page.php",
                "Palette.json",
                "README.md",
                "Routes.rb",
                "Run.rs",
                "Schema.sql",
                "Style.scss",
                "Table.jsx",
                "Task.ts",
                "Theme.yaml",
                "Tools.js",
                "View.swift",
            ],
        ),
    ];
    for (name, screenshot, files) in examples {
        let folder = glib::home_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        for file in files {
            let path = folder.join(file);
            if file.ends_with('/') {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::write(path, "Lumen icon example").unwrap();
            }
        }
        let browser = Browser::open(None, folder);
        ready(&browser);
        let v = &browser.view;
        assert!(v.icons.is_mapped());
        assert_eq!(v.model.iter_n_children(None), files.len() as i32);
        for (index, entry) in browser.listing.borrow().entries.iter().enumerate() {
            let iter = v.model.iter_nth_child(None, index as i32).unwrap();
            let image = v.model.value(&iter, 0).get::<gdk_pixbuf::Pixbuf>().unwrap();
            assert_eq!(image.width(), 48);
            assert_ne!(entry.icon, icons::Icon::Unknown, "{}", entry.name);
        }
        capture(&browser, screenshot);
        browser.window.upgrade().unwrap().close();
        pump(120);
        assert!(browser.closed.get());
    }
}

pub(super) fn scan(folder: &Path) -> Scan {
    Scan {
        folder: folder.to_owned(),
        hidden: false,
        revealed: Vec::new(),
        order: Order::Name,
        descending: false,
        recursive: false,
        query: String::new(),
        filters: Default::default(),
        scope: None,
        week_start: 0,
    }
}

#[test]
fn directory_aliases_keep_the_display_address_and_the_physical_parent() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let mount = fixture.path().join("disk");
    let alias = fixture.path().join("bookmark");
    let folder = mount.join("docs");
    fs::create_dir_all(&folder).unwrap();
    symlink(&folder, &alias).unwrap();
    symlink(fixture.path().join("outside"), folder.join("shortcut")).unwrap();
    let listing = scan(&alias).run(&AtomicBool::new(false)).unwrap();
    let mut place = Place::at(alias.clone());
    place.resolved = listing.resolved;
    let path = &listing.entries[0].path;
    assert_eq!(path, &alias.join("shortcut"));
    assert_eq!(place.physical(path), folder.join("shortcut"));
    assert_eq!(place.physical(&alias), folder);
    assert!(place.within(&mount) && place.within(&alias));
    assert!(!place.within(&fixture.path().join("dis")));
    // Resolution is captured when listed, before the volume disappears.
    fs::remove_file(&alias).unwrap();
    assert!(place.within(&mount));
}

#[test]
fn natural_order_and_disjoint_search_results() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("project");
    let nested = root.join("nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(root.join("Frame 10.txt"), "ab").unwrap();
    fs::write(root.join("Frame 2.txt"), "abc").unwrap();
    fs::write(root.join(".Frame 3.txt"), "hidden").unwrap();
    fs::write(nested.join("Frame 24.txt"), "child").unwrap();
    fs::write(fixture.path().join("Frame 9.txt"), "external").unwrap();
    symlink(fixture.path(), root.join("loop")).unwrap();
    let cancel = AtomicBool::new(false);
    let mut plan = scan(&root);
    let names = |plan: &Scan| {
        plan.run(&cancel)
            .unwrap()
            .entries
            .into_iter()
            .map(|e| e.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&plan),
        ["nested", "Frame 2.txt", "Frame 10.txt", "loop"]
    );
    plan.query = "fRaMe .TXT".into();
    plan.order = Order::Size;
    assert_eq!(names(&plan), ["Frame 10.txt", "Frame 2.txt"]);
    plan.recursive = true;
    plan.descending = true;
    assert_eq!(
        names(&plan),
        ["Frame 24.txt", "Frame 2.txt", "Frame 10.txt"]
    );
    plan.hidden = true;
    assert_eq!(names(&plan).first().unwrap(), ".Frame 3.txt");
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        plan.run(&cancel).unwrap_err().kind(),
        std::io::ErrorKind::Interrupted
    );
}

#[test]
fn displayed_names_never_replace_original_paths() {
    use std::os::unix::ffi::OsStrExt;
    let fixture = tempfile::tempdir().unwrap();
    let file = fixture
        .path()
        .join(std::ffi::OsStr::from_bytes(b"a\n\xff\xE2\x80\xAE.txt"));
    fs::write(&file, "content").unwrap();
    let list = scan(fixture.path()).run(&AtomicBool::new(false)).unwrap();
    assert_eq!(list.entries[0].path, file);
    assert_eq!(list.entries[0].name, "a���.txt");
    assert_eq!(
        model::location("a/../b", fixture.path()),
        fixture.path().join("b")
    );
    assert_eq!(
        model::location("~/data", fixture.path()),
        glib::home_dir().join("data")
    );
    assert_eq!(
        model::location("/../tmp", fixture.path()),
        Path::new("/tmp")
    );
}

#[test]
fn display_and_name_validation_agree_on_hidden_controls() {
    for control in [
        '\n', '\u{0085}', '\u{061c}', '\u{200e}', '\u{200f}', '\u{2028}', '\u{202e}', '\u{2066}',
        '\u{2069}',
    ] {
        let name = format!("report{control}.txt");
        assert_eq!(display(Path::new(&name)), "report�.txt");
        assert!(operations::name_error(&name).is_some());
    }
    let text = "תמונה #1 – 写真.png";
    assert_eq!(display(Path::new(text)), text);
    assert!(operations::name_error(text).is_none());
}

#[test]
fn addresses_and_type_hints_do_not_open_files_or_drop_hosts() {
    use std::os::unix::ffi::OsStrExt;
    assert_eq!(
        model::local_uri("file://localhost/").unwrap(),
        Path::new("/")
    );
    assert_eq!(
        model::local_uri("file:///tmp/a%FF")
            .unwrap()
            .as_os_str()
            .as_bytes(),
        b"/tmp/a\xff"
    );
    for uri in [
        "file://elsewhere/tmp/item",
        "file:///%2e%2e/item",
        "file:///tmp/a%00b",
        "file:///tmp/#fragment",
    ] {
        assert_eq!(model::local_uri(uri), None);
    }
    // A nonexistent path still has a type hint. Using the empty-byte
    // overload would label an ambiguous name as an empty document.
    assert_eq!(
        model::file_type(Path::new("/no-such/demo.png")),
        "image/png"
    );
    assert_ne!(
        model::file_type(Path::new("/no-such/demo.md")),
        "application/x-zerosize"
    );
}

#[test]
fn tab_history_is_bounded_and_keeps_each_place() {
    let mut tab = Tab::new("/".into());
    for i in 0..100 {
        let mut place = Place::at(PathBuf::from(format!("/{i}")));
        place.page = i;
        place.query = i.to_string();
        tab.go(place);
    }
    assert_eq!(tab.back.len(), 80);
    assert!(tab.step(false));
    assert_eq!(tab.place.page, 98);
    assert_eq!(tab.place.query, "98");
    assert!(tab.step(true));
    assert_eq!(tab.place.folder, Path::new("/99"));
    assert!(tab.step(false));
    tab.go(Place::at("/elsewhere".into()));
    assert!(!tab.step(true));
    assert_eq!(tab.place.folder, Path::new("/elsewhere"));
}

pub(super) fn named(parent: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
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

/// Exercise the actual permanent action only in a fresh XDG directory
/// inside the disposable compositor. Never use a developer's home bin.
#[test]
#[ignore = "scripts/test-wayland lumen::tests::empty_recycle_bin"]
fn empty_recycle_bin() {
    use gdk::{keys::constants as key, ModifierType as M};
    use gtk::ResponseType;
    use std::env;
    for (key, expected) in [
        ("ASTER_PRIVATE_TRAY_TEST", "1"),
        ("HOME", "/case/fixture/home"),
        ("XDG_DATA_HOME", "/case/fixture/data"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(
            env::var(key).as_deref(),
            Ok(expected),
            "use scripts/test-wayland"
        );
    }
    let data = tempfile::tempdir_in("/case/fixture/home").unwrap();
    env::set_var("XDG_DATA_HOME", data.path());
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/lumen-empty-bin");
    gtk::init().unwrap();
    styles();
    let bin = data.path().join("Trash/files");
    assert_eq!(operations::trash_root(), bin);
    let folder = data.path().join("Documents");
    let original = folder.join("note.txt");
    fs::create_dir_all(&folder).unwrap();
    fs::write(&original, "Keep me").unwrap();
    fs::create_dir_all(bin.join("Photos")).unwrap();
    fs::write(bin.join("Photos/sample.jpg"), "sample").unwrap();
    fs::write(bin.join("note.txt"), "Discard me").unwrap();
    fs::write(bin.join(".hidden"), "hidden").unwrap();

    // Prime the first configure. A floating compositor may retain its
    // original size after a programmatic resize of an already mapped window.
    config::save(
        "lumen",
        &Preferences {
            width: 530,
            height: 380,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, folder.clone());
    let window = browser.window.upgrade().unwrap();
    let action = &browser.view.empty_bin;
    let finish = || {
        let stop = Instant::now() + Duration::from_secs(6);
        while browser.operations.busy() {
            assert!(Instant::now() < stop, "empty-bin operation timed out");
            pump(10);
        }
        ready(&browser);
    };
    let confirm = || {
        let stop = Instant::now() + Duration::from_secs(6);
        loop {
            if let Some(dialog) = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
                .find(|d| d.is_mapped() && d.widget_name() == "lumen-empty-confirm")
            {
                pump(130);
                view::check_header(dialog.upcast_ref(), Some(&window));
                assert!(browser.operations.busy());
                assert!(!browser.operations.widget().is_visible());
                let cancel = dialog.widget_for_response(ResponseType::Cancel).unwrap();
                assert_eq!(dialog.default_widget().as_ref(), Some(&cancel));
                assert!(cancel.is_focus());
                let question = dialog.accessible().unwrap().description().unwrap();
                assert!(question.contains("all 3 items") && question.contains("cannot be undone"));
                return dialog;
            }
            assert!(Instant::now() < stop, "missing bin confirmation");
            pump(10);
        }
    };
    let menu = || {
        pump(180);
        window
            .focused_widget()
            .unwrap()
            .ancestor(gtk::Popover::static_type())
            .unwrap()
            .downcast::<gtk::Popover>()
            .unwrap()
    };
    let command = |menu: &gtk::Popover| {
        named(menu, "lumen-menu-empty-bin")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
    };

    ready(&browser);
    assert!(browser.compact.get());
    assert!(!action.is_visible());
    browser.act(actions::Action::EmptyBin);
    assert!(!browser.operations.busy());
    assert!(browser.key(key::F10, M::empty()));
    let ordinary_menu = menu();
    assert!(named(&ordinary_menu, "lumen-menu-empty-bin").is_none());
    ordinary_menu.popdown();
    pump(210);

    browser.change(bin.clone());
    ready(&browser);
    assert!(action.is_mapped() && action.is_sensitive());
    assert_eq!(action.label().as_deref(), Some("Empty Recycle Bin…"));
    assert!(action.allocated_height() >= 34);
    let (left, _) = action.translate_coordinates(&window, 0, 0).unwrap();
    assert!(left >= 0 && left + action.allocated_width() <= window.allocated_width());
    select(&browser, "note.txt");
    // Reproduce the warning in a real selection. The status label must
    // stay transparent so GTK cannot paint an inset strip over the bar.
    assert!(browser.key(key::c, M::CONTROL_MASK));
    assert_eq!(
        browser.view.message.text().as_str(),
        "Restore items before using them outside the Recycle Bin."
    );
    assert!(!browser.view.message.style_context().has_class("warning"));
    assert!(browser.view.notice.is_visible());
    capture(&browser, "bin-restore-warning");
    assert!(browser.key(key::Escape, M::empty()));
    assert!(!browser.view.notice.is_visible());
    assert!(browser.key(key::Delete, M::empty()));
    assert!(browser.view.message.text().contains("Empty Recycle Bin…"));
    assert!(!browser.view.message.style_context().has_class("warning"));
    assert!(!browser.operations.busy());
    capture(&browser, "bin-notice");

    // Selection does not narrow the scope. Enter on the default button
    // cancels the operation without touching the selection or any files.
    assert!(browser.key(key::F10, M::empty()));
    let global = menu();
    command(&global).clicked();
    let prompt = confirm();
    assert!(!action.is_sensitive());
    capture_window(prompt.upcast_ref(), "bin-confirm");
    assert!(prompt.activate_default());
    finish();
    assert!(!browser.operations.widget().is_visible());
    assert_eq!(browser.selected(), [bin.join("note.txt")]);
    assert_eq!(fs::read_dir(&bin).unwrap().count(), 3);

    // The worker cannot post an old question after a trip to another
    // folder, even if the same location is active again at delivery.
    action.clicked();
    browser.change(folder.clone());
    browser.change(bin.clone());
    finish();
    assert_eq!(fs::read_dir(&bin).unwrap().count(), 3);

    browser.find();
    browser.view.search.set_text("no matches");
    browser.filter();
    ready(&browser);
    assert!(browser.listing.borrow().entries.is_empty());
    assert!(action.is_sensitive());
    browser.menu(&browser.view.empty_area, None, false);
    let context = menu();
    command(&context).clicked();
    confirm().response(ResponseType::Cancel);
    finish();

    action.grab_focus();
    assert!(window.activate_focus());
    confirm().response(ResponseType::Accept);
    finish();
    assert_eq!(fs::read_dir(&bin).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(&original).unwrap(), "Keep me");
    assert!(browser.view.empty_area.is_focus());
    assert!(action.is_mapped() && !action.is_sensitive());
    browser.end_search();
    ready(&browser);
    assert_eq!(browser.view.empty.text(), "The Recycle Bin is empty.");
    capture(&browser, "bin-empty");
    browser.menu(&browser.view.empty_area, None, false);
    let empty_menu = menu();
    assert!(!command(&empty_menu).is_sensitive());
    empty_menu.popdown();
    pump(210);
    browser.change(folder);
    ready(&browser);
    assert!(!action.is_visible());
    window.close();
}

/// Exercise tab history without a selection, both empty models, live refresh,
/// a changed preview, and teardown while a worker still has a result pending.
#[test]
#[ignore = "requires the private scripts/test-wayland seat"]
fn browser_navigation() {
    use gdk::{keys::constants as key, ModifierType as M};
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    std::env::set_var("XDG_CONFIG_HOME", "/case/fixture/lumen-navigation");
    let fixture = tempfile::tempdir_in(glib::home_dir()).unwrap();
    let folder = fixture.path();
    let empty = folder.join("empty");
    fs::create_dir(&empty).unwrap();
    for i in 1..=440 {
        fs::write(folder.join(format!("note {i}.txt")), "Original").unwrap();
    }
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, folder.to_owned());
    let window = browser.window.upgrade().unwrap();
    ready(&browser);
    assert_eq!(browser.listing.borrow().entries.len(), 441);
    // Ctrl+Alt+N belongs to the nested system tray. The alternative
    // binding opens the same cancellable New file dialog on both seats.
    assert!(browser.key(key::f, M::CONTROL_MASK | M::SHIFT_MASK));
    pump(150);
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
        .find(|d| {
            d.is_mapped()
                && d.widget_name() == "lumen-new-file"
                && d.transient_for().as_ref() == Some(&window)
        })
        .expect("New file dialog");
    assert_eq!(
        dialog.accessible().unwrap().name().as_deref(),
        Some("New File")
    );
    let field = named(&dialog, "lumen-name").expect("editable file name");
    assert_eq!(
        field.accessible().unwrap().name().as_deref(),
        Some("File Name")
    );
    dialog.response(gtk::ResponseType::Cancel);
    pump(90);
    assert_eq!(browser.listing.borrow().entries.len(), 441);
    browser.page_by(true);
    assert!(browser.selected().is_empty());
    browser.new_tab(empty);
    ready(&browser);
    assert_eq!(browser.view.empty.text(), "This folder is empty");
    assert!(browser.selected().is_empty());
    browser.edit_location();
    assert_eq!(
        browser
            .view
            .location
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("Folder Path")
    );
    assert!(browser.key(key::Escape, M::empty()));
    assert!(browser.view.empty_area.is_mapped());
    assert!(browser.view.empty_area.is_focus());
    browser.view.grid.clicked();
    assert!(browser.view.empty_area.is_focus());
    assert!(browser.selected().is_empty());
    browser.view.list.clicked();
    browser.switch(0);
    ready(&browser);
    assert!(
        browser.view.table.is_focus(),
        "focus follows the active tab"
    );
    assert_eq!(browser.page.get(), 1);
    assert_eq!(browser.view.model.iter_n_children(None), 41);
    let second = browser.view.tabs.children().remove(1);
    let close = named(&second, "lumen-close-tab").unwrap();
    assert_eq!(
        close.accessible().unwrap().name().as_deref(),
        Some("Close Tab 2, empty")
    );
    close.grab_focus();
    assert!(close.is_focus());
    browser.close_tab(1);
    assert!(browser.view.table.is_focus());
    browser.page_by(false);
    browser.find();
    browser.view.search.set_text("no-match-here");
    browser.filter();
    ready(&browser);
    assert_eq!(browser.view.empty.text(), "No matching files");
    assert!(browser.selected().is_empty());
    assert!(
        browser.view.search.is_focus(),
        "the scan must not interrupt typing"
    );
    browser.end_search();
    ready(&browser);
    assert!(
        browser.view.table.is_focus(),
        "focus follows the restored listing"
    );
    // A successful query also swaps in the temporary loading view on
    // Escape. Test the other presentation and moving away during a scan.
    browser.view.grid.clicked();
    browser.find();
    browser.view.search.set_text("note 431.txt");
    browser.filter();
    ready(&browser);
    assert!(browser.view.search.is_focus());
    assert_eq!(browser.listing.borrow().entries.len(), 1);
    browser.end_search();
    ready(&browser);
    assert!(browser.view.icons.is_focus());
    assert!(browser.selected().is_empty(), "a cursor is not a selection");
    browser.find();
    browser.view.search.set_text("note 2.txt");
    browser.filter();
    browser.end_search();
    browser.edit_location();
    ready(&browser);
    assert!(
        browser.view.location.is_focus(),
        "leave the new focus alone"
    );
    assert!(browser.key(key::Escape, M::empty()));
    browser.view.list.clicked();
    assert!(browser.view.table.is_focus());
    // Simulate selecting a different file while the old rows remain on
    // screen during a refresh, before the queued worker result can land.
    browser.refresh();
    select(&browser, "note 2.txt");
    let preview = || {
        named(&browser.preview.root, "lumen-preview-text")
            .unwrap()
            .downcast::<gtk::TextView>()
            .unwrap()
    };
    let text = || {
        let buffer = preview().buffer().unwrap();
        let (a, b) = buffer.bounds();
        buffer.text(&a, &b, false).unwrap().to_string()
    };
    assert_eq!(text(), "Original");
    preview().grab_focus();
    assert!(!browser.key(key::c, M::CONTROL_MASK));
    assert!(!browser.key(key::Delete, M::empty()));
    fs::write(folder.join("note 2.txt"), "Changed in place").unwrap();
    let stop = Instant::now() + Duration::from_secs(5);
    loop {
        pump(60);
        if named(&browser.preview.root, "lumen-preview-text").is_some()
            && text() == "Changed in place"
        {
            break;
        }
        assert!(Instant::now() < stop, "changed preview was not refreshed");
    }
    let kept = preview();
    fs::write(folder.join("note 1.txt"), "Unrelated change").unwrap();
    pump(600);
    ready(&browser);
    assert_eq!(preview(), kept, "other changes must not restart a preview");
    let original_size = window.size();
    window.resize(710, 520);
    pump(330);
    // A compositor can retain its original configure after a programmatic
    // resize. COSMIC in particular may do this for a floating window. Keep
    // the live-resize test wherever possible, otherwise check the same
    // compact layout and selection after restoring a saved window size.
    let (browser, window) = if window.size() == original_size
        && std::env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic")
    {
        window.close();
        pump(180);
        assert!(browser.closed.get());
        let prefs = Preferences {
            width: 710,
            height: 520,
            ..Preferences::load()
        };
        config::save("lumen", &prefs).unwrap();
        let compact = Browser::open(None, folder.to_owned());
        let window = compact.window.upgrade().unwrap();
        ready(&compact);
        select(&compact, "note 2.txt");
        (compact, window)
    } else {
        (browser, window)
    };
    let (width, height) = window.size();
    assert!(
        browser.compact.get(),
        "compact layout unavailable at {width} x {height}"
    );
    assert!(!browser.preview.root.is_visible());
    // Both views keep their full scrollbar hit area outside the file cells.
    capture(&browser, "compact");
    separate_scrollbar(&browser.view.details, &browser.view.table);
    browser.view.grid.clicked();
    capture(&browser, "compact-grid");
    separate_scrollbar(&browser.view.tiles, &browser.view.icons);
    browser.view.list.clicked();
    pump(150);
    browser.view.preview.clicked();
    assert!(browser.preview.root.is_visible());
    assert!(!browser.view.sidebar.is_visible());
    assert!(browser.selected().len() == 1);
    capture(&browser, "compact-preview");
    separate_scrollbar(&browser.view.details, &browser.view.table);
    browser.scan();
    window.close();
    pump(180);
    assert!(browser.closed.get());
    assert!(browser.current.borrow().is_none());
    assert!(browser.monitor.borrow().is_none());
    let saved = Preferences::load();
    assert_eq!((saved.width, saved.height), (width, height));
}

mod preview_width;

#[test]
#[ignore = "scripts/test-wayland [--cosmic] lumen_column_alignment"]
fn lumen_column_alignment() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let folder = tempfile::tempdir_in("/case/fixture").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", folder.path().join("profile"));
    gtk::init().unwrap();
    styles();
    fs::write(folder.path().join("welcome.txt"), "Column layout fixture").unwrap();
    for n in 0..26 {
        fs::write(folder.path().join(format!("Report {n:02}.txt")), "Sample").unwrap();
    }
    config::save(
        "lumen",
        &Preferences {
            width: 760,
            height: 520,
            sidebar: false,
            preview: false,
            grid: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, folder.path().to_owned());
    ready(&browser);
    for sidebar in [false, true, false, true] {
        if browser.view.sidebar.is_visible() != sidebar {
            browser.view.toggle.clicked();
            pump(230);
        }
        let table = &browser.view.table;
        continuous_header(&browser.view.details);
        let visible = table
            .columns()
            .into_iter()
            .filter(|c| c.is_visible())
            .collect::<Vec<_>>();
        assert_eq!(visible.len(), if sidebar { 3 } else { 4 });
        if sidebar {
            capture(&browser, "columns-compact");
        }
        let mut edge = 0;
        for column in visible {
            assert_eq!(
                column.x_offset(),
                edge,
                "Header offset for {:?}",
                column.title()
            );
            edge += column.width();
        }
        assert_eq!(
            edge,
            table.allocated_width(),
            "Last column should reach the right edge"
        );
    }
    browser.window.upgrade().unwrap().close();
    pump(50);
}

#[test]
#[ignore = "scripts/test-wayland [--cosmic] lumen_accessibility"]
fn lumen_accessibility() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let fixture = tempfile::tempdir_in("/case/fixture").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("profile"));
    let files = fixture.path().join("Reading samples");
    fs::create_dir_all(&files).unwrap();
    fs::write(
        files.join("Text sample.txt"),
        "Settings changes keep the divider in place.",
    )
    .unwrap();
    fs::write(files.join("Project.toml"), "[project]\nname='aster'\n").unwrap();
    gtk::init().unwrap();
    let dir = config::directory();
    assert!(!dir.exists(), "start with a new Lumen profile");
    styles();
    assert!(dir.is_dir(), "the file watch needs an existing parent");
    assert!(!dir.join("accessibility.json").exists());
    let prefs = Preferences {
        width: 1090,
        height: 580,
        preview: true,
        grid: false,
        ..Preferences::default()
    };
    config::save("lumen", &prefs).unwrap();
    let browser = Browser::open(None, files);
    ready(&browser);
    select(&browser, "Text sample.txt");
    let width = browser.preview.root.allocated_width();
    let size = || {
        browser
            .view
            .table
            .pango_context()
            .font_description()
            .unwrap()
            .size()
    };
    let base = size();
    let change = |large: bool| {
        let text = if large { "larger" } else { "standard" };
        config::save(
            "accessibility",
            &serde_json::json!({"size":text,"contrast":large,"reduce_motion":large}),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while crate::accessibility::reduce_motion() != large {
            assert!(
                Instant::now() < deadline,
                "Lumen missed the atomic preference replacement"
            );
            pump(30);
        }
        pump(220);
        assert_eq!(width, browser.preview.root.allocated_width());
    };
    change(true);
    assert!(size() > base);
    tab_style::pane_glyphs(&browser);
    capture(&browser, "high-contrast");
    change(false);
    assert_eq!(base, size());
    browser.window.upgrade().unwrap().close();
    pump(45);
}

#[test]
#[ignore = "requires scripts/test-wayland"]
fn compact_restore_minimum() {
    let project = sample();
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, project);
    ready(&browser);
    let window = browser.window.upgrade().unwrap();
    let normal = browser.view.root.allocated_width();
    let preview = &browser.preview.root;
    let saved = browser.prefs.borrow().preview_width;
    assert!(normal >= 790 && preview.is_visible());
    // This is the minimum GTK advertises before the compositor sends the
    // next configure. The wide layout used to require 680 px, blocking a
    // 554 px snap even though dragging to that width worked.
    assert!(browser.view.root.preferred_width().0 <= 530);
    assert!(window.preferred_width().0 <= 554);
    browser.layout(554);
    assert!(!preview.is_visible() && browser.view.sidebar.is_visible());
    browser.layout(normal);
    pump(150);
    assert!(preview.is_visible());
    assert_eq!(preview.allocated_width(), saved);
    assert_eq!(browser.prefs.borrow().preview_width, saved);
    window.close();
}
