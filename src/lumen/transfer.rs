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

struct Press {
    x: i32,
    y: i32,
    row: gtk::TreeRowReference,
    group: bool,
}

// Let a rectangle start beside a filename, even when the directory has
// enough rows to fill the window. Measure the displayed text (including
// tags), not the column, which expands to fill all the unused space.
fn over_name(
    table: &gtk::TreeView,
    row: &gtk::TreePath,
    column: &gtk::TreeViewColumn,
    x: i32,
) -> bool {
    if table.column(0).as_ref() != Some(column) {
        return false;
    }
    let Some(model) = table.model() else {
        return false;
    };
    let Some(iter) = model.iter(row) else {
        return false;
    };
    let Some(text) = column.cells().last().cloned() else {
        return false;
    };
    let Some((offset, _)) = column.cell_get_position(&text) else {
        return false;
    };
    let layout = table.create_pango_layout(None);
    let Ok(markup) = model.value(&iter, 7).get::<glib::GString>() else {
        return false;
    };
    layout.set_markup(&markup);
    x <= offset + layout.pixel_size().0 + 2 * text.padding().0
}

impl Browser {
    fn file_press(
        &self,
        widget: &gtk::Widget,
        event: &gdk::EventButton,
        pressed: &RefCell<Option<Press>>,
    ) -> glib::Propagation {
        use gdk::ModifierType as M;
        use glib::Propagation::{Proceed, Stop};
        if event.button() != 1 {
            return Proceed;
        }
        pressed.take();
        if event.event_type() != gdk::EventType::ButtonPress {
            return Proceed;
        }
        let (x, y) = event.position();
        let (x, y) = (x as i32, y as i32);
        let v = &self.view;
        let select = v.table.is_rubber_banding();
        let modified = event.state().intersects(M::CONTROL_MASK | M::SHIFT_MASK);
        let (path, group) = if let Some(table) = widget.downcast_ref::<gtk::TreeView>() {
            if event.window() != table.bin_window() {
                return Proceed;
            }
            let Some((Some(row), Some(column), cell_x, _)) = table.path_at_pos(x, y) else {
                return Proceed;
            };
            let selected = table.selection().path_is_selected(&row);
            if select && !selected && !over_name(table, &row, &column, cell_x) {
                return Proceed;
            }
            (row, selected && table.selection().count_selected_rows() > 1)
        } else {
            let Some(row) = v.icons.path_at_pos(x, y) else {
                if !select {
                    widget.grab_focus();
                    if !modified {
                        v.icons.unselect_all();
                    }
                    return Stop;
                }
                return Proceed;
            };
            let selected = v.icons.path_is_selected(&row);
            (row, selected && v.icons.selected_items().len() > 1)
        };
        if self.trash() || modified {
            return Proceed;
        }
        let Some(row) = gtk::TreeRowReference::new(&v.model, &path) else {
            return Proceed;
        };
        pressed.replace(Some(Press { x, y, row, group }));
        if group {
            // GTK collapses a multi-selection on button down. Defer that
            // click until release so dragging offers the complete group.
            widget.grab_focus();
            Stop
        } else {
            Proceed
        }
    }

    fn file_motion(
        &self,
        widget: &gtk::Widget,
        event: &gdk::EventMotion,
        pressed: &RefCell<Option<Press>>,
        targets: &gtk::TargetList,
    ) -> glib::Propagation {
        use glib::Propagation::{Proceed, Stop};
        if !event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
            pressed.take();
            return Proceed;
        }
        let (x, y) = event.position();
        if !pressed
            .borrow()
            .as_ref()
            .is_some_and(|p| widget.drag_check_threshold(p.x, p.y, x as i32, y as i32))
        {
            return Proceed;
        }
        // A reload can invalidate a pressed row before the first motion.
        let Some(row) = pressed.take().and_then(|p| p.row.path()) else {
            return Proceed;
        };
        let selected = if let Some(table) = widget.downcast_ref::<gtk::TreeView>() {
            table.selection().path_is_selected(&row)
        } else {
            self.view.icons.path_is_selected(&row)
        };
        if !selected || self.trash() {
            return Proceed;
        }
        widget.drag_begin_with_coordinates(
            targets,
            DragAction::COPY | DragAction::MOVE,
            1,
            gtk::current_event().as_ref(),
            -1,
            -1,
        );
        Stop
    }

    fn file_release(
        &self,
        widget: &gtk::Widget,
        event: &gdk::EventButton,
        pressed: &RefCell<Option<Press>>,
    ) -> glib::Propagation {
        use glib::Propagation::{Proceed, Stop};
        if event.button() != 1 {
            return Proceed;
        }
        let Some(row) = pressed
            .take()
            .filter(|p| p.group)
            .and_then(|p| p.row.path())
        else {
            return Proceed;
        };
        if let Some(table) = widget.downcast_ref::<gtk::TreeView>() {
            gtk::prelude::TreeViewExt::set_cursor(table, &row, gtk::TreeViewColumn::NONE, false);
        } else {
            let icons = &self.view.icons;
            icons.unselect_all();
            icons.set_cursor(&row, gtk::CellRenderer::NONE, false);
            icons.select_path(&row);
        }
        Stop
    }

    pub(super) fn offer_files(self: &Rc<Self>, widget: &gtk::Widget) {
        // A widget-wide drag source claims every drag, even one that
        // starts in empty space. Leave those to GTK's range selection.
        let pressed = Rc::new(RefCell::new(None));
        widget
            .add_events(gdk::EventMask::BUTTON_RELEASE_MASK | gdk::EventMask::BUTTON1_MOTION_MASK);
        widget.connect_button_press_event(
            glib::clone!(@weak self as browser, @strong pressed => @default-return glib::Propagation::Proceed, move |w, event| {
                browser.file_press(w, event, &pressed)
            }),
        );
        let targets = gtk::TargetList::new(&formats());
        widget.connect_motion_notify_event(
            glib::clone!(@weak self as browser, @strong pressed => @default-return glib::Propagation::Proceed, move |w, event| {
                browser.file_motion(w, event, &pressed, &targets)
            }),
        );
        widget.connect_button_release_event(
            glib::clone!(@weak self as browser, @strong pressed => @default-return glib::Propagation::Proceed, move |w, event| {
                browser.file_release(w, event, &pressed)
            }),
        );
        widget.connect_unmap(move |_| {
            pressed.take();
        });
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
