//! Exercise the real visible range, list model, decoder and Settings file
//! monitor on a private Wayland seat. All images are disposable fixtures.
use super::*;
use crate::lumen::{styles, Preferences};
use std::{fs, path::Path, time::Instant};

#[track_caller]
fn until(ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready() {
        assert!(Instant::now() < deadline, "thumbnail update timed out");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn toggle(root: &gtk::Widget) -> Option<gtk::CheckButton> {
    if root.widget_name() == "settings-lumen-thumbnails" {
        return root.clone().downcast().ok();
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(toggle)
}

fn png(path: &Path, portrait: bool, rgb: (f64, f64, f64)) {
    let (w, h) = if portrait { (96, 192) } else { (192, 96) };
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
    cr.paint().unwrap();
    image
        .write_to_png(&mut fs::File::create(path).unwrap())
        .unwrap();
}

/// The cell renderer reads column zero. Checking just the worker's return
/// value would miss stale updates, clipping and a wrong list/grid size.
fn icon(browser: &Browser, path: &Path) -> Pixbuf {
    let listing = browser.listing.borrow();
    let row = listing.entries.iter().position(|e| e.path == path).unwrap();
    let model = &browser.view.model;
    let iter = model.iter_nth_child(None, row as i32).unwrap();
    model.value(&iter, 0).get::<Pixbuf>().unwrap()
}

fn fallback(browser: &Browser, path: &Path) {
    let listing = browser.listing.borrow();
    let entry = listing.entries.iter().find(|e| e.path == path).unwrap();
    let size = browser.views.get().size();
    let original = browser.icons.borrow_mut().get(entry.icon, size).unwrap();
    assert_eq!(
        icon(browser, path),
        original,
        "expected type icon for {path:?}"
    );
}

#[track_caller]
fn frame(image: &Pixbuf, edge: i32, portrait: bool, color: [u8; 3]) {
    assert_eq!(
        (image.width(), image.height(), image.n_channels()),
        (edge, edge, 4)
    );
    let bytes = image.read_pixel_bytes();
    let mid = edge / 2;
    let at = |x: i32, y: i32| (y * image.rowstride() + x * 4) as usize;
    let center = at(mid, mid);
    assert_eq!(&bytes[center..center + 3], &color);
    // A 2:1 image must span the long axis. Allow one blended pixel at
    // either edge of the short axis after the second scale to list size.
    let solid = |x, y| bytes[at(x, y) + 3] > 127;
    let horizontal = (0..edge).filter(|&x| solid(x, mid)).count() as i32;
    let vertical = (0..edge).filter(|&y| solid(mid, y)).count() as i32;
    let (short, long) = if portrait {
        (horizontal, vertical)
    } else {
        (vertical, horizontal)
    };
    assert_eq!(long, edge);
    assert!((short - mid).abs() <= 1);
    assert!(!solid(1, 1) && !solid(edge - 2, edge - 2));
}

#[test]
#[ignore = "scripts/test-wayland thumbnail_lifecycle"]
fn thumbnail_lifecycle() {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(std::env::var("GDK_BACKEND").as_deref(), Ok("wayland"));
    let fixture = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("config"));
    let gallery = fixture.path().join("Gallery");
    let pending = fixture.path().join("Pending");
    let last = fixture.path().join("Last");
    for folder in [&gallery, &pending, &last] {
        fs::create_dir(folder).unwrap();
    }
    let wide = gallery.join("A.png");
    let tall = gallery.join("B.png");
    let broken = gallery.join("C.png");
    let far = gallery.join("Z.png");
    png(&wide, false, (1., 0., 0.));
    png(&tall, true, (0., 1., 0.));
    fs::write(&broken, b"invalid PNG").unwrap();
    for n in 0..96 {
        fs::write(gallery.join(format!("Note-{n}.txt")), b"text").unwrap();
    }
    png(&far, true, (0., 0., 1.));
    let stale = pending.join("A.png");
    let queued = pending.join("B.png");
    png(&stale, false, (1., 0., 0.));
    png(&queued, true, (0., 0., 1.));
    let plain = last.join("A.txt");
    fs::write(&plain, b"no image").unwrap();
    let fresh = last.join("B.png");
    png(&fresh, false, (0., 1., 0.));

    gtk::init().unwrap();
    styles();
    crate::config::save(
        "lumen",
        &Preferences {
            width: 860,
            height: 550,
            preview: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, gallery.clone());
    let state = &browser.thumbnails;
    let cached = |path: &Path| state.cache.borrow().iter().any(|item| item.path == path);
    let idle = || {
        browser.current.borrow().is_none() && !state.busy.get() && state.delay.borrow().is_none()
    };
    until(|| idle() && cached(&broken) && cached(&wide) && cached(&tall));
    assert!(browser.view.table.is_mapped());
    frame(&icon(&browser, &wide), 22, false, [255, 0, 0]);
    frame(&icon(&browser, &tall), 22, true, [0, 255, 0]);
    fallback(&browser, &broken);
    fallback(&browser, &far);
    assert!(!cached(&far));
    browser.view.reload.clicked();
    assert!(!cached(&broken), "manual refresh retries a failed decoder");
    assert!(cached(&wide), "a successful image stays in memory");
    until(|| idle() && cached(&broken));
    fallback(&browser, &broken);

    browser.view.grid.clicked();
    until(|| browser.view.icons.is_mapped() && state.visited.borrow().contains(&2));
    frame(&icon(&browser, &wide), 48, false, [255, 0, 0]);
    frame(&icon(&browser, &tall), 48, true, [0, 255, 0]);
    fallback(&browser, &broken);
    assert!(!cached(&far));

    // The folder monitor must invalidate an old stamp even when the writer
    // keeps both the name and inode. No explicit refresh or new tab here.
    let before = Stamp::new(&fs::metadata(&wide).unwrap());
    png(&wide, false, (0., 0., 1.));
    let after = Stamp::new(&fs::metadata(&wide).unwrap());
    assert_eq!(before.id, after.id);
    assert_ne!(before, after);
    until(|| {
        idle()
            && state
                .cache
                .borrow()
                .iter()
                .any(|item| item.path == wide && item.stamp == after)
    });
    frame(&icon(&browser, &wide), 48, false, [0, 0, 255]);
    let scroll = browser.view.tiles.vadjustment();
    assert!(scroll.upper() > scroll.page_size());
    scroll.set_value(scroll.upper() - scroll.page_size());
    until(|| idle() && cached(&far));
    frame(&icon(&browser, &far), 48, true, [0, 0, 255]);
    // The small source cache can still contain these files. Check the
    // model itself to catch pixbufs accidentally retained for a whole page.
    assert!(cached(&wide) && cached(&tall));
    fallback(&browser, &wide);
    fallback(&browser, &tall);
    assert!(!state.visited.borrow().contains(&0));
    assert!(
        state.visited.borrow().contains(&2),
        "keep failed rows visited"
    );
    scroll.set_value(0.);
    until(|| idle() && state.displayed.borrow().contains(&0));
    frame(&icon(&browser, &wide), 48, false, [0, 0, 255]);
    frame(&icon(&browser, &tall), 48, true, [0, 255, 0]);
    fallback(&browser, &broken);
    fallback(&browser, &far);

    // Drive the actual Settings control, not the browser's receiver. A
    // disable must clear both cached pictures and queued work in Lumen.
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    let panel = thumbnail_settings::panel();
    let toggle = toggle(&panel).unwrap();
    settings.add(&panel);
    settings.show_all();
    until(|| toggle.is_mapped() && toggle.is_active());
    browser.change(pending);
    until(|| cached(&stale) && state.busy.get());
    // Icons was selected for Gallery alone. A new folder starts in
    // Details and must not inherit a 48px image from the previous grid.
    assert!(browser.view.table.is_mapped());
    frame(&icon(&browser, &stale), 22, false, [255, 0, 0]);
    let job = state.cancel.borrow().clone();
    toggle.set_active(false);
    until(|| idle() && !state.enabled());
    assert!(job.stopped() && state.cache.borrow().is_empty());
    fallback(&browser, &stale);
    fallback(&browser, &queued);

    // The previous job and the text file in the final folder share row
    // zero. Neither that job nor the intermediate scan may paint it.
    toggle.set_active(true);
    until(|| state.enabled() && state.busy.get());
    let job = state.cancel.borrow().clone();
    browser.change(gallery);
    browser.change(last);
    assert!(job.stopped());
    until(|| idle() && cached(&fresh));
    assert!(!cached(&stale));
    fallback(&browser, &plain);
    assert!(browser.view.table.is_mapped());
    frame(&icon(&browser, &fresh), 22, false, [0, 255, 0]);
    settings.close();
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}

#[test]
#[ignore = "scripts/test-wayland [--nested] thumbnail_cache_reuse"]
fn thumbnail_cache_reuse() {
    use crate::lumen::views::{Change, Mode};
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let fixture = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("config"));
    let gallery = fixture.path().join("Photos");
    fs::create_dir(&gallery).unwrap();
    let photo = |row: usize| gallery.join(format!("{row:03}.png"));
    png(&photo(0), false, (1., 0., 0.));
    let image = fs::read(photo(0)).unwrap();
    // A single extra visible item once turned every hit into a miss. The
    // worker looking up row zero evicted row one, row one evicted two, etc.
    for row in 1..=CACHE_LIMIT {
        fs::write(photo(row), &image).unwrap();
    }

    gtk::init().unwrap();
    styles();
    crate::config::save(
        "lumen",
        &Preferences {
            width: 1000,
            height: 600,
            sidebar: false,
            preview: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, gallery.clone());
    browser.change_view(Change::Layout(Mode::Compact));
    let state = &browser.thumbnails;
    let settle = || {
        until(|| {
            browser.current.borrow().is_none()
                && state.delay.borrow().is_none()
                && !state.busy.get()
                && state.displayed.borrow().len() == CACHE_LIMIT + 1
        });
        assert_eq!(state.cache.borrow().len(), CACHE_LIMIT);
    };
    settle();
    let sources: Vec<_> = state
        .cache
        .borrow()
        .iter()
        .map(|item| item.picture.as_ref().unwrap().downgrade())
        .collect();
    browser.change_view(Change::Size(0));
    settle();
    assert_eq!(
        sources
            .iter()
            .filter(|item| item.upgrade().is_some())
            .count(),
        CACHE_LIMIT - 1,
        "one visible miss should replace only one decoded frame"
    );
    frame(&icon(&browser, &photo(0)), 16, false, [255, 0, 0]);
    frame(&icon(&browser, &photo(CACHE_LIMIT)), 16, false, [255, 0, 0]);
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}

#[test]
#[ignore = "scripts/test-wayland [--nested] thumbnail_gallery_retention"]
fn thumbnail_gallery_retention() {
    use crate::lumen::views::{Change, Mode};
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let fixture = tempfile::tempdir_in("/case/fixture/home").unwrap();
    std::env::set_var("XDG_CONFIG_HOME", fixture.path().join("config"));
    let gallery = fixture.path().join("Gallery");
    fs::create_dir(&gallery).unwrap();
    let photo = |row: usize| gallery.join(format!("{row:03}.png"));
    png(&photo(0), false, (1., 0., 0.));
    let image = fs::read(photo(0)).unwrap();
    for row in 1..PAGE {
        fs::write(photo(row), &image).unwrap();
    }

    gtk::init().unwrap();
    styles();
    crate::config::save(
        "lumen",
        &Preferences {
            width: 780,
            height: 510,
            preview: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let browser = Browser::open(None, gallery.clone());
    browser.change_view(Change::Layout(Mode::Gallery));
    browser.change_view(Change::Size(3));
    let state = &browser.thumbnails;
    let scroll = browser.view.tiles.vadjustment();
    let settle = || {
        until(|| {
            !state.busy.get()
                && state.delay.borrow().is_none()
                && browser
                    .visible_rows()
                    .is_some_and(|mut rows| rows.all(|row| state.displayed.borrow().contains(&row)))
        });
        let rows = browser.visible_rows().unwrap();
        assert!(state.displayed.borrow().len() <= rows.count() + 2 * ROW_MARGIN as usize);
        assert!(state.cache.borrow().len() <= CACHE_LIMIT);
    };
    until(|| browser.current.borrow().is_none() && state.displayed.borrow().contains(&0));
    settle();
    let original = icon(&browser, &photo(0)).downgrade();
    frame(&original.upgrade().unwrap(), 96, false, [255, 0, 0]);
    assert!(scroll.upper() > scroll.page_size());
    for fraction in [0.25, 0.5, 0.75, 1.] {
        scroll.set_value(fraction * (scroll.upper() - scroll.page_size()));
        settle();
    }
    fallback(&browser, &photo(0));
    frame(&icon(&browser, &photo(PAGE - 1)), 96, false, [255, 0, 0]);

    // The source may still be in the cache on a small screen. Simulate
    // pressure there and check that a cold revisit decodes a fresh frame.
    state.cache.borrow_mut().clear();
    assert!(
        original.upgrade().is_none(),
        "offscreen pixbuf still retained"
    );
    scroll.set_value(0.);
    settle();
    frame(&icon(&browser, &photo(0)), 96, false, [255, 0, 0]);
    fallback(&browser, &photo(PAGE - 1));
    let changes = Rc::new(Cell::new(0));
    browser
        .view
        .model
        .connect_row_changed(glib::clone!(@strong changes => move |_,_,_| {
            changes.set(changes.get()+1);
        }));
    let ready = Instant::now() + Duration::from_millis(210);
    until(|| Instant::now() >= ready);
    assert_eq!(changes.get(), 0, "idle viewport repainted");
    browser.window.upgrade().unwrap().close();
    until(|| browser.closed.get());
}
