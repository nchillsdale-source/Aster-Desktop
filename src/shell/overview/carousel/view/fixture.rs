//! Isolated Wayland fixtures only. No session setting, environment flag or
//! executable option in the desktop build selects this test renderer.
use super::*;

impl Shell {
    pub(in crate::shell) fn fixture_carousel(self: &Rc<Self>) {
        assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
        assert_eq!(std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref(), Ok("1"));
        assert!(!crate::session::standalone());
        assert!(!self.carousel_available());
        assert!(self.overview.carousel.view().is_none());
        let view = View::build(self, |context| {
            // Even a plausible primary node cannot turn Mesa's software
            // fixture into a hardware renderer in the production path.
            assert!(Scene::new(context.clone(), "renderD128").is_none());
            Scene::diagnostic(context)
        })
        .expect("The guest needs GL 3.2 or GLES 3");
        let state = &self.overview.carousel;
        state.scene.replace(Some(view));
        state.status.set(Status::Ready);
        self.refresh_carousel();
    }

    pub(in crate::shell) fn fixture_carousel_art(&self) {
        let view = self.overview.carousel.view().unwrap();
        assert!(view.active());
        let windows = self.taskbar().windows();
        for card in view.cards.borrow().iter() {
            let title = windows.title(card.id).unwrap();
            if card.offset == 0 {
                assert_eq!(windows.active_id(), Some(card.id));
                assert_eq!(view.title.text().as_str(), title);
            }
            let (name, icon) = match title.as_str() {
                "Research" => ("Web", "web-browser-symbolic"),
                "Transcript" => ("Terminal", "utilities-terminal-symbolic"),
                "Calendar" => ("Calendar", "x-office-calendar-symbolic"),
                "Design review" => ("Photos", "image-x-generic-symbolic"),
                "Cartography" => ("Lumen", crate::lumen::APP_ID),
                "Notes" => ("Editor", "accessories-text-editor-symbolic"),
                "Settings" => ("Aster", crate::SHELL_ID),
                "Mail" => ("Mail", "mail-unread-symbolic"),
                _ => panic!("unexpected fixture client"),
            };
            let icon = crate::ui::system_icons::application_icon(icon)
                .unwrap_or_else(|| gio::ThemedIcon::new(icon).upcast());
            let app_id = windows.switcher_app(card.id).unwrap();
            let position = view.tiles.borrow()[&card.id].position;
            let tile = Tile::compose(&view, card.id, &app_id, position, name, Some(icon)).unwrap();
            view.tiles.borrow_mut().insert(card.id, tile);
        }
        view.area.queue_render();
    }

    pub(in crate::shell) fn fixture_carousel_rekey(&self) {
        let view = self.overview.carousel.view().unwrap();
        let id = self.taskbar().windows().active_id().unwrap();
        let old = view.tiles.borrow()[&id].serial;
        view.tiles.borrow_mut().get_mut(&id).unwrap().app_id = "provisional".to_owned();
        assert!(self.reconcile_carousel());
        let tiles = view.tiles.borrow();
        assert_ne!(tiles[&id].serial, old);
        assert_eq!(
            tiles[&id].app_id,
            self.taskbar().windows().switcher_app(id).unwrap()
        );
    }

    pub(in crate::shell) fn fixture_carousel_frame(&self) -> bool {
        let Some(view) = self.overview.carousel.view() else {
            return false;
        };
        if !view.active() || view.tick.borrow().is_some() {
            return false;
        }
        let previous = gdk::GLContext::current();
        let valid = view.current().is_some()
            && view.scene.borrow().as_ref().is_some_and(|scene| {
                scene.texture_count() == 1 + view.cards.borrow().len()
                    && scene.sample_frame(&view.area)
            });
        restore_context(previous);
        valid
    }

    pub(in crate::shell) fn fixture_carousel_widget(&self) -> Option<gtk::Widget> {
        let view = self.overview.carousel.view()?;
        if !view.active() || !view.host.is_mapped() {
            return None;
        }
        assert!(!view.host.accepts_focus() && !view.host.gets_focus_on_map());
        assert!(!view.host.is_active() && !view.host.is_decorated());
        Some(view.root.clone().upcast())
    }

    /// Capture our rendered widgets with the panel in its foreground
    /// position. Compositor tests cover actual stacking and hit testing.
    pub(in crate::shell) fn fixture_carousel_picture(&self) -> cairo::ImageSurface {
        let view = self.overview.carousel.view().unwrap();
        assert!(self.fixture_carousel_frame());
        view.host.check_resize();
        let (w, h) = (view.root.allocated_width(), view.root.allocated_height());
        assert_eq!(
            (w, h),
            (view.area.allocated_width(), view.area.allocated_height())
        );
        let mut dock_offset = 0.;
        if view.on_panel() && w > self.window.allocated_width() {
            // An extra-wide test allocation can reuse the real Dock's
            // centered contents with transparent space on either side.
            assert!(self.taskbar().is_dock());
            dock_offset = f64::from(w - self.window.allocated_width()) / 2.;
        } else if view.on_panel() {
            assert_eq!(
                (w, h),
                (
                    self.window.allocated_width(),
                    self.window.allocated_height()
                )
            );
        }
        let image = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
        let cr = cairo::Context::new(&image).unwrap();
        view.root.draw(&cr);
        if let Some(layers) = self.layers.as_ref().filter(|_| view.on_panel()) {
            layers.panel.check_resize();
            assert!(layers.panel.is_mapped());
            assert!(self
                .taskbar()
                .root
                .child()
                .unwrap()
                .downcast::<gtk::Revealer>()
                .unwrap()
                .reveals_child());
            cr.translate(dock_offset, 0.);
            if !self.taskbar().top() {
                cr.translate(0., (h - layers.panel.allocated_height()) as f64);
            }
            layers.panel.child().unwrap().draw(&cr);
        }
        image
    }

    /// Exercise full-size GPU buffers for additional logical output shapes
    /// without changing the guest compositor resolution. Secondary monitors
    /// have wallpaper but no second copy of Aster's interactive panel.
    pub(in crate::shell) fn fixture_carousel_output(&self, w: i32, h: i32, panel: bool) {
        let view = self.overview.carousel.view().unwrap();
        assert!(!view.active());
        let output = Output::current(self, None).unwrap();
        // Leave the layer-shell role unchanged. The child paints a bounded
        // logical desktop independently of the guest's virtual output.
        view.root.set_halign(gtk::Align::Start);
        view.root.set_valign(gtk::Align::Start);
        view.root.set_size_request(w, h);
        let bars = if panel { output.bars(self) } else { (0, 0) };
        view.arrange(w, h, bars, 1).unwrap();
        view.background
            .replace(Some(output.backdrop(self).unwrap()));
        view.on_panel.set(panel);
        let (ids, index, title): (&[u32], usize, &str) = if panel {
            (&[1, 2, 3, 4, 5, 6, 7, 8], 1, "Travel photographs")
        } else {
            (&[1, 2, 3, 4, 5, 6], 0, "Summer photographs")
        };
        let cards = geometry::neighborhood(ids, index);
        for card in &cards {
            let (label, icon) = match card.id {
                1 => ("Photos", "image-x-generic-symbolic"),
                2 => ("Lumen", crate::lumen::APP_ID),
                3 => ("Editor", "accessories-text-editor-symbolic"),
                4 => ("Calendar", "x-office-calendar-symbolic"),
                5 => ("Terminal", "utilities-terminal-symbolic"),
                7 => ("Aster", crate::SHELL_ID),
                8 => ("Web", "web-browser-symbolic"),
                _ => ("Mail", "mail-unread-symbolic"),
            };
            let icon = crate::ui::system_icons::application_icon(icon)
                .unwrap_or_else(|| gio::ThemedIcon::new(icon).upcast());
            let tile = Tile::compose(&view, card.id, label, None, label, Some(icon)).unwrap();
            view.tiles.borrow_mut().insert(card.id, tile);
        }
        view.show(cards, index, ids.len(), false, title);
    }

    /// Allow multiple compositor frame requests in a deliberately slow
    /// software test seat. Other tests cover unmodified dismissal timing.
    pub(in crate::shell) fn fixture_hold_carousel(&self) {
        assert!(self.overview.carousel.view().unwrap().active());
        self.overview.timeout.take().unwrap().remove();
    }

    pub(in crate::shell) fn fixture_carousel_center(&self) -> Option<[u8; 3]> {
        let view = self.overview.carousel.view()?;
        let previous = gdk::GLContext::current();
        let color = view
            .current()
            .and_then(|_| view.scene.borrow().as_ref()?.sample_center(&view.area));
        restore_context(previous);
        color
    }

    pub(in crate::shell) fn fixture_carousel_pixels(&self, id: u32) -> Option<(u64, u32)> {
        let view = self.overview.carousel.view()?;
        let frames = view.live.frames.borrow();
        let frame = frames.get(&id)?;
        let image = &frame.image;
        let mut sample = 0u32;
        let offset = image.stride() * image.height().div_euclid(2) + (image.width() / 2) * 4;
        image
            .with_data(|data| {
                sample = u32::from_ne_bytes(data[offset as usize..][..4].try_into().unwrap());
            })
            .unwrap();
        Some((frame.serial, sample & 0x00ff_ffff))
    }

    pub(in crate::shell) fn fixture_carousel_empty(&self) {
        let view = self.overview.carousel.view().unwrap();
        assert!(!view.active());
        assert!(!view.host.is_mapped());
        assert!(view.background.borrow().is_none());
        assert!(view.cards.borrow().is_empty());
        assert!(view.tiles.borrow().is_empty());
        assert!(view.live.frames.borrow().is_empty());
        assert!(view.live.disconnected());
        assert!(view.title.text().is_empty());
        assert!(view
            .root
            .accessible()
            .unwrap()
            .name()
            .is_none_or(|s| s.is_empty()));
        assert!(view.tick.borrow().is_none());
        assert_eq!(view.scene.borrow().as_ref().unwrap().texture_count(), 0);
    }

    pub(in crate::shell) fn fixture_lose_carousel(self: &Rc<Self>) {
        let view = self.overview.carousel.view().unwrap();
        view.release();
        self.carousel_failed(&view);
    }
}
