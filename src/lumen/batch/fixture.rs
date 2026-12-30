//! Shared native UI probes. Run each ignored test in its own private
//! Wayland process so the GTK main context and temporary profile are isolated.
use super::*;
use std::time::Instant;

pub(in crate::lumen) fn init() -> tempfile::TempDir {
    let home = "/case/fixture/home";
    assert_eq!(std::env::var("HOME").as_deref(), Ok(home));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    let root = tempfile::tempdir_in(home).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    gtk::init().unwrap();
    styles();
    root
}

#[track_caller]
pub(in crate::lumen) fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready() {
        assert!(Instant::now() < deadline, "Lumen UI timed out");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(in crate::lumen) fn settle() {
    let start = Instant::now();
    until(|| start.elapsed() >= Duration::from_millis(140));
}

pub(in crate::lumen) fn open(folder: &Path) -> Rc<Browser> {
    let browser = Browser::open(None, folder.to_owned());
    until(|| browser.current.borrow().is_none());
    settle();
    browser
}

#[track_caller]
pub(in crate::lumen) fn dialog(browser: &Browser, id: &str) -> gtk::Dialog {
    let current = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .find(|w| w.widget_name() == id && w.is_mapped())
            .and_then(|w| w.downcast::<gtk::Dialog>().ok())
    };
    until(|| current().is_some());
    settle();
    let dialog = current().unwrap();
    view::check_header(dialog.upcast_ref(), browser.window.upgrade().as_ref());
    dialog
}

#[track_caller]
pub(in crate::lumen) fn named(dialog: &gtk::Dialog, id: &str) -> gtk::Widget {
    fn child(widget: &gtk::Widget, id: &str) -> Option<gtk::Widget> {
        if widget.widget_name() == id {
            return Some(widget.clone());
        }
        widget
            .downcast_ref::<gtk::Container>()?
            .children()
            .into_iter()
            .find_map(|w| child(&w, id))
    }
    child(dialog.upcast_ref(), id).unwrap_or_else(|| panic!("missing {id}"))
}

pub(in crate::lumen) fn close(browser: &Browser, dialog: &gtk::Dialog, response: ResponseType) {
    dialog.response(response);
    until(|| !dialog.is_mapped() && !browser.operations.busy());
    settle();
}
