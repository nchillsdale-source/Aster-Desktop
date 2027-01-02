//! Keep independent clipboard and conflict state for simultaneous batches
//! in one window. Only the main context owns the visible operation strip.
use super::{tr, Operations};
use gtk::prelude::*;
use std::rc::Rc;

impl Operations {
    pub(in crate::lumen) fn accepts_transfer(&self) -> bool {
        (self.active.borrow().is_none() || self.pending_transfer.get())
            && self.siblings.borrow().len() < 31
    }

    pub(in crate::lumen) fn port(self: &Rc<Self>) -> Option<Rc<Self>> {
        let parent = self.parent.upgrade()?;
        if !self.busy() {
            return Some(self.clone());
        }
        if !self.accepts_transfer() {
            return None;
        }
        let other = Self::new_context(&parent, false);
        other.host.replace(Rc::downgrade(self));
        self.siblings.borrow_mut().push(other.clone());
        self.multiple();
        Some(other)
    }

    pub(super) fn multiple(&self) {
        let n = self.siblings.borrow().len() + usize::from(self.active.borrow().is_some());
        self.status
            .set_text(&format!("{}  ·  {n}", tr("File Transfers")));
        self.stop
            .set_visible(n == 1 && self.active.borrow().is_some());
        self.volume.hide();
        self.manager.show();
        self.row.show();
    }

    pub(super) fn show_transfers(&self) {
        let app = self
            .parent
            .upgrade()
            .and_then(|window| window.application());
        super::transfers::present(app.as_ref(), false);
    }

    pub(super) fn current_dialog(&self) -> Option<gtk::Dialog> {
        let host = self.host.borrow().upgrade();
        let main = host.as_deref().unwrap_or(self);
        let primary = main.prompt.borrow().clone();
        primary.or_else(|| {
            main.siblings
                .borrow()
                .iter()
                .find_map(|s| s.prompt.borrow().clone())
        })
    }
}
