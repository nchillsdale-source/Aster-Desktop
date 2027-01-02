//! Run the filesystem and pixel tests with `./dev cargo test lumen::preview`.
//! `scripts/test-wayland lumen::preview` also exercises the real GTK controls
//! and nested Bubblewrap helpers. It needs FFmpeg with ffprobe, the seekable
//! fd protocol, SVG decoding, VP8 encoding, lavfi and Poppler's pdftoppm. All inputs are
//! generated inside the private session. No audio server is contacted.
mod studio;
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
fn editing_requires_a_matching_single_still_stream_with_ordinary_depth() {
    let probe = |format: &str, codec: &str, pixels: &str, width: u32| {
        serde_json::from_value::<decode::Probe>(serde_json::json!({
            "streams": [{"codec_type":"video", "codec_name":codec, "width": width, "height":3000, "pix_fmt":pixels}],
            "format":{"format_name":format}
        })).unwrap()
    };
    let png = probe("png_pipe", "png", "rgba", 4000);
    assert!(png.editable("png"));
    assert!(!png.editable("jpg"));
    assert!(!probe("png_pipe", "png", "rgba64be", 4000).editable("png"));
    assert!(!probe("apng", "apng", "rgba", 4000).editable("png"));
    assert!(!probe("svg_pipe", "svg", "rgba", 4000).editable("png"));
    assert!(!probe("jpeg_pipe", "mjpeg", "yuvj420p", 8001).editable("jpg"));
    assert!(probe("jpeg_pipe", "mjpeg", "yuvj420p", 8000).editable("jpeg"));
    let mut multiple = probe("png_pipe", "png", "rgb24", 4000);
    multiple.streams.push(decode::Stream::default());
    assert!(!multiple.editable("png"));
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
    press_with(window, key, gdk::ModifierType::empty());
}

fn press_with(window: &gtk::Window, key: gdk::keys::Key, modifiers: gdk::ModifierType) {
    let mut event = gdk::Event::new(gdk::EventType::KeyPress);
    let input = event.downcast_mut::<gdk::EventKey>().unwrap().as_mut();
    input.keyval = *key;
    input.state = modifiers.bits();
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

    // Refreshing an empty selection must preserve the accessible hint,
    // including across a full clear during a device or directory change.
    pane.show(None);
    let hint = pane.body.children().last().unwrap().clone();
    let icon = pane.body.children()[0].clone();
    pane.show(None);
    assert_eq!(pane.body.children(), [icon, hint.clone()]);
    pane.stop();
    assert!(pane.body.children().is_empty());
    pane.show(None);
    assert_eq!(pane.body.children().last(), Some(&hint));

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
            editable: None,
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

/// One seat covers a real ink gesture at 150% zoom after a pan, a crop
/// entered entirely by keyboard, and both paths through save confirmation.
#[test]
#[ignore = "scripts/test-wayland lumen_image_editor"]
fn lumen_image_editor() {
    use crate::lumen::{
        batch::fixture::{init, open},
        tests::{
            capture_window,
            pointer::{event, point_at},
            select,
        },
    };
    use gtk::ResponseType as Response;
    let dir = init();
    let file = dir.path().join("Photo.png");
    let copy = dir.path().join("Photo-edit.png");
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 2600, 1300).unwrap();
    let cr = cairo::Context::new(&surface).unwrap();
    cr.set_source_rgba(0.1, 0.3, 0.6, 0.7);
    cr.paint().unwrap();
    surface
        .write_to_png(&mut File::create(&file).unwrap())
        .unwrap();
    let before = fs::read(&file).unwrap();
    let browser = open(dir.path());
    let owner = browser.window.upgrade().unwrap();
    let show = || {
        select(&browser, "Photo.png");
        let expand = || widget(browser.preview.root.upcast_ref(), "lumen-preview-expand");
        until(|| expand().is_some());
        expand()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .clicked();
        until(|| detail_window().is_some());
        let detail = detail_window().unwrap();
        let edit = widget(detail.upcast_ref(), "lumen-image-edit").expect("PNG is editable");
        edit.downcast::<gtk::Button>().unwrap().clicked();
        until(|| widget(detail.upcast_ref(), "lumen-image-save").is_some());
        settle();
        detail
    };
    let dialog = |name: &str| {
        let active = || {
            gtk::Window::list_toplevels()
                .into_iter()
                .find(|w| w.is_mapped() && w.widget_name() == name)
        };
        until(|| active().is_some());
        settle();
        active().unwrap().downcast::<gtk::Dialog>().unwrap()
    };
    let press_button = |window: &gtk::Window, id: &str| {
        let button = widget(window.upcast_ref(), id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .downcast::<gtk::Button>()
            .unwrap();
        assert!(button.is_mapped() && button.is_sensitive(), "{id}");
        button.clicked();
        settle();
    };
    let window = show();
    let size = widget(window.upcast_ref(), "lumen-detail-size")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert_eq!(size.text().as_str(), "2600 × 1300 px");
    assert_eq!(size.tooltip_text().as_deref(), Some("2600 × 1300 px"));
    capture_window(&window, "image-editor");
    window.fullscreen();
    until(|| window.allocated_width() == 1600 && window.allocated_height() == 1000);
    settle();
    let hit = |id| press_button(&window, id);
    hit("lumen-detail-plus");
    let area = widget(window.upcast_ref(), "lumen-detail-image").unwrap();
    let (cx, cy) = area
        .translate_coordinates(
            &window,
            area.allocated_width() / 2,
            area.allocated_height() / 2,
        )
        .unwrap();
    let drag = |x0, y0, x1, y1| {
        point_at(x0, y0);
        event(b'b');
        point_at((x0 + x1) / 2, (y0 + y1) / 2);
        point_at(x1, y1);
        event(b'u');
        settle();
    };
    drag(cx, cy, cx + 90, cy);
    hit("lumen-image-draw");
    let brush = widget(window.upcast_ref(), "lumen-image-width")
        .unwrap()
        .downcast::<gtk::SpinButton>()
        .unwrap();
    brush.set_value(42.);
    drag(cx + 90, cy - 90, cx + 90, cy + 90);
    hit("lumen-image-undo-stroke");
    assert_eq!(size.text().as_str(), "2600 × 1300 px");
    brush.grab_focus();
    drag(cx + 130, cy - 90, cx + 130, cy + 90);
    assert!(size.text().starts_with('•'));
    press_with(
        &window,
        gdk::keys::constants::z,
        gdk::ModifierType::CONTROL_MASK,
    );
    assert_eq!(size.text().as_str(), "2600 × 1300 px");
    drag(cx + 90, cy - 90, cx + 90, cy + 90);
    // A tap should leave one round dot in the chosen color. Hovering
    // nearby shows the brush size without adding another mark.
    hit("lumen-image-color");
    let picker = dialog("lumen-brush-picker");
    let input = |id| widget(picker.upcast_ref(), id).unwrap();
    let entry = input("lumen-color-hex").downcast::<gtk::Entry>().unwrap();
    assert_eq!(entry.text().as_str(), "#FF3D26");
    press_button(picker.upcast_ref(), "lumen-color-blue");
    assert_eq!(entry.text().as_str(), "#3D89FF");
    entry.set_text("invalid");
    assert!(!picker
        .widget_for_response(Response::Accept)
        .unwrap()
        .is_sensitive());
    press_button(picker.upcast_ref(), "lumen-color-blue");
    assert_eq!(entry.text().as_str(), "#3D89FF");
    entry.set_text("#00ff00");
    input("lumen-channel-blue")
        .downcast::<gtk::Scale>()
        .unwrap()
        .set_value(102.);
    settle();
    assert_eq!(entry.text().as_str(), "#00FF66");
    assert!(picker
        .widget_for_response(Response::Accept)
        .unwrap()
        .is_sensitive());
    capture_window(picker.upcast_ref(), "image-palette");
    picker.response(Response::Accept);
    settle();
    brush.set_value(68.);
    point_at(cx - 90, cy);
    event(b'b');
    event(b'u');
    point_at(cx + 270, cy);
    settle();
    capture_window(&window, "image-drawing");
    hit("lumen-image-done");
    hit("lumen-image-right");
    assert!(size.text().contains("1300 × 2600 px"));
    hit("lumen-image-crop");
    hit("lumen-image-bounds");
    let bounds = dialog("lumen-image-crop-bounds");
    for (id, value) in [("x", 100.), ("y", 100.), ("w", 1100.), ("h", 2400.)] {
        let f = widget(bounds.upcast_ref(), &format!("lumen-image-{id}"))
            .unwrap()
            .downcast::<gtk::SpinButton>()
            .unwrap();
        f.set_value(value);
    }
    settle();
    capture_window(bounds.upcast_ref(), "image-bounds");
    bounds.response(Response::Accept);
    settle();
    capture_window(&window, "image-crop");
    hit("lumen-image-apply");
    assert!(size.text().contains("1100 × 2400 px"));
    hit("lumen-image-save");
    dialog("lumen-image-replace").response(Response::Cancel);
    settle();
    assert_eq!(fs::read(&file).unwrap(), before);
    hit("lumen-image-save-as");
    let dest = dialog("lumen-image-copy");
    assert_eq!(
        widget(dest.upcast_ref(), "lumen-image-file-name")
            .unwrap()
            .downcast::<gtk::Entry>()
            .unwrap()
            .text()
            .as_str(),
        "Photo-edit.png"
    );
    capture_window(dest.upcast_ref(), "image-save-as");
    dest.response(Response::Accept);
    until(|| copy.exists() && !window.is_mapped());
    assert_eq!(fs::read(&file).unwrap(), before);
    let image = decode::original(&inspect::pin(&copy).unwrap(), &Cancel::default())
        .unwrap()
        .pixels;
    assert_eq!((image.width, image.height), (1100, 2400));
    let pixel = |x: usize, y: usize| image.data.as_chunks::<4>().0[y * 1100 + x];
    assert!(
        pixel(550, 1200)[0] > 245 && pixel(550, 1200)[3] == 255,
        "center {:?}",
        pixel(550, 1200)
    );
    assert!(pixel(550, 1300)[3] < 190);
    assert_eq!(pixel(550, 1005), [0, 255, 102, 255]);
    assert!(pixel(575, 1005)[1] > 245 && pixel(605, 1005)[3] < 190);
    assert!((1340..1450).all(|y| pixel(550, y)[3] < 190));
    assert!(pixel(50, 50)[3] < 190);
    settle();
    let window = show();
    press_button(&window, "lumen-image-left");
    owner.close();
    settle();
    // A compositor can decline a request to close a blocked parent before
    // GTK even receives delete-event. If so, exercise the guard directly.
    assert!(owner.is_mapped() && window.is_mapped());
    if !gtk::Window::list_toplevels()
        .iter()
        .any(|w| w.is_mapped() && w.widget_name() == "lumen-image-discard")
    {
        let delete = gdk::Event::new(gdk::EventType::Delete);
        assert!(owner.emit_by_name::<bool>("delete-event", &[&delete]));
    }
    dialog("lumen-image-discard").response(Response::Cancel);
    settle();
    assert!(owner.is_mapped() && window.is_mapped());
    window.close();
    dialog("lumen-image-discard").response(Response::Cancel);
    settle();
    assert!(window.is_mapped());
    press_button(&window, "lumen-image-save");
    dialog("lumen-image-replace").response(Response::Accept);
    until(|| !window.is_mapped());
    let original = decode::original(&inspect::pin(&file).unwrap(), &Cancel::default())
        .unwrap()
        .pixels;
    assert_eq!((original.width, original.height), (1300, 2600));
    owner.close();
    settle();
}

#[test]
#[ignore = "scripts/test-wayland lumen_image_compact"]
fn lumen_image_compact() {
    use crate::{
        config,
        lumen::{
            batch::fixture::{init, open},
            settings,
            tests::{capture_window, select},
            Preferences,
        },
    };
    let dir = init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    config::save(
        "lumen",
        &Preferences {
            width: 550,
            height: 414,
            sidebar: false,
            ..Preferences::default()
        },
    )
    .unwrap();
    let file = dir.path().join("Lake.jpg");
    let image = crate::landscape::render(880, 440, crate::landscape::Wallpaper::Dusk).unwrap();
    let path = dir.path().join("Lake.png");
    image
        .write_to_png(&mut File::create(&path).unwrap())
        .unwrap();
    let pixels = decode::original(&inspect::pin(&path).unwrap(), &Cancel::default())
        .unwrap()
        .pixels;
    let bitmap = stage::pixbuf(pixels);
    fs::write(
        &file,
        bitmap
            .save_to_bufferv("jpeg", &[("quality", "92")])
            .unwrap(),
    )
    .unwrap();
    let browser = open(dir.path());
    let owner = browser.window.upgrade().unwrap();
    let show = || {
        select(&browser, "Lake.jpg");
        let expand = || widget(browser.preview.root.upcast_ref(), "lumen-preview-expand");
        until(|| expand().is_some());
        expand()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .clicked();
        until(|| detail_window().is_some());
        settle();
        detail_window().unwrap()
    };
    let window = show();
    let get = |id: &str| widget(window.upcast_ref(), id).unwrap_or_else(|| panic!("missing {id}"));
    let hit = |id| {
        let button = get(id).downcast::<gtk::Button>().unwrap();
        assert!(button.is_mapped() && button.is_sensitive(), "{id}");
        button.clicked();
        settle();
    };
    assert_eq!(
        get("lumen-image-edit")
            .downcast::<gtk::Button>()
            .unwrap()
            .label()
            .as_deref(),
        Some(tr("Edit"))
    );
    hit("lumen-image-edit");
    until(|| widget(window.upcast_ref(), "lumen-image-save").is_some());
    settle();
    let check = |label: &str, extra: &[&str]| {
        let width = window.allocated_width();
        assert!(width <= 610, "editor forced the window to {width}px");
        for id in [
            "lumen-image-save",
            "lumen-image-save-as",
            "lumen-detail-fit",
        ]
        .iter()
        .chain(extra)
        {
            let control = get(id);
            let (x, y) = control.translate_coordinates(&window, 0, 0).unwrap();
            assert!(
                control.is_mapped()
                    && x >= 0
                    && y >= 0
                    && x + control.allocated_width() <= width
                    && y + control.allocated_height() <= window.allocated_height(),
                "{label}: {id}"
            );
        }
        assert!(get("lumen-detail-image").allocated_height() >= 132);
        assert!(
            !get("lumen-detail-size")
                .downcast::<gtk::Label>()
                .unwrap()
                .layout()
                .unwrap()
                .is_ellipsized(),
            "{label} resolution"
        );
        capture_window(&window, label);
    };
    hit("lumen-image-horizontal");
    hit("lumen-image-vertical");
    hit("lumen-image-reset");
    assert!(!get("lumen-image-save").is_sensitive());
    hit("lumen-image-undo");
    assert!(get("lumen-image-save").is_sensitive());
    check(
        "editor-compact",
        &["lumen-image-reset", "lumen-image-crop", "lumen-image-draw"],
    );
    hit("lumen-image-draw");
    check(
        "brush-compact",
        &[
            "lumen-image-freehand",
            "lumen-image-arrow",
            "lumen-image-rectangle",
            "lumen-image-color",
            "lumen-image-width",
            "lumen-image-done",
        ],
    );
    hit("lumen-image-color");
    let palette = gtk::Window::list_toplevels()
        .into_iter()
        .find(|w| w.is_mapped() && w.widget_name() == "lumen-brush-picker")
        .unwrap()
        .downcast::<gtk::Dialog>()
        .unwrap();
    assert!(palette.allocated_width() <= 510 && palette.allocated_height() <= 540);
    capture_window(palette.upcast_ref(), "palette-compact");
    palette.response(gtk::ResponseType::Cancel);
    settle();
    hit("lumen-image-done");
    hit("lumen-image-crop");
    check("crop-compact", &["lumen-image-bounds", "lumen-image-apply"]);
    hit("lumen-image-cancel");
    hit("lumen-image-reset");
    window.close();
    until(|| !window.is_mapped());
    config::save(
        settings::KEY,
        &settings::Options {
            edit_images: false,
            ..Default::default()
        },
    )
    .unwrap();
    let read_only = show();
    assert!(widget(read_only.upcast_ref(), "lumen-image-edit").is_none());
    read_only.close();
    owner.close();
    settle();
    let owner = gtk::Window::new(gtk::WindowType::Toplevel);
    let folder = dir.path().join("Screenshots");
    let review = review_screenshot(
        &owner,
        520,
        240,
        [28, 65, 99, 255].repeat(520 * 240),
        folder.clone(),
        |path| assert!(path.is_none()),
    );
    until(|| review.is_mapped());
    settle();
    let get = |id: &str| widget(review.upcast_ref(), id).unwrap();
    let y = |id: &str| get(id).translate_coordinates(&review, 0, 0).unwrap().1;
    assert!(y("lumen-image-draw") > y("lumen-image-save-as") + 24);
    get("lumen-image-draw")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    settle();
    for id in [
        "lumen-image-clipboard",
        "lumen-image-save-as",
        "lumen-image-rectangle",
        "lumen-image-width",
        "lumen-image-done",
    ] {
        let control = get(id);
        let (x, y) = control.translate_coordinates(&review, 0, 0).unwrap();
        assert!(
            control.is_mapped()
                && x >= 0
                && y >= 0
                && x + control.allocated_width() <= review.allocated_width()
                && y + control.allocated_height() <= review.allocated_height(),
            "review {id}"
        );
    }
    capture_window(&review, "screen-compact");
    assert!(get("lumen-image-width-caption").is_mapped());
    review.fullscreen();
    until(|| review.allocated_width() == 1600 && review.allocated_height() == 1000);
    settle();
    assert!((y("lumen-image-width") - y("lumen-image-save-as")).abs() < 16);
    review.unfullscreen();
    until(|| review.allocated_width() < 1600);
    settle();
    eprintln!(
        "Restored screenshot {} × {} px",
        review.allocated_width(),
        review.allocated_height()
    );
    capture_window(&review, "screen-restored");
    assert!(review.allocated_width() < 850);
    assert!(get("lumen-image-width-caption").is_mapped());
    assert!(y("lumen-image-width") > y("lumen-image-save-as") + 24);
    review.close();
    until(|| !review.is_mapped());
    assert!(!folder.exists());
}

/// A generated 3440 × 1440 desktop passes directly to the review window.
/// The only disk and clipboard access here is inside the private test seat.
#[test]
#[ignore = "scripts/test-wayland lumen_screenshot_markup"]
fn lumen_screenshot_markup() {
    use crate::lumen::{
        batch::fixture::init,
        settings,
        tests::pointer::{event, point_at},
    };
    use gdk::keys::constants as key;
    use gtk::ResponseType as Response;
    let dir = init();
    assert_eq!(
        env::var("XDG_RUNTIME_DIR").as_deref(),
        Ok("/case/fixture/runtime")
    );
    crate::config::save(
        settings::KEY,
        &settings::Options {
            edit_images: false,
            ..Default::default()
        },
    )
    .unwrap();
    let folder = dir.path().join("Pictures/Screenshots");
    let owner = gtk::Window::new(gtk::WindowType::Toplevel);
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("unchanged");
    let done = Rc::new(RefCell::new(Vec::new()));
    let show = || {
        let mut desktop =
            crate::landscape::render(3440, 1440, crate::landscape::Wallpaper::Dusk).unwrap();
        let rgba: Vec<u8> = desktop
            .data()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let [_, r, g, b] = u32::from_ne_bytes(*p).to_be_bytes();
                [r, g, b, 255]
            })
            .collect();
        let done = done.clone();
        let window = review_screenshot(&owner, 3440, 1440, rgba, folder.clone(), move |path| {
            done.borrow_mut().push(path)
        });
        until(|| window.is_mapped());
        settle();
        window
    };
    let dialog = |name: &str| {
        let find = || {
            gtk::Window::list_toplevels()
                .into_iter()
                .find(|w| w.is_mapped() && w.widget_name() == name)
        };
        until(|| find().is_some());
        settle();
        find().unwrap().downcast::<gtk::Dialog>().unwrap()
    };
    let capture_window = |window: &gtk::Window, name: &str| {
        // The first Wayland configure can arrive after map, even after
        // a fixed delay on a busy test desktop. Wait for GTK to paint
        // the exact dialog before drawing it to the test surface.
        let painted = Rc::new(Cell::new(false));
        let signal = window.connect_draw(glib::clone!(@strong painted => move |_, _| {
            painted.set(true);
            glib::Propagation::Proceed
        }));
        window.queue_draw();
        until(|| painted.get());
        window.disconnect(signal);
        ui::capture_widget(window, &format!("lumen-{name}"));
    };
    let window = show();
    let get = |id: &str| widget(window.upcast_ref(), id).unwrap_or_else(|| panic!("missing {id}"));
    let click = |id: &str| {
        let button = get(id).downcast::<gtk::Button>().unwrap();
        assert!(button.is_mapped() && button.is_sensitive(), "{id}");
        button.clicked();
        settle();
    };
    crate::lumen::view::check_header(&window, Some(&owner));
    assert!(!owner.is_mapped());
    assert!(get("lumen-image-save-as").is_sensitive());
    assert!(widget(window.upcast_ref(), "lumen-image-save").is_none());
    assert!(widget(window.upcast_ref(), "lumen-image-edit").is_none());
    capture_window(&window, "screen-review");
    press_with(&window, key::s, gdk::ModifierType::CONTROL_MASK);
    let save = dialog("lumen-image-copy");
    let entry = widget(save.upcast_ref(), "lumen-image-file-name")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    let name = entry.text().to_string();
    assert!(name.starts_with("Screenshot_") && name.ends_with(".png"));
    assert_eq!(entry.selection_bounds(), Some((0, (name.len() - 4) as i32)));
    capture_window(save.upcast_ref(), "screen-save");
    widget(save.upcast_ref(), "lumen-image-folder")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    let picker = dialog("lumen-image-folder-picker");
    // The chooser populates the places sidebar and file list asynchronously
    // after mapping. Let GTK lay out both before the test draws the widget.
    settle();
    settle();
    capture_window(picker.upcast_ref(), "screen-folder");
    picker.response(Response::Cancel);
    settle();
    save.response(Response::Cancel);
    settle();
    assert!(!folder.exists());
    window.fullscreen();
    until(|| window.allocated_width() == 1600 && window.allocated_height() == 1000);
    settle();
    click("lumen-image-draw");
    click("lumen-image-color");
    let palette = dialog("lumen-brush-picker");
    widget(palette.upcast_ref(), "lumen-color-purple")
        .unwrap()
        .downcast::<gtk::RadioButton>()
        .unwrap()
        .set_active(true);
    settle();
    capture_window(palette.upcast_ref(), "screen-color");
    event(b'e'); // physical Escape must keep the original red brush
    until(|| !palette.is_mapped());
    assert!(get("lumen-image-color")
        .tooltip_text()
        .unwrap()
        .contains("#FF3D26"));
    let canvas = get("lumen-detail-image");
    let (x, y) = canvas
        .translate_coordinates(
            &window,
            canvas.allocated_width() / 2,
            canvas.allocated_height() / 2,
        )
        .unwrap();
    let drag = |start: (i32, i32), end: (i32, i32)| {
        point_at(x + start.0, y + start.1);
        event(b'b');
        point_at(x, y + 200); // A shape must ignore incidental intermediate points.
        point_at(x + end.0, y + end.1);
        event(b'u');
        settle();
    };
    get("lumen-image-width")
        .downcast::<gtk::SpinButton>()
        .unwrap()
        .set_value(18.);
    click("lumen-image-arrow");
    drag((-150, 90), (150, -90));
    click("lumen-image-rectangle");
    drag((365, -45), (200, -175));
    point_at(110, 40);
    settle();
    capture_window(&window, "screen-markup");
    assert!(!folder.exists());
    assert_eq!(board.wait_for_text().as_deref(), Some("unchanged"));
    press_with(&window, key::c, gdk::ModifierType::CONTROL_MASK);
    until(|| {
        get("lumen-detail-size")
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            == tr("Copied")
    });
    let png = board
        .wait_for_contents(&gdk::Atom::intern("image/png"))
        .unwrap()
        .data();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(window.is_mapped() && !folder.exists() && done.borrow().is_empty());
    press(&window, key::Escape);
    window.close();
    dialog("lumen-image-discard").response(Response::Cancel);
    settle();
    assert!(window.is_mapped());
    click("lumen-image-save-as");
    let save = dialog("lumen-image-copy");
    let file = folder.join(name);
    save.response(Response::Accept);
    until(|| !done.borrow().is_empty());
    assert_eq!(done.borrow().as_slice(), &[Some(file.clone())]);
    assert_eq!(fs::read(&file).unwrap(), png);
    let image = decode::original(&inspect::pin(&file).unwrap(), &Cancel::default())
        .unwrap()
        .pixels;
    assert_eq!((image.width, image.height), (3440, 1440));
    let ink = |x: usize, y: usize| {
        let [r, g, b, a] = image.data.as_chunks::<4>().0[y * 3440 + x];
        r > 247 && g < 70 && b < 53 && a == 255
    };
    assert!(ink(1720, 720), "arrow misses the center");
    assert!(
        (2141..2161).any(|x| ink(x, 485)),
        "rectangle left side is missing"
    );
    assert!(!ink(1720, 1150) && !ink(2290, 485));
    // Simulate a session lock while a save prompt is open. Destruction must
    // bypass that dialog and finish exactly once, with no new image.
    let second = show();
    press_with(&second, key::s, gdk::ModifierType::CONTROL_MASK);
    let prompt = dialog("lumen-image-copy");
    // SAFETY: Neither GTK window is used again after synchronously destroying
    // their hierarchy. This simulates the capture policy revoking permission.
    unsafe {
        second.destroy();
    }
    drop(prompt);
    settle();
    assert_eq!(done.borrow().as_slice(), &[Some(file), None]);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    // Revoke immediately after the shortcut, before the asynchronous
    // callback starts. No late dialog or clipboard write may escape.
    board.set_text("protected");
    for command in [key::s, key::c] {
        let review = review_screenshot(
            &owner,
            8,
            8,
            [32, 65, 124, 255].repeat(64),
            folder.clone(),
            |path| assert!(path.is_none()),
        );
        until(|| review.is_mapped());
        press_with(&review, command, gdk::ModifierType::CONTROL_MASK);
        // SAFETY: This synthetic window is never used following destruction.
        unsafe {
            review.destroy();
        }
        settle();
        assert!(!gtk::Window::list_toplevels()
            .iter()
            .any(|w| w.is_mapped() && w.widget_name() == "lumen-image-copy"));
        assert_eq!(board.wait_for_text().as_deref(), Some("protected"));
    }
}

/// A phone photo can contain a second JPEG for HDR and an appended movie.
/// Use generated pixels so the fixture never contains a personal photo.
#[test]
#[ignore = "scripts/test-wayland lumen_motion_photo"]
fn lumen_motion_photo() {
    use crate::lumen::{
        batch::fixture::{init, open},
        tests::{capture_window, select},
    };
    let dir = init();
    let jpeg = |w, h, color| {
        let bitmap = gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, w, h).unwrap();
        bitmap.fill(color);
        bitmap
            .save_to_bufferv("jpeg", &[("quality", "92")])
            .unwrap()
    };
    // An ordinary JPEG stays replaceable, even with a phone-like name.
    // Two unrelated JPEGs must still fail the single-frame check.
    let plain = jpeg(32, 18, 0x1964e6ff);
    let plain_path = dir.path().join("Ordinary.MP.jpg");
    let decode_plain = || decode::original(&inspect::pin(&plain_path).unwrap(), &Cancel::default());
    fs::write(&plain_path, &plain).unwrap();
    assert!(!decode_plain().unwrap().copy_only);
    fs::write(&plain_path, plain.repeat(2)).unwrap();
    assert!(decode_plain().is_err());
    fs::remove_file(plain_path).unwrap();

    let primary = jpeg(2256, 4000, 0x1964e6ff);
    let auxiliary = jpeg(563, 999, 0xfefefeff);
    let xmp = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x='adobe:ns:meta/' \
                xmlns:hdrgm='http://ns.adobe.com/hdr-gain-map/1.0/' hdrgm:Version='1.0' \
                xmlns:GCamera='http://ns.google.com/photos/1.0/camera/' GCamera:MotionPhoto='1'/>";
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
    bytes.extend_from_slice(&((xmp.len() + 2) as u16).to_be_bytes());
    bytes.extend_from_slice(xmp);
    bytes.extend_from_slice(&primary[2..]);
    bytes.extend_from_slice(&auxiliary);
    bytes.extend_from_slice(b"\0\0\0\x10ftypisom\0\0\0\0");
    // Detection follows the actual image, even after a rename.
    let path = dir.path().join("Portrait.jpg");
    fs::write(&path, &bytes).unwrap();
    let browser = open(dir.path());
    let owner = browser.window.upgrade().unwrap();
    select(&browser, "Portrait.jpg");
    let open_image = || widget(browser.preview.root.upcast_ref(), "lumen-preview-expand");
    until(|| open_image().is_some());
    open_image()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    until(|| detail_window().is_some());
    let window = detail_window().unwrap();
    let get = |name: &str| widget(window.upcast_ref(), name);
    let click = |id: &str| {
        let button = get(id).unwrap().downcast::<gtk::Button>().unwrap();
        assert!(button.is_mapped() && button.is_sensitive(), "{id}");
        button.clicked();
    };
    let dialog = |name: &str| {
        gtk::Window::list_toplevels()
            .into_iter()
            .find(|w| w.is_mapped() && w.widget_name() == name)
    };
    click("lumen-image-edit");
    until(|| get("lumen-image-save-as").is_some() || dialog("lumen-image-error").is_some());
    assert!(
        dialog("lumen-image-error").is_none(),
        "the HDR gain map is not a second photo"
    );
    settle();
    assert!(get("lumen-image-save").is_none());
    let size = get("lumen-detail-size")
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(size.text().contains("2256 × 4000"));
    assert!(size.text().contains(tr("Still photo")));
    assert_eq!(
        get("lumen-image-save-as")
            .unwrap()
            .tooltip_text()
            .as_deref(),
        Some(tr("Save As (Ctrl+S)"))
    );
    click("lumen-image-right");
    settle();
    assert!(size.text().contains("4000 × 2256"));
    click("lumen-image-save-as");
    until(|| dialog("lumen-image-copy").is_some());
    let first = dialog("lumen-image-copy")
        .unwrap()
        .downcast::<gtk::Dialog>()
        .unwrap();
    first.response(gtk::ResponseType::Cancel);
    until(|| !first.is_mapped());
    assert!(window.is_mapped());
    press_with(
        &window,
        gdk::keys::constants::s,
        gdk::ModifierType::CONTROL_MASK,
    );
    until(|| dialog("lumen-image-copy").is_some());
    assert!(dialog("lumen-image-replace").is_none());
    let save = dialog("lumen-image-copy")
        .unwrap()
        .downcast::<gtk::Dialog>()
        .unwrap();
    let entry = widget(save.upcast_ref(), "lumen-image-file-name")
        .unwrap()
        .downcast::<gtk::Entry>()
        .unwrap();
    assert_eq!(entry.text().as_str(), "Portrait-edit.png");
    // GTK can map the dialog before allocating the wrapped help text.
    // Wait for the actual form to paint before taking a test screenshot.
    let painted = Rc::new(Cell::new(false));
    let ready = painted.clone();
    let handler = entry.connect_draw(move |_, _| {
        ready.set(true);
        glib::Propagation::Proceed
    });
    entry.queue_draw();
    until(|| painted.get() && entry.is_focus());
    entry.disconnect(handler);
    capture_window(save.upcast_ref(), "still-photo-copy");
    entry.set_text("Portrait.jpg");
    save.response(gtk::ResponseType::Accept);
    settle();
    assert!(save.is_visible() && fs::read(&path).unwrap() == bytes);
    entry.set_text("Portrait-edit.png");
    save.response(gtk::ResponseType::Accept);
    until(|| !window.is_mapped());
    let out = dir.path().join("Portrait-edit.png");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let edited = decode::original(&inspect::pin(&out).unwrap(), &Cancel::default())
        .unwrap()
        .pixels;
    assert_eq!((edited.width, edited.height), (4000, 2256));
    assert!(
        edited.data[0] < 50 && edited.data[2] > 200,
        "exported the wrong frame"
    );
    owner.close();
    settle();
}
