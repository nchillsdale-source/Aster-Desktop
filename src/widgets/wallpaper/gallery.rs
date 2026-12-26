//! Lightweight wallpaper previews. Each visible button owns one small,
//! immutable picture. Resizes repaint it at the new size without opening
//! an SVG, starting a player, or reading anything from the user's profile.
use super::{Origin, Scene, Source, Workspace, SCENES, STILLS};
use crate::{landscape, ui};
use cairo::ImageSurface;
use gtk::prelude::*;
use std::{f64::consts::FRAC_PI_2, rc::Rc};

/// Keep the center of each illustration visible as the gallery reflows.
/// The labels remain usable even if a preview cannot be allocated.
fn thumbnail(image: ImageSurface, width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(width, height);
    if width < 0 {
        // Scene tiles fill their column, unlike the fixed-size still
        // swatches. Keep the full panoramic composition visible even on
        // a maximized ultrawide desktop. Defer the height request until
        // GTK has finished allocating this row to avoid nested layouts.
        let aspect = f64::from(image.height()) / f64::from(image.width());
        area.connect_size_allocate(move |area, allocation| {
            let width = allocation.width();
            let height = (f64::from(width) * aspect).round() as i32;
            if width > 1 && area.height_request() != height {
                glib::idle_add_local_once(glib::clone!(@weak area => move || {
                    if area.allocated_width() == width && area.height_request() != height {
                        area.set_height_request(height);
                    }
                }));
            }
        });
    }
    area.connect_draw(move |area, cr| {
        let w = f64::from(area.allocated_width());
        let h = f64::from(area.allocated_height());
        let scale = (w / f64::from(image.width())).max(h / f64::from(image.height()));
        let r = 5.;
        for (i, (x, y)) in [(w - r, r), (w - r, h - r), (r, h - r), (r, r)]
            .into_iter()
            .enumerate()
        {
            let end = i as f64 * FRAC_PI_2;
            cr.arc(x, y, r, end - FRAC_PI_2, end);
        }
        cr.close_path();
        cr.clip();
        cr.translate(w / 2., h / 2.);
        cr.scale(scale, scale);
        let _ = cr.set_source_surface(
            &image,
            -f64::from(image.width()) / 2.,
            -f64::from(image.height()) / 2.,
        );
        let _ = cr.paint();
        glib::Propagation::Stop
    });
    area
}

fn tile(title: &str, active: bool, content: &gtk::Box) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name(title);
    if let Some(accessible) = button.accessible() {
        accessible.set_name(title);
        if active {
            accessible.set_description("Current Wallpaper");
        }
    }
    button.style_context().add_class("wallpaper-tile");
    let caption = ui::hbox(5);
    caption.set_halign(gtk::Align::Center);
    if active {
        button.style_context().add_class("wallpaper-selected");
        caption.add(&ui::icon("object-select-symbolic", 14));
        button.set_tooltip_text(Some(&format!("{title} · Current Wallpaper")));
    } else {
        button.set_tooltip_text(Some(&format!("Use {title}")));
    }
    caption.add(&gtk::Label::new(Some(title)));
    content.add(&caption);
    button.add(content);
    button
}

impl Workspace {
    /// Let GTK measure two pairs instead of four separate children. Wide
    /// panels get a single row, narrow ones a balanced two-by-two grid.
    /// No resize callback needs to move buttons or disturb keyboard focus.
    pub(super) fn animated_gallery(
        source: Source,
        select: impl Fn(&Scene) + 'static,
    ) -> gtk::FlowBox {
        let select = Rc::new(select);
        let gallery = gtk::FlowBox::new();
        gallery.set_widget_name("wallpaper-scenes");
        gallery.set_selection_mode(gtk::SelectionMode::None);
        gallery.set_min_children_per_line(1);
        gallery.set_max_children_per_line(2);
        gallery.set_homogeneous(true);
        gallery.set_column_spacing(8);
        gallery.set_row_spacing(8);
        for pair in SCENES.chunks(2) {
            let row = ui::hbox(8);
            row.set_homogeneous(true);
            row.set_width_request(262);
            for scene in pair {
                let content = ui::vbox(6);
                let mut data = scene.preview;
                if let Ok(image) = ImageSurface::create_from_png(&mut data) {
                    content.add(&thumbnail(image, -1, 72));
                }
                let button = tile(scene.title, scene.source == source, &content);
                button.connect_clicked(glib::clone!(@strong select => move |button| {
                    if button.is_mapped() && button.is_sensitive() && scene.source != source {
                        select(scene);
                    }
                }));
                row.pack_start(&button, true, true, 0);
            }
            let child = gtk::FlowBoxChild::new();
            child.set_can_focus(false);
            child.add(&row);
            gallery.add(&child);
        }
        gallery
    }

    pub(super) fn still_gallery(
        self: &Rc<Self>,
        page: &gtk::Box,
        origin: &Origin,
        source: Source,
    ) -> gtk::Box {
        let row = ui::hbox(8);
        row.set_homogeneous(true);
        for (title, style) in STILLS {
            let active = source == Source::Still && self.desktop.borrow().wallpaper == style;
            // The three stills are small native Cairo drawings. Render
            // just a swatch once, keeping HiDPI samples sharp at 2×.
            let content = ui::hbox(8);
            content.set_halign(gtk::Align::Center);
            if let Ok(image) = landscape::render(92, 52, style) {
                content.add(&thumbnail(image, 46, 26));
            }
            let button = tile(title, active, &content);
            let origin = origin.clone();
            button.connect_clicked(
                glib::clone!(@weak self as board, @weak page => move |button| {
                    if !button.is_mapped() || board.wall.loading.borrow().is_some() { return; }
                    board.set_still(style);
                    board.wallpaper_settings(&page, origin.clone());
                }),
            );
            row.pack_start(&button, true, true, 0);
        }
        row
    }
}
