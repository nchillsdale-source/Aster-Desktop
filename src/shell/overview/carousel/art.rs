//! Compose window artwork from a bounded, authorized frame or local catalog
//! art. A tile never retains window pixels or requests a capture itself.
use super::*;
use gdk_pixbuf::Pixbuf;
use std::cell::OnceCell;
#[cfg(test)]
mod tests;

pub(super) struct Tile {
    /// Stable identity for the lifetime of this app/window pairing. Async
    /// artwork can replace the fallback texture without changing the lease.
    pub lease: u64,
    pub serial: u64,
    width: i32,
    fallback: OnceCell<Option<cairo::ImageSurface>>,
    pub app_id: String,
    pub position: Option<usize>,
    label: String,
    icon: Option<Pixbuf>,
    footer: Option<Footer>,
    pending: Option<gio::Cancellable>,
}

impl Drop for Tile {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.cancel();
        }
    }
}

impl Tile {
    pub(super) fn new(
        view: &Rc<View>,
        shell: &Shell,
        id: u32,
        app_id: &str,
        position: Option<usize>,
    ) -> Option<Self> {
        let apps = shell.launcher.apps();
        let app = apps.for_window(app_id);
        let fallback = match app_id {
            crate::SHELL_ID => "Aster Desktop",
            crate::lumen::APP_ID => "Lumen",
            "" => tr("Application"),
            _ => app_id,
        };
        let mut label = crate::text::external_label(app.map_or(fallback, |a| &a.name), 60);
        if label.is_empty() {
            label = tr("Application").to_owned();
        }
        let icon = crate::ui::system_icons::application_icon(app_id)
            .or_else(|| app.and_then(|a| a.info.icon()));
        Self::compose(view, id, app_id, position, &label, icon)
    }

    pub(super) fn compose(
        view: &Rc<View>,
        id: u32,
        app_id: &str,
        position: Option<usize>,
        label: &str,
        icon: Option<gio::Icon>,
    ) -> Option<Self> {
        let lease = view.next_serial();
        let width = view.artwork_width.get();
        if !(384..=1024).contains(&width) {
            return None;
        }
        let mut tile = Self {
            lease,
            serial: lease,
            width,
            fallback: OnceCell::new(),
            app_id: app_id.to_owned(),
            position,
            label: label.to_owned(),
            icon: None,
            footer: None,
            pending: None,
        };
        // Show a lettermark immediately. Resolve only known local desktop
        // artwork and let GTK decode off the keyboard/activation path.
        let Some(icon) = icon.filter(|icon| {
            icon.is::<gio::ThemedIcon>()
                || icon.is::<gio::BytesIcon>()
                || icon
                    .downcast_ref::<gio::FileIcon>()
                    .is_some_and(|i| i.file().is_native())
        }) else {
            return Some(tile);
        };
        let size = width * 3 / 10;
        let pending = gio::Cancellable::new();
        let complete = glib::clone!(@weak view => move |result: Result<Pixbuf,glib::Error>| {
            let Ok(icon) = result else { return; };
            // A fast wrap, remap, close or new burst can reuse a window
            // ID. Complete only the exact artwork request still visible.
            let changed = view.tiles.borrow_mut().get_mut(&id).is_some_and(|tile| {
                tile.resolve_icon(lease, view.next_serial(), icon)
            });
            if changed {
                view.area.queue_render();
            };
        });
        if let Some(embedded) = icon.downcast_ref::<gio::BytesIcon>() {
            // Render Aster's own SVG artwork at the requested tile density.
            // The theme path otherwise enlarges the original 48 px bitmap.
            let stream = gio::MemoryInputStream::from_bytes(&embedded.bytes());
            Pixbuf::from_stream_at_scale_async(&stream, size, size, true, Some(&pending), complete);
        } else if let Some(info) = gtk::IconTheme::default()
            .and_then(|theme| theme.lookup_by_gicon(&icon, size, gtk::IconLookupFlags::FORCE_SIZE))
        {
            info.load_symbolic_for_context_async(
                &view.area.style_context(),
                Some(&pending),
                move |result| complete(result.map(|(icon, _)| icon)),
            );
        } else {
            return Some(tile);
        }
        tile.pending = Some(pending);
        Some(tile)
    }

    /// Compose only if this frame needs local artwork. A capture or an
    /// asynchronous icon can arrive before the first render. Never build a
    /// lettermark just to replace it before the user sees it.
    pub(super) fn fallback(&self, area: &gtk::GLArea) -> Option<&cairo::ImageSurface> {
        self.fallback
            .get_or_init(|| {
                // Live footers draw the ordinal separately.
                let label = self.position.map(|n| format!("{}  ·  {n}", self.label));
                paint(
                    area,
                    self.width,
                    label.as_deref().unwrap_or(&self.label),
                    self.icon.as_ref(),
                )
            })
            .as_ref()
    }

    /// Return whether an existing fallback texture needs repainting.
    fn resolve_icon(&mut self, lease: u64, serial: u64, icon: Pixbuf) -> bool {
        if lease != self.lease {
            return false;
        }
        // Keep live surfaces under the viewer's control. The next fresh
        // frame will pick up this icon without invalidating a live lease.
        self.icon = Some(icon);
        self.footer.take();
        self.serial = serial;
        self.pending.take();
        // A pending first draw already sees the new icon. An active
        // live image uses the next frame, so only repaint a drawn fallback.
        self.fallback.take().is_some()
    }

    /// The caller owns the surface and retires it when the capture ends.
    /// Only the footer (local icon and app label) is cached across frames.
    pub(super) fn live(
        &mut self,
        area: &gtk::GLArea,
        frame: &Pixbuf,
        backing: &mut Backing,
    ) -> Option<cairo::ImageSurface> {
        let width = self.width;
        let content = Content::fit(width, frame.width(), frame.height())?;
        let size = accessibility::font_pixels(16).clamp(14, 21);
        let high = accessibility::high_contrast();
        if self
            .footer
            .as_ref()
            .is_none_or(|f| f.size != size || f.high != high)
        {
            self.footer = Some(Footer::paint(self, area, width, size, high)?);
        }
        let surface = content.draw(width, frame, self.footer.as_ref()?, backing)?;
        // Keep only local metadata for recovery if the live feed ends.
        self.fallback.take();
        Some(surface)
    }
}

/// One neutral gradient for all live cards in a burst. Never draw a
/// window into this surface. The viewer clears it with the subscription.
#[derive(Default)]
pub(super) struct Backing(Option<cairo::ImageSurface>);

impl Backing {
    fn gradient(&mut self, width: i32) -> Option<&cairo::ImageSurface> {
        if self.0.as_ref().is_none_or(|image| image.width() != width) {
            let surface =
                cairo::ImageSurface::create(cairo::Format::ARgb32, width, footer_y(width)).ok()?;
            let cr = cairo::Context::new(&surface).ok()?;
            let s = f64::from(width) / 400.;
            let dusk =
                cairo::RadialGradient::new(200. * s, 72. * s, 0., 200. * s, 72. * s, 230. * s);
            dusk.add_color_stop_rgb(0., 0.20, 0.24, 0.33);
            dusk.add_color_stop_rgb(1., 0.058, 0.073, 0.12);
            cr.set_source(&dusk).ok()?;
            cr.paint().ok()?;
            self.0 = Some(surface);
        }
        self.0.as_ref()
    }
}

/// Layout in physical pixels to keep small type inside the window sharp.
/// The ring shader masks the outer edge and rounds all four corners.
#[derive(Debug)]
struct Content {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn footer_y(width: i32) -> i32 {
    (196 * width + 200) / 400
}

impl Content {
    fn fit(width: i32, w: i32, h: i32) -> Option<Self> {
        // The portal scales off-thread. Bound that contract here too, before
        // a source bitmap can require any main-thread conversion or upload.
        if !(384..=1024).contains(&width)
            || !(1..=1024).contains(&w)
            || !(1..=1024).contains(&h)
            || w * h > 1024 * 600
        {
            return None;
        }
        let top = (width + 19) / 20;
        let room = footer_y(width) - top - (width + 65) / 66;
        let scale = (f64::from(width - 2 * top) / f64::from(w)).min(f64::from(room) / f64::from(h));
        let w = (f64::from(w) * scale).round().max(1.) as i32;
        let h = (f64::from(h) * scale).round().max(1.) as i32;
        Some(Self {
            x: (width - w) / 2,
            y: top + (room - h) / 2,
            w,
            h,
        })
    }

    fn draw(
        &self,
        width: i32,
        frame: &Pixbuf,
        footer: &Footer,
        backing: &mut Backing,
    ) -> Option<cairo::ImageSurface> {
        let surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, width, width * 5 / 8).ok()?;
        let cr = cairo::Context::new(&surface).ok()?;
        // An opaque footer covers the bottom strip. Transparent and
        // portrait windows show the shared neutral backing above it.
        cr.set_source_surface(backing.gradient(width)?, 0., 0.)
            .ok()?;
        cr.paint().ok()?;
        let [x, y, w, h] = [self.x, self.y, self.w, self.h].map(f64::from);
        cr.rectangle(x - 0.5, y - 0.5, w + 1., h + 1.);
        cr.set_line_width(1.);
        cr.set_source_rgba(0.86, 0.9, 1., if footer.high { 0.62 } else { 0.22 });
        cr.stroke().ok()?;
        cr.save().ok()?;
        cr.rectangle(x, y, w, h);
        cr.clip();
        cr.translate(x, y);
        cr.scale(w / f64::from(frame.width()), h / f64::from(frame.height()));
        cr.set_source_pixbuf(frame, 0., 0.);
        cr.source().set_extend(cairo::Extend::Pad);
        cr.source().set_filter(cairo::Filter::Good);
        cr.paint().ok()?;
        cr.restore().ok()?;
        cr.set_source_surface(&footer.image, 0., f64::from(footer_y(width)))
            .ok()?;
        cr.paint().ok()?;
        cr.status().ok()?;
        Some(surface)
    }
}

struct Footer {
    image: cairo::ImageSurface,
    size: i32,
    high: bool,
}

impl Footer {
    fn paint(tile: &Tile, area: &gtk::GLArea, width: i32, size: i32, high: bool) -> Option<Self> {
        let image = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            width,
            width * 5 / 8 - footer_y(width),
        )
        .ok()?;
        let cr = cairo::Context::new(&image).ok()?;
        let s = f64::from(width) / 400.;
        cr.scale(s, s);
        cr.set_source_rgb(0.038, 0.05, 0.084);
        cr.paint().ok()?;
        cr.rectangle(0., 0., 400., 1. / s);
        cr.set_source_rgba(0.83, 0.87, 1., if high { 0.75 } else { 0.22 });
        cr.fill().ok()?;
        let text = |value: &str, pixels: i32, x: i32, width: i32, alignment| {
            let layout = area.create_pango_layout(Some(value));
            let mut font = pango::FontDescription::from_string("Sans Semi-Bold");
            font.set_absolute_size(f64::from(pixels * pango::SCALE));
            layout.set_font_description(Some(&font));
            layout.set_single_paragraph_mode(true);
            layout.set_ellipsize(pango::EllipsizeMode::Middle);
            layout.set_alignment(alignment);
            layout.set_width(width * pango::SCALE);
            let y = 19.5 - f64::from(layout.pixel_size().1) * 0.5;
            gtk::render_layout(&area.style_context(), &cr, f64::from(x), y, &layout);
        };
        if let Some(icon) = tile.icon.as_ref() {
            let w = f64::from(icon.width());
            let h = f64::from(icon.height());
            let factor = 25. / w.max(h).max(1.);
            cr.save().ok()?;
            cr.translate(41.5 - w * factor * 0.5, 19.5 - h * factor * 0.5);
            cr.scale(factor, factor);
            cr.set_source_pixbuf(icon, 0., 0.);
            cr.source().set_filter(cairo::Filter::Best);
            cr.paint().ok()?;
            cr.restore().ok()?;
        } else {
            crate::ui::preferences::rounded(&cr, 29., 7., 25., 25., 7.);
            cr.set_source_rgb(0.21, 0.29, 0.42);
            cr.fill().ok()?;
            let mark = tile
                .label
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('•');
            text(
                &mark.to_uppercase().collect::<String>(),
                15,
                29,
                25,
                pango::Alignment::Center,
            );
        }
        let mut end = 370;
        if let Some(position) = tile.position {
            let number = position.to_string();
            let width = (number.len() as i32 * (size - 5) + 16).clamp(30, 112);
            let x = end - width;
            crate::ui::preferences::rounded(&cr, f64::from(x), 7., f64::from(width), 25., 9.);
            cr.set_source_rgb(0.21, 0.24, 0.32);
            cr.fill().ok()?;
            text(&number, size - 2, x, width, pango::Alignment::Center);
            end = x - 10;
        }
        text(&tile.label, size, 64, end - 64, pango::Alignment::Left);
        cr.status().ok()?;
        drop(cr);
        Some(Self { image, size, high })
    }
}

fn paint(
    area: &gtk::GLArea,
    width: i32,
    label: &str,
    icon: Option<&Pixbuf>,
) -> Option<cairo::ImageSurface> {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, width * 5 / 8).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    let scale = f64::from(width) / 400.;
    cr.scale(scale, scale);

    // Repeated windows get distinguishable accents within the focus ring.
    let colors = [
        (0.24, 0.49, 0.71),
        (0.43, 0.35, 0.67),
        (0.19, 0.54, 0.51),
        (0.67, 0.36, 0.39),
        (0.36, 0.43, 0.68),
        (0.69, 0.44, 0.27),
    ];
    let key = label.bytes().fold(0usize, |n, b| {
        n.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let (r, g, b) = colors[key % colors.len()];
    let gradient = cairo::RadialGradient::new(200., 70., 0., 200., 35., 235.);
    gradient.add_color_stop_rgb(0., r, g, b);
    gradient.add_color_stop_rgb(1., 0.075, 0.096, 0.154);
    cr.set_source(&gradient).ok()?;
    cr.paint().ok()?;
    cr.set_line_width(1.35);
    for (x, y, radius) in [(38., 248., 164.), (370., 18., 176.)] {
        cr.arc(x, y, radius, 0., std::f64::consts::TAU);
        cr.set_source_rgba(0.95, 0.96, 1., 0.035);
        cr.fill_preserve().ok()?;
        cr.set_source_rgba(0.95, 0.96, 1., 0.1);
        cr.stroke().ok()?;
    }

    let draw_text = |text: &str, pixels: i32, center_y: f64| {
        let layout = area.create_pango_layout(Some(text));
        let mut font = pango::FontDescription::from_string("Sans Semi-Bold");
        font.set_absolute_size(f64::from(pixels * pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_single_paragraph_mode(true);
        layout.set_ellipsize(pango::EllipsizeMode::Middle);
        layout.set_alignment(pango::Alignment::Center);
        layout.set_width(332 * pango::SCALE);
        let y = center_y - f64::from(layout.pixel_size().1) * 0.5;
        gtk::render_layout(&area.style_context(), &cr, 34., y, &layout);
    };
    if let Some(icon) = icon {
        let w = f64::from(icon.width());
        let h = f64::from(icon.height());
        let factor = 112. / w.max(h).max(1.);
        cr.save().ok()?;
        cr.translate(200. - 0.5 * w * factor, 102. - 0.5 * h * factor);
        cr.scale(factor, factor);
        cr.set_source_pixbuf(icon, 0., 0.);
        cr.paint().ok()?;
        cr.restore().ok()?;
    } else {
        crate::ui::preferences::rounded(&cr, 151., 53., 98., 98., 25.);
        cr.set_source_rgba(0.035, 0.049, 0.087, 0.55);
        cr.fill().ok()?;
        let mark = label.chars().find(|c| c.is_alphanumeric()).unwrap_or('•');
        draw_text(&mark.to_uppercase().collect::<String>(), 55, 101.);
    }
    draw_text(label, accessibility::font_pixels(23).min(30), 195.);
    cr.status().ok()?;
    Some(surface)
}
