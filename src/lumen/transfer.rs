//! Accept local file lists only. External drops can only copy. For a
//! reviewed move between Lumen views, Lumen owns both the move and any
//! rollback, so GTK must never tell the drag source to delete its data.
use super::*;
use gdk::DragAction;

fn formats() -> [gtk::TargetEntry; 1] {
    [gtk::TargetEntry::new(
        "text/uri-list",
        gtk::TargetFlags::empty(),
        1,
    )]
}

impl Browser {
    pub(super) fn offer_files(self: &Rc<Self>, widget: &gtk::Widget) {
        widget.drag_source_set(
            gdk::ModifierType::BUTTON1_MASK,
            &formats(),
            DragAction::COPY | DragAction::MOVE,
        );
        // A directory monitor can change the selection during a drag.
        // Snapshot the offered URIs once, while the gesture is starting.
        let offer = Rc::new(RefCell::new(Vec::new()));
        widget.connect_drag_begin(
            glib::clone!(@weak self as browser, @strong offer => move |_, _| {
                let mut uris = offer.borrow_mut();
                uris.clear();
                if !browser.trash() {
                    uris.extend(browser.selected().iter().map(|p| gio::File::for_path(browser.physical(p)).uri()));
                }
            }),
        );
        widget.connect_drag_data_get(glib::clone!(@strong offer => move |_, _, selection, _, _| {
            let uris = offer.borrow();
            if !uris.is_empty() {
                selection.set_uris(&uris.iter().map(|uri| uri.as_str()).collect::<Vec<_>>());
            }
        }));
        widget.connect_drag_end(move |_, _| offer.borrow_mut().clear());
    }

    fn drop_target(&self, widget: &gtk::Widget, x: i32, y: i32) -> PathBuf {
        let view = &self.view;
        let row = if widget.is::<gtk::TreeView>() {
            let (x, y) = view.table.convert_widget_to_bin_window_coords(x, y);
            view.table.path_at_pos(x, y).and_then(|hit| hit.0)
        } else if widget.is::<gtk::IconView>() {
            let (x, y) = view.icons.convert_widget_to_bin_window_coords(x, y);
            view.icons.path_at_pos(x, y)
        } else {
            None
        };
        row.as_ref()
            .and_then(|row| self.entry_at(row))
            .filter(|entry| entry.folder)
            .map_or_else(|| self.folder(), |entry| entry.path.clone())
    }

    pub(super) fn accept_drop(
        self: &Rc<Self>,
        widget: &impl IsA<gtk::Widget>,
        side: Option<PathBuf>,
    ) {
        widget.drag_dest_set(
            gtk::DestDefaults::MOTION | gtk::DestDefaults::HIGHLIGHT,
            &formats(),
            DragAction::COPY | DragAction::MOVE,
        );
        // Requesting data is asynchronous. A re-sort, monitor refresh or
        // tab change must not redirect the files to a different row.
        let pending = Rc::new(RefCell::new(None));
        widget.connect_drag_drop(glib::clone!(@weak self as browser, @strong pending => @default-return false, move |w, context, x, y, time| {
            let Some(target) = w.drag_dest_find_target(context, None) else { return false };
            let moving = context.selected_action() == DragAction::MOVE;
            if moving && !context.drag_get_source_widget().is_some_and(|source| {
                matches!(source.widget_name().as_str(), "lumen-list" | "lumen-icons")
            }) {
                browser.notice("Drop to copy, or use Cut and Paste to move files.");
                return false;
            }
            let dest = side.clone().unwrap_or_else(|| browser.physical(&browser.drop_target(w.as_ref(), x, y)));
            if browser.operations.busy() || dest.starts_with(operations::trash_root()) {
                browser.notice("Choose a writable folder after the current operation finishes.");
                return false;
            }
            let Some(token) = browser.operations.begin_read(&dest) else { return false };
            pending.replace(Some((context.downgrade(), token, dest, moving)));
            w.drag_get_data(context, &target, time);
            true
        }));
        widget.connect_drag_data_received(glib::clone!(@weak self as browser => move |_, context, _, _, data, _, time| {
            // A late reply after cancellation must not consume a newer drag.
            if !pending.borrow().as_ref().is_some_and(|(saved, _, _, _)| saved.upgrade().as_ref() == Some(context)) {
                context.drag_finish(false, false, time);
                return;
            }
            let accepted = pending.take().is_some_and(|(_, token, dest, moving)| {
                !browser.closed.get() && browser.operations.receive_drop(token, operations::drop_paths(data), dest, moving)
            });
            context.drag_finish(accepted, false, time);
        }));
    }
}
