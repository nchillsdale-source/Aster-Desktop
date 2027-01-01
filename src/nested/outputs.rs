//! Keep a single interactive desktop on a stable output. GDK indexes can
//! change on hotplug. Persist a connector name and rebuild only the surfaces
//! affected by a display change. All operations run on the GTK thread.
use super::{Api, Layers};
use crate::widgets::Board;
use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

thread_local! {
    // There is only one shell on a login bus. A weak link lets the Displays
    // panel request a rebind without extending the shell's lifetime.
    static CURRENT: RefCell<Weak<Outputs>> = const { RefCell::new(Weak::new()) };
}

pub(crate) fn primary() -> Option<String> {
    crate::config::load("panel-output")
}

/// Live panel output, including the temporary fallback if a dock is
/// unplugged. Window tracking uses this name for output-local geometry.
pub(crate) fn current_connector() -> Option<String> {
    let outputs = CURRENT.with_borrow(Weak::upgrade)?;
    let value = outputs.connector.borrow().clone();
    value
}

pub(crate) fn panel_monitor() -> Option<gdk::Monitor> {
    let outputs = CURRENT.with_borrow(Weak::upgrade)?;
    let monitor = outputs.primary.borrow().clone();
    monitor
}

/// Secondary canvases persist through project switches. Release the borrow
/// before invoking any callback that might trigger GTK signals.
pub(crate) fn for_each_background(mut f: impl FnMut(&gtk::Overlay)) {
    for (_, canvas) in wallpaper_canvases() {
        f(&canvas);
    }
}

/// Only the extra layer windows. The primary canvas belongs to Board.
pub(crate) fn wallpaper_canvases() -> Vec<(Option<String>, gtk::Overlay)> {
    let Some(outputs) = CURRENT.with_borrow(Weak::upgrade) else {
        return Vec::new();
    };
    let others = outputs.others.borrow();
    others
        .iter()
        .map(|item| (item.port.clone(), item.canvas.clone()))
        .collect()
}

/// Coalesce changes to the shared output snapshots, including fit edits.
pub(crate) fn refresh_backgrounds() {
    if let Some(outputs) = CURRENT.with_borrow(Weak::upgrade) {
        outputs.queue(true);
    }
}

/// A disconnected preference stays recorded. When that output is reattached,
/// the panel moves back. Selecting Automatic explicitly clears the preference.
pub(crate) fn set_primary(name: Option<String>) -> Result<(), String> {
    let outputs = CURRENT
        .with_borrow(Weak::upgrade)
        .ok_or("Choose a display in an Aster login session.")?;
    let screen = gdk::Screen::default().ok_or("No screen is connected.")?;
    if let Some(value) = name.as_deref() {
        if !(0..screen.display().n_monitors())
            .any(|i| crate::displays::connector(i).as_deref() == Some(value))
        {
            return Err("This display has disconnected.".into());
        }
    }
    crate::config::save("panel-output", &name).map_err(|e| e.to_string())?;
    outputs.preference.replace(name);
    outputs.queue(false);
    Ok(())
}

struct Background {
    port: Option<String>,
    monitor: gdk::Monitor,
    window: gtk::Window,
    canvas: gtk::Overlay,
}

impl Drop for Background {
    fn drop(&mut self) {
        // GtkWindow retains a reference until close. Hide first so an
        // outgoing backdrop cannot cover a newly moved desktop for a frame.
        self.window.hide();
        // An animated player may immediately move to the primary canvas.
        if let Some(child) = self.canvas.child() {
            self.canvas.remove(&child);
        }
        self.window.close();
    }
}

pub(super) struct Outputs {
    api: &'static Api,
    desktop: [gtk::Window; 3],
    board: Weak<Board>,
    primary: RefCell<Option<gdk::Monitor>>,
    preference: RefCell<Option<String>>,
    connector: RefCell<Option<String>>,
    others: RefCell<Vec<Background>>,
    signal: RefCell<Option<(gdk::Screen, glib::SignalHandlerId)>>,
    queued: Cell<bool>,
    redraw: Cell<bool>,
    stopped: Cell<bool>,
}

impl Outputs {
    pub(super) fn new(layers: &Layers, background: &gtk::Window, board: &Rc<Board>) -> Rc<Self> {
        let this = Rc::new(Self {
            api: layers.api,
            desktop: [
                background.clone(),
                layers.panel.clone(),
                layers.controls.clone(),
            ],
            board: Rc::downgrade(board),
            primary: RefCell::default(),
            preference: RefCell::new(primary()),
            connector: RefCell::default(),
            others: RefCell::default(),
            signal: RefCell::default(),
            queued: Cell::new(false),
            redraw: Cell::new(false),
            stopped: Cell::new(false),
        });
        CURRENT.with_borrow_mut(|current| *current = Rc::downgrade(&this));
        if let Some(screen) = gdk::Screen::default() {
            let id = screen
                .connect_monitors_changed(glib::clone!(@weak this => move |_| this.queue(false)));
            this.signal.replace(Some((screen, id)));
        }
        this.reconcile();
        this
    }

    fn queue(self: &Rc<Self>, artwork: bool) {
        if self.stopped.get() {
            return;
        }
        if artwork {
            if self.others.borrow().is_empty() {
                return;
            }
            self.redraw.set(true);
        }
        if !self.queued.replace(true) {
            glib::idle_add_local_once(glib::clone!(@weak self as outputs => move || {
                outputs.queued.set(false);
                outputs.reconcile();
            }));
        }
    }

    fn place(&self, window: &gtk::Window, monitor: &gdk::Monitor) {
        // SAFETY: Both objects belong to this display on GTK's main thread.
        // Layer Shell retains its own GdkMonitor reference until reassigned.
        unsafe {
            (self.api.monitor)(window.to_glib_none().0, monitor.to_glib_none().0);
        }
    }

    fn reconcile(&self) {
        if self.stopped.get() {
            return;
        }
        let (Some(display), Some(board)) = (gdk::Display::default(), self.board.upgrade()) else {
            return;
        };
        let known: Vec<_> = (0..display.n_monitors())
            .filter_map(|i| Some((crate::displays::connector(i), display.monitor(i)?)))
            .collect();
        // A dock can briefly report zero outputs between two hotplug
        // events. Keep the shell and its unsaved work alive until it settles.
        let Some((_, first)) = known.first() else {
            return;
        };
        let chosen = self
            .preference
            .borrow()
            .as_ref()
            .and_then(|name| {
                known
                    .iter()
                    .find(|(id, _)| id.as_ref() == Some(name))
                    .map(|(_, output)| output.clone())
            })
            .or_else(|| {
                display
                    .primary_monitor()
                    .filter(|m| known.iter().any(|(_, o)| o == m))
            })
            .unwrap_or_else(|| first.clone());
        self.connector.replace(
            known
                .iter()
                .find(|(_, monitor)| monitor == &chosen)
                .and_then(|(id, _)| id.clone()),
        );
        let redraw = self.redraw.replace(false);
        // GTK may emit signals while moving the main layers. Don't hold a
        // RefCell borrow through a GTK call or leave an outdated background.
        let mut others = self.others.take();
        others
            .retain(|item| item.monitor != chosen && known.iter().any(|(_, m)| m == &item.monitor));
        if self.primary.borrow().as_ref() != Some(&chosen) {
            self.primary.replace(Some(chosen.clone()));
            for window in &self.desktop {
                self.place(window, &chosen);
            }
        }
        for (port, monitor) in known {
            if monitor == chosen {
                continue;
            }
            if let Some(previous) = others.iter_mut().find(|entry| entry.monitor == monitor) {
                previous.port = port;
                continue;
            }
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            self.api.init_window(&window, c"aster-wallpaper", 0);
            self.place(&window, &monitor);
            // Decorative secondary surfaces never acquire keyboard focus.
            // SAFETY: gtk-layer-shell keyboard mode zero is NONE.
            unsafe {
                (self.api.keyboard)(window.to_glib_none().0, 0);
            }
            let canvas = gtk::Overlay::new();
            window.add(&canvas);
            others.push(Background {
                port,
                monitor,
                window,
                canvas,
            });
        }
        let windows: Vec<_> = others.iter().map(|b| b.window.clone()).collect();
        self.others.replace(others);
        board.refresh_outputs(redraw);
        for window in windows {
            if !window.is_visible() {
                window.show_all();
            }
        }
    }

    pub(super) fn shutdown(&self) {
        self.stopped.set(true);
        if let Some((screen, id)) = self.signal.take() {
            screen.disconnect(id);
        }
        self.others.take();
    }
}

/// The private winit compositor exposes one monitor. Register one extra
/// backdrop until the next topology scan to exercise snapshot invalidation
/// without requiring a second connector or changing display settings.
#[cfg(test)]
#[test]
#[ignore = "scripts/test-wayland --cosmic wallpaper_secondary_fit"]
fn wallpaper_secondary_fit() {
    if std::env::var("ASTER_TEST_COMPOSITOR").as_deref() != Ok("cosmic") {
        return;
    }
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", home.path());
    gtk::init().unwrap();
    let board = Board::new(|_| {}, |message| panic!("{message}"));
    let desktop = gtk::Window::new(gtk::WindowType::Toplevel);
    let layers = Layers::new(&desktop).unwrap();
    let outputs = Outputs::new(&layers, &desktop, &board);
    board.use_preset("Northlight").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while board.animation_state().is_none() {
        assert!(std::time::Instant::now() < deadline);
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let settings = gtk::Window::new(gtk::WindowType::Toplevel);
    settings.add(&board.wallpaper_preferences());
    settings.show_all();
    fn find(root: &gtk::Widget, name: &str) -> Option<gtk::Button> {
        if let Some(button) = root.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(name) {
                return Some(button.clone());
            }
        }
        root.downcast_ref::<gtk::Container>()?
            .children()
            .iter()
            .find_map(|child| find(child, name))
    }
    let click = |name| find(settings.upcast_ref(), name).unwrap().clicked();
    outputs.others.borrow_mut().push(Background {
        port: None,
        monitor: outputs.primary.borrow().clone().unwrap(),
        window: gtk::Window::new(gtk::WindowType::Toplevel),
        canvas: gtk::Overlay::new(),
    });
    let player = board.canvas.child().unwrap();
    click("Pause Animation");
    click("12 fps");
    assert!(
        !outputs.redraw.get(),
        "unrelated settings must reuse secondary pixels"
    );
    click("Contain");
    assert_eq!(board.canvas.child().as_ref(), Some(&player));
    assert!(outputs.redraw.get() && outputs.queued.get());
    click("Stretch");
    assert!(outputs.redraw.get() && outputs.queued.get());
    outputs.shutdown();
    settings.close();
    desktop.close();
    layers.shutdown();
}
