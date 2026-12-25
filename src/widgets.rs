//! The widget canvas contains no desktop-file scanner or application icons.
//! The JSON model outlives each GTK view. Rebuilds happen only on edits to a
//! recipe, while live values update the existing labels and gauges in place.
mod data;
mod editor;
mod layout;
mod model;
mod views;
mod wallpaper;

use crate::{config, landscape};
use data::Readings;
use gtk::prelude::*;
use model::{Card, Desktop, Recipe};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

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
    desktop: RefCell<Desktop>,
    wall: wallpaper::State,
    drag: Cell<Option<Drag>>,
    reflow_queued: Cell<bool>,
    views: RefCell<Vec<views::View>>,
    metrics: RefCell<Readings>,
    open: Box<dyn Fn(Option<usize>)>,
    pending_write: RefCell<Option<glib::SourceId>>,
    report: Box<dyn Fn(&str)>,
}

impl Board {
    pub fn new(
        open: impl Fn(Option<usize>) + 'static,
        report: impl Fn(&str) + 'static,
    ) -> Rc<Self> {
        let board = Rc::new(Self {
            canvas: gtk::Overlay::new(),
            layout: gtk::Layout::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE),
            desktop: RefCell::new(config::load("desktop")),
            wall: wallpaper::State::default(),
            drag: Cell::new(None),
            reflow_queued: Cell::new(false),
            views: RefCell::new(Vec::new()),
            metrics: RefCell::new(Readings::default()),
            open: Box::new(open),
            report: Box::new(report),
            pending_write: RefCell::new(None),
        });
        board.restore_wallpaper();
        board.canvas.add_overlay(&board.layout);
        board.layout.style_context().add_class("canvas");
        board.layout.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
        let weak = Rc::downgrade(&board);
        board.layout.connect_button_press_event(move |_, event| {
            if event.button() == 3 {
                if let Some(board) = weak.upgrade() {
                    (board.open)(None);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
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
                            board.reposition();
                        }));
                    }
                }
            }
        });
        board.rebuild();

        // One timer for the whole board, regardless of the number of widgets.
        // An invisible board never requests samples from /proc or redraws.
        let weak = Rc::downgrade(&board);
        glib::timeout_add_seconds_local(3, move || {
            let Some(board) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if board.canvas.is_mapped() {
                board.refresh();
            }
            glib::ControlFlow::Continue
        });
        board
    }

    /// Reserve panel space only in the interactive layer. The wallpaper
    /// continues across the whole stage, including beneath translucent panels.
    pub fn set_insets(&self, top: i32, bottom: i32) {
        self.layout.set_margin_top(top.max(0));
        self.layout.set_margin_bottom(bottom.max(0));
    }

    fn space(&self) -> (i32, i32) {
        (
            self.layout.allocated_width(),
            self.layout.allocated_height(),
        )
    }

    fn background(&self) {
        if let Some(old) = self.canvas.child() {
            self.canvas.remove(&old);
        }
        let wallpaper = landscape::wallpaper(self.desktop.borrow().wallpaper);
        self.canvas.add(&wallpaper);
        wallpaper.show();
    }

    fn rebuild(self: &Rc<Self>) {
        self.drag.set(None);
        let mut views = self.views.borrow_mut();
        for view in views.drain(..) {
            self.layout.remove(&view.widget);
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
            Some(i) => desktop.widgets[i].recipe = recipe,
            None => {
                let spot = desktop.place(&recipe, self.space());
                desktop.widgets.push(Card { recipe, spot });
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
        if let Some(previous) = self.pending_write.take() {
            previous.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            if let Some(board) = weak.upgrade() {
                board.pending_write.take();
                board.save();
            }
        });
        self.pending_write.replace(Some(id));
    }

    pub fn flush(&self) {
        if self.pending_write.borrow().is_some() {
            self.save();
        }
    }

    fn save(&self) {
        if let Some(id) = self.pending_write.take() {
            id.remove();
        }
        if let Err(err) = config::save("desktop", &*self.desktop.borrow()) {
            (self.report)(&format!("Could not save this desktop. {err}"));
        }
    }
}

/// Only widget headers take the drag grab. Text editing, scrolling, and native
/// context menus inside a note remain fully usable. The clock has no card
/// background, so the entire face serves as its handle.
fn drag_handle(board: &Rc<Board>, index: usize, content: &impl IsA<gtk::Widget>) -> gtk::EventBox {
    let handle = gtk::EventBox::new();
    handle.set_visible_window(false);
    handle.add(content);
    handle.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK,
    );
    handle.set_tooltip_text(Some("Drag to move · Right-click to edit"));
    let weak: Weak<Board> = Rc::downgrade(board);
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
impl Board {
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
    pub fn animation_state(&self) -> Option<(f64, bool)> {
        self.wall.playback_state()
    }
}
