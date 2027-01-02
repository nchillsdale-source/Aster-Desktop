use super::*;
use gdk_pixbuf::Colorspace;

#[test]
fn live_windows_fit_above_the_footer_without_clipping_or_distortion() {
    for width in [384, 448, 640, 768, 960, 1024] {
        for (w, h) in [
            (1024, 600),
            (320, 600),
            (600, 600),
            (900, 150),
            (1, 1),
            (1, 600),
            (1024, 1),
        ] {
            let panel = Content::fit(width, w, h).unwrap();
            assert!(panel.w > 0 && panel.h > 0);
            assert!(panel.x >= width / 20 && panel.y >= width / 20);
            assert!(panel.x + panel.w <= width - width / 20);
            assert!(panel.y + panel.h < footer_y(width));
            assert!((panel.w * h - panel.h * w).abs() <= w.max(h));
            assert!((width - 2 * panel.x - panel.w).abs() <= 1);
        }
    }
}

#[test]
fn invalid_or_oversize_window_frames_are_declined_before_conversion() {
    for (w, h) in [
        (0, 10),
        (10, 0),
        (-1, 10),
        (1025, 1),
        (1, 1025),
        (1024, 601),
        (i32::MAX, i32::MAX),
    ] {
        assert!(Content::fit(640, w, h).is_none());
    }
    assert!(Content::fit(1025, 800, 480).is_none());
}

fn green_footer(width: i32) -> Footer {
    let strip = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        width,
        width * 5 / 8 - footer_y(width),
    )
    .unwrap();
    let cr = cairo::Context::new(&strip).unwrap();
    cr.set_source_rgb(0., 1., 0.);
    cr.paint().unwrap();
    drop(cr);
    Footer {
        image: strip,
        size: 16,
        high: false,
    }
}

#[test]
fn live_frame_uses_only_the_window_region_and_preserves_transparency() {
    let width = 640;
    let footer = green_footer(width);
    let mut backing = Backing::default();
    for (w, h) in [(512, 320), (180, 480)] {
        let target = Content::fit(width, w, h).unwrap();
        let frame = Pixbuf::new(Colorspace::Rgb, true, 8, w, h).unwrap();
        let mut draw = |color| {
            frame.fill(color);
            let mut art = target.draw(width, &frame, &footer, &mut backing).unwrap();
            let stride = art.stride() as usize;
            let data = art.data().unwrap();
            let pixel = |x: i32, y: i32| {
                let i = y as usize * stride + x as usize * 4;
                u32::from_ne_bytes(data[i..i + 4].try_into().unwrap())
            };
            assert_eq!(pixel(width / 2, footer_y(width) + 1), 0xff00ff00);
            assert_ne!(pixel(1, 1), 0xffff0000);
            pixel(width / 2, target.y + target.h / 2)
        };
        let background = draw(0xff000000);
        assert_eq!(draw(0x0000ff00), background);
        let translucent = draw(0xff000080);
        assert_eq!(translucent >> 24, 255);
        assert!(background < translucent && translucent < 0xffff0000);
        assert_eq!(draw(0xff0000ff), 0xffff0000);
    }
}

#[test]
fn padded_rgb_frames_reach_all_four_corners_in_the_right_order() {
    let bytes =
        glib::Bytes::from_static(&[255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0]);
    let source = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, false, 8, 2, 2, 8);
    let target = Content::fit(384, 2, 2).unwrap();
    let mut image = target
        .draw(384, &source, &green_footer(384), &mut Backing::default())
        .unwrap();
    let stride = image.stride() as usize;
    let data = image.data().unwrap();
    let pixel = |x: i32, y: i32| {
        let i = (target.y + y) as usize * stride + (target.x + x) as usize * 4;
        u32::from_ne_bytes(data[i..i + 4].try_into().unwrap())
    };
    assert_eq!(pixel(0, 0), 0xffff0000);
    assert_eq!(pixel(target.w - 1, 0), 0xff00ff00);
    assert_eq!(pixel(0, target.h - 1), 0xff0000ff);
    assert_eq!(pixel(target.w - 1, target.h - 1), 0xffffffff);
}

#[test]
fn a_late_icon_updates_only_the_matching_fallback_and_preserves_its_lease() {
    let image = || cairo::ImageSurface::create(cairo::Format::ARgb32, 384, 240).unwrap();
    let icon = || Pixbuf::new(Colorspace::Rgb, true, 8, 24, 24).unwrap();
    let mut tile = Tile {
        lease: 9,
        serial: 9,
        width: 384,
        fallback: OnceCell::from(Some(image())),
        app_id: "editor".into(),
        position: Some(2),
        label: "Editor".into(),
        icon: None,
        footer: Some(green_footer(384)),
        pending: Some(gio::Cancellable::new()),
    };
    assert!(!tile.resolve_icon(8, 10, icon()));
    assert_eq!((tile.lease, tile.serial), (9, 9));
    assert!(tile.fallback.get().is_some());
    assert!(tile.pending.is_some() && tile.footer.is_some() && tile.icon.is_none());
    assert!(tile.resolve_icon(9, 11, icon()));
    assert_eq!((tile.lease, tile.serial), (9, 11));
    assert!(tile.fallback.get().is_none());
    assert!(tile.pending.is_none() && tile.footer.is_none() && tile.icon.is_some());
}

#[test]
fn shared_backing_survives_changes_of_content_and_tracks_the_output_width() {
    let mut backing = Backing::default();
    let original = backing.gradient(640).unwrap().clone();
    let frame = Pixbuf::new(Colorspace::Rgb, true, 8, 640, 400).unwrap();
    let footer = green_footer(640);
    let target = Content::fit(640, 640, 400).unwrap();
    let mut draw = |color| {
        frame.fill(color);
        let art = target.draw(640, &frame, &footer, &mut backing).unwrap();
        art.take_data().unwrap().to_vec()
    };
    let empty = draw(0);
    assert_ne!(draw(0xff0000ff), empty);
    assert_eq!(draw(0), empty);
    assert_eq!(
        backing.gradient(640).unwrap().to_raw_none(),
        original.to_raw_none()
    );
    let resized = backing.gradient(384).unwrap();
    assert_eq!((resized.width(), resized.height()), (384, footer_y(384)));
}
