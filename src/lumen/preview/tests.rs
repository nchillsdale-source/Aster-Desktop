//! Run the filesystem and pixel tests with `./dev cargo test lumen::preview`.
//! `scripts/test-wayland lumen::preview` also exercises the real GTK controls
//! and nested Bubblewrap helpers. It needs FFmpeg with ffprobe, the seekable
//! fd protocol, SVG decoding, VP8 encoding, lavfi and Poppler's pdftoppm. All inputs are
//! generated inside the private session. No audio server is contacted.
use super::*;
use std::{
    env,
    fs::{self, File},
    io::Read,
    os::unix::fs::symlink,
    time::Instant,
};

#[test]
fn strict_pixels_preserve_binary_whitespace_and_reject_bad_sizes() {
    let mut stream = &b"P6\n1 1\n255\n \n#P6\n1 1\n255\nxyz"[..];
    for expected in [b" \n#", b"xyz"] {
        let frame = decode::Pixels::next(&mut stream).unwrap().unwrap();
        assert_eq!(frame.data, expected);
    }
    assert!(decode::Pixels::next(&mut stream).unwrap().is_none());
    for invalid in [
        &b"P6\n641 1\n255\n"[..],
        b"P6\n1 -1\n255\n",
        b"P6\n0 1\n255\n",
        b"P6\n1 1\n255\ntr",
        b"P7\nENDHDR\n",
        &[b'a'; 161],
    ] {
        assert!(decode::Pixels::next(&mut &invalid[..]).is_err());
    }
}

#[test]
fn excerpts_handle_unicode_boundaries_binary_files_and_many_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    for (body, expected) in [
        ("x".repeat(32767) + "🌊", "x".repeat(32767)),
        ("line\n".repeat(402), "line\n".repeat(400)),
    ] {
        fs::write(&path, body).unwrap();
        let item = inspect::load(&path, &Cancel::default()).unwrap();
        assert!(matches!(item.visual, Visual::Text(text) if text == expected));
        assert!(item.note.is_some());
    }
    fs::write(&path, b"binary\0data").unwrap();
    let item = inspect::load(&path, &Cancel::default()).unwrap();
    assert!(matches!(item.visual, Visual::Icon(icons::Icon::Text)));
    assert!(item.note.is_some());
}

#[test]
fn links_are_metadata_only_and_folders_count_visible_immediate_children() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    let alias = dir.path().join("alias");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inside"), "private").unwrap();
    fs::write(dir.path().join(".hidden"), "private").unwrap();
    fs::write(dir.path().join("visible"), "visible").unwrap();
    symlink(&folder, &alias).unwrap();
    let inspect = |p: &Path| inspect::load(p, &Cancel::default());
    assert_eq!(inspect(&alias).unwrap().kind, "Symbolic link");
    assert!(inspect(&alias.join("inside")).is_err());
    let item = inspect(dir.path()).unwrap();
    for key in ["Visible Files", "Visible Folders"] {
        assert!(item.rows.contains(&(key, "1".into())));
    }
    assert_eq!(clock(3650.), "1:00:50");
    assert_eq!(clock(decode::CLIP), "2:00");
}

fn generate(args: &[&str]) -> Vec<u8> {
    let empty = tempfile::tempfile().unwrap();
    let mut options = vec![
        "-v",
        "error",
        "-nostdin",
        "-filter_threads",
        "1",
        "-f",
        "lavfi",
    ];
    options.extend(args);
    options.push("pipe:1");
    process::capture(&empty, process::Tool::Ffmpeg, &options, &Cancel::default())
        .expect("generate a small synthetic fixture inside the decoder sandbox")
}

fn samples(dir: &Path) -> PathBuf {
    let cancel = Cancel::default();
    let picture = dir.join("wide.png");
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, 900, 450).unwrap();
    let cr = cairo::Context::new(&image).unwrap();
    cr.set_source_rgb(1., 0., 0.);
    cr.paint().unwrap();
    image
        .write_to_png(&mut File::create(&picture).unwrap())
        .unwrap();
    let item = inspect::load(&picture, &cancel).unwrap();
    let Visual::Picture(pixels) = item.visual else {
        panic!("{:?}", item.note)
    };
    assert_eq!((pixels.width, pixels.height), (640, 320));
    assert_eq!(&pixels.data[..4], &[255, 0, 0, 255]);

    // A blank portrait page also checks the PPM decoder's first/last bytes.
    let pdf = dir.join("blank.pdf");
    fs::write(
        &pdf,
        b"%PDF-1.3\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n\
        2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n\
        3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 450]>>\nendobj\n\
        trailer\n<</Size 4/Root 1 0 R>>\n%%EOF",
    )
    .unwrap();
    let item = inspect::load(&pdf, &cancel).unwrap();
    let Visual::Picture(pixels) = item.visual else {
        panic!("{:?}", item.note)
    };
    assert_eq!(pixels.height, 640);
    assert!(pixels.data.iter().all(|channel| *channel == 255));
    let still = item.still.unwrap();
    let full = decode::detail(&still.file, still.pdf, &cancel).unwrap();
    assert_eq!(full.height, 2048);

    // The graphic has distinguishable areas above, below and beside its
    // centre, so the zoom test observes a different drawing, not just a
    // changed scale label on an empty or solid-colour surface.
    let svg = dir.join("orbit.svg");
    fs::write(
        &svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800">
      <rect width="1200" height="800" fill="#101d35"/>
      <circle cx="600" cy="400" r="265" stroke="#548dba" stroke-width="4" fill="none"/>
      <circle cx="600" cy="400" r="178" stroke="#548dba" stroke-width="4" fill="none"/>
      <circle cx="600" cy="400" r="92" fill="#ffb38b"/>
      <circle cx="358" cy="292" r="38" fill="#98c4f1"/>
      <circle cx="716" cy="535" r="24" fill="#9de4d1"/>
    </svg>"##,
    )
    .unwrap();
    let item = inspect::load(&svg, &cancel).unwrap();
    let Visual::Picture(pixels) = item.visual else {
        panic!("SVG failed: {:?}", item.note)
    };
    assert_eq!(pixels.width, 640);
    assert!((426..=427).contains(&pixels.height));
    let mid = ((pixels.height / 2 * pixels.width + pixels.width / 2) * pixels.channels) as usize;
    assert!(pixels.data[mid] >= 250 && pixels.data[mid + 2] < 150);

    let sound = dir.join("silence.wav");
    fs::write(
        &sound,
        generate(&["-i", "anullsrc=r=8000:cl=mono", "-t", "1", "-f", "wav"]),
    )
    .unwrap();
    let item = inspect::load(&sound, &cancel).unwrap();
    let Visual::Wave(peaks) = item.visual else {
        panic!("{:?}", item.note)
    };
    assert!(!peaks.is_empty() && peaks.iter().all(|value| *value == 0.));
    let mut source = decode::stream(&item.playback.unwrap().file, 0., false).unwrap();
    let mut samples = [1; 2048];
    process::output(&mut source, &cancel, Duration::from_secs(3))
        .unwrap()
        .read_exact(&mut samples)
        .unwrap();
    assert_eq!(samples, [0; 2048]);

    let video = dir.join("sample.webm");
    fs::write(
        &video,
        generate(&[
            "-i",
            "testsrc2=size=160x90:rate=24",
            "-t",
            "2",
            "-an",
            "-c:v",
            "libvpx",
            "-deadline",
            "realtime",
            "-threads",
            "1",
            "-f",
            "webm",
        ]),
    )
    .unwrap();
    let item = inspect::load(&video, &cancel).unwrap();
    assert!(item.playback.is_some(), "{:?}", item.note);
    assert_eq!(item.playback.unwrap().duration, Some(2.));
    video
}

fn widget(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .iter()
        .find_map(|child| widget(child, name))
}

#[track_caller]
fn until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "preview timed out"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle() {
    let started = Instant::now();
    until(|| started.elapsed() >= Duration::from_millis(110));
}

/// Keep the synthetic host's allocation path identical to Lumen's split
/// view. In particular a DrawingArea with a zero height request can be
/// mapped but only a single pixel high inside a GtkScrolledWindow.
fn poster(pane: &Preview, aspect: f64) -> gtk::Widget {
    let image = || widget(pane.root.upcast_ref(), "lumen-preview-image");
    until(|| image().is_some_and(|w| w.is_mapped() && w.allocated_width() >= 200));
    settle();
    let image = image().unwrap();
    let expected = (f64::from(image.allocated_width()) / aspect)
        .round()
        .clamp(120., 380.) as i32;
    assert!(image.allocated_height() >= 120);
    assert!(
        (image.allocated_height() - expected).abs() <= 2,
        "{:?}, expected height {expected}",
        image.allocation()
    );
    image
}

/// Compare actual Cairo output instead of assuming a changing timecode
/// means the GTK drawing area showed new frames.
fn render(area: &gtk::Widget) -> Vec<u8> {
    assert!(area.is_mapped() && area.allocated_width() > 1 && area.allocated_height() > 1);
    let mut surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        area.allocated_width(),
        area.allocated_height(),
    )
    .unwrap();
    area.draw(&cairo::Context::new(&surface).unwrap());
    let data = surface.data().unwrap();
    assert!(
        data.as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3].iter().any(|&v| v > 100)),
        "blank drawing"
    );
    data.to_vec()
}

/// Follow only children of this private test process, including helper
/// grandchildren inside Bubblewrap. Save their kernel paths while they are
/// alive so adoption by a reaper cannot hide a process leak later.
fn helper_paths() -> Vec<PathBuf> {
    // GTK may have its own long-lived Bubblewrap processes for icon
    // decoding. Identify the exact /decoder child first and follow only
    // that chain of ancestors up to the current test process.
    fn family(pid: u32, depth: usize) -> Option<Vec<PathBuf>> {
        let path = PathBuf::from(format!("/proc/{pid}"));
        if fs::read_to_string(path.join("comm")).ok()?.trim() == "decoder" {
            return Some(vec![path]);
        }
        if depth == 0 {
            return None;
        }
        for task in fs::read_dir(path.join("task")).ok()?.flatten() {
            let Ok(children) = fs::read_to_string(task.path().join("children")) else {
                continue;
            };
            for id in children
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
            {
                if let Some(mut chain) = family(id, depth - 1) {
                    if pid != std::process::id() {
                        chain.push(path);
                    }
                    return Some(chain);
                }
            }
        }
        None
    }
    let paths = family(std::process::id(), 5).expect("live decoder process");
    assert!(
        paths.len() >= 2,
        "expected a sandbox supervisor and decoder: {paths:?}"
    );
    paths
}

#[track_caller]
fn reaped(children: &[PathBuf]) {
    let start = Instant::now();
    until(|| {
        if start.elapsed() > Duration::from_secs(2) {
            let remaining = children
                .iter()
                .filter_map(|p| fs::read_to_string(p.join("stat")).ok())
                .map(|s| s.split_whitespace().take(4).collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>();
            assert!(
                remaining.is_empty(),
                "decoder children not reaped: {remaining:?}"
            );
        }
        children.iter().all(|path| !path.exists())
    });
}

fn detail_window() -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .find(|w| w.is_mapped() && w.widget_name() == "lumen-detail")?
        .downcast()
        .ok()
}

fn press(window: &gtk::Window, key: gdk::keys::Key) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    event
        .downcast_mut::<gdk::EventKey>()
        .unwrap()
        .as_mut()
        .keyval = *key;
    assert!(window.emit_by_name::<bool>("key-press-event", &[&event]));
}

#[test]
#[ignore = "scripts/test-wayland lumen::preview"]
fn private_media_controls() {
    for (name, value) in [
        ("HOME", "/case/fixture/home"),
        ("XDG_DATA_HOME", "/case/fixture/data"),
        ("XDG_RUNTIME_DIR", "/case/fixture/runtime"),
        ("GDK_BACKEND", "wayland"),
    ] {
        assert_eq!(
            env::var(name).as_deref(),
            Ok(value),
            "use scripts/test-wayland"
        );
    }
    gtk::init().unwrap();
    crate::lumen::styles();
    let dir = tempfile::tempdir().unwrap();
    let video = samples(dir.path());
    let text = dir.path().join("code.rs");
    fs::write(&text, "fn main() {}").unwrap();
    let cache = Rc::new(RefCell::new(icons::Cache::default()));
    let pane = Preview::new(cache.clone());
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(900, 600);
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    split.pack1(&ui::vbox(0), true, true);
    split.pack2(&pane.root, false, false);
    split.set_position(545);
    window.add(&split);
    let find = |name| widget(pane.root.upcast_ref(), name);
    pane.show(Some(&video));
    assert!(pane.delay.take().is_none());
    window.show_all();
    until(|| pane.player.borrow().is_some());
    let image = poster(&pane, 16. / 9.);
    let first_width = image.allocated_width();
    render(&image);
    split.set_position(360);
    until(|| image.allocated_width() > first_width + 90);
    let image = poster(&pane, 16. / 9.);
    render(&image);
    assert!(pane.root.preferred_width().0 <= 236);
    let play = find("lumen-preview-play")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    let seek = find("lumen-preview-seek")
        .unwrap()
        .downcast::<gtk::Scale>()
        .unwrap();
    assert_eq!(seek.value(), 0.);
    play.emit_clicked();
    until(|| seek.value() > 0.14);
    let initial = render(&image);
    until(|| seek.value() > 0.48);
    let next = render(&image);
    assert_eq!(initial.len(), next.len());
    assert!(
        initial
            .iter()
            .zip(&next)
            .filter(|(a, b)| a.abs_diff(**b) > 8)
            .count()
            > 1000
    );
    pane.show(Some(&video));
    assert_eq!(
        find("lumen-preview-play").unwrap(),
        play.clone().upcast::<gtk::Widget>()
    );
    let children = helper_paths();
    play.emit_clicked();
    reaped(&children);
    seek.emit_by_name::<bool>("change-value", &[&gtk::ScrollType::Jump, &0.85f64]);
    assert_eq!(seek.value(), 0.85);
    play.emit_clicked();
    until(|| seek.value() > 1.);
    let children = helper_paths();
    pane.root.hide();
    reaped(&children);
    assert!(pane.player.borrow().is_none());
    assert!(pane.body.children().is_empty());
    pane.root.show();
    pane.show(Some(&video));
    pane.show(Some(&text));
    until(|| find("lumen-preview-text").is_some());
    assert!(pane.player.borrow().is_none());

    // The fallback uses the same cached drawing as the grid even for a
    // mixed-case extension. Unsupported contents never become a thumbnail.
    let archive = dir.path().join("Example.ZIP");
    fs::write(&archive, b"PK\0\0").unwrap();
    let expected = cache
        .borrow_mut()
        .get(icons::Icon::Archive, icons::Size::Grid);
    pane.show(Some(&archive));
    until(|| find("lumen-preview-symbol").is_some());
    let placeholder = find("lumen-preview-symbol")
        .unwrap()
        .downcast::<gtk::Image>()
        .unwrap();
    assert_eq!(placeholder.pixbuf(), expected);

    pane.show(Some(&video));
    let again = poster(&pane, 16. / 9.);
    assert_ne!(again, image);
    render(&again);
    pane.show(Some(&dir.path().join("wide.png")));
    render(&poster(&pane, 2.));
    let svg = dir.path().join("orbit.svg");
    pane.show(Some(&svg));
    render(&poster(&pane, 1.5));
    let expand = find("lumen-preview-expand")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    assert!(expand.allocated_width() > 200 && expand.allocated_height() >= 120);
    // A replacement at the original name cannot redirect the larger read.
    fs::rename(&svg, dir.path().join("moved.svg")).unwrap();
    fs::write(&svg, b"not an SVG").unwrap();
    expand.emit_clicked();
    until(|| detail_window().is_some());
    let detail = detail_window().unwrap();
    crate::lumen::view::check_header(&detail, Some(&window));
    let lookup = |name| widget(detail.upcast_ref(), name).unwrap();
    let size = lookup("lumen-detail-size")
        .downcast::<gtk::Label>()
        .unwrap();
    until(|| size.text() == "1200 × 800 px");
    settle();
    let loaded = lookup("lumen-detail-image");
    let regular = render(&loaded);
    press(&detail, gdk::keys::constants::plus);
    settle();
    let zoomed = render(&loaded);
    assert!(regular != zoomed);
    press(&detail, gdk::keys::constants::_0);
    settle();
    assert!(regular == render(&loaded));
    press(&detail, gdk::keys::constants::Escape);
    until(|| detail_window().is_none());
    assert!(expand.is_mapped());
    expand.emit_clicked();
    until(|| detail_window().is_some());
    pane.stop();
    until(|| detail_window().is_none());
    expand.emit_clicked();
    assert!(detail_window().is_none());
    assert!(pane.body.children().is_empty());

    let lake = dir.path().join("Dusk on the lake.png");
    crate::landscape::render(1440, 880, crate::landscape::Wallpaper::Dusk)
        .unwrap()
        .write_to_png(&mut File::create(&lake).unwrap())
        .unwrap();
    pane.show(Some(&lake));
    render(&poster(&pane, 1440. / 880.));
    find("lumen-preview-expand")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    until(|| detail_window().is_some());
    let detail = detail_window().unwrap();
    let size = widget(detail.upcast_ref(), "lumen-detail-size")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    until(|| size.text() == "1440 × 880 px");
    settle();
    detail.check_resize();
    let surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        detail.allocated_width(),
        detail.allocated_height(),
    )
    .unwrap();
    detail.draw(&cairo::Context::new(&surface).unwrap());
    let output = format!(
        "/case/results/{}-lumen-expanded.png",
        env::var("ASTER_TEST_COMPOSITOR").unwrap()
    );
    surface
        .write_to_png(&mut File::create(output).unwrap())
        .unwrap();
    // The only Close control lives in the shared native header. Check
    // its action separately from Escape and cancellation on reselection.
    assert!(widget(detail.upcast_ref(), "lumen-detail-close").is_none());
    crate::lumen::view::check_header(&detail, Some(&window)).emit_clicked();
    until(|| detail_window().is_none());
    window.close();
}

/// A square photo near the last visible metadata row used to alternate
/// between two widths forever. The thumbnail's requested height followed
/// the changing width, repeatedly showing and hiding the vertical bar.
#[test]
#[ignore = "scripts/test-wayland preview_overflow_stays_still"]
fn preview_overflow_stays_still() {
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    gtk::init().unwrap();
    crate::lumen::styles();
    let pane = Preview::new(Rc::new(RefCell::new(icons::Cache::default())));
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    // COSMIC in kiosk mode can constrain the parent to its entire output.
    // Resize the split itself so both compositors see the same threshold.
    window.set_default_size(1000, 780);
    let split = gtk::Paned::new(gtk::Orientation::Horizontal);
    split.pack1(&ui::vbox(0), true, true);
    split.pack2(&pane.root, false, false);
    split.set_position(545);
    let stage = gtk::Fixed::new();
    split.set_size_request(900, 740);
    stage.put(&split, 20, 20);
    window.add(&stage);
    window.show_all();
    until(|| pane.root.is_mapped());
    settle();
    // A mapped full-height thumb on an empty preview is misleading. Check
    // the real widget, not just the adjustment (which was already correct).
    let scroll = pane
        .body
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let shown = || {
        let mut bars = Vec::new();
        for widget in [
            scroll.vscrollbar(),
            widget(pane.root.upcast_ref(), "lumen-preview-vertical"),
        ]
        .into_iter()
        .flatten()
        {
            if widget.is_mapped() {
                bars.push(widget);
            }
        }
        bars
    };
    assert!(shown().is_empty(), "empty preview shows a scrollbar");
    pane.clear();
    pane.display(Item {
        name: "Square sample.png".into(),
        kind: "PNG image".into(),
        rows: vec![
            ("Size", "100 kB".into()),
            ("Modified", "Today".into()),
            ("Dimensions", "800 × 800".into()),
        ],
        visual: Visual::Picture(decode::Pixels {
            width: 320,
            height: 320,
            channels: 3,
            data: vec![112; 320 * 320 * 3],
        }),
        still: Some(inspect::Still {
            file: Arc::new(tempfile::tempfile().unwrap()),
            pdf: false,
        }),
        playback: None,
        note: None,
    });
    let image = poster(&pane, 1.);
    let title = widget(pane.root.upcast_ref(), "lumen-preview-name").unwrap();
    let frame = split.allocated_height() - scroll.allocated_height();
    let required = frame + pane.body.preferred_height().0;
    let observed = Rc::new(RefCell::new(Vec::new()));
    image.connect_size_allocate(glib::clone!(@strong observed => move |_, r| {
        let mut history = observed.borrow_mut();
        let size = (r.width(), r.height());
        if history.last() != Some(&size) { history.push(size); }
    }));
    let initial = (pane.root.allocated_width(), image.allocated_width());
    // Sample both sides and the middle of the one-scrollbar-wide boundary.
    for spare in [-6, -40, 0, 14, -1, -10, 28] {
        split.set_size_request(900, required + spare);
        until(|| split.allocated_height() == required + spare);
        settle();
        observed.borrow_mut().clear();
        let y = title.allocation().y();
        settle();
        settle();
        assert!(
            observed.borrow().len() <= 1,
            "photo keeps moving with {spare}px spare: {:?}",
            observed.borrow()
        );
        assert_eq!(title.allocation().y(), y, "metadata shifted after layout");
        assert_eq!(
            (pane.root.allocated_width(), image.allocated_width()),
            initial
        );
        let adjustment = scroll.vadjustment();
        assert_eq!(
            adjustment.upper() > adjustment.page_size(),
            spare < 0,
            "overflow with {spare}px spare"
        );
        let bars = shown();
        assert_eq!(
            bars.len(),
            usize::from(spare < 0),
            "bars with {spare}px spare"
        );
        if let Some(bar) = bars.first() {
            let (left, _) = bar.translate_coordinates(&pane.root, 0, 0).unwrap();
            let (right, _) = scroll
                .translate_coordinates(&pane.root, scroll.allocated_width(), 0)
                .unwrap();
            assert!(left >= right, "scrollbar covers the preview");
            assert!(bar.is_sensitive());
        }
    }
    // Return directly from a scrolling preview to the empty hint.
    split.set_size_request(900, required - 40);
    until(|| !shown().is_empty());
    pane.show(None);
    settle();
    assert!(shown().is_empty());
    window.close();
}
