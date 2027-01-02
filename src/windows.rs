//! Track windows across Aster's COSMIC outputs. The Plasma preview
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

type Rect = (i32, i32, i32, i32);

/// Client titles and fallback app names appear next to Aster's project
/// labels in task menus, search results, hover text and the switcher.
/// Keep ordinary RTL names, but prevent a client from adding a second line
/// or reordering the text that follows its label. Never change lookup IDs.
pub(crate) fn caption(text: &str) -> String {
    crate::text::preview(text, 300)
}

/// COSMIC reports the same spanning window once for each output, using
/// local logical coordinates. Keep membership even before geometry arrives
/// so a maximized window can be attributed to the correct monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Placement {
    global: u32,
    connector: Option<Rc<str>>,
    rect: Option<Rect>,
}

/// A snapshot of one application window on any visible workspace.
/// All outputs remain in the task list. Only the bar's coverage query
/// restricts the result to a single connector.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    pub active: bool,
    pub minimized: bool,
    pub(crate) project: Option<u64>,
    pub(crate) project_hidden: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub rect: Option<Rect>,
    outputs: Vec<Placement>,
}

impl Task {
    /// Canvas uses the connector belonging to this exact logical rectangle.
    /// A spanning window has a different origin on each display.
    pub(crate) fn canvas_placement(&self) -> Option<(Option<&str>, Rect)> {
        self.outputs
            .iter()
            .find_map(|output| Some((output.connector.as_deref(), output.rect?)))
    }

    /// A missing connector means the one-window backend. For a named
    /// display, never substitute a rectangle from a different output.
    fn covers(&self, connector: Option<&str>, test: &impl Fn(&Task, Option<Rect>) -> bool) -> bool {
        if let Some(name) = connector {
            self.outputs
                .iter()
                .find(|p| p.connector.as_deref() == Some(name))
                .is_some_and(|p| test(self, p.rect))
        } else {
            test(self, self.rect)
        }
    }
}

/// Ordered by which listeners need the change. Moving a window can
/// cover the panel, but only a fullscreen client pauses a wallpaper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Unchanged,
    Coverage,
    Fullscreen,
    Tasks,
}

/// Compare borrowed compositor records against the last published snapshot.
/// Reuse storage for a drag or resize and leave other clients untouched.
fn sync_snapshot<'a>(snapshot: &mut Vec<Task>, visible: impl Iterator<Item = &'a Task>) -> Change {
    let mut change = Change::Unchanged;
    let mut count = 0;
    for task in visible {
        let slot = count;
        count += 1;
        let Some(old) = snapshot.get_mut(slot) else {
            snapshot.push(task.clone());
            change = Change::Tasks;
            continue;
        };
        if old.id != task.id
            || old.app_id != task.app_id
            || old.title != task.title
            || old.active != task.active
            || old.minimized != task.minimized
            || old.project != task.project
            || old.project_hidden != task.project_hidden
        {
            *old = task.clone();
            change = Change::Tasks;
        } else if old.rect != task.rect
            || old.maximized != task.maximized
            || old.fullscreen != task.fullscreen
            || old.outputs != task.outputs
        {
            // Check both ends of the transition, including a client
            // moving to a different output while still fullscreen.
            let placement = if old.fullscreen || task.fullscreen {
                Change::Fullscreen
            } else {
                Change::Coverage
            };
            old.rect = task.rect;
            old.maximized = task.maximized;
            old.fullscreen = task.fullscreen;
            old.outputs.clone_from(&task.outputs);
            change = change.max(placement);
        }
    }
    if count < snapshot.len() {
        snapshot.truncate(count);
        change = Change::Tasks;
    }
    change
}

type Listener = Rc<dyn Fn(Change)>;

#[derive(Default)]
pub struct Windows {
    client: RefCell<Option<Client>>,
    callbacks: RefCell<Rc<Vec<Listener>>>,
    dismiss_switcher: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Windows {
    #[cfg(test)]
    pub fn new(nested: bool) -> Rc<Self> {
        Self::open(nested, false)
    }

    pub(crate) fn for_panel(nested: bool) -> Rc<Self> {
        Self::open(nested, !crate::session::recovery())
    }

    fn open(nested: bool, manage_projects: bool) -> Rc<Self> {
        let windows = Rc::new(Self::default());
        if nested {
            *windows.client.borrow_mut() = Client::open(Rc::downgrade(&windows), manage_projects);
        }
        windows
    }

    /// False on the Plasma preview and when the private compositor lacks
    /// one of the protocols or actions required for live task controls.
    pub fn supported(&self) -> bool {
        self.client.borrow().is_some()
    }

    pub(crate) fn manages_projects(&self) -> bool {
        self.client
            .borrow()
            .as_ref()
            .is_some_and(|c| c.model.projects.is_some())
    }

    pub(crate) fn select_project(&self, id: u64, hide: bool, archived: &[u64], focus: Option<u32>) {
        self.update(|client| {
            if let Some(projects) = &client.model.projects {
                for project in archived {
                    projects.release(project.to_string());
                }
                projects.select(id.to_string(), hide as u32, focus.unwrap_or(0));
            }
            true
        });
    }

    pub(crate) fn assign_project(&self, window: u32, id: Option<u64>) {
        self.update(|client| {
            client.model.assign_project(window, id);
            true
        });
    }

    pub(crate) fn release_projects(&self) {
        self.update(|client| {
            if let Some(projects) = &client.model.projects {
                projects.release(String::new());
            }
            true
        });
    }

    pub(crate) fn project_launched(&self, pid: i32, project: u64) {
        self.update(|client| {
            if let Some(projects) = &client.model.projects {
                projects.launched(pid, project.to_string());
            }
            true
        });
    }

    // The fullscreen carousel has no keyboard focus. Receive a one-shot
    // dismissal from the compositor without observing client key events.
    pub(crate) fn connect_switcher_dismissed(&self, callback: impl Fn() + 'static) {
        self.dismiss_switcher.replace(Some(Rc::new(callback)));
    }

    pub(crate) fn switcher_visible(&self, visible: bool) {
        self.update(|client| {
            client.model.switcher_visible(visible);
            true
        });
    }

    /// Subscribe after constructing the panel. Obtain the initial contents
    /// with list(), and capture a weak reference to the panel in the callback.
    pub fn connect_changed(&self, callback: impl Fn() + 'static) {
        self.subscribe(move |_| callback());
    }

    /// Wallpaper and gaming policies depend on fullscreen output membership,
    /// focus and minimization. Skip ordinary drag and resize events.
    pub(crate) fn connect_fullscreen_changed(&self, callback: impl Fn() + 'static) {
        self.subscribe(move |change| {
            if change >= Change::Fullscreen {
                callback();
            }
        });
    }

    /// The task strip and overview do not consume geometry or coverage.
    pub(crate) fn connect_tasks_changed(&self, callback: impl Fn() + 'static) {
        self.subscribe(move |change| {
            if change == Change::Tasks {
                callback();
            }
        });
    }

    fn subscribe(&self, callback: impl Fn(Change) + 'static) {
        // Registration is rare. Copy the list only if a listener registers
        // another during dispatch, never on every frame of a window drag.
        Rc::make_mut(&mut self.callbacks.borrow_mut()).push(Rc::new(callback));
    }

    pub fn list(&self) -> Vec<Task> {
        self.client
            .borrow()
            .as_ref()
            .map(|client| client.tasks.clone())
            .unwrap_or_default()
    }

    pub(crate) fn preview_source(&self, id: u32) -> Option<String> {
        self.client.borrow().as_ref()?.model.preview_source(id)
    }

    /// GTK 3's Wayland backend need not emit an iconified state on a
    /// mapped toplevel. The compositor reports taskbar minimizes here.
    /// This hint is only used to *discard* a pending review. A client-
    /// supplied title or app ID must never confer any permission.
    pub(crate) fn minimized_tool(&self, title: &str) -> bool {
        self.client.borrow().as_ref().is_some_and(|client| {
            client
                .tasks
                .iter()
                .any(|task| task.minimized && task.app_id == crate::SHELL_ID && task.title == title)
        })
    }

    /// Do not clone titles or the per-output geometry for every pointer
    /// event. This predicate only reads the immutable snapshot.
    pub(crate) fn covers(
        &self,
        connector: Option<&str>,
        test: impl Fn(&Task, Option<Rect>) -> bool,
    ) -> bool {
        self.client.borrow().as_ref().is_some_and(|client| {
            client
                .tasks
                .iter()
                .any(|task| task.covers(connector, &test))
        })
    }

    /// Focus history needs only the current ID, not all the session's titles.
    pub(crate) fn active_id(&self) -> Option<u32> {
        let client = self.client.borrow();
        client
            .as_ref()?
            .tasks
            .iter()
            .find(|task| task.active && !task.minimized)
            .map(|task| task.id)
    }

    /// A fullscreen client can lose its activated bit while a shell menu
    /// owns the keyboard. It is still the destination beneath that menu.
    /// Leave the choice of window to the compositor's live focus stack.
    pub(crate) fn has_focus_target(&self) -> bool {
        self.active_id().is_some()
            || self.covers(crate::nested::current_connector().as_deref(), |task, _| {
                task.fullscreen && !task.minimized
            })
    }

    /// All visible compositor workspaces, independent of Aster project
    /// assignments. Tests compare IDs without depending on application names.
    #[cfg(test)]
    pub(crate) fn disconnect_for_test(&self) {
        self.client.borrow_mut().take();
    }

    #[cfg(test)]
    pub(crate) fn unminimized_ids(&self) -> Vec<u32> {
        let slot = self.client.borrow();
        let Some(client) = slot.as_ref() else {
            return Vec::new();
        };
        client
            .tasks
            .iter()
            .filter(|task| !task.minimized)
            .map(|task| task.id)
            .collect()
    }

    pub(crate) fn title(&self, id: u32) -> Option<String> {
        let client = self.client.borrow();
        let task = client.as_ref()?.tasks.iter().find(|w| w.id == id)?;
        Some(if task.title.is_empty() {
            task.app_id.clone()
        } else {
            task.title.clone()
        })
    }

    /// Visible switcher cards need just an application identity. Avoid
    /// copying private titles or full task lists on each shortcut repeat.
    pub(crate) fn switcher_app(&self, id: u32) -> Option<String> {
        let client = self.client.borrow();
        let task = client.as_ref()?.tasks.iter().find(|w| w.id == id)?;
        Some(task.app_id.clone())
    }

    /// Only output-local placement for the window that held focus at the
    /// start of the burst. No secondary window titles leave this model.
    pub(crate) fn switcher_outputs(&self, id: u32) -> Vec<(Rc<str>, Option<Rect>)> {
        let client = self.client.borrow();
        let Some(task) = client
            .as_ref()
            .and_then(|c| c.tasks.iter().find(|w| w.id == id))
        else {
            return Vec::new();
        };
        task.outputs
            .iter()
            .filter_map(|p| Some((p.connector.clone()?, p.rect)))
            .collect()
    }

    /// Direct actions for overview controls. Repeated shortcut responses
    /// can arrive before a previous activation has been acknowledged, so
    /// the operation must never toggle based on an old focus snapshot.
    pub(crate) fn activate(&self, id: u32) {
        self.update(|client| {
            client.model.activate(id);
            true
        });
    }

    pub(crate) fn minimize(&self, id: u32) {
        self.update(|client| {
            client.model.minimize(id);
            true
        });
    }

    /// A task may leave the visible list while its compositor workspace
    /// is inactive. Keep its Aster assignment until the handle closes.
    pub(crate) fn tracks(&self, id: u32) -> bool {
        self.client
            .borrow()
            .as_ref()
            .is_some_and(|client| client.model.tracks(id))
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
        let change = if !action(client) || !client.model.available || !client.flush() {
            // A dead socket stays readable. Drop its watch and forget the
            // old handles so a disconnected compositor cannot spin GTK.
            slot.take();
            Change::Tasks
        } else {
            client.refresh()
        };
        let dismiss = slot
            .as_mut()
            .is_none_or(|client| std::mem::take(&mut client.model.dismiss_switcher));
        // Listeners are allowed to read the snapshot or issue a request.
        drop(slot);
        if dismiss {
            let callback = self.dismiss_switcher.borrow().clone();
            if let Some(callback) = callback {
                callback();
            }
        }
        if change != Change::Unchanged {
            self.notify(change);
        }
    }

    fn notify(&self, change: Change) {
        let listeners = self.callbacks.borrow().clone();
        for callback in listeners.iter() {
            callback(change);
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
    fn open(owner: Weak<Windows>, manage_projects: bool) -> Option<Self> {
        let (queue, model) = Model::connect(manage_projects)?;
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

    fn refresh(&mut self) -> Change {
        if !self.model.take_changed() {
            return Change::Unchanged;
        }
        sync_snapshot(&mut self.tasks, self.model.visible())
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
