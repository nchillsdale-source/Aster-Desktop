//! A small typed GtkBox keeps menu and bus state local to this panel.
//! Destroying the panel must release both service names, even if a GTK
//! animation or an in-flight D-Bus call still holds the widget alive.

use super::{bus::Bus, menu::Popup, Item};
use gtk::subclass::prelude::*;
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub struct State {
    pub(super) shell: OnceCell<std::rc::Weak<crate::shell::Shell>>,
    pub(super) preferences: super::preferences::Visibility,
    pub(super) closed: Cell<bool>,
    pub(super) generation: Cell<u64>,
    pub(super) bus: RefCell<Option<Bus>>,
    pub(super) watcher: RefCell<String>,
    pub(super) snapshot: Cell<bool>,
    pub(super) snapshot_changed: Cell<bool>,
    pub(super) items: RefCell<Vec<Rc<Item>>>,
    pub(super) changed: OnceCell<Box<dyn Fn()>>,
    pub(super) overflow: OnceCell<gtk::Button>,
    pub(super) popup: RefCell<Option<Rc<Popup>>>,
}

#[glib::object_subclass]
impl ObjectSubclass for State {
    const NAME: &'static str = "AsterIndicatorStrip";
    type Type = super::Strip;
    type ParentType = gtk::Box;
}

impl ObjectImpl for State {}
impl ContainerImpl for State {}
impl BoxImpl for State {}
impl State {
    pub(super) fn stop(&self) {
        self.closed.set(true);
        self.bus.take();
        self.popup.take();
        self.items.take();
    }
}

impl WidgetImpl for State {
    fn destroy(&self) {
        self.stop();
        self.parent_destroy();
    }
}
