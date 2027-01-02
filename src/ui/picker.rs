//! Project folders, local files and SVG imports share the existing popup.
//! A native dialog gets its own xdg_toplevel, which a compositor must place
//! below Aster's overlay layer. An embedded GTK chooser keeps the file list,
//! pointer events, focus and confirmation buttons on one Wayland surface.
use super::{button, hbox, label, short, vbox};
use crate::locale::tr;
use glib::clone;
use gtk::prelude::*;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

/// Resolve an inline chooser to its own tool. All the preview windows
/// share one GtkWindow, so registering on that toplevel lets an unrelated
/// editor steal or clear the foreground window's Escape handler.
fn owner(widget: &impl IsA<gtk::Widget>) -> Option<gtk::Widget> {
    let mut current = widget.as_ref().clone();
    loop {
        if current.widget_name() == "aster-tool-layer" || current.is::<gtk::Window>() {
            return Some(current);
        }
        current = current.parent()?;
    }
}

pub(crate) fn actions(widget: &impl IsA<gtk::Widget>) -> Option<gio::ActionGroup> {
    owner(widget)?.action_group("aster-picker")
}

pub(crate) fn bind_cancel(cancel: &gtk::Button) {
    let group = gio::SimpleActionGroup::new();
    let back = gio::SimpleAction::new("cancel", None);
    back.connect_activate(clone!(@weak cancel => move |_, _| {
        if cancel.is_mapped() && cancel.is_sensitive() { cancel.clicked(); }
    }));
    group.add_action(&back);
    cancel.connect_map(clone!(@strong group => move |button| {
        if let Some(tool) = owner(button) {
            tool.insert_action_group("aster-picker", Some(&group));
        }
    }));
    cancel.connect_unmap(move |button| {
        if let Some(tool) = owner(button) {
            // An earlier request may unmap after its successor has appeared.
            if tool.action_group("aster-picker").as_ref() == Some(group.upcast_ref()) {
                tool.insert_action_group("aster-picker", gio::ActionGroup::NONE);
            }
        }
    });
}

/// A selection on a removable volume or FUSE mount may take time to stat.
/// Keep the operation on GIO's workers and bind its reply to the exact
/// selection. Double-clicking while it is pending still opens that item.
#[derive(Default)]
struct Choice {
    path: Option<PathBuf>,
    pending: Option<gio::Cancellable>,
    activated: bool,
}

impl Choice {
    fn select(&mut self, path: Option<PathBuf>) -> Option<gio::Cancellable> {
        if let Some(old) = self.pending.take() {
            old.cancel();
        }
        self.activated = self.activated && self.path == path;
        self.path = path;
        self.pending = self.path.as_ref().map(|_| gio::Cancellable::new());
        self.pending.clone()
    }

    /// Ignore a late reply even when the user has come back to the same
    /// filename. Only the most recent request owns the activation intent.
    fn finish(&mut self, token: &gio::Cancellable) -> Option<bool> {
        if self.pending.as_ref() != Some(token) {
            return None;
        }
        self.pending = None;
        Some(std::mem::take(&mut self.activated))
    }
}

pub enum Kind {
    Project,
    WindowWallpaper,
    ThemeFolder,
    // Widget settings size themselves to their content. Workspace panels
    // instead receive their available space directly from the shell.
    Wallpaper {
        width: i32,
        height: i32,
    },
    // Suggest common extensions in an embedded Settings page. Callers
    // still validate the selected bytes independently of the filename.
    LocalFile {
        title: &'static str,
        patterns: &'static [&'static str],
    },
}

pub fn browser(
    kind: Kind,
    folder: PathBuf,
    on_response: impl Fn(Option<PathBuf>) + 'static,
) -> gtk::Box {
    let (title, action, verb) = match kind {
        Kind::ThemeFolder => (
            tr("Export Theme to Folder"),
            gtk::FileChooserAction::SelectFolder,
            tr("Export"),
        ),
        Kind::Project => (
            "Choose a Project Folder",
            gtk::FileChooserAction::SelectFolder,
            "Choose Folder",
        ),
        Kind::WindowWallpaper | Kind::Wallpaper { .. } => (
            "Choose an SVG Wallpaper",
            gtk::FileChooserAction::Open,
            "Use Wallpaper",
        ),
        Kind::LocalFile { title, .. } => (title, gtk::FileChooserAction::Open, tr("Choose")),
    };
    let root = vbox(12);
    root.set_widget_name("aster-file-picker");
    let standalone = matches!(kind, Kind::Project | Kind::WindowWallpaper);
    let header = if standalone {
        super::window::header(title, "folder-open-symbolic", "Close File Picker")
    } else {
        let head = hbox(10);
        let caption = label(title, "title");
        caption.set_ellipsize(pango::EllipsizeMode::End);
        head.pack_start(&caption, true, true, 0);
        head
    };
    let cancel = button(tr("Cancel"), "secondary");
    cancel.set_widget_name("picker-cancel");
    header.add(&cancel);
    let accept = button(verb, "primary");
    accept.set_widget_name("picker-accept");
    accept.set_sensitive(false);
    header.add(&accept);
    if !standalone {
        root.add(&header);
    }

    let files = gtk::FileChooserWidget::new(action);
    files.set_local_only(true);
    files.set_create_folders(false);
    files.set_select_multiple(false);
    // GTK provides asynchronous directory loading, bookmarks, location
    // entry (Ctrl+L), hidden files (Ctrl+H) and keyboard navigation.
    let frame = crate::ui::scroller();
    frame.style_context().add_class("aster-files");
    frame.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    if let Kind::LocalFile { patterns, .. } = kind {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(title));
        for pattern in patterns {
            filter.add_pattern(pattern);
        }
        files.add_filter(filter);
        let all = gtk::FileFilter::new();
        all.set_name(Some(tr("All Files")));
        all.add_pattern("*");
        files.add_filter(all);
        frame.set_size_request(310, 280);
    } else if matches!(kind, Kind::ThemeFolder) {
        frame.set_size_request(310, 220);
    } else if !matches!(kind, Kind::Project) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("SVG Images"));
        filter.add_pattern("*.[sS][vV][gG]");
        filter.add_mime_type("image/svg+xml");
        files.add_filter(filter);
        if let Kind::Wallpaper { width, height } = kind {
            frame.set_size_request(width, height);
        } else {
            frame.set_size_request(420, 220);
        }
    }
    // FileChooserWidget creates its own places and folder scrollers.
    // Give those internal lists the same reserved space as the outer pane.
    fn reserve_list_edges(widget: &gtk::Widget) {
        if let Some(scroller) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            scroller.set_overlay_scrolling(false);
        }
        if let Some(container) = widget.downcast_ref::<gtk::Container>() {
            for child in container.children() {
                reserve_list_edges(&child);
            }
        }
    }
    reserve_list_edges(files.upcast_ref());
    frame.add(&files);
    root.pack_start(&frame, true, true, 0);

    // Controls in a filename must not reorder or split adjacent text.
    // The actual operation keeps the original bytes in Choice.
    let path = short("", "caption", 60);
    path.set_ellipsize(pango::EllipsizeMode::Middle);
    root.add(&path);
    let choice = Rc::new(RefCell::new(Choice::default()));
    let required = match action {
        gtk::FileChooserAction::SelectFolder => gio::FileType::Directory,
        _ => gio::FileType::Regular,
    };
    files.connect_selection_changed(
        clone!(@weak path, @weak accept, @strong choice => move |files| {
            let selected = files.filename();
            let text = selected.as_deref().map(|p| crate::text::clean(&p.to_string_lossy())).unwrap_or_default();
            path.set_text(&text);
            path.set_tooltip_text(Some(&text));
            accept.set_sensitive(false);
            let file = selected.as_ref().map(gio::File::for_path);
            let token = choice.borrow_mut().select(selected);
            let (Some(file), Some(token)) = (file, token) else { return };
            file.query_info_async(
                "standard::type",
                gio::FileQueryInfoFlags::NONE,
                glib::Priority::DEFAULT,
                Some(&token),
                clone!(@weak accept, @strong token, @strong choice => move |result| {
                    let activated = choice.borrow_mut().finish(&token);
                    let Some(activated) = activated else { return };
                    let valid = result.is_ok_and(|info| info.file_type() == required);
                    accept.set_sensitive(valid);
                    if valid && activated && accept.is_mapped() {
                        accept.clicked();
                    }
                }),
            );
        }),
    );
    files.set_current_folder(folder);
    files.connect_file_activated(clone!(@weak accept, @strong choice => move |files| {
        if !accept.is_mapped() || files.filename() != choice.borrow().path { return; }
        if accept.is_sensitive() {
            accept.clicked();
        } else if choice.borrow().pending.is_some() {
            choice.borrow_mut().activated = true;
        }
    }));
    let respond = Rc::new(on_response);
    accept.connect_clicked(
        clone!(@weak files, @strong respond, @strong choice => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                let selected = files.filename();
                if selected.is_some() && selected == choice.borrow().path { respond(selected); }
            }
        }),
    );
    cancel.connect_clicked(move |button| {
        if button.is_mapped() {
            respond(None);
        }
    });

    bind_cancel(&cancel);
    root.connect_map(clone!(@weak files => move |_| { files.grab_focus(); }));
    if matches!(kind, Kind::LocalFile { .. }) {
        // The toplevel can focus Cancel after the map callback. Moving
        // focus forward would land in Places, where Ctrl+L does nothing.
        // Start in GTK 3's file list so Enter opens the selected file.
        fn file_list(widget: &gtk::Widget) -> Option<gtk::TreeView> {
            if !widget.is_mapped() || !widget.is_sensitive() {
                return None;
            }
            if let Some(view) = widget.downcast_ref::<gtk::TreeView>() {
                return Some(view.clone());
            }
            widget
                .downcast_ref::<gtk::Container>()?
                .children()
                .iter()
                .find_map(file_list)
        }
        root.connect_map(clone!(@weak files, @weak cancel => move |_| {
            glib::idle_add_local_once(clone!(@weak files, @weak cancel => move || {
                if !files.is_mapped() { return; }
                if let Some(view) = file_list(files.upcast_ref()) {
                    view.grab_focus();
                } else if cancel.is_focus() {
                    files.child_focus(gtk::DirectionType::TabForward);
                }
            }));
        }));
    }
    root.connect_unmap(move |_| choice.borrow_mut().activated = false);
    if standalone {
        super::window::wrap(&header, &root)
    } else {
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_picker_request_can_activate_a_selection() {
        let mut choice = Choice::default();
        let first = Some(PathBuf::from("/first"));
        let old = choice.select(first.clone()).unwrap();
        choice.activated = true;
        let other = choice.select(Some(PathBuf::from("/other"))).unwrap();
        assert!(old.is_cancelled());
        assert!(!choice.activated);
        let active = choice.select(first).unwrap();
        choice.activated = true;
        assert_eq!(choice.finish(&old), None);
        assert_eq!(choice.finish(&other), None);
        assert_eq!(choice.finish(&active), Some(true));
        assert_eq!(choice.finish(&active), None);
        assert!(choice.select(None).is_none());
    }
}
