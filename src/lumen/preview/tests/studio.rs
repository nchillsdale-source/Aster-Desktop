//! Synthetic review windows only. Real clipboard and keyboard interaction is
//! confined to the disposable Wayland seat used by scripts/test-wayland.
use super::*;
use crate::{
    config,
    lumen::{batch::fixture::init, tests::capture_window},
};
use gdk::{keys::constants as key, ModifierType as Mod};
use gtk::ResponseType as Response;

fn sample() -> Vec<u8> {
    with_title("Aster Studio")
}

fn with_title(title: &str) -> Vec<u8> {
    let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 960, 430).unwrap();
    {
        let cr = cairo::Context::new(&image).unwrap();
        cr.set_source_rgb(0.98, 0.97, 0.94);
        cr.paint().unwrap();
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(46.);
        cr.set_source_rgb(0.12, 0.18, 0.23);
        cr.move_to(54., 96.);
        cr.show_text(title).unwrap();
        cr.set_font_size(27.);
        cr.move_to(56., 226.);
        cr.show_text("Private access code").unwrap();
        cr.move_to(456., 226.);
        cr.show_text("DEMO 1234").unwrap();
        cr.set_source_rgb(0.14, 0.25, 0.38);
        cr.move_to(56., 352.);
        cr.show_text("Meet at the north entrance").unwrap();
    }
    let bytes = image.data().unwrap();
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let [_, r, g, b] = u32::from_ne_bytes(*p).to_be_bytes();
            [r, g, b, 255]
        })
        .collect()
}

fn dialog(id: &str) -> Option<gtk::Dialog> {
    gtk::Window::list_toplevels()
        .into_iter()
        .find(|w| w.is_mapped() && w.widget_name() == id)?
        .downcast()
        .ok()
}

#[track_caller]
fn control(window: &gtk::Window, id: &str) -> gtk::Widget {
    let child = widget(window.upcast_ref(), id).unwrap_or_else(|| panic!("Missing {id}"));
    assert!(child.is_mapped(), "{id} is not mapped");
    let (x, y) = child.translate_coordinates(window, 0, 0).unwrap();
    assert!(
        x >= 0
            && y >= 0
            && x + child.allocated_width() <= window.allocated_width()
            && y + child.allocated_height() <= window.allocated_height(),
        "{id} outside viewport at {x},{y}"
    );
    child
}

#[track_caller]
fn click(window: &gtk::Window, id: &str) {
    let button = control(window, id).downcast::<gtk::Button>().unwrap();
    assert!(button.is_sensitive(), "{id} disabled");
    button.clicked();
    settle();
}

fn area(window: &gtk::Window, id: &str, positions: [i32; 4]) {
    click(window, id);
    let popup = dialog("lumen-image-crop-bounds").unwrap();
    for (id, n) in ["x", "y", "w", "h"].into_iter().zip(positions) {
        control(popup.upcast_ref(), &format!("lumen-image-{id}"))
            .downcast::<gtk::SpinButton>()
            .unwrap()
            .set_value(f64::from(n));
    }
    popup.response(Response::Accept);
    settle();
}

fn mapped(window: &gtk::Window) {
    until(|| window.is_mapped());
    settle();
}

#[test]
#[ignore = "scripts/test-wayland lumen_studio_review"]
fn lumen_studio_review() {
    let dir = init();
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    let folder = dir.path().join("Screenshots");
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("unchanged");
    let saved = Rc::new(RefCell::new(Vec::new()));
    let review = review_screenshot(
        &parent,
        960,
        430,
        sample(),
        folder.clone(),
        glib::clone!(@strong saved => move |path| {
            saved.borrow_mut().push(path);
        }),
    );
    mapped(&review);
    click(&review, "lumen-image-highlight");
    area(&review, "lumen-image-highlight-bounds", [41, 308, 472, 62]);
    let color = control(&review, "studio-highlight-color")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    color.set_active(Some(1));
    click(&review, "lumen-image-highlight-apply");
    click(&review, "lumen-image-redact");
    assert!(!control(&review, "lumen-image-clipboard").is_sensitive());
    assert!(!control(&review, "lumen-image-save-as").is_sensitive());
    press_with(&review, key::s, Mod::CONTROL_MASK);
    press_with(&review, key::c, Mod::CONTROL_MASK);
    settle();
    assert!(dialog("lumen-image-copy").is_none());
    assert_eq!(board.wait_for_text().as_deref(), Some("unchanged"));
    let size = control(&review, "lumen-detail-size")
        .downcast::<gtk::Label>()
        .unwrap();
    let canvas = control(&review, "lumen-detail-image");
    until(|| canvas.has_focus());
    // A locked Caps key and the number pad still permit precise edits.
    press_with(&review, key::A, Mod::CONTROL_MASK);
    assert!(size.text().contains("960 × 430"));
    press_with(&review, key::KP_Left, Mod::CONTROL_MASK | Mod::SHIFT_MASK);
    assert!(size.text().contains("950 × 430"));
    area(&review, "lumen-image-redact-bounds", [438, 180, 242, 64]);
    until(|| canvas.has_focus());
    press_with(&review, key::Right, Mod::CONTROL_MASK);
    press_with(&review, key::Down, Mod::SHIFT_MASK);
    assert!(size.text().contains("242 × 65"));
    let bounds = canvas.accessible().unwrap().description().unwrap();
    assert!(bounds.contains("448 px") && bounds.contains("180 px") && bounds.contains("Shift"));
    settle();
    capture_window(&review, "studio-redact");
    press(&review, key::Return);
    settle();
    assert!(control(&review, "lumen-image-clipboard").is_sensitive());
    assert!(size.text().contains("Redacted"));
    assert!(!folder.exists());
    capture_window(&review, "studio-masked");
    click(&review, "lumen-image-clipboard");
    until(|| size.text() == tr("Copied"));
    let png = board
        .wait_for_contents(&gdk::Atom::intern("image/png"))
        .unwrap()
        .data();
    let frame = gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(png.clone())).unwrap();
    let bytes = frame.read_pixel_bytes();
    let pixel = |x, y| {
        let i = (y * frame.rowstride() + x * frame.n_channels()) as usize;
        &bytes[i..i + 4]
    };
    assert_eq!(pixel(448, 180), [0, 0, 0, 255]);
    assert_eq!(pixel(689, 244), [0, 0, 0, 255]);
    assert_ne!(pixel(447, 180), [0, 0, 0, 255]);
    assert_ne!(pixel(690, 244), [0, 0, 0, 255]);
    assert_eq!(pixel(40, 308), pixel(20, 160));
    assert_ne!(pixel(41, 308), pixel(20, 160));
    assert!(!folder.exists());
    click(&review, "lumen-image-undo");
    assert!(!size.text().contains("Redacted"));
    click(&review, "lumen-image-reset");
    press_with(&review, key::z, Mod::CONTROL_MASK);
    click(&review, "lumen-image-redact");
    area(&review, "lumen-image-redact-bounds", [448, 180, 242, 65]);
    click(&review, "lumen-image-redact-apply");
    assert!(saved.borrow().is_empty() && !folder.exists());
    click(&review, "lumen-image-save-as");
    let save = dialog("lumen-image-copy").unwrap();
    save.response(Response::Accept);
    until(|| !saved.borrow().is_empty());
    assert_eq!(saved.borrow().len(), 1);
    let file = saved.borrow_mut().pop().flatten().unwrap();
    assert!(file.starts_with(&folder));
    assert_eq!(std::fs::read(file).unwrap(), png);
}

#[test]
#[ignore = "scripts/test-wayland lumen_studio_ocr"]
fn lumen_studio_ocr() {
    let dir = init();
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    let folder = dir.path().join("Screenshots");
    let review = review_screenshot(&parent, 960, 430, sample(), folder.clone(), |path| {
        assert!(path.is_none())
    });
    mapped(&review);
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("untouched");
    click(&review, "lumen-image-text");
    area(&review, "lumen-image-text-bounds", [36, 18, 416, 117]);
    capture_window(&review, "studio-text-selection");
    click(&review, "lumen-image-text-apply");
    until(|| dialog("studio-text-review").is_some());
    let popup = dialog("studio-text-review").unwrap();
    let status = control(popup.upcast_ref(), "studio-text-status")
        .downcast::<gtk::Label>()
        .unwrap();
    until(|| !status.text().starts_with("Reading"));
    settle();
    assert_eq!(board.wait_for_text().as_deref(), Some("untouched"));
    let text = widget(popup.upcast_ref(), "studio-text-result")
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    if text.is_mapped() {
        let buffer = text.buffer().unwrap();
        let (start, end) = buffer.bounds();
        let result = buffer.text(&start, &end, false).unwrap();
        assert_eq!(result.trim(), "Aster Studio");
        assert!(!text.accepts_tab() && text.is_editable());
        assert!(text.has_focus());
        assert_eq!(
            status.accessible().unwrap().role(),
            gtk::atk::Role::Statusbar
        );
        capture_window(popup.upcast_ref(), "studio-text");
        let primary = gtk::Clipboard::get(&gdk::SELECTION_PRIMARY);
        primary.set_text("prior selection");
        // Some test compositors have no PRIMARY protocol. On either kind
        // of seat, selecting a word to edit must leave both boards alone.
        let prior = primary.wait_for_text();
        buffer.select_range(&start, &buffer.iter_at_offset(5));
        settle();
        assert_eq!(primary.wait_for_text(), prior);
        assert_eq!(board.wait_for_text().as_deref(), Some("untouched"));
        text.emit_copy_clipboard();
        assert_eq!(board.wait_for_text().as_deref(), Some("Aster"));
        assert_eq!(primary.wait_for_text(), prior);
        buffer.set_text("");
        assert!(!popup
            .widget_for_response(Response::Accept)
            .unwrap()
            .is_sensitive());
        buffer.set_text("Reviewed result");
        popup.response(Response::Accept);
        assert_eq!(board.wait_for_text().as_deref(), Some("Reviewed result"));
        buffer.set_text("New result");
        assert_ne!(status.text(), tr("Copied"));
        assert_eq!(board.wait_for_text().as_deref(), Some("Reviewed result"));
    } else {
        // The isolated guest may omit the optional language package.
        assert!(
            status.text().contains("tesseract")
                || status.text().contains("Python 3")
                || status.text().contains("Bubblewrap"),
            "{}",
            status.text()
        );
        assert!(!popup
            .widget_for_response(Response::Accept)
            .unwrap()
            .is_sensitive());
        capture_window(popup.upcast_ref(), "studio-text-unavailable");
    }
    popup.response(Response::Close);
    until(|| !popup.is_mapped());
    settle();
    if widget(review.upcast_ref(), "lumen-image-text")
        .unwrap()
        .is_mapped()
    {
        click(&review, "lumen-image-text");
    }
    // Prompt destruction revokes the worker even before its first GLib turn.
    board.set_text("lock");
    control(&review, "lumen-image-text-apply")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    let popup = dialog("studio-text-review").unwrap();
    // SAFETY: this window is never touched again after simulated revocation.
    unsafe {
        review.destroy();
    }
    until(|| !popup.is_mapped());
    settle();
    assert_eq!(board.wait_for_text().as_deref(), Some("lock"));
    assert!(!folder.exists());
}

#[test]
#[ignore = "scripts/test-wayland lumen_studio_language"]
fn lumen_studio_language() {
    let dir = init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    let folder = dir.path().join("Screenshots");
    let review = review_screenshot(
        &parent,
        960,
        430,
        with_title("Mañana a las tres"),
        folder.clone(),
        |path| assert!(path.is_none()),
    );
    mapped(&review);
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("sin cambios");
    click(&review, "lumen-image-text");
    let language = control(&review, "studio-text-language")
        .downcast::<gtk::ComboBoxText>()
        .unwrap();
    assert_eq!(language.active(), Some(0));
    area(&review, "lumen-image-text-bounds", [36, 18, 600, 117]);
    click(&review, "lumen-image-text-apply");
    let popup = dialog("studio-text-review").unwrap();
    let status = control(popup.upcast_ref(), "studio-text-status")
        .downcast::<gtk::Label>()
        .unwrap();
    until(|| !status.text().starts_with("Leyendo"));
    settle();
    assert_eq!(board.wait_for_text().as_deref(), Some("sin cambios"));
    assert!(!folder.exists());
    let text = widget(popup.upcast_ref(), "studio-text-result")
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    if text.is_mapped() {
        let buffer = text.buffer().unwrap();
        let (start, end) = buffer.bounds();
        let result = buffer.text(&start, &end, false).unwrap();
        assert_eq!(result.trim(), "Mañana a las tres");
        assert!(status.text().contains("Copiar texto"));
        capture_window(popup.upcast_ref(), "studio-text-spanish");
    } else {
        assert!(!popup
            .widget_for_response(Response::Accept)
            .unwrap()
            .is_sensitive());
        assert!(
            status.text().contains("tesseract")
                || status.text().contains("Python 3")
                || status.text().contains("Bubblewrap"),
            "{}",
            status.text()
        );
        if !std::path::Path::new("/usr/share/tesseract/tessdata/spa.traineddata").is_file() {
            assert!(status.text().contains("tesseract-langpack-spa"));
        }
        capture_window(popup.upcast_ref(), "studio-text-language-missing");
    }
    popup.response(Response::Close);
    until(|| !popup.is_mapped());
    review.close();
    until(|| !review.is_mapped());
}

#[test]
#[ignore = "scripts/test-wayland lumen_studio_attachment"]
fn lumen_studio_attachment() {
    let _dir = init();
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    board.set_text("unchanged");
    let mut original = sample();
    original[..4].copy_from_slice(&[13, 17, 25, 0]);
    let output = Rc::new(RefCell::new(Vec::new()));
    let review = review_attachment(
        &parent,
        960,
        430,
        original,
        glib::clone!(@strong output => move |result| output.borrow_mut().push(result)),
    );
    mapped(&review);
    for id in [
        "lumen-image-save-as",
        "lumen-image-clipboard",
        "lumen-image-text",
    ] {
        assert!(
            widget(review.upcast_ref(), id).is_none(),
            "{id} unavailable for attachments"
        );
    }
    press_with(&review, key::s, Mod::CONTROL_MASK);
    press_with(&review, key::c, Mod::CONTROL_MASK);
    settle();
    assert!(dialog("lumen-image-copy").is_none());
    click(&review, "lumen-image-redact");
    assert!(!control(&review, "lumen-image-attach").is_sensitive());
    area(&review, "lumen-image-redact-bounds", [428, 176, 342, 84]);
    click(&review, "lumen-image-redact-apply");
    capture_window(&review, "studio-report-image");
    assert!(output.borrow().is_empty());
    click(&review, "lumen-image-attach");
    until(|| !output.borrow().is_empty());
    assert_eq!(output.borrow().len(), 1);
    let frame = output.borrow_mut().pop().flatten().unwrap();
    let bytes = frame.read_pixel_bytes();
    assert_eq!(&bytes[..4], &[255; 4]);
    let i = (208 * frame.rowstride() + 480 * 4) as usize;
    assert_eq!(&bytes[i..i + 4], &[0, 0, 0, 255]);
    assert_eq!(board.wait_for_text().as_deref(), Some("unchanged"));
}

#[test]
#[ignore = "scripts/test-wayland lumen_studio_compact"]
fn lumen_studio_compact() {
    let dir = init();
    config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    crate::locale::initialize();
    config::save(
        "accessibility",
        &serde_json::json!({"size":"larger","contrast":true,"reduce_motion":true}),
    )
    .unwrap();
    until(crate::accessibility::reduce_motion);
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.set_default_size(510, 355);
    parent.add(&screenshot_preferences());
    parent.show_all();
    mapped(&parent);
    let defaults = |name| {
        control(&parent, name)
            .downcast::<gtk::ComboBoxText>()
            .unwrap()
    };
    defaults("studio-language-default").set_active(Some(1));
    defaults("studio-highlight-default").set_active(Some(3));
    settle();
    capture_window(&parent, "studio-settings-compact");
    let folder = dir.path().join("Screenshots");
    let review = review_screenshot(
        &parent,
        520,
        240,
        [58, 85, 113, 255].repeat(520 * 240),
        folder,
        |p| assert!(p.is_none()),
    );
    mapped(&review);
    assert!(review.allocated_width() <= 800);
    capture_window(&review, "studio-compact");
    for tool in ["highlight", "redact", "text"] {
        let id = format!("lumen-image-{tool}");
        click(&review, &id);
        for key in ["apply", "cancel", "bounds"] {
            control(&review, &format!("{id}-{key}"));
        }
        let hint = control(&review, "studio-selection-hint")
            .downcast::<gtk::Label>()
            .unwrap();
        assert!(hint.text().contains("Mayús"));
        assert!(control(&review, "lumen-detail-image").allocated_height() >= 90);
        let combo = |name| {
            control(&review, name)
                .downcast::<gtk::ComboBoxText>()
                .unwrap()
        };
        if tool == "highlight" {
            assert_eq!(combo("studio-highlight-color").active(), Some(3));
        }
        if tool == "text" {
            let language = combo("studio-text-language");
            assert_eq!(language.active(), Some(1));
            language.set_active(Some(3));
        }
        settle();
        capture_window(&review, &format!("studio-{tool}-compact"));
        press(&review, key::Escape);
        settle();
        assert!(control(&review, &id).has_focus());
        assert!(control(&review, "lumen-image-save-as").is_sensitive());
    }
    assert_eq!(defaults("studio-language-default").active(), Some(1));
    let saved: serde_json::Value = config::load("studio-images");
    assert_eq!(saved["language"], "english");
    assert_eq!(saved["highlight"], "pink");
    review.close();
    until(|| !review.is_mapped());
    parent.close();
    settle();
}
