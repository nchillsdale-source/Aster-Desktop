//! Agent Center publishes two counters for the selected workspace. Neither
//! prompts nor model replies ever enter a card or its saved JSON recipe.
use super::{Board, Workspace};
use crate::ui;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Agents {
    open: RefCell<Option<Rc<dyn Fn()>>>,
    counts: Cell<(usize, usize)>,
    project: RefCell<String>,
    running: glib::WeakRef<gtk::Label>,
    waiting: glib::WeakRef<gtk::Label>,
    name: glib::WeakRef<gtk::Label>,
    button: glib::WeakRef<gtk::Button>,
}

impl Board {
    pub(crate) fn on_agents(&self, open: impl Fn() + 'static) {
        let active = self.active.borrow();
        active.agents.open.replace(Some(Rc::new(open)));
        active.agents.refresh();
    }

    pub(crate) fn agent_progress(&self, id: u64, running: usize, queued: usize) {
        let active = self.active.borrow();
        if id == active.id && active.agents.counts.replace((running, queued)) != (running, queued) {
            active.agents.refresh();
        }
    }
}

impl Agents {
    pub(super) fn inherit(&self, previous: &Self) {
        // Only the shell action crosses workspaces. Counters are refreshed
        // by the shell from the newly selected project's actual queue.
        self.open.replace(previous.open.borrow().clone());
    }

    pub(super) fn project(&self, name: &str) {
        self.project.replace(crate::text::clean(name));
        self.refresh();
    }

    fn clear_labels(&self) {
        for target in [&self.running, &self.waiting, &self.name] {
            if let Some(label) = target.upgrade() {
                label.set_text("");
                label.set_tooltip_text(None);
            }
        }
    }

    pub(super) fn detach(&self) {
        self.clear_labels();
        for target in [&self.running, &self.waiting, &self.name] {
            target.set(None);
        }
        if let Some(button) = self.button.upgrade() {
            button.set_sensitive(false);
        }
        self.button.set(None);
    }

    fn refresh(&self) {
        let Some(button) = self.button.upgrade().filter(|b| b.is_mapped()) else {
            return;
        };
        let (running, queued) = self.counts.get();
        if let Some(label) = self.running.upgrade() {
            label.set_text(&running.to_string());
        }
        if let Some(label) = self.waiting.upgrade() {
            label.set_text(&queued.to_string());
        }
        if let Some(label) = self.name.upgrade() {
            let name = self.project.borrow();
            let name = if name.is_empty() { "Home" } else { &name };
            label.set_text(name);
            label.set_tooltip_text(Some(name));
        }
        button.set_sensitive(self.open.borrow().is_some());
    }
}

impl Drop for Agents {
    fn drop(&mut self) {
        self.detach();
    }
}

impl Workspace {
    pub(super) fn agent_card(self: &Rc<Self>, outer: &gtk::Box) {
        let counts = ui::hbox(8);
        counts.set_homogeneous(true);
        for (title, name, target) in [
            ("Running", "agent-queue-running", &self.agents.running),
            ("Queued", "agent-queue-waiting", &self.agents.waiting),
        ] {
            let row = ui::hbox(6);
            let number = ui::label("0", "queue-number");
            number.set_widget_name(name);
            number.style_context().add_class("tint");
            target.set(Some(&number));
            row.add(&number);
            row.add(&ui::label(title, "gauge-label"));
            counts.add(&row);
        }
        outer.pack_start(&counts, true, true, 0);
        let footer = ui::hbox(6);
        let label = ui::short("", "caption", 1);
        label.set_widget_name("agent-queue-project");
        self.agents.name.set(Some(&label));
        footer.pack_start(&label, true, true, 0);
        let button = ui::button("Agent Center", "widget-link");
        button.set_widget_name("agent-queue-open");
        button.set_tooltip_text(Some("Open Agent Center for this workspace"));
        button.connect_map(glib::clone!(@weak self as board => move |button| {
            if board.agents.button.upgrade().as_ref() == Some(button) {
                board.agents.refresh();
            }
        }));
        button.connect_unmap(glib::clone!(@weak self as board => move |button| {
            if board.agents.button.upgrade().as_ref() == Some(button) {
                board.agents.clear_labels();
            }
        }));
        button.connect_clicked(glib::clone!(@weak self as board => move |button| {
            if button.is_mapped() && button.is_sensitive() && board.agents.button.upgrade().as_ref() == Some(button) {
                let open = board.agents.open.borrow().clone();
                if let Some(open) = open { open(); }
            }
        }));
        self.agents.button.set(Some(&button));
        footer.add(&button);
        outer.add(&footer);
        self.agents.refresh();
    }
}
