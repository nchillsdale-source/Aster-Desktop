//! Track windows on Aster's single nested COSMIC output. The Plasma preview
//! never opens this connection. Check for the COSMIC interfaces before
//! subscribing to Wayland's list of top-level windows.
//!
//! Drive the connection from GLib socket events. Watch for writability only
//! while outgoing data needs to drain, and remove the watch on disconnect
//! so a dead socket cannot keep the GTK loop busy.

mod model;
mod protocols;

use glib::{ControlFlow, IOCondition, SourceId};
use model::Model;
use std::{
    cell::RefCell,
    io::ErrorKind,
    os::fd::{AsFd, AsRawFd},
    rc::{Rc, Weak},
};
use wayland_client::{backend::WaylandError, EventQueue};

/// A snapshot of a single application window on the visible workspace.
/// Rectangles are (x, y, width, height) in logical pixels relative to the
/// nested output. They can be unavailable while a surface is being mapped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub rect: Option<(i32, i32, i32, i32)>,
}

#[derive(Default)]
pub struct Windows {
    client: RefCell<Option<Client>>,
    callbacks: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Windows {
    pub fn new(nested: bool) -> Rc<Self> {
        let windows = Rc::new(Self::default());
        if nested {
            *windows.client.borrow_mut() = Client::open(Rc::downgrade(&windows));
        }
        windows
    }

    /// False on the Plasma preview and when the private compositor lacks
    /// one of the protocols or actions required for live task controls.
    pub fn supported(&self) -> bool {
        self.client.borrow().is_some()
    }

    /// Subscribe after constructing the panel. Obtain the initial contents
    /// with list(), and capture a weak reference to the panel in the callback.
    pub fn connect_changed(&self, callback: impl Fn() + 'static) {
        self.callbacks.borrow_mut().push(Rc::new(callback));
    }

    pub fn list(&self) -> Vec<Task> {
        self.client
            .borrow()
            .as_ref()
            .map(|client| client.tasks.clone())
            .unwrap_or_default()
    }

    /// Clicking the focused task minimizes it. Other tasks are restored
    /// and activated on COSMIC's seat. Wait for the compositor's reply
    /// before updating the UI.
    pub fn toggle(&self, id: u32) {
        self.update(|client| {
            client.model.toggle(id);
            true
        });
    }

    /// Request an ordinary application close, preserving save prompts.
    /// A declined request leaves the task intact.
    pub fn close(&self, id: u32) {
        self.update(|client| {
            client.model.close(id);
            true
        });
    }

    fn update(&self, action: impl FnOnce(&mut Client) -> bool) {
        let mut slot = self.client.borrow_mut();
        let Some(client) = slot.as_mut() else { return };
        if !action(client) || !client.model.available || !client.flush() {
            // A dead socket stays readable. Drop its watch and forget the
            // old handles so a disconnected compositor cannot spin GTK.
            slot.take();
        } else if !client.refresh() {
            return;
        }
        // Listeners are allowed to read the snapshot or issue a request.
        drop(slot);
        let listeners = self.callbacks.borrow().clone();
        for callback in listeners {
            callback();
        }
    }
}

/// A dedicated connection leaves all reading of GDK's socket to GDK. GLib
/// watches our descriptor on the UI thread, without a worker or a timer.
struct Client {
    owner: Weak<Windows>,
    queue: EventQueue<Model>,
    model: Model,
    tasks: Vec<Task>,
    source: Option<SourceId>,
    waiting_to_write: bool,
}

impl Client {
    fn open(owner: Weak<Windows>) -> Option<Self> {
        let (queue, model) = Model::connect()?;
        let mut client = Self {
            owner,
            queue,
            model,
            tasks: Vec::new(),
            source: None,
            waiting_to_write: false,
        };
        client.refresh();
        client.flush().then_some(client)
    }

    fn refresh(&mut self) -> bool {
        if !self.model.take_changed() {
            return false;
        }
        let tasks = self.model.visible();
        if tasks == self.tasks {
            return false;
        }
        self.tasks = tasks;
        true
    }

    fn receive(&mut self, events: IOCondition) -> bool {
        if events.intersects(IOCondition::ERR | IOCondition::HUP | IOCondition::NVAL) {
            return false;
        }
        if events.contains(IOCondition::IN) {
            if let Some(read) = self.queue.prepare_read() {
                match read.read() {
                    Ok(_) => (),
                    Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => (),
                    Err(_) => return false,
                }
            }
            return self.queue.dispatch_pending(&mut self.model).is_ok();
        }
        true
    }

    fn flush(&mut self) -> bool {
        // A socket is almost always writable. Keep OUT disabled unless
        // Wayland's outgoing buffer really needs to drain asynchronously.
        let wait = match self.queue.flush() {
            Ok(()) => false,
            Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => true,
            Err(_) => return false,
        };
        if self.source.is_none() || wait != self.waiting_to_write {
            self.unwatch();
            self.waiting_to_write = wait;
            let mut events = IOCondition::IN | IOCondition::ERR | IOCondition::HUP;
            if wait {
                events |= IOCondition::OUT;
            }
            let owner = self.owner.clone();
            self.source = Some(glib::source::unix_fd_add_local(
                self.queue.as_fd().as_raw_fd(),
                events,
                move |_, events| {
                    let Some(windows) = owner.upgrade() else {
                        return ControlFlow::Break;
                    };
                    windows.update(|client| client.receive(events));
                    ControlFlow::Continue
                },
            ));
        }
        true
    }

    fn unwatch(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.unwatch();
    }
}

#[cfg(test)]
mod tests;
