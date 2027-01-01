//! One toplevel and one operation controller. Each side owns its navigation,
//! selection and monitoring. The second side is allocated only on request.
use super::*;
use std::rc::Weak;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Side {
    #[default]
    Files,
    Places,
    Preview,
}

#[derive(Default)]
pub(super) struct Pane {
    right: bool,
    // The window retains the left browser, which owns the right browser.
    // Never give a delayed GTK callback a cycle back to the other side.
    other: RefCell<Weak<Browser>>,
    owned: RefCell<Option<Rc<Browser>>>,
    pub side: Cell<Side>,
}
impl Pane {
    pub fn new(right: bool) -> Self {
        Self {
            right,
            ..Self::default()
        }
    }
}

impl Browser {
    pub(super) fn peer(&self) -> Option<Rc<Self>> {
        self.pane.other.borrow().upgrade()
    }

    pub(super) fn is_split(&self) -> bool {
        self.frame.divided.get()
    }

    /// A shrinking GtkPaned may clip its child at the minimum requisition.
    /// Use the actual slot, so the toolbar and Places respond to the part
    /// of the current pane the user can see. Both children allow shrinking.
    pub(super) fn visible_width(&self, allocated: i32) -> i32 {
        let columns = &self.frame.columns;
        if !self.is_split() || columns.max_position() <= 0 {
            return allocated;
        }
        let width = if self.pane.right {
            columns.max_position() - columns.position()
        } else {
            columns.position()
        };
        width.min(allocated)
    }

    pub(super) fn is_current(&self) -> bool {
        self.frame.active_right.get() == self.pane.right
    }

    pub(super) fn current_pane(self: &Rc<Self>) -> Rc<Self> {
        if self.is_current() {
            self.clone()
        } else {
            self.peer().unwrap_or_else(|| self.clone())
        }
    }

    fn highlight(&self) {
        let style = self.view.bar.style_context();
        if self.is_split() && self.is_current() {
            style.add_class("active-pane");
        } else {
            style.remove_class("active-pane");
        }
    }

    pub(super) fn activate_pane(&self) {
        self.frame.active_right.set(self.pane.right);
        self.frame
            .tabs
            .set_visible_child_name(if self.pane.right { "right" } else { "left" });
        self.highlight();
        if let Some(peer) = self.peer() {
            peer.highlight();
        }
        if let (Some(window), Ok(tabs)) = (self.window.upgrade(), self.tabs.try_borrow()) {
            let place = &tabs[self.active.get()].place;
            let title = if place.folder == operations::trash_root()
                || place.resolved.as_deref() == Some(&operations::trash_root())
            {
                tr("Recycle Bin").to_owned()
            } else {
                basename(&place.folder)
            };
            window.set_title(&format!("{title} — Lumen"));
        }
    }

    pub(super) fn connect_frame(self: &Rc<Self>, window: &gtk::Window) {
        window.connect_key_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |_,event| {
            if browser.current_pane().key(event.keyval(),event.state()) {glib::Propagation::Stop} else {glib::Propagation::Proceed}
        }));
        window.connect_set_focus(glib::clone!(@weak self as browser => move |_, focus| {
            if !browser.is_split() {return;}
            let Some(focus) = focus else {return};
            let Some(other) = browser.current_pane().peer() else {return};
            if focus.is_ancestor(&other.view.root) {
                other.activate_pane();
            }
        }));
        self.view.more.connect_clicked(
            glib::clone!(@weak self as browser => move |b| browser.current_pane().menu(b,None,true)),
        );
        self.frame.dual.connect_clicked(
            glib::clone!(@weak self as browser => move |_| browser.current_pane().toggle_split()),
        );
        self.frame.tools.connect_clicked(
            glib::clone!(@weak self as browser => move |_| browser.current_pane().file_tools()),
        );
        self.operations
            .connect_busy_changed(glib::clone!(@weak self as browser => move || {
                browser.update_bin_action();
                if let Some(peer)=browser.peer() { peer.update_bin_action(); }
            }));
        self.operations
            .connect_completed(glib::clone!(@weak self as browser => move |report| {
                if report.changed {
                    browser.completed(&report.created);
                    if let Some(peer) = browser.peer() {peer.completed(&report.created);}
                }
            }));
        // Avoid reducing a pane to an unreachable sliver, including after
        // changing the monitor scale or tiling a previously wide window.
        self.frame.columns.connect_size_allocate(
            glib::clone!(@weak self as browser => move |split,rect| {
                if browser.is_split() && rect.width() >= 500 {
                    let edge = 242;
                    let next = split.position().clamp(edge, rect.width() - edge - 8);
                    if next != split.position(){split.set_position(next);}
                    // A clipped child's allocation may not change at all.
                    browser.queue_layout();
                    if let Some(other) = browser.peer() {
                        other.queue_layout();
                    }
                }
            }),
        );
    }

    pub(super) fn switch_pane(&self) {
        if let Some(peer) = self.peer().filter(|_| self.is_split()) {
            peer.activate_pane();
            peer.focus_files();
        }
    }

    pub(super) fn toggle_split(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade().filter(|_| !self.closed.get()) else {
            return;
        };
        let other = self.peer().unwrap_or_else(|| {
            let other = Self::make_pane(
                &window,
                Place::at(self.folder()),
                self.prefs.borrow().clone(),
                self.frame.clone(),
                self.operations.clone(),
                true,
            );
            self.pane.other.replace(Rc::downgrade(&other));
            other.pane.other.replace(Rc::downgrade(self));
            self.pane.owned.replace(Some(other.clone()));
            other
        });
        let opening = !self.is_split();
        self.frame.divided.set(opening);
        // Only the outside footer corners meet the window frame. A
        // single pane can be either child, with its sibling hidden.
        let columns = self.frame.columns.style_context();
        if opening {
            columns.add_class("split");
        } else {
            columns.remove_class("split");
        }
        view::state(&self.frame.dual, opening);
        let title = if opening {
            tr("Close Other Pane · F3")
        } else {
            tr("Split View · F3")
        };
        self.frame.dual.set_tooltip_text(Some(title));
        ui::accessible_name(&self.frame.dual, title);
        for pane in [self, &other] {
            pane.pane.side.set(Side::Files);
            pane.layout_state.set(None);
        }
        if opening {
            other.view.root.show();
            let width = self.frame.columns.allocated_width();
            let available = if width < 500 {
                window.default_size().0
            } else {
                width
            };
            self.frame.columns.set_position((available - 6) / 2);
            for pane in [self, &other] {
                pane.layout(available / 2);
            }
            other.restore();
        } else {
            other.remember();
            other.navigation.set(other.navigation.get().wrapping_add(1));
            other.stop_monitor();
            other.cancel_scan();
            other.clear();
            other.view.root.hide();
            self.layout(self.frame.columns.allocated_width());
        }
        self.activate_pane();
        self.focus_files();
    }

    pub(super) fn show_side(&self, side: Side) {
        let width = self.visible_width(self.view.root.allocated_width());
        if width < if side == Side::Places { 430 } else { 520 } {
            self.notice(tr("Widen this pane or press F3 to close the other pane."));
            return;
        }
        self.pane.side.set(if self.pane.side.get() == side {
            Side::Files
        } else {
            side
        });
        self.layout_state.set(None);
        self.layout(width);
        self.selection_changed();
    }

    pub(super) fn transfer_to_peer(self: &Rc<Self>, paths: &[PathBuf], moving: bool) {
        let Some(peer) = self.peer().filter(|_| self.is_split()) else {
            return;
        };
        if peer.trash()
            || self.trash()
            || peer.current.borrow().is_some()
            || !peer.loaded.get()
            || !self.loaded.get()
        {
            self.notice(tr("Wait for both folders to load outside the Recycle Bin."));
            return;
        }
        let Some(target_stamp) = peer.listing.borrow().folder_stamp else {
            self.notice(tr("Wait for both folders to load outside the Recycle Bin."));
            return;
        };
        let target = peer.physical(&peer.folder());
        let Some(items) = self.captured_items(paths).filter(|p| !p.is_empty()) else {
            self.notice(tr("Select items in the active pane and try again."));
            return;
        };
        if items.iter().any(|(p, _)| p.parent() == Some(&target)) {
            self.notice(tr("Open a different destination in the other pane."));
            return;
        }
        let sources = items.iter().map(|(path, _)| path.clone()).collect();
        if !self.operations.transfer_checked(
            sources,
            target,
            moving,
            items.into_iter().collect(),
            target_stamp,
        ) {
            self.notice(tr("Finish the current file operation first."));
        }
    }
}
