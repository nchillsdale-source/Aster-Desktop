use super::{classify, fallback, Icon};

#[test]
fn artwork_is_complete_safe_and_editable() {
    let mut names = std::collections::HashSet::new();
    for &(icon, name) in Icon::ALL {
        assert!(names.insert(name), "duplicate asset {name}");
        let doc = roxmltree::Document::parse(icon.svg()).unwrap();
        assert_eq!(doc.root_element().attribute("viewBox"), Some("0 0 48 48"));
        for node in doc.descendants().filter(|n| n.is_element()) {
            assert!(
                matches!(
                    node.tag_name().name(),
                    "svg"
                        | "title"
                        | "defs"
                        | "linearGradient"
                        | "stop"
                        | "path"
                        | "circle"
                        | "ellipse"
                        | "rect"
                        | "g"
                ),
                "{name}"
            );
            for attr in node.attributes() {
                assert!(!attr.name().starts_with("on"));
                assert!(!matches!(attr.name(), "href" | "style" | "src"));
                if attr.value().contains("url(") {
                    assert!(matches!(
                        attr.value(),
                        "url(#fold)" | "url(#cover)" | "url(#tab)"
                    ));
                }
            }
        }
        assert!(fallback::draw(icon, 22).is_ok(), "fallback for {name}");
    }
}

#[test]
fn specific_names_suffixes_and_mime_aliases() {
    use Icon::*;
    for (name, mime, expected) in [
        ("cargo.toml", "text/plain", Cargo),
        ("package.json", "application/json", Npm),
        ("package-lock.json", "application/json", Lock),
        ("readme.md", "text/markdown", Readme),
        ("script.test.ts", "text/plain", TestCode),
        ("runtime.so.6.3", "application/octet-stream", Library),
        ("cloud.tar.zst", "application/zstd", Archive),
        ("logo.svgz", "image/png", Vector),
        ("details.d.ts", "video/mp2t", Types),
        ("weights.safetensors", "", Ai),
        ("shot.jpg.exe", "image/jpeg", Application),
        ("scene", "image/svg+xml", Vector),
        ("image.unknown", "image/x-new", Image),
        ("message", "message/rfc822", Email),
        ("feed", "application/vendor+json", Json),
        ("movie", "video/x-new", Video),
        ("file", "application/octet-stream", Unknown),
    ] {
        assert_eq!(classify::file(name, mime, false, false), expected, "{name}");
    }
    assert_eq!(classify::file("tool", "", true, false), Application);
    assert_eq!(classify::file("empty", "", false, true), Empty);
    assert_eq!(classify::folder("src"), Project);
    assert_eq!(classify::folder("cover.pdf"), Folder);
}

#[test]
fn physical_type_wins_over_a_misleading_suffix() {
    use super::Icon::*;
    use std::{
        fs,
        os::unix::{fs::symlink, net::UnixListener},
    };
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("data.pdf");
    let classify = || {
        Icon::entry(
            "data.pdf",
            &fs::symlink_metadata(&file).unwrap(),
            "application/pdf",
        )
    };
    fs::create_dir(&file).unwrap();
    assert_eq!(classify(), Folder);
    fs::remove_dir(&file).unwrap();
    symlink(root.path().join("missing"), &file).unwrap();
    assert_eq!(classify(), Link);
    fs::remove_file(&file).unwrap();
    let _socket = UnixListener::bind(&file).unwrap();
    assert_eq!(classify(), Socket);
}

/// Render the exact same Pixbufs as the browser. This opt-in contact sheet
/// checks every asset at all three sizes and shows grid and detail icons
/// side by side. Run with scripts/test-wayland icon_contact_sheet.
#[test]
#[ignore = "requires the private scripts/test-wayland seat and librsvg"]
fn icon_contact_sheet() {
    use super::{Cache, Size};
    use gdk::prelude::GdkContextExt;
    use std::{collections::HashSet, env, fs::File};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    gtk::init().unwrap();
    let mut cache = Cache::default();
    let rows = Icon::ALL.len().div_ceil(12);
    let sheet =
        cairo::ImageSurface::create(cairo::Format::ARgb32, 1464, 16 + rows as i32 * 88).unwrap();
    let c = cairo::Context::new(&sheet).unwrap();
    c.set_source_rgb(0.086, 0.098, 0.133);
    c.paint().unwrap();
    c.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    c.set_font_size(11.);
    let mut pictures = HashSet::new();
    let mut bytes = 0;
    for (index, &(icon, name)) in Icon::ALL.iter().enumerate() {
        assert!(
            crate::svg::icon(icon.svg(), 22).is_some(),
            "could not render {name}"
        );
        let x = (index % 12) as f64 * 122. + 61.;
        let y = (index / 12) as f64 * 88. + 39.;
        for (size, offset) in [
            (Size::Sidebar, 0.),
            (Size::Details, 29.),
            (Size::Grid, -13.),
        ] {
            let n = size as i32;
            let image = cache.get(icon, size).unwrap();
            assert_eq!(cache.get(icon, size).as_ref(), Some(&image));
            assert_eq!(
                (image.width(), image.height(), image.n_channels()),
                (n, n, 4)
            );
            let pixels = image.read_pixel_bytes();
            bytes += pixels.len();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] > 200)
                    .count()
                    > (n * n / 3) as usize,
                "blank {name}"
            );
            assert_eq!(pixels[3], 0, "opaque corner in {name}");
            if size == Size::Grid {
                assert!(pictures.insert(pixels.to_vec()), "duplicate art in {name}");
            }
            if size != Size::Sidebar {
                c.set_source_pixbuf(
                    &image,
                    x + offset - f64::from(n) / 2.,
                    y - f64::from(n) / 2.,
                );
                c.paint().unwrap();
            }
        }
        c.set_source_rgb(0.79, 0.82, 0.89);
        let width = c.text_extents(name).unwrap().width();
        c.move_to(x - width / 2., y + 39.);
        c.show_text(name).unwrap();
    }
    assert_eq!(cache.0.len(), Icon::ALL.len() * 3);
    eprintln!(
        "{} embedded icons, {bytes} bytes of pixels at all three resolutions",
        pictures.len()
    );
    let mode = env::var("ASTER_TEST_COMPOSITOR").unwrap();
    let path = format!("/case/results/{mode}-lumen-icons.png");
    sheet
        .write_to_png(&mut File::create(path).unwrap())
        .unwrap();
}
