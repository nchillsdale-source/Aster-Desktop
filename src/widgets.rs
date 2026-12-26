//! The widget canvas contains no desktop-file scanner or application icons.
//! The board owns one persistent GTK canvas and refresh timer. Its workspace
//! owns the cards, their saved state and the currently playing wallpaper.
mod activity;
mod changes;
mod data;
mod editor;
mod git;
mod layout;
mod model;
mod views;
pub(crate) mod wallpaper;
mod watch;

use crate::{config, landscape};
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
}

pub struct Board {
    pub canvas: gtk::Overlay,
    layout: gtk::Layout,
    active: RefCell<Rc<Workspace>>,
    reflow_queued: Cell<bool>,
    windows: std::cell::OnceCell<Weak<crate::windows::Windows>>,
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
    views: RefCell<Vec<views::View>>,
    metrics: RefCell<Readings>,
    open: Rc<dyn Fn(Option<usize>)>,
    pending_write: RefCell<Option<glib::SourceId>>,
    dirty: Cell<bool>,
    report: Rc<dyn Fn(&str)>,
}

impl Board {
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
            reflow_queued: Cell::new(false),
            windows: std::cell::OnceCell::new(),
        });
        crate::locale::bind_board(&board);
        board.active.borrow().restore_wallpaper();
        board.canvas.add_overlay(&board.layout);
        board.layout.style_context().add_class("canvas");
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
                    // Moving children inside size-allocate loses GTK's follow-up
                    // layout request. Wait for this allocation to finish first.
                    if !board.reflow_queued.replace(true) {
                        glib::idle_add_local_once(glib::clone!(@weak board => move || {
                            board.reflow_queued.set(false);
                            board.active.borrow().reposition();
                        }));
                    }
                }
            }
        });
        board.active.borrow().rebuild();

        // One timer for the whole board, regardless of the number of widgets.
        // An invisible board never requests samples from /proc or redraws.
        let weak = Rc::downgrade(&board);
        glib::timeout_add_seconds_local(3, move || {
            let Some(board) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if board.canvas.is_mapped() {
                board.active.borrow().refresh();
            }
            glib::ControlFlow::Continue
        });
        board
    }

    /// A regional preference changes only presentation. Reuse the current
    /// readings so refreshing clock faces and custom date fields does not
    /// sample sensors, refresh Git metadata or interrupt an in-progress note.
    pub(crate) fn refresh_clock(&self) {
        let workspace = self.active.borrow();
        let metrics = workspace.metrics.borrow();
        let desktop = workspace.desktop.borrow();
        let views = workspace.views.borrow();
        for (card, view) in desktop.widgets.iter().zip(views.iter()) {
            if matches!(card.recipe.kind, model::Kind::Clock | model::Kind::Custom) {
                (view.refresh)(&metrics);
            }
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
        self.update_coverage();
        next.restore_wallpaper();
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
            views: RefCell::new(Vec::new()),
            metrics: RefCell::new(Readings::default()),
            open,
            report,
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

    fn background(&self, style: landscape::Wallpaper) {
        if let Some(old) = self.canvas.child() {
            self.canvas.remove(&old);
        }
        let wallpaper = landscape::wallpaper(style);
        self.canvas.add(&wallpaper);
        wallpaper.show();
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
            let view = views::build(self, index, &card.recipe);
            self.layout.put(&view.widget, 0, 0);
            view.widget.show_all();
            views.push(view);
        }
        drop(views);
        self.refresh();
        self.reposition();
    }

    fn reposition(&self) {
        let space = self.space();
        if self.drag.get().is_some() || space.0 <= 1 || space.1 <= 1 {
            return;
        }
        let positions = self.desktop.borrow().layout(space);
        for (rect, view) in positions.iter().zip(self.views.borrow().iter()) {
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
        }));
    }

    fn move_drag(&self, index: usize, pointer: (f64, f64)) {
        let Some(mut drag) = self.drag.get().filter(|d| d.index == index) else {
            return;
        };
        let desktop = self.desktop.borrow();
        let recipe = &desktop.widgets[index].recipe;
        let (width, height) = self.space();
        let x = (pointer.0 - drag.offset.0).round() as i32;
        let y = (pointer.1 - drag.offset.1).round() as i32;
        drag.target = (
            x.clamp(0, (width - recipe.width()).max(0)),
            y.clamp(0, (height - recipe.height()).max(0)),
        );
        self.drag.set(Some(drag));
        let (x, y) = drag.target;
        self.layout.move_(&self.views.borrow()[index].widget, x, y);
    }

    fn finish_drag(&self, index: usize, commit: bool) {
        let Some(drag) = self.drag.get().filter(|d| d.index == index) else {
            return;
        };
        self.drag.set(None);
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

    fn refresh(&self) {
        // A background layer can stay mapped beneath a fullscreen app.
        // Do not repaint hidden clocks and gauges or sample /proc there.
        // Event-driven project watchers and note saves stay independent.
        if self.wall.covered.get() {
            self.metrics.borrow_mut().skip_interval();
            return;
        }
        let views = self.views.borrow();
        let mut metrics = self.metrics.borrow_mut();
        if views.iter().any(|view| view.samples_metrics) {
            metrics.update();
        }
        for view in views.iter() {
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
    handle.set_tooltip_text(Some("Drag to move · Right-click to edit"));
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

pub fn clock_text() -> (String, String) {
    (data::date("%-I:%M %p"), data::date("%a, %b %-d"))
}

#[cfg(test)]
impl Workspace {
    pub fn refresh_for_test(&self) {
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
                "overlap in a widget layout with enough available space"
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
