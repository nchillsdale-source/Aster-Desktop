//! Lumen's two pane controls share their artwork with menus. Treat the
//! embedded PNGs as alpha masks so they follow GTK's foreground, including
//! the selected and high-contrast colors, just like theme symbols.
use cairo::{Filter, ImageSurface, SurfacePattern};
use gtk::prelude::*;

pub(crate) const SPLIT_VIEW: &str = "aster-split-view";
pub(crate) const PREVIEW_PANE: &str = "aster-preview-pane";

fn decode(mut png: &[u8]) -> Option<ImageSurface> {
    ImageSurface::create_from_png(&mut png).ok()
}

thread_local! {
    static SPLIT: Option<ImageSurface> = decode(include_bytes!("../../assets/lumen-controls/split-view.png"));
    static PREVIEW: Option<ImageSurface> = decode(include_bytes!("../../assets/lumen-controls/preview-pane.png"));
}

fn stencil(mask: &ImageSurface, size: i32) -> SurfacePattern {
    // Map logical coordinates to the original PNG. The Cairo context
    // supplies the backing scale, including after a monitor change.
    let ratio = f64::from(mask.width()) / f64::from(size);
    let pattern = SurfacePattern::create(mask);
    pattern.set_matrix(cairo::Matrix::new(ratio, 0., 0., ratio, 0., 0.));
    pattern.set_filter(Filter::Best);
    pattern
}

pub(super) fn image(name: &str, size: i32) -> Option<gtk::Image> {
    let (mask, fallback) = match name {
        SPLIT_VIEW => (&SPLIT, "view-dual-symbolic"),
        PREVIEW_PANE => (&PREVIEW, "view-reveal-symbolic"),
        _ => return None,
    };
    let Some(mask) = mask.with(Clone::clone) else {
        let image = gtk::Image::from_icon_name(Some(fallback), gtk::IconSize::Button);
        image.set_pixel_size(size);
        return Some(image);
    };
    let image = gtk::Image::new();
    image.set_size_request(size, size);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    let pattern = stencil(&mask, size);
    image.connect_draw(move |image, cr| {
        let color = image.style_context().color(image.state_flags());
        cr.set_source_rgba(color.red(), color.green(), color.blue(), color.alpha());
        let _ = cr.mask(&pattern);
        glib::Propagation::Stop
    });
    Some(image)
}

#[test]
fn pane_symbols_retain_distinct_silhouettes_at_toolbar_size() {
    for scale in 1..=4 {
        let edge = 16 * scale;
        let render = |mask: &Option<ImageSurface>| {
            let png = mask.as_ref().unwrap();
            assert_eq!(png.width(), png.height());
            assert!(png.width() >= edge);
            let mut image = ImageSurface::create(cairo::Format::A8, edge, edge).unwrap();
            image.set_device_scale(scale.into(), scale.into());
            let cr = cairo::Context::new(&image).unwrap();
            cr.mask(stencil(png, 16)).unwrap();
            drop(cr);
            let pixels = image.data().unwrap();
            assert_eq!(pixels[0], 0);
            let lit = pixels.iter().filter(|&&alpha| alpha >= 128).count();
            assert!((pixels.len() / 10..pixels.len() / 2).contains(&lit));
            pixels.to_vec()
        };
        let split = SPLIT.with(render);
        let preview = PREVIEW.with(render);
        let different = split
            .iter()
            .zip(&preview)
            .filter(|(a, b)| a.abs_diff(**b) > 96)
            .count();
        assert!(different > split.len() / 8);
    }
}
