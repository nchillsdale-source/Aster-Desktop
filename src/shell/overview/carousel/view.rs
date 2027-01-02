mod live;
use super::{
    art::Tile,
    display::Output,
    geometry::{self, Position, Viewport},
    *,
};
use crate::svg::carousel_gpu::{Face, Scene};

pub(super) struct View {
    owner: Weak<Shell>,
    host: gtk::Window,
    root: gtk::Overlay,
    caption: gtk::Box,
    showing: Cell<bool>,
    on_panel: Cell<bool>,
    frame: Cell<Option<Viewport>>,
    pub(super) artwork_width: Cell<i32>,
    background: RefCell<Option<cairo::ImageSurface>>,
    pub(super) area: gtk::GLArea,
    title: gtk::Label,
    count: gtk::Label,
    scene: RefCell<Option<Scene>>,
    cards: RefCell<Vec<Position>>,
    pub(super) tiles: RefCell<HashMap<u32, Tile>>,
    live: live::Images,
    serial: Cell<u64>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    turn: Cell<f32>,
    pub(super) reverse: Cell<bool>,
}

impl View {
    pub(super) fn attach(shell: &Rc<Shell>, node: &str) -> Option<Rc<Self>> {
        Self::build(shell, |context| Scene::new(context, node))
    }

    fn build(
        shell: &Rc<Shell>,
        prepare: impl FnOnce(gdk::GLContext) -> Option<Scene>,
    ) -> Option<Rc<Self>> {
        let host = gtk::Window::new(gtk::WindowType::Toplevel);
        host.set_widget_name("carousel-output");
        host.set_decorated(false);
        host.set_default_size(1, 1);
        host.set_accept_focus(false);
        host.set_focus_on_map(false);
        host.set_skip_taskbar_hint(true);
        if shell.layers.is_some() {
            // Four anchors, negative exclusive zone and no keyboard focus.
            // The compositor keeps this client's panel above the scene.
            if !crate::nested::floating(&host, c"aster-carousel", false) {
                host.close();
                return None;
            }
        } else if !cfg!(test) {
            host.close();
            return None;
        }
        let root = gtk::Overlay::new();
        root.set_widget_name("overview-carousel");
        if let Some(info) = root.accessible() {
            info.set_role(gtk::atk::Role::Notification);
        }
        let area = gtk::GLArea::new();
        area.set_widget_name("carousel-scene");
        area.set_required_version(3, 2);
        area.set_has_alpha(true);
        area.set_auto_render(false);
        area.set_can_focus(false);
        area.set_hexpand(true);
        area.set_vexpand(true);
        root.add(&area);
        let caption = ui::vbox(8);
        caption.set_valign(gtk::Align::End);
        caption.style_context().add_class("carousel-caption");
        let title = ui::label("", "carousel-window");
        title.set_xalign(0.5);
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_single_line_mode(true);
        title.set_max_width_chars(1);
        caption.add(&title);
        let count = ui::label("", "carousel-count");
        let row = ui::hbox(17);
        row.set_halign(gtk::Align::Center);
        let separator = || {
            let line = gtk::Separator::new(gtk::Orientation::Horizontal);
            line.set_valign(gtk::Align::Center);
            line.set_width_request(52);
            line
        };
        row.add(&separator());
        row.add(&count);
        row.add(&separator());
        caption.add(&row);
        root.add_overlay(&caption);
        root.set_overlay_pass_through(&caption, true);
        host.add(&root);
        root.show_all();
        // Do not pass a click to a document hidden by this full-screen
        // layer. Aster's panel has its own input region above this one.
        host.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::TOUCH_MASK);
        host.connect_button_press_event(glib::clone!(@weak shell =>
        @default-return glib::Propagation::Stop, move |_, _| {
            shell.dismiss_carousel();
            glib::Propagation::Stop
        }));
        host.connect_touch_event(glib::clone!(@weak shell =>
        @default-return glib::Propagation::Stop, move |_, _| {
            shell.dismiss_carousel();
            glib::Propagation::Stop
        }));
        let view = Rc::new(Self {
            owner: Rc::downgrade(shell),
            host,
            caption,
            showing: Cell::new(false),
            on_panel: Cell::new(false),
            frame: Cell::new(None),
            artwork_width: Cell::new(640),
            background: RefCell::default(),
            root,
            area,
            title,
            count,
            scene: RefCell::default(),
            cards: RefCell::default(),
            tiles: RefCell::default(),
            live: live::Images::default(),
            serial: Cell::new(0),
            tick: RefCell::default(),
            turn: Cell::new(0.),
            reverse: Cell::new(false),
        });
        // Realize only after the desktop has reported a hardware renderer.
        // The controls layer and the switcher stay hidden during preparation.
        let previous = gdk::GLContext::current();
        view.area.realize();
        let scene = view.current().and_then(prepare);
        restore_context(previous);
        if scene.is_none() {
            view.host.close();
            return None;
        }
        view.scene.replace(scene);
        view.host
            .connect_unmap(glib::clone!(@weak view, @weak shell => move |_| {
                if view.active() {
                    shell.dismiss_carousel();
                }
            }));
        view.area
            .connect_render(glib::clone!(@weak view, @weak shell =>
                @default-return glib::Propagation::Stop, move |_, _| {
                    if view.active() && !view.draw() && view.scene.take().is_some() {
                        shell.carousel_failed(&view);
                    }
                    glib::Propagation::Stop
                }
            ));
        view.area
            .connect_draw(glib::clone!(@weak view, @weak shell =>
                @default-return glib::Propagation::Stop, move |area, _| {
                    if area.error().is_some() || view.scene.borrow().is_none() {
                        shell.carousel_failed(&view);
                        return glib::Propagation::Stop;
                    }
                    glib::Propagation::Proceed
                }
            ));
        view.area
            .connect_unrealize(glib::clone!(@weak view, @weak shell => move |_| {
                if view.scene.borrow().is_some() {
                    view.release();
                    shell.carousel_failed(&view);
                }
            }));
        Some(view)
    }

    fn current(&self) -> Option<gdk::GLContext> {
        if !self.area.is_realized() || self.area.error().is_some() {
            return None;
        }
        self.area.make_current();
        let context = self.area.context()?;
        (self.area.error().is_none() && gdk::GLContext::current().as_ref() == Some(&context))
            .then_some(context)
    }

    fn release(&self) {
        let previous = gdk::GLContext::current();
        self.current();
        self.scene.take();
        restore_context(previous);
    }

    pub(super) fn detach(self: &Rc<Self>) {
        self.hide();
        self.release();
        self.host.close();
    }

    pub(super) fn active(&self) -> bool {
        self.showing.get()
    }

    pub(super) fn on_panel(&self) -> bool {
        self.on_panel.get()
    }

    pub(super) fn all_live(&self, ids: &[u32]) -> bool {
        self.cards
            .borrow()
            .iter()
            .all(|card| ids.contains(&card.id))
    }

    pub(super) fn next_serial(&self) -> u64 {
        let serial = self.serial.get().wrapping_add(1);
        self.serial.set(serial);
        serial
    }

    pub(super) fn present(
        self: &Rc<Self>,
        shell: &Rc<Shell>,
        active: Option<u32>,
        cards: Vec<Position>,
        index: usize,
        reverse: bool,
        title: &str,
    ) -> bool {
        if self.scene.borrow().is_none() || self.area.error().is_some() || !self.area.is_realized()
        {
            shell.carousel_failed(self);
            return false;
        }
        if !self.active() && self.prepare_output(shell, active).is_none() {
            return false;
        }
        let count = shell.overview.history.borrow().ring.len();
        if count < 2 || !self.sync_tiles(shell, &cards, index, count) {
            return false;
        }
        self.show(cards, index, count, reverse, title);
        if !self.active() {
            return false;
        }
        shell.taskbar().windows().switcher_visible(true);
        self.refresh_live(shell);
        if self.on_panel() {
            shell.taskbar().refresh();
        }
        true
    }

    fn prepare_output(&self, shell: &Shell, active: Option<u32>) -> Option<()> {
        let output = Output::current(shell, active)?;
        if shell.layers.is_some() {
            if !crate::nested::overlay_monitor(&self.host, &output.monitor) {
                return None;
            }
        } else {
            #[cfg(test)]
            self.host.resize(output.width, output.height);
        }
        self.arrange(
            output.width,
            output.height,
            output.bars(shell),
            output.monitor.scale_factor(),
        )?;
        self.background.replace(Some(output.backdrop(shell)?));
        self.on_panel.set(output.on_panel);
        Some(())
    }

    fn arrange(&self, w: i32, h: i32, (top, bottom): (i32, i32), scale: i32) -> Option<()> {
        let style = self.caption.style_context();
        for (name, active) in [("compact", h < 650), ("large", h >= 1250)] {
            if active {
                style.add_class(name);
            } else {
                style.remove_class(name);
            }
        }
        self.caption.set_margin_start(w / 14);
        self.caption.set_margin_end(w / 14);
        self.caption.set_margin_bottom(0);
        let frame = Viewport::fit(w, h, top, bottom, self.caption.preferred_height().1)?;
        self.caption.set_margin_bottom(frame.title_bottom);
        self.artwork_width.set(frame.texture_width(w, scale));
        self.frame.set(Some(frame));
        Some(())
    }

    /// Some clients set a provisional app ID before the final window maps.
    /// Replace its artwork without changing focus, pose or dismissal time.
    pub(super) fn reconcile(
        self: &Rc<Self>,
        shell: &Shell,
        index: usize,
        count: usize,
        title: &str,
    ) -> bool {
        self.set_caption(index, count, title);
        if !self.sync_tiles(shell, &self.cards.borrow(), index, count) {
            return false;
        }
        self.refresh_live(shell);
        true
    }

    fn sync_tiles(
        self: &Rc<Self>,
        shell: &Shell,
        cards: &[Position],
        index: usize,
        count: usize,
    ) -> bool {
        self.tiles
            .borrow_mut()
            .retain(|id, _| cards.iter().any(|card| card.id == *id));
        let windows = shell.taskbar().windows();
        let mut apps = Vec::with_capacity(cards.len());
        for card in cards {
            let Some(app_id) = windows.switcher_app(card.id) else {
                return false;
            };
            apps.push((card, app_id));
        }
        for (card, app_id) in &apps {
            let duplicate = apps
                .iter()
                .any(|(other, name)| other.id != card.id && name == app_id);
            let position = duplicate.then(|| {
                (index as i64 + i64::from(card.offset)).rem_euclid(count as i64) as usize + 1
            });
            if self
                .tiles
                .borrow()
                .get(&card.id)
                .is_some_and(|t| t.position == position && t.app_id == *app_id)
            {
                continue;
            }
            let Some(tile) = Tile::new(self, shell, card.id, app_id, position) else {
                return false;
            };
            self.tiles.borrow_mut().insert(card.id, tile);
            if self.active() {
                self.area.queue_render();
            }
        }
        true
    }

    pub(super) fn set_caption(&self, index: usize, count: usize, title: &str) {
        let number = format!("{} / {count}", index + 1);
        if self.title.text() == title && self.count.text() == number {
            return;
        }
        self.title.set_text(title);
        self.count.set_text(&number);
        ui::accessible_name(
            &self.root,
            &format!("{} {} {count} · {title}", index + 1, tr("of")),
        );
    }

    fn show(
        self: &Rc<Self>,
        cards: Vec<Position>,
        index: usize,
        count: usize,
        reverse: bool,
        title: &str,
    ) {
        self.stop_tick();
        let previous = self.active().then(|| self.turn.get());
        let turn = geometry::retarget(previous, reverse);
        self.turn.set(turn);
        self.reverse.set(reverse);
        self.cards.replace(cards);
        self.set_caption(index, count, title);
        if !self.showing.replace(true) {
            self.warm_local();
            self.host.show();
        }
        self.area.queue_render();

        let start = glib::monotonic_time();
        let duration = f64::from(effects::switching().duration_ms) * 1000.;
        let tick = self.area.add_tick_callback(glib::clone!(
            @weak self as view => @default-return glib::ControlFlow::Break,
            move |area, clock| {
                let elapsed = (clock.frame_time() - start) as f64 / duration;
                let t = elapsed.clamp(0., 1.);
                view.turn.set(turn * (1. - effects::ease(t) as f32));
                area.queue_render();
                if t >= 1. {
                    view.tick.take();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            }
        ));
        self.tick.replace(Some(tick));
    }

    fn stop_tick(&self) {
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
    }

    fn draw(&self) -> bool {
        let Some(frame) = self.frame.get() else {
            return false;
        };
        let background = self.background.borrow();
        let Some(backdrop) = background.as_ref() else {
            return false;
        };
        let poses = geometry::poses(&self.cards.borrow(), self.turn.get());
        let tiles = self.tiles.borrow();
        let images = self.live.frames.borrow();
        let mut faces = Vec::with_capacity(poses.len());
        let floor = if accessibility::high_contrast() {
            0.82
        } else {
            0.63
        };
        for pose in poses {
            let Some(tile) = tiles.get(&pose.id) else {
                return false;
            };
            let (serial, art) = if let Some(live) = images
                .get(&pose.id)
                .filter(|f| f.target.lease == tile.lease)
            {
                (live.serial, &live.image)
            } else {
                let Some(image) = tile.fallback(&self.area) else {
                    return false;
                };
                (tile.serial, image)
            };
            faces.push(Face {
                serial,
                art,
                perspective: frame.project(pose.perspective),
                light: pose.light.max(floor),
            });
        }
        self.scene.borrow_mut().as_mut().is_some_and(|scene| {
            scene
                .draw(&self.area, backdrop, frame.title_top, &faces)
                .is_some()
        })
    }

    pub(super) fn hide(self: &Rc<Self>) {
        self.stop_tick();
        self.live.clear();
        self.cards.borrow_mut().clear();
        self.tiles.borrow_mut().clear();
        self.background.take();
        self.frame.take();
        if !self.showing.replace(false) {
            return;
        }
        self.host.hide();
        if let Some(shell) = self.owner.upgrade() {
            shell.taskbar().windows().switcher_visible(false);
            if self.on_panel.replace(false) {
                shell.taskbar().refresh();
            }
        }
        self.title.set_text("");
        self.count.set_text("");
        ui::accessible_name(&self.root, "");
        let previous = gdk::GLContext::current();
        let cleared = self.current().is_some()
            && self
                .scene
                .borrow_mut()
                .as_mut()
                .is_some_and(|scene| scene.clear(&self.area).is_some());
        if !cleared && self.scene.take().is_some() {
            if let Some(shell) = self.owner.upgrade() {
                shell.carousel_failed(self);
            }
        }
        restore_context(previous);
    }
}

fn restore_context(context: Option<gdk::GLContext>) {
    if let Some(context) = context {
        context.make_current();
    } else {
        gdk::GLContext::clear_current();
    }
}

#[cfg(test)]
mod fixture;
