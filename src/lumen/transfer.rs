//! Accept local file lists only. External drops can only copy. For a
//! reviewed move between Lumen views, Lumen owns both the move and any
//! rollback, so GTK must never tell the drag source to delete its data.
use super::*;
use gdk::DragAction;
use std::rc::Weak;

// Some Wayland backends do not expose the source widget to the destination.
// Offer a process-local marker alongside the unchanged text/uri-list. It
// identifies local gestures only, never authorizes a move or exports stamps.
fn local_marker() -> gtk::TargetEntry {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name =
        NAME.get_or_init(|| format!("application/x-lumen-drag-{}", glib::uuid_string_random()));
    gtk::TargetEntry::new(name, gtk::TargetFlags::empty(), 2)
}

struct Offer {
    widget: glib::WeakRef<gtk::Widget>,
    context: glib::WeakRef<gdk::DragContext>,
    paths: Vec<PathBuf>,
    stamps: operations::Cut,
}

// The source widget owns its offer until drag-end. Neither this lookup
// nor a late destination callback can keep a source view or its rows alive.
thread_local! {
    static DRAGS: RefCell<Vec<Weak<Offer>>> = const { RefCell::new(Vec::new()) };
}

fn local_offer(source: Option<&gtk::Widget>) -> Option<Weak<Offer>> {
    DRAGS.with_borrow(|drags| {
        let mut matches = drags.iter().filter_map(Weak::upgrade).filter(|offer| {
            offer
                .widget
                .upgrade()
                .is_some_and(|w| source.is_none_or(|source| source == &w))
        });
        let offer = matches.next()?;
        // On a multi-seat display an unidentified source must be unique.
        matches.next().is_none().then(|| Rc::downgrade(&offer))
    })
}

struct Pending {
    operations: Rc<Operations>,
    context: glib::WeakRef<gdk::DragContext>,
    token: gio::Cancellable,
    source: Option<Weak<Offer>>,
    dir: PathBuf,
    stamp: Option<operations::Stamp>,
    moving: bool,
}

/// Keep the shared URI decoder and its size limits for every drop. A
/// missing or reordered local offer must never become an external copy.
fn bind_rows(
    source: Option<Weak<Offer>>,
    paths: Option<Vec<PathBuf>>,
) -> (Option<Vec<PathBuf>>, Option<operations::Cut>) {
    let Some(source) = source else {
        return (paths, None);
    };
    let Some(offer) = source
        .upgrade()
        .filter(|o| paths.as_ref() == Some(&o.paths))
    else {
        return (None, None);
    };
    (paths, Some(offer.stamps.clone()))
}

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
        let [uri] = formats();
        let targets = gtk::TargetList::new(&[uri, local_marker()]);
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
        // Capture GTK's original order and physical rows once. A refresh
        // can change both selection and identity while the button is down.
        let current = Rc::new(RefCell::new(None));
        widget.connect_drag_begin(
            glib::clone!(@weak self as browser, @strong current => move |widget, context| {
                current.take();
                if browser.trash() { return; }
                let (paths, stamps) = browser.transfer_rows(&browser.selected());
                if paths.is_empty() || paths.len() != stamps.len() { return; }
                let offer = Rc::new(Offer {
                    widget: widget.downgrade(),
                    context: context.downgrade(),
                    paths,
                    stamps,
                });
                DRAGS.with_borrow_mut(|drags| {
                    drags.retain(|drag| drag.strong_count() != 0);
                    drags.push(Rc::downgrade(&offer));
                });
                current.replace(Some(offer));
            }),
        );
        widget.connect_drag_data_get(glib::clone!(@strong current => move |_, context, selection, info, _| {
            let Some(offer) = current.borrow().clone().filter(|o| o.context.upgrade().as_ref() == Some(context)) else { return };
            if info == 2 {
                selection.set(&selection.target(), 8, b"1");
            } else {
                let uris: Vec<_> = offer.paths.iter().map(|p| gio::File::for_path(p).uri()).collect();
                selection.set_uris(&uris.iter().map(|uri| uri.as_str()).collect::<Vec<_>>());
            }
        }));
        widget.connect_drag_end(move |_, context| {
            if current
                .borrow()
                .as_ref()
                .is_some_and(|o| o.context.upgrade().as_ref() == Some(context))
            {
                current.take();
            }
        });
    }

    fn drop_target(
        &self,
        widget: &gtk::Widget,
        x: i32,
        y: i32,
        side: Option<&Path>,
    ) -> Option<(PathBuf, Option<operations::Stamp>)> {
        if let Some(path) = side {
            if path != self.folder() {
                // A bookmark may have no corresponding loaded row. Do not
                // block the GTK thread resolving a volume or network path.
                return Some(
                    self.visible_entry(path)
                        .filter(|entry| entry.folder)
                        .map_or_else(
                            || (path.to_owned(), None),
                            |entry| (self.physical(path), Some(entry.stamp)),
                        ),
                );
            }
        }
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
        if let Some(entry) = row
            .as_ref()
            .and_then(|row| self.entry_at(row))
            .filter(|entry| entry.folder)
        {
            return Some((self.physical(&entry.path), Some(entry.stamp)));
        }
        Some((
            self.physical(&self.folder()),
            Some(self.listing.borrow().folder_stamp?),
        ))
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
        let marker = gtk::TargetList::new(&[local_marker()]);
        widget.connect_drag_drop(glib::clone!(@weak self as browser, @strong pending => @default-return false, move |w, context, x, y, time| {
            let Some(target) = w.drag_dest_find_target(context, None) else { return false };
            let moving = context.selected_action() == DragAction::MOVE;
            let source_widget = context.drag_get_source_widget().filter(|source| {
                matches!(source.widget_name().as_str(), "lumen-list" | "lumen-icons")
            });
            if moving && source_widget.is_none() {
                browser.notice("Drop to copy, or use Cut and Paste to move files.");
                return false;
            }
            let source = if source_widget.is_some() || w.drag_dest_find_target(context, Some(&marker)).is_some() {
                let Some(offer) = local_offer(source_widget.as_ref()) else {
                    browser.notice(tr("Selection changed. Refresh the folder and try again."));
                    return false;
                };
                Some(offer)
            } else {
                None
            };
            let Some((dir, stamp)) = browser.drop_target(w.as_ref(), x, y, side.as_deref()) else {
                browser.notice(tr("The destination changed. Choose the folder again."));
                return false;
            };
            if !browser.operations.accepts_transfer() || dir.starts_with(operations::trash_root()) {
                browser.notice("Choose a writable folder after the current operation finishes.");
                return false;
            }
            let Some(operations)=browser.operations.port() else{return false};
            let Some(token) = operations.begin_read(&dir) else { return false };
            pending.replace(Some(Pending {operations,context: context.downgrade(), token, source, dir, stamp, moving}));
            w.drag_get_data(context, &target, time);
            true
        }));
        widget.connect_drag_data_received(glib::clone!(@weak self as browser => move |_, context, _, _, data, _, time| {
            // A late reply after cancellation must not consume a newer drag.
            if !pending.borrow().as_ref().is_some_and(|p| p.context.upgrade().as_ref() == Some(context)) {
                context.drag_finish(false, false, time);
                return;
            }
            let accepted = pending.take().is_some_and(|p| {
                let (paths, sources) = bind_rows(p.source, operations::drop_paths(data));
                !browser.closed.get() && p.operations.receive_drop(p.token, paths, p.dir, p.moving, sources, p.stamp)
            });
            context.drag_finish(accepted, false, time);
        }));
    }
}

#[test]
fn internal_drop_requires_the_original_order_and_live_offer() {
    use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt};
    let dir = tempfile::tempdir().unwrap();
    let paths = vec![
        dir.path().join("z #?.txt"),
        dir.path().join(OsStr::from_bytes(b"a-\xff")),
    ];
    let stamps = paths
        .iter()
        .map(|path| {
            fs::write(path, "file").unwrap();
            (
                path.clone(),
                operations::Stamp::new(&fs::symlink_metadata(path).unwrap()),
            )
        })
        .collect();
    let offer = Rc::new(Offer {
        widget: glib::WeakRef::new(),
        context: glib::WeakRef::new(),
        paths: paths.clone(),
        stamps,
    });
    let source = Rc::downgrade(&offer);
    let roundtrip: Vec<_> = paths
        .iter()
        .map(|path| {
            let uri = gio::File::for_path(path).uri();
            model::local_uri(&uri).unwrap()
        })
        .collect();
    assert_eq!(roundtrip, paths);
    assert_eq!(
        bind_rows(Some(source.clone()), Some(roundtrip)),
        (Some(paths.clone()), Some(offer.stamps.clone()))
    );
    let mut reversed = paths.clone();
    reversed.reverse();
    assert_eq!(
        bind_rows(Some(source.clone()), Some(reversed)),
        (None, None)
    );
    assert_eq!(bind_rows(Some(source.clone()), None), (None, None));
    drop(offer);
    assert_eq!(bind_rows(Some(source), Some(paths.clone())), (None, None));
    assert_eq!(bind_rows(None, Some(paths.clone())), (Some(paths), None));
}
