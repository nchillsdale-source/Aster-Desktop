//! The widget canvas contains no desktop-file scanner or application icons.
//! The board owns one persistent GTK canvas. Its workspace
//! owns the cards, their saved state and the currently playing wallpaper.
mod activity;
mod calculator;
mod changes;
mod checklist;
mod converter;
mod data;
mod editor;
mod focus;
mod git;
mod grid;
mod layout;
mod model;
mod templates;
mod views;
pub(crate) mod wallpaper;
mod watch;

use crate::config;
#[cfg(test)]
use crate::landscape;
use data::Readings;
use gtk::prelude::*;
pub(crate) use model::Kind;
use model::{Card, Desktop, Recipe};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

/// Use the same bundled artwork at every entry point. Some icon themes
/// draw the generic grid as a field of tiny dots at title-bar sizes.
pub(crate) const ICON: &str = "aster-widgets";

/// During a drag, keep the active tile under the pointer without continuously
/// changing its saved anchor or sliding its neighbors out of the way.
#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    offset: (f64, f64),
    start: (i32, i32),
    target: (i32, i32),
    moving: bool,
}

pub struct Board {
    pub canvas: gtk::Overlay,
    layout: gtk::Layout,
    active: RefCell<Rc<Workspace>>,
    windows: std::cell::OnceCell<Weak<crate::windows::Windows>>,
    gaming: Cell<bool>,
}

/// Only the board keeps this model alive. Every project-specific callback
/// targets it weakly, including delayed text edits and SVG loads. Replacing it
/// invalidates the previous visit even if we immediately return to the same ID.
struct Workspace {
    id: u64,
    canvas: gtk::Overlay,
    layout: gtk::Layout,
    desktop: RefCell<Desktop>,
    library_revision: Cell<u64>,
    wall: wallpaper::State,
    git: Rc<git::State>,
    changes: Rc<changes::Changes>,
    agents: activity::Agents,
    drag: Cell<Option<Drag>>,
    reflow_queued: Cell<bool>,
    views: RefCell<Vec<views::View>>,
    language: crate::ui::preferences::Observers,
    metrics: RefCell<Readings>,
    sampling: RefCell<Option<Rc<data::Sampler>>>,
    open: Rc<dyn Fn(Option<usize>)>,
    countdown: Cell<Option<glib::SourceId>>,
    pending_write: RefCell<Option<glib::SourceId>>,
    dirty: Cell<bool>,
    report: Rc<dyn Fn(&str)>,
}

/// Keep an action tied to this particular rendering of one installed
/// card. Queued GTK edits must never write to a replacement at the same
/// index after a rebuild, removal or project switch.
#[derive(Clone)]
struct Binding {
    workspace: Weak<Workspace>,
    root: glib::WeakRef<gtk::Box>,
    index: usize,
    version: Rc<()>,
}

// A truncated number can be mistaken for a different answer. Measure the
// actual font (including the user's text scale) and shrink only when needed.
// Reserve stable row height in CSS to avoid moving controls while typing.
fn fit_number(result: &gtk::Label) {
    let last = Cell::new(100);
    result.connect_size_allocate(move |label, allocation| {
        let room = allocation.width() - 2;
        if room <= 0 {
            return;
        }
        let layout = label.create_pango_layout(Some(&label.text()));
        let mut percent = 100;
        let mut attrs = None;
        while layout.pixel_size().0 > room && percent > 40 {
            percent -= 2;
            let list = pango::AttrList::new();
            list.insert(pango::AttrFloat::new_scale(f64::from(percent) / 100.));
            layout.set_attributes(Some(&list));
            attrs = Some(list);
        }
        if last.replace(percent) != percent {
            label.set_attributes(attrs.as_ref());
        }
    });
}

impl Binding {
    fn new(workspace: &Rc<Workspace>, root: &gtk::Box, index: usize, card: &Card) -> Self {
        Self {
            workspace: Rc::downgrade(workspace),
            root: root.downgrade(),
            index,
            version: card.version.clone(),
        }
    }

    fn current(&self) -> bool {
        self.root
            .upgrade()
            .is_some_and(|root| root.parent().is_some())
            && self.workspace.upgrade().is_some_and(|board| {
                board
                    .desktop
                    .borrow()
                    .widgets
                    .get(self.index)
                    .is_some_and(|card| Rc::ptr_eq(&card.version, &self.version))
            })
    }

    /// Session-only edits can survive a card rebuild without causing a
    /// disk write on every keystroke.
    fn edit(&self, change: impl FnOnce(&mut Card)) -> Option<Rc<Workspace>> {
        let workspace = self.workspace.upgrade().filter(|_| self.current())?;
        change(&mut workspace.desktop.borrow_mut().widgets[self.index]);
        Some(workspace)
    }

    /// Use the existing delayed writer, so entering numbers or ticking
    /// several tasks does not synchronously rewrite desktop.json each time.
    fn update(&self, change: impl FnOnce(&mut Card)) -> bool {
        let Some(workspace) = self.edit(change) else {
            return false;
        };
        workspace.defer_save();
        true
    }
}

impl Board {
    /// Cover the whole card plane, including cards created by a delayed
    /// rebuild. Keep the wallpaper, drafts, positions and timers intact.
    pub(crate) fn set_presenting(&self, enabled: bool) {
        let active = self.active.borrow().clone();
        active.drag.set(None);
        self.layout.set_no_show_all(enabled);
        self.layout.set_visible(!enabled);
        if enabled {
            // A one-time read can still be in flight after the live watch
            // stops. Invalidate it and clear retained labels and tooltips.
            active.git.reset();
            active.stop_sampling();
        } else {
            active.refresh();
        }
    }

    /// Listen to the layout's own bin window only. A menu inside a note
    /// or a right-click on a widget title belongs to that widget.
    pub(crate) fn on_wallpaper(&self, open: impl Fn(i32, i32) + 'static) {
        self.layout
            .connect_button_press_event(move |layout, event| {
                if event.button() == 3 && event.window() == layout.bin_window() {
                    let (x, y) = event.position();
                    open(x.round() as i32, y.round() as i32);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
    }

    pub fn new(
        open: impl Fn(Option<usize>) + 'static,
        report: impl Fn(&str) + 'static,
    ) -> Rc<Self> {
        let canvas = gtk::Overlay::new();
        let layout = gtk::Layout::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        let active = Workspace::load(0, &canvas, &layout, Rc::new(open), Rc::new(report));
        let board = Rc::new(Self {
            canvas,
            layout,
            active: RefCell::new(active),
            windows: std::cell::OnceCell::new(),
            gaming: Cell::default(),
        });
        crate::locale::bind_board(&board);
        board.active.borrow().restore_wallpaper();
        board.canvas.add_overlay(&board.layout);
        board.layout.style_context().add_class("canvas");
        board.layout.connect_draw(
            glib::clone!(@weak board => @default-return glib::Propagation::Proceed, move |_, cr| {
                let active = board.active.borrow();
                if active.drag.get().is_some_and(|drag| drag.moving) {
                    let grid = active.desktop.borrow().grid;
                    if grid.enabled {
                        grid::dots(cr, grid.spacing);
                    }
                }
                glib::Propagation::Proceed
            }),
        );
        // GtkPopover dismisses an outside click on release. Without the
        // matching event, clicking empty wallpaper can strand the app menu.
        board
            .layout
            .add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK);
        let weak = Rc::downgrade(&board);
        board.layout.connect_size_allocate(move |layout, size| {
            if let Some(board) = weak.upgrade() {
                let dims = (size.width() as u32, size.height() as u32);
                if layout.size() != dims {
                    layout.set_size(dims.0, dims.1);
                    board.active.borrow().queue_reflow();
                }
            }
        });
        board.active.borrow().rebuild();

        board
            .canvas
            .connect_map(glib::clone!(@weak board => move |_| {
                let active = board.active.borrow();
                active.sync_timers();
                active.refresh();
            }));
        board
            .canvas
            .connect_unmap(glib::clone!(@weak board => move |_| {
                let active = board.active.borrow();
                active.sync_timers();
                active.stop_sampling();
            }));
        board
    }

    /// A regional preference changes only presentation. Reuse the current
    /// readings so refreshing clock faces and custom date fields does not
    /// sample sensors, refresh Git metadata or interrupt an in-progress note.
    pub(crate) fn refresh_language(&self, changed: bool) {
        let active = self.active.borrow().clone();
        if changed {
            active.language.notify();
        }
        active.refresh_clock();
    }

    /// Clock faces and template fields only show minutes. Use the panel's
    /// existing clock wakeup, even when this board has no system monitor.
    pub(crate) fn tick_clock(&self) {
        let active = self.active.borrow();
        if self.canvas.is_mapped() && !active.wall.background_paused.get() {
            active.refresh_clock();
        }
    }

    pub fn panel(&self, index: Option<usize>, close: Rc<dyn Fn()>) -> gtk::Widget {
        let active = self.active.borrow().clone();
        // A queued Cancel from an old editor must not close an unrelated
        // shell overlay opened after the project changed.
        let close = Rc::new(glib::clone!(@weak active as _current => move || close()));
        active.panel(index, close)
    }

    /// The shell calls this before committing a switch. An I/O failure keeps
    /// the current model dirty, allowing a retry without losing the last edit.
    pub fn flush_for_switch(&self) -> std::io::Result<()> {
        self.active.borrow().flush_for_switch()
    }

    pub fn flush(&self) {
        self.active.borrow().flush();
    }

    /// Preserve the visible canvas and its shell bindings while replacing
    /// the document beneath it. ID 0 always selects the original Home files.
    pub fn switch_workspace(&self, id: u64) {
        let next = {
            let current = self.active.borrow();
            if current.id == id {
                return;
            }
            // Also protect direct callers. A successful preflight makes this
            // check cheap and avoids writing a pristine default desktop.
            if let Err(err) = current.flush_for_switch() {
                (current.report)(&format!("Could not save this desktop. {err}"));
                return;
            }
            current.drag.set(None);
            current.stop_sampling();
            if let Some(source) = current.countdown.take() {
                source.remove();
            }
            let next = Workspace::load(
                id,
                &self.canvas,
                &self.layout,
                current.open.clone(),
                current.report.clone(),
            );
            next.agents.inherit(&current.agents);
            next
        };
        // Drop the old player and its frame clock before swapping children.
        // Reuse the overlay and layout so shell parenting and insets survive.
        self.active.replace(next.clone());
        next.restore_wallpaper();
        self.update_coverage();
        next.rebuild();
    }

    /// Reserve panel space only in the interactive layer. The wallpaper
    /// continues across the whole stage, including beneath translucent panels.
    pub fn set_insets(&self, top: i32, bottom: i32) {
        self.layout.set_margin_top(top.max(0));
        self.layout.set_margin_bottom(bottom.max(0));
    }
}

impl Workspace {
    fn load(
        id: u64,
        canvas: &gtk::Overlay,
        layout: &gtk::Layout,
        open: Rc<dyn Fn(Option<usize>)>,
        report: Rc<dyn Fn(&str)>,
    ) -> Rc<Self> {
        Rc::new(Self {
            id,
            canvas: canvas.clone(),
            layout: layout.clone(),
            desktop: RefCell::new(config::load_for(id, "desktop")),
            library_revision: Cell::default(),
            wall: wallpaper::State::default(),
            git: Rc::default(),
            changes: Rc::default(),
            agents: activity::Agents::default(),
            drag: Cell::new(None),
            reflow_queued: Cell::new(false),
            views: RefCell::new(Vec::new()),
            language: crate::ui::preferences::Observers::default(),
            metrics: RefCell::new(Readings::default()),
            sampling: RefCell::default(),
            open,
            report,
            countdown: Cell::new(None),
            pending_write: RefCell::new(None),
            dirty: Cell::new(false),
        })
    }

    fn space(&self) -> (i32, i32) {
        (
            self.layout.allocated_width(),
            self.layout.allocated_height(),
        )
    }

    /// Refresh only translated labels on live cards. Rebuilding a card
    /// would discard the selection and undo history of a note in progress.
    fn observe_title(
        self: &Rc<Self>,
        owner: &impl IsA<gtk::Widget>,
        index: usize,
        update: impl Fn(&str) + 'static,
    ) {
        self.language.observe(
            owner,
            glib::clone!(@weak self as board => move || {
                let title = board.desktop.borrow().widgets.get(index)
                    .map(|card| card.recipe.display_title().to_owned());
                if let Some(title) = title {
                    update(&title);
                }
            }),
        );
    }

    fn rebuild(self: &Rc<Self>) {
        self.library_changed();
        self.drag.set(None);
        self.git.detach();
        self.changes.detach();
        self.agents.detach();
        let mut views = self.views.borrow_mut();
        views.clear();
        // On a project switch the previous model has already been dropped.
        // Its widgets are still parented to this persistent layout.
        for child in self.layout.children() {
            self.layout.remove(&child);
        }
        for (index, card) in self.desktop.borrow().widgets.iter().enumerate() {
            let view = views::build(self, index, card);
            // GTK size requests are minimums. Reflow if text or contents
            // change the card's footprint, never on a position-only move.
            let previous = Cell::new((card.recipe.width(), card.recipe.height()));
            view.widget
                .connect_size_allocate(glib::clone!(@weak self as board => move |_, rect| {
                    let size = (rect.width(), rect.height());
                    if previous.replace(size) != size {
                        board.queue_reflow();
                    }
                }));
            self.layout.put(&view.widget, 0, 0);
            view.widget.show_all();
            views.push(view);
        }
        drop(views);
        self.sync_timers();
        // A workspace can first appear with Gaming Mode already on.
        // Initialize its clock and custom text without polling sensors.
        if self.wall.background_paused.get() {
            self.refresh_clock();
        } else {
            self.refresh();
        }
        self.reposition();
    }

    // Moving children inside size-allocate loses GTK's follow-up layout
    // request. Wait for the whole batch of allocations to finish first.
    fn queue_reflow(self: &Rc<Self>) {
        if !self.reflow_queued.replace(true) {
            glib::idle_add_local_once(glib::clone!(@weak self as board => move || {
                board.reflow_queued.set(false);
                board.reposition();
            }));
        }
    }

    fn reposition(&self) {
        let space = self.space();
        if self.drag.get().is_some() || space.0 <= 1 || space.1 <= 1 {
            return;
        }
        let desktop = self.desktop.borrow();
        let views = self.views.borrow();
        for (card, view) in desktop.widgets.iter().zip(views.iter()) {
            // The keypad expands with the card. On a short screen, give
            // the bottom row room above the panel, then restore the
            // requested size when the canvas grows. GTK still enforces
            // the natural minimum for the current text and button sizes.
            if card.recipe.kind == Kind::Calculator {
                let height = card.recipe.height().min(space.1);
                if view.widget.height_request() != height {
                    view.widget.set_height_request(height);
                }
            }
            card.measured.set((
                view.widget.allocated_width(),
                view.widget.allocated_height(),
            ));
        }
        let positions = desktop.layout(space);
        for (rect, view) in positions.iter().zip(views.iter()) {
            let (x, y) = (rect.x, rect.y);
            if (
                self.layout.child_x(&view.widget),
                self.layout.child_y(&view.widget),
            ) != (x, y)
            {
                self.layout.move_(&view.widget, x, y);
            }
        }
    }

    fn start_drag(&self, index: usize, pointer: (f64, f64)) {
        if self.desktop.borrow().locked {
            return;
        }
        let views = self.views.borrow();
        let widget = &views[index].widget;
        let start = (self.layout.child_x(widget), self.layout.child_y(widget));
        self.drag.set(Some(Drag {
            index,
            offset: (
                pointer.0 - f64::from(start.0),
                pointer.1 - f64::from(start.1),
            ),
            start,
            target: start,
            moving: false,
        }));
    }

    fn move_drag(&self, index: usize, pointer: (f64, f64)) {
        let Some(mut drag) = self.drag.get().filter(|d| d.index == index) else {
            return;
        };
        let desktop = self.desktop.borrow();
        let x = (pointer.0 - drag.offset.0).round() as i32;
        let y = (pointer.1 - drag.offset.1).round() as i32;
        if desktop.grid.enabled && !drag.moving {
            // A click or small shake must not snap a previously free card.
            if x.abs_diff(drag.start.0).max(y.abs_diff(drag.start.1)) < 4 {
                return;
            }
            self.layout.queue_draw();
        }
        let previous = drag.target;
        drag.moving = true;
        drag.target = desktop
            .grid
            .target((x, y), desktop.widgets[index].size(), self.space());
        self.drag.set(Some(drag));
        if drag.target != previous {
            let (x, y) = drag.target;
            self.layout.move_(&self.views.borrow()[index].widget, x, y);
        }
    }

    fn finish_drag(&self, index: usize, commit: bool) {
        let Some(drag) = self.drag.get().filter(|d| d.index == index) else {
            return;
        };
        self.drag.set(None);
        if drag.moving && self.desktop.borrow().grid.enabled {
            self.layout.queue_draw();
        }
        if commit && drag.start != drag.target && !self.desktop.borrow().locked {
            let spot = self
                .desktop
                .borrow()
                .dropped(index, drag.target, self.space());
            self.desktop.borrow_mut().widgets[index].spot = spot;
            self.save();
        }
        // An interrupted grab discards the preview. This also reconciles
        // any viewport changes deferred until the pointer was released.
        self.reposition();
    }

    fn nudge(self: &Rc<Self>, index: usize, direction: (i32, i32)) {
        let space = self.space();
        let desktop = self.desktop.borrow();
        if desktop.locked || self.drag.get().is_some() {
            return;
        }
        let views = self.views.borrow();
        let widget = &views[index].widget;
        let start = (self.layout.child_x(widget), self.layout.child_y(widget));
        let target = desktop
            .grid
            .nudge(start, direction, desktop.widgets[index].size(), space);
        if target == start {
            return;
        }
        let spot = desktop.dropped(index, target, space);
        drop(desktop);
        drop(views);
        self.desktop.borrow_mut().widgets[index].spot = spot;
        self.reposition();
        // Holding an arrow key down should not rewrite the desktop at the
        // repeat rate. Workspace changes and exit still flush immediately.
        self.defer_save();
    }

    fn refresh_clock(&self) {
        if self.wall.covered.get() {
            return;
        }
        let metrics = self.metrics.borrow();
        for view in self.views.borrow().iter() {
            if view.shows_clock {
                (view.refresh)(&metrics);
            }
        }
    }

    fn stop_sampling(&self) {
        self.sampling.take();
        self.metrics.borrow_mut().skip_interval();
    }

    fn refresh(self: &Rc<Self>) {
        if self.wall.background_paused.get() || self.layout.is_no_show_all() {
            return;
        }
        if self.canvas.is_mapped() {
            let sources = self
                .views
                .borrow()
                .iter()
                .fold(data::Sources::default(), |all, view| {
                    all.combine(view.sources)
                });
            // Keep the current CPU baseline when unrelated cards change.
            let current = self
                .sampling
                .borrow()
                .as_ref()
                .map(|sampler| sampler.sources);
            if current != Some(sources) {
                self.stop_sampling();
                self.sampling.replace(data::Sampler::start(self, sources));
            }
        }
        let metrics = *self.metrics.borrow();
        for view in self.views.borrow().iter() {
            (view.refresh)(&metrics);
        }
    }

    fn apply(self: &Rc<Self>, index: Option<usize>, recipe: Recipe) {
        let mut desktop = self.desktop.borrow_mut();
        match index {
            Some(i) => desktop.widgets[i].edit(recipe),
            None => {
                let spot = desktop.place(&recipe, self.space());
                desktop.widgets.push(Card::new(recipe, spot));
            }
        }
        drop(desktop);
        self.rebuild();
        self.save();
    }

    /// A note updates the in-memory document on every keystroke. Coalesce
    /// writes during typing, then flush immediately on any other edit or exit.
    fn note(self: &Rc<Self>, index: usize, value: String) {
        self.desktop.borrow_mut().widgets[index].recipe.text = value;
        self.defer_save();
    }

    fn defer_save(self: &Rc<Self>) {
        self.dirty.set(true);
        if let Some(previous) = self.pending_write.take() {
            previous.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            if let Some(board) = weak.upgrade() {
                board.pending_write.take();
                board.flush();
            }
        });
        self.pending_write.replace(Some(id));
    }

    fn flush(&self) {
        if let Err(err) = self.flush_for_switch() {
            (self.report)(&format!("Could not save this desktop. {err}"));
        }
    }

    fn save(&self) {
        self.dirty.set(true);
        self.flush();
    }

    fn flush_for_switch(&self) -> std::io::Result<()> {
        if let Some(id) = self.pending_write.take() {
            id.remove();
        }
        // A failed scheduled write no longer has a timer. Track dirtiness
        // separately, so a switch still retries it and can surface the error.
        if self.dirty.get() {
            config::save_for(self.id, "desktop", &*self.desktop.borrow())?;
            self.dirty.set(false);
        }
        self.flush_wallpaper()
    }
}

/// Only widget headers take the drag grab. Text editing, scrolling, and native
/// context menus inside a note remain fully usable. The clock has no card
/// background, so the entire face serves as its handle.
fn drag_handle(
    board: &Rc<Workspace>,
    index: usize,
    content: &impl IsA<gtk::Widget>,
) -> gtk::EventBox {
    let handle = gtk::EventBox::new();
    handle.set_visible_window(false);
    handle.add(content);
    handle.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK,
    );
    handle.set_can_focus(true);
    handle.set_widget_name("widget-move-handle");
    board.observe_title(
        &handle,
        index,
        glib::clone!(@weak handle => move |title| {
            let hint = crate::locale::tr(
                "Drag or use the arrow keys to move · Right-click or press Enter to edit",
            );
            handle.set_tooltip_text(Some(hint));
            if let Some(info) = handle.accessible() {
                info.set_name(title);
                info.set_description(hint);
            }
        }),
    );
    handle.connect_draw(|handle, cr| {
        if handle.has_visible_focus() {
            // Draw after the child so an opaque high-contrast clock face
            // cannot hide the focus indicator.
            if let Some(child) = handle.child() {
                handle.propagate_draw(&child, cr);
            }
            let w = f64::from(handle.allocated_width());
            let h = f64::from(handle.allocated_height());
            crate::ui::preferences::rounded(cr, 1., 1., w - 2., h - 2., 7.);
            cr.set_line_width(4.);
            cr.set_source_rgb(0.06, 0.08, 0.14);
            let _ = cr.stroke_preserve();
            cr.set_line_width(2.);
            cr.set_source_rgb(1., 0.83, 0.65);
            let _ = cr.stroke();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    handle.connect_key_press_event(glib::clone!(@weak board => @default-return glib::Propagation::Proceed, move |handle, event| {
        use gdk::{keys::constants as key, ModifierType as Mod};
        if !handle.is_mapped() || event.state().intersects(Mod::CONTROL_MASK | Mod::SHIFT_MASK | Mod::MOD1_MASK | Mod::SUPER_MASK | Mod::MOD4_MASK | Mod::META_MASK) {
            return glib::Propagation::Proceed;
        }
        match event.keyval() {
            key::Left => board.nudge(index, (-1, 0)),
            key::Right => board.nudge(index, (1, 0)),
            key::Up => board.nudge(index, (0, -1)),
            key::Down => board.nudge(index, (0, 1)),
            key::Return | key::KP_Enter => (board.open)(Some(index)),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }));
    let weak: Weak<Workspace> = Rc::downgrade(board);
    handle.connect_button_press_event(glib::clone!(@strong weak => move |_,event| {
        if let Some(board) = weak.upgrade() {
            match event.button() {
                1 => board.start_drag(index, event.root()),
                3 => (board.open)(Some(index)),
                _ => {},
            }
        }
        glib::Propagation::Stop
    }));
    handle.connect_motion_notify_event(glib::clone!(@strong weak => move |_,event| {
        if let Some(board) = weak.upgrade() {
            board.move_drag(index, event.root());
        }
        glib::Propagation::Stop
    }));
    handle.connect_button_release_event(glib::clone!(@strong weak => move |_, event| {
        if event.button() == 1 {
            if let Some(board) = weak.upgrade() {
                board.finish_drag(index, true);
            }
        }
        glib::Propagation::Stop
    }));
    handle.connect_grab_broken_event(move |_, _| {
        if let Some(board) = weak.upgrade() {
            board.finish_drag(index, false);
        }
        glib::Propagation::Proceed
    });
    handle
}

#[cfg(test)]
impl Workspace {
    pub fn refresh_for_test(self: &Rc<Self>) {
        self.refresh();
        let positions = self.desktop.borrow().layout(self.space());
        let mut bounds = Vec::new();
        for (rect, view) in positions.iter().zip(self.views.borrow().iter()) {
            let expected = (rect.x, rect.y);
            let actual = view.widget.allocation();
            assert_eq!(
                (actual.x(), actual.y()),
                expected,
                "wrong widget coordinates"
            );
            assert!(actual.x() + actual.width() <= self.space().0);
            assert!(actual.y() + actual.height() <= self.space().1);
            assert!(
                bounds.iter().all(|prior| actual.intersect(prior).is_none()),
                "overlap in a widget layout with enough available space: {actual:?} vs {bounds:?}"
            );
            bounds.push(actual);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl Board {
    pub fn refresh_for_test(&self) {
        self.active.borrow().refresh_for_test()
    }

    pub fn animation_state(&self) -> Option<(f64, bool)> {
        self.active.borrow().wall.playback_state()
    }
}
