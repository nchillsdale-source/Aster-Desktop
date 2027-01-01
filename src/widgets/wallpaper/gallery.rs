//! Lightweight wallpaper previews. The open galleries share immutable
//! pictures. Resizes repaint them at the new size without opening
//! an SVG, starting a player, or reading anything from the user's profile.
use super::{Origin, Picture, Scene, Source, Workspace, SCENES, STILLS};
use crate::{landscape, locale::tr, ui};
use cairo::ImageSurface;
use gtk::{prelude::*, subclass::prelude::ObjectSubclassIsExt};
use std::{
    cell::{OnceCell, RefCell},
    f64::consts::FRAC_PI_2,
    rc::{Rc, Weak},
};

// A gallery rebuild used to decode every poster on GTK's main thread.
// Keep just one set while Settings or Widgets is showing these choices.
// A waiting or recovery page alone never starts a decode.
#[derive(Default)]
struct Posters([OnceCell<Option<ImageSurface>>; SCENES.len()]);

impl Posters {
    fn shared() -> Rc<Self> {
        thread_local! {
            static CURRENT: RefCell<Weak<Posters>> = const { RefCell::new(Weak::new()) };
        }
        CURRENT.with_borrow_mut(|slot| {
            if let Some(posters) = slot.upgrade() {
                return posters;
            }
            let posters = Rc::new(Self::default());
            *slot = Rc::downgrade(&posters);
            posters
        })
    }

    fn image(&self, index: usize) -> Option<ImageSurface> {
        self.0[index]
            .get_or_init(|| {
                let mut bytes = SCENES[index].preview;
                ImageSurface::create_from_png(&mut bytes).ok()
            })
            .clone()
    }
}

#[cfg(test)]
#[test]
fn overlapping_galleries_share_pixels_until_the_last_page_closes() {
    let first = Posters::shared();
    let second = Posters::shared();
    assert!(first.0.iter().all(|slot| slot.get().is_none()));
    for index in 0..SCENES.len() {
        let a = first.image(index).unwrap();
        let b = second.image(index).unwrap();
        assert_eq!(a.to_raw_none(), b.to_raw_none());
    }
    let weak = Rc::downgrade(&first);
    drop(first);
    assert!(weak.upgrade().is_some());
    drop(second);
    assert!(weak.upgrade().is_none());
}

// Give the editor a natural width without raising its minimum. A full-width
// GTK box otherwise stretches the three stills past 1000 px each on an
// ultrawide display. The narrow Widgets editor must still reflow freely.
mod column {
    use gtk::{prelude::WidgetExt, subclass::prelude::*};

    pub struct Layout {
        pub(super) posters: std::rc::Rc<super::Posters>,
    }

    impl Default for Layout {
        fn default() -> Self {
            Self {
                posters: super::Posters::shared(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Layout {
        const NAME: &'static str = "AsterWallpaperColumn";
        type Type = super::Column;
        type ParentType = gtk::Box;
    }
    impl ObjectImpl for Layout {}
    impl ContainerImpl for Layout {}
    impl BoxImpl for Layout {}
    impl WidgetImpl for Layout {
        fn preferred_width(&self) -> (i32, i32) {
            let (min, _) = self.parent_preferred_width();
            // Three stills at most one device pixel per poster pixel, 6 px
            // tile edges, two 8 px gaps and the group's 12 px padding.
            let width = 688 / self.obj().scale_factor().max(1);
            (min, min.max(3 * (width + 12) + 2 * 8 + 24))
        }
    }
}

glib::wrapper! {
    pub struct Column(ObjectSubclass<column::Layout>)
        @extends gtk::Box, gtk::Container, gtk::Widget,
        @implements gtk::Buildable, gtk::Orientable;
}

pub(super) fn fields() -> Column {
    let column = glib::Object::new::<Column>();
    column.set_orientation(gtk::Orientation::Vertical);
    column.set_spacing(12);
    column.set_halign(gtk::Align::Center);
    column
}

pub(super) fn preview_height(area: &gtk::DrawingArea, aspect: f64) {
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

/// Keep the center of each illustration visible as the gallery reflows.
/// The labels remain usable even if a preview cannot be allocated.
pub(super) fn thumbnail(image: ImageSurface, width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(width, height);
    if width < 0 {
        // Scene tiles fill their column, unlike the fixed-size still
        // swatches. Keep the full panoramic composition visible even on
        // a maximized ultrawide desktop. Defer the height request until
        // GTK has finished allocating this row to avoid nested layouts.
        let aspect = f64::from(image.height()) / f64::from(image.width());
        preview_height(&area, aspect);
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

pub(super) fn tile(title: &str, active: bool, content: &gtk::Box) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name(title);
    if let Some(accessible) = button.accessible() {
        accessible.set_name(title);
        if active {
            accessible.set_description(tr("Current Wallpaper"));
        }
    }
    button.style_context().add_class("wallpaper-tile");
    let caption = ui::hbox(5);
    caption.set_halign(gtk::Align::Center);
    if active {
        button.style_context().add_class("wallpaper-selected");
        caption.add(&ui::icon("object-select-symbolic", 14));
        button.set_tooltip_text(Some(
            &tr("{title} · Current Wallpaper").replace("{title}", title),
        ));
    } else {
        button.set_tooltip_text(Some(&tr("Use {title}").replace("{title}", title)));
    }
    caption.add(&gtk::Label::new(Some(title)));
    content.add(&caption);
    button.add(content);
    button
}

/// The selected tile is replaced when its check mark and fit controls
/// change. Restore keyboard navigation after allocation, on this page only.
pub(super) fn focus_selection(page: &gtk::Box) {
    fn selected(w: &gtk::Widget) -> Option<gtk::Widget> {
        if w.style_context().has_class("wallpaper-selected") {
            return Some(w.clone());
        }
        w.downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(selected)
    }
    if let Some(tile) = selected(page.upcast_ref()) {
        glib::idle_add_local_once(glib::clone!(@weak tile => move || {
            if tile.is_mapped() && tile.is_sensitive() {
                tile.grab_focus();
            }
        }));
    }
}

impl Column {
    /// Give each preview its own equal-sized cell. GTK can wrap a final
    /// incomplete row without stretching it or changing the focus order.
    pub(super) fn svg_gallery(
        &self,
        source: Option<Source>,
        animated: bool,
        select: impl Fn(&Scene, bool) + 'static,
    ) -> gtk::FlowBox {
        let select = Rc::new(select);
        let gallery = gtk::FlowBox::new();
        gallery.set_widget_name(if animated {
            "wallpaper-scenes"
        } else {
            "wallpaper-stills"
        });
        gallery.set_selection_mode(gtk::SelectionMode::None);
        gallery.set_min_children_per_line(1);
        gallery.set_max_children_per_line(if animated { 4 } else { 3 });
        gallery.set_homogeneous(true);
        gallery.set_column_spacing(8);
        gallery.set_row_spacing(8);
        for (index, scene) in SCENES
            .iter()
            .enumerate()
            .filter(|(_, s)| s.animated == animated)
        {
            let content = ui::vbox(6);
            if let Some(image) = self.imp().posters.image(index) {
                content.add(&thumbnail(image, -1, 72));
            }
            let button = tile(scene.title, Some(scene.source) == source, &content);
            button.set_width_request(132);
            button.connect_clicked(glib::clone!(@strong select => move |button| {
                if button.is_mapped() && button.is_sensitive() && Some(scene.source) != source {
                    select(scene,button.is_focus());
                }
            }));
            let child = gtk::FlowBoxChild::new();
            child.set_can_focus(false);
            child.add(&button);
            gallery.add(&child);
        }
        gallery
    }
}

impl Workspace {
    pub(super) fn still_gallery(
        self: &Rc<Self>,
        picture: &Rc<Picture>,
        page: &gtk::Box,
        origin: &Origin,
        source: Option<Source>,
    ) -> gtk::Box {
        let row = ui::hbox(8);
        row.set_homogeneous(true);
        for (title, style) in STILLS {
            let active = source == Some(Source::Still)
                && picture
                    .prefs
                    .borrow()
                    .still
                    .unwrap_or(self.desktop.borrow().wallpaper)
                    == style;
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
                glib::clone!(@weak picture, @weak self as board, @weak page => move |button| {
                    if !button.is_mapped() || picture.loading.borrow().is_some() { return; }
                    let focus = button.is_focus();
                    board.set_still(&picture,style);
                    board.show_wallpaper(&picture,&page, origin.clone());
                    if focus { focus_selection(&page); }
                }),
            );
            row.pack_start(&button, true, true, 0);
        }
        row
    }
}
