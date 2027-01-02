//! Aster Canvas is a temporary view of the existing project and toplevel
//! registries. Closing it drops the scene, names, coordinates and gestures.
//! Neither wallpaper nor window pixels are read or saved.
mod cards;
mod input;
mod map;
mod model;
mod preferences;
mod zoom;
use super::*;
use crate::{locale::tr, ui::preferences::form};
use cards::Card;
use model::{Desk, Geometry, Item, Project, Scene, Target};
use preferences::{Options, MAX, MIN};

#[derive(Default)]
pub(super) struct Canvas {
    view: RefCell<Weak<View>>,
}

impl Shell {
    pub(super) fn bind_canvas(self: &Rc<Self>) {
        let windows = self.taskbar().windows();
        windows.connect_changed(glib::clone!(@weak self as shell =>move ||{
            let current=shell.canvas.view.borrow().upgrade();
            if let Some(view)=current{view.queue(false);}
        }));
        windows.connect_tasks_changed(
            glib::clone!(@weak self as shell =>move ||shell.refresh_canvas()),
        );
    }

    pub(crate) fn refresh_canvas(&self) {
        if let Some(view) = self.canvas.view.borrow().upgrade() {
            view.queue(true);
        }
    }

    pub(super) fn canvas_panel(self: &Rc<Self>) -> gtk::Widget {
        self.end_cycle();
        View::build(self)
    }

    pub(super) fn focus_canvas(&self) {
        if let Some(view) = self.canvas.view.borrow().upgrade() {
            view.focus(Focus::Desk(Some(self.workspaces.borrow().active().id)));
        }
    }

    pub(super) fn canvas_key(self: &Rc<Self>, event: &gdk::EventKey) -> bool {
        let view = self.canvas.view.borrow().upgrade();
        view.is_some_and(|view| view.key(event))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shape {
    columns: usize,
    rows: usize,
    map_height: i32,
    list_rows: i32,
    inset_x: i32,
    inset_y: i32,
}

impl Shape {
    fn fit(width: i32, height: i32, scale: i32, count: usize) -> Self {
        let scale = scale.clamp(MIN, MAX);
        let mut columns =
            (((width.max(1) + 10) * 100 / (330 * scale)).clamp(1, 4) as usize).min(count.max(1));
        let rows = if height >= 2 * (150 + scale * 6 / 5) + 14 && count > columns {
            2
        } else {
            1
        };
        // Balance two short rows (four desktops should form a 2×2 map)
        // and scale the actual card footprint even on sparse pages.
        if rows == 2 {
            columns = columns.min(count.div_ceil(rows));
        }
        let tile_width = if columns == 1 { 860 } else { 500 };
        let tile_height = if rows == 1 { 478 } else { 312 };
        let grid_width = (tile_width * scale / 100 + 12) * columns as i32 - 12;
        let grid_height = (tile_height * scale / 100 + 12) * rows as i32 - 12;
        let inset_x = ((width - grid_width) / 2).max(0);
        let inset_y = ((height - grid_height) / 2).max(0);
        let room = (height - inset_y * 2 + 12) / rows as i32 - 12;
        let list_rows = ((room - 84 - scale) / 48).clamp(1, 4);
        let map_height = (scale * 6 / 5).min((room - 76 - list_rows * 48).max(76));
        Self {
            columns,
            rows,
            map_height,
            list_rows,
            inset_x,
            inset_y,
        }
    }

    fn capacity(self) -> usize {
        (self.columns * self.rows).max(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Desk(Project),
    Row(Target, bool),
}

struct View {
    shell: Weak<Shell>,
    options: Options,
    scale: Cell<i32>,
    shape: Cell<Shape>,
    scene: RefCell<Scene>,
    geometry: RefCell<Geometry>,
    offset: Cell<usize>,
    cards: RefCell<Vec<Card>>,
    root: glib::WeakRef<gtk::Overlay>,
    scroll: gtk::ScrolledWindow,
    grid: gtk::Grid,
    minus: gtk::Button,
    reset: gtk::Button,
    plus: gtk::Button,
    message: gtk::Label,
    cancel: gtk::Button,
    previous: gtk::Button,
    page: gtk::Label,
    next: gtk::Button,
    scheduled: Cell<bool>,
    dirty: Cell<bool>,
    drag_epoch: Rc<Cell<u64>>,
    drag_source: glib::WeakRef<gtk::Button>,
    moving: Cell<Option<Target>>,
    flight: zoom::Flight,
}

fn icon_button(id: &str, icon: &str, action: &str) -> gtk::Button {
    let b = ui::icon_button(icon, tr(action));
    b.set_widget_name(id);
    b.set_size_request(44, 44);
    b
}

impl View {
    fn build(shell: &Rc<Shell>) -> gtk::Widget {
        let root = gtk::Overlay::new();
        root.set_widget_name("aster-canvas");
        root.style_context().add_class("aster-canvas");
        let column = ui::vbox(10);
        let head = ui::hbox(5);
        let title = ui::short(tr("Aster Canvas"), "canvas-title", 25);
        head.pack_start(&title, true, true, 0);
        let minus = icon_button("canvas-smaller", "zoom-out-symbolic", "Zoom out · Ctrl+−");
        let reset = ui::button("100%", "canvas-reset");
        reset.set_widget_name("canvas-reset");
        reset.set_height_request(44);
        reset.set_tooltip_text(Some(tr("Reset zoom · Ctrl+0")));
        let plus = icon_button("canvas-larger", "zoom-in-symbolic", "Zoom in · Ctrl++");
        let settings = icon_button(
            "canvas-preferences",
            "preferences-system-symbolic",
            "Canvas settings",
        );
        let close = icon_button(
            "canvas-close",
            "window-close-symbolic",
            "Close Canvas · Esc",
        );
        for b in [&minus, &reset, &plus, &settings, &close] {
            head.add(b);
        }
        column.add(&head);
        let grid = gtk::Grid::new();
        grid.set_widget_name("canvas-grid");
        grid.set_row_spacing(12);
        grid.set_column_spacing(12);
        grid.set_column_homogeneous(true);
        grid.set_row_homogeneous(true);
        grid.set_vexpand(true);
        grid.set_hexpand(true);
        let scroll = ui::scroll(&grid);
        ui::accessible_name(&scroll, tr("Project desktops"));
        column.pack_start(&scroll, true, true, 0);
        let footer = ui::hbox(6);
        let projects = icon_button("canvas-projects", "folder-symbolic", "Manage workspaces");
        let message = ui::short("", "canvas-help", 68);
        message.set_widget_name("canvas-status");
        if let Some(a) = message.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        let cancel = form::action("canvas-cancel", "Cancel", false);
        let previous = icon_button(
            "canvas-prev",
            "go-previous-symbolic",
            "Previous Page · Page Up",
        );
        let page = ui::label("", "canvas-page");
        let next = icon_button("canvas-next", "go-next-symbolic", "Next Page · Page Down");
        for widget in [
            cancel.upcast_ref::<gtk::Widget>(),
            previous.upcast_ref(),
            next.upcast_ref(),
            page.upcast_ref(),
        ] {
            widget.show_all();
            widget.set_no_show_all(true);
            widget.hide();
        }
        footer.add(&projects);
        footer.pack_start(&message, true, true, 0);
        footer.add(&cancel);
        footer.add(&previous);
        footer.add(&page);
        footer.add(&next);
        column.add(&footer);
        root.add(&column);
        let options = Options::open();
        let scene = Scene::capture(shell, options);
        let shape = Shape::fit(1080, 570, options.zoom, scene.desks.len());
        let view = Rc::new(Self {
            shell: Rc::downgrade(shell),
            options,
            scale: Cell::new(options.zoom),
            shape: Cell::new(shape),
            offset: Cell::new(scene.current() / shape.capacity() * shape.capacity()),
            scene: RefCell::new(scene),
            geometry: RefCell::new(Geometry::capture(shell)),
            cards: RefCell::default(),
            root: root.downgrade(),
            scroll,
            grid,
            minus,
            reset,
            plus,
            message,
            cancel,
            previous,
            page,
            next,
            scheduled: Cell::default(),
            dirty: Cell::default(),
            drag_epoch: Rc::default(),
            drag_source: glib::WeakRef::new(),
            moving: Cell::default(),
            flight: zoom::Flight::default(),
        });
        shell.canvas.view.replace(Rc::downgrade(&view));
        settings.connect_clicked(
            glib::clone!(@weak shell=> move |b| if b.is_mapped(){shell.show_setting("canvas");}),
        );
        projects.connect_clicked(
            glib::clone!(@weak shell=> move |b| if b.is_mapped(){shell.show(Page::Workspaces);}),
        );
        close.connect_clicked(
            glib::clone!(@weak shell=>move|b|if b.is_mapped(){shell.close_page(Page::Canvas);}),
        );
        view.bind();
        view.render(None);
        // The overlay is the sole owner. The shell keeps no titles or
        // view callbacks alive after the last root widget disappears.
        root.connect_unmap(glib::clone!(@weak view=>move |_|view.invalidate()));
        root.connect_map(move |root| {
            view.queue(false);
            // Let the initial monitor-dependent layout reach the child
            // cards before measuring the current desktop for the zoom.
            let ready = Cell::new(false);
            root.add_tick_callback(
                glib::clone!(@weak view => @default-return glib::ControlFlow::Break, move |_,_| {
                    if !ready.replace(true) { return glib::ControlFlow::Continue; }
                    view.appear();
                    glib::ControlFlow::Break
                }),
            );
        });
        root.upcast()
    }

    fn host(&self) -> Option<Rc<Shell>> {
        self.shell.upgrade().filter(|s| {
            self.scroll.is_mapped() && s.active_page() == Some(Page::Canvas) && !s.presenting()
        })
    }

    fn invalidate(&self) {
        self.drag_epoch.set(self.drag_epoch.get().wrapping_add(1));
        self.drag_source.set(None);
        self.flight.cancel();
    }

    fn layout(&self) -> Shape {
        Shape::fit(
            crate::accessibility::reading_width(self.scroll.allocated_width()),
            crate::accessibility::reading_width(self.scroll.allocated_height()),
            self.scale.get(),
            self.scene.borrow().desks.len(),
        )
    }

    fn resize(self: &Rc<Self>) {
        if self.host().is_none() || self.flight.entering() {
            return;
        }
        let shape = self.layout();
        if self.shape.replace(shape) != shape {
            self.render(self.focused());
        }
    }

    // Coalesce geometry and membership updates. A move/resize changes
    // only the overlay allocations, preserving focus and scroll position.
    fn queue(self: &Rc<Self>, full: bool) {
        if full {
            self.dirty.set(true);
        }
        if self.scheduled.replace(true) {
            return;
        }
        glib::timeout_add_local_once(
            Duration::from_millis(55),
            glib::clone!(@weak self as view=>move||{
                view.scheduled.set(false);
                let Some(shell)=view.host() else{return};
                if view.dragging() || view.flight.entering(){view.queue(false);return;}
                let geometry=Geometry::capture(&shell);
                if geometry != *view.geometry.borrow(){
                    view.geometry.replace(geometry);
                    for tile in view.cards.borrow().iter(){
                        tile.map.queue_allocate();
                        tile.map.queue_draw();
                    }
                }
                if view.dirty.replace(false){
                    let scene=Scene::capture(&shell,view.options);
                    if scene!=*view.scene.borrow(){
                        let focus=view.focused();
                        let stale=view.moving.get().is_some_and(|target|scene.revision!=view.scene.borrow().revision || !scene.find(target).is_some_and(|w| w.movable));
                        if stale{view.moving.set(None);}
                        view.scene.replace(scene);
                        view.shape.set(view.layout());
                        view.render(focus);
                        if stale{view.status(tr("This window changed. Select it again."));}
                    }
                }
            }),
        );
    }

    fn status(&self, text: &str) {
        self.message.set_text(text);
        self.message.set_tooltip_text(Some(text));
        ui::accessible_name(&self.message, text);
    }

    fn render(self: &Rc<Self>, focus: Option<Focus>) {
        self.invalidate();
        self.cards.borrow_mut().clear();
        for widget in self.grid.children() {
            self.grid.remove(&widget);
        }
        let scene = self.scene.borrow();
        let tracked = focus.and_then(|f| match f {
            Focus::Desk(id) => scene.desk(id),
            Focus::Row(target, _) => scene
                .desks
                .iter()
                .position(|d| d.items.iter().any(|w| w.target == target)),
        });
        let shape = self.shape.get();
        self.grid.set_margin_start(shape.inset_x);
        self.grid.set_margin_end(shape.inset_x);
        self.grid.set_margin_top(shape.inset_y);
        self.grid.set_margin_bottom(shape.inset_y);
        let capacity = shape.capacity();
        let at = tracked
            .unwrap_or_else(|| self.offset.get())
            .min(scene.desks.len().saturating_sub(1));
        let start = at / capacity * capacity;
        self.offset.set(start);
        let allowed = if let Some(target) = self.moving.get().and_then(|w| scene.find(w)) {
            self.status(&format!(
                "{} · {}",
                tr("Choose where to move"),
                target.title
            ));
            true
        } else {
            self.status(tr(if !scene.connected {
                "Open a full Aster session for application windows."
            } else if scene
                .desks
                .iter()
                .any(|d| d.items.iter().any(|w| w.movable))
            {
                "Drag a window to a desktop or press Ctrl+M to move it."
            } else {
                "Choose a desktop to open it. Use the folder to manage projects."
            }));
            false
        };
        self.cancel.set_visible(allowed);
        self.minus.set_sensitive(self.scale.get() > MIN);
        self.plus.set_sensitive(self.scale.get() < MAX);
        let level = format!("{}%", self.scale.get());
        self.reset.set_label(&level);
        ui::accessible_name(
            &self.reset,
            &format!("{} · {level}", tr("Reset zoom · Ctrl+0")),
        );
        let pages = scene.desks.len().div_ceil(capacity).max(1);
        self.page
            .set_text(&format!("{} / {pages}", start / capacity + 1));
        self.page.set_visible(pages > 1);
        self.previous.set_visible(pages > 1);
        self.next.set_visible(pages > 1);
        self.previous.set_sensitive(start > 0);
        self.next
            .set_sensitive(start + capacity < scene.desks.len());
        for (i, desk) in scene.desks.iter().skip(start).take(capacity).enumerate() {
            let card = Card::build(self, desk);
            self.grid.attach(
                &card.root,
                (i % shape.columns) as i32,
                (i / shape.columns) as i32,
                1,
                1,
            );
            self.cards.borrow_mut().push(card);
        }
        drop(scene);
        self.grid.show_all();
        if let Some(focus) = focus {
            self.focus(focus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_keeps_a_desktop_available_and_limits_live_buttons() {
        for size in [(1, 1), (320, 220), (700, 420), (1080, 585), (3000, 1080)] {
            let mut prior = usize::MAX;
            for scale in MIN..=MAX {
                let shape = Shape::fit(size.0, size.1, scale, 150);
                assert!((1..=8).contains(&shape.capacity()));
                assert!(shape.capacity() <= prior);
                prior = shape.capacity();
            }
        }
        assert_eq!(Shape::fit(1080, 580, 100, 2).capacity(), 2);
        assert_eq!(Shape::fit(1080, 580, 100, 4).columns, 2);
        assert_eq!(Shape::fit(1080, 580, 100, 6).capacity(), 6);
        let out = Shape::fit(1080, 585, 60, 2);
        let into = Shape::fit(1080, 585, 140, 2);
        assert!(out.inset_x > into.inset_x && out.inset_y > into.inset_y);
    }
}
