//! Observe GTK's CLIPBOARD selection and check the offered formats before
//! reading a payload. A private clipboard hint takes precedence even when
//! the same selection offers ordinary text.
//!
//! Wayland can withhold selection changes while another window has focus.
//! The Plasma history button opens Klipper's own interface. Aster never
//! imports its private database.

mod history;

use super::{empty, icon, label, list_in, panel, row, Axis, Row};
use crate::{
    config,
    locale::tr,
    ui::{accessible_name, icon_button, preferences::Observers},
};
use gtk::prelude::*;
use history::{Clip, History, PNG_LIMIT, TEXT_LIMIT};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

const PREVIEW_HEIGHT: i32 = 240;
const MAX_TARGETS: usize = 256;

/// Only this boolean ever goes to disk, never a clip or search string.
#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    paused: bool,
}

// A fresh profile follows the default. An existing but unreadable choice
// could be an opt-out. Never start collecting again just because the disk
// is unavailable, the document is damaged or its permissions changed.
fn paused_at_start(path: &std::path::Path) -> bool {
    match config::read_private_limited::<Preferences>(path, 4096) {
        Ok(prefs) => prefs.paused,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
    }
}

pub(super) struct Session {
    board: Option<gtk::Clipboard>,
    listener: Cell<Option<glib::SignalHandlerId>>,
    history: RefCell<History>,
    paused: Cell<bool>,
    save_failed: Cell<bool>,
    editors: Observers,
    generation: Cell<u64>,
    view: RefCell<Weak<View>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // GTK's clipboard singleton can outlive a shell window. Disconnect
        // its listener on teardown if a second shell is opened in-process.
        if let (Some(board), Some(id)) = (&self.board, self.listener.take()) {
            board.disconnect(id);
        }
    }
}

impl Session {
    pub fn new(live: bool) -> Rc<Self> {
        let session = Rc::new(Self {
            board: live.then(|| gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD)),
            listener: Cell::default(),
            history: RefCell::default(),
            paused: Cell::new(live && paused_at_start(&config::directory().join("tray.json"))),
            save_failed: Cell::default(),
            editors: Observers::default(),
            generation: Cell::new(0),
            view: RefCell::default(),
        });
        if let Some(board) = &session.board {
            // gtk-rs 0.18 omits the typed binding for GdkEventOwnerChange.
            // connect_local keeps the callback on GTK's main thread and
            // avoids polling or creating a privileged Wayland data device.
            let weak = Rc::downgrade(&session);
            let listener = board.connect_local("owner-change", false, move |_| {
                if let Some(session) = weak.upgrade() {
                    session.capture();
                }
                None
            });
            session.listener.set(Some(listener));
        }
        session
    }

    /// A clipboard provider may reply after a later copy, pause or clear.
    /// Invalidate pending replies without blocking the UI on IPC.
    fn invalidate(&self) -> u64 {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        generation
    }

    fn capture(self: &Rc<Self>) {
        let Some(board) = &self.board else { return };
        if self.paused.get() {
            return;
        }
        let generation = self.invalidate();
        let weak = Rc::downgrade(self);
        board.request_contents(&gdk::Atom::intern("TARGETS"), move |board, offer| {
            let Some(session) = weak.upgrade() else {
                return;
            };
            if generation != session.generation.get() {
                return;
            }
            // Inspect *all* offered formats before requesting any payload.
            // Password managers often offer ordinary UTF-8 plus a private hint.
            let names = offer
                .targets()
                .unwrap_or_default()
                .into_iter()
                .map(|atom| atom.name());
            let Some(target) = preferred_target(names) else {
                return;
            };
            let atom = gdk::Atom::intern(&target);
            board.request_contents(&atom, move |_, data| {
                let Some(session) = weak.upgrade() else {
                    return;
                };
                if generation != session.generation.get() {
                    return;
                }
                if let Some(item) = decode(data) {
                    session.remember(item);
                }
            });
        });
    }

    fn remember(&self, item: Clip) {
        let changed = self.history.borrow_mut().remember(Rc::new(item));
        if changed {
            if let Some(view) = self.view.borrow().upgrade() {
                view.render();
            }
        }
    }

    /// Both the tray and Settings pause the same listener. Invalidate any
    /// in-flight read before it can retain a copy made during a pause.
    fn set_paused(&self, paused: bool) {
        if paused == self.paused.get() {
            return;
        }
        self.invalidate();
        self.paused.set(paused);
        self.save_failed
            .set(self.board.is_some() && config::save("tray", &Preferences { paused }).is_err());
        self.editors.notify();
        let view = self.view.borrow().upgrade();
        if let Some(view) = view.filter(|v| v.search.is_mapped()) {
            view.render();
        }
    }

    /// This page deliberately omits clipboard contents. Opening Settings
    /// should never put someone's recent copies on a shared screen.
    pub(super) fn preferences(self: &Rc<Self>) -> gtk::Widget {
        use crate::ui;
        let root = ui::preferences::group(tr("Clipboard Privacy"));
        let capture = gtk::CheckButton::with_label(tr("Keep Clipboard History"));
        capture.set_widget_name("settings-clipboard-history");
        capture.style_context().add_class("workspace-option");
        capture.set_active(!self.paused.get());
        root.add(&capture);
        root.add(&ui::paragraph(
            tr("Aster keeps up to 24 text or image copies in memory. Turn history off to stop collecting new items. Existing copies stay until you clear them or quit Aster."),
            "pref-help",
        ));
        let status = ui::paragraph(
            tr("Could not save. This setting applies until exit."),
            "warning",
        );
        status.set_no_show_all(true);
        root.add(&status);
        // A Settings window behind the tray can still be mapped. Keep
        // both surfaces current and synchronize hidden forms on remap.
        self.editors.observe(
            &capture,
            glib::clone!(@weak self as session, @weak capture, @weak status => move || {
                let recording = !session.paused.get();
                if capture.is_active() != recording {
                    capture.set_active(recording);
                }
                status.set_visible(session.save_failed.get());
            }),
        );
        capture.connect_toggled(glib::clone!(@weak self as session => move |button| {
            if button.is_mapped() {
                session.set_paused(!button.is_active());
            }
        }));
        root.upcast()
    }

    pub fn popup(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        let (root, head) = panel(tr("Clipboard"), "edit-paste-symbolic");
        root.set_widget_name("clipboard-tray");
        let count = label("0", "tray-count");
        let pause = gtk::Button::new();
        pause.style_context().add_class("icon-button");
        pause.set_always_show_image(true);
        let clear = icon_button("edit-clear-all-symbolic", tr("Clear Aster History Only"));
        head.add(&count);
        head.add(&pause);
        head.add(&clear);
        let search = gtk::SearchEntry::new();
        search.set_widget_name("clipboard-search");
        search.style_context().add_class("aster-search");
        search.set_placeholder_text(Some(tr("Search clipboard")));
        accessible_name(&search, tr("Search clipboard"));
        root.add(&search);
        let (rows, scroll) = list_in(&root, 96, PREVIEW_HEIGHT);
        let footer = Row::new(Axis::Horizontal, 8);
        footer.style_context().add_class("tray-footer");
        let status = crate::ui::paragraph("", "tray-detail");
        status.set_max_width_chars(24);
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        footer.pack_start(&status, true, true, 0);
        if self.board.is_some() && is_plasma() {
            let plasma = gtk::Button::with_label(tr("Plasma History"));
            plasma.set_tooltip_text(Some(tr("Show KDE’s Clipboard History in Klipper")));
            footer.add(&plasma);
            plasma.connect_clicked(glib::clone!(@strong close, @weak status => move |_| {
                glib::spawn_future_local(glib::clone!(@strong close, @weak status => async move {
                    let opened = show_klipper().await.is_ok();
                    // A delayed D-Bus reply belongs only to the popup that
                    // requested it. Leave any newer overlay alone.
                    if !status.is_mapped() {
                        return;
                    }
                    if opened {
                        close();
                    } else {
                        status.set_text(tr("Klipper is unavailable"));
                    }
                }));
            }));
        }
        root.add(&footer);

        let view = Rc::new(View {
            session: self.clone(),
            count,
            search,
            rows,
            scroll,
            visible: RefCell::default(),
            status,
            clear,
            pause,
            close,
        });
        self.view.replace(Rc::downgrade(&view));
        view.bind();
        // This is the sole strong owner of the view. Widgets inside the view
        // hold weak references so dismissal drops rows, previews and handlers.
        root.connect_map(move |_| {
            view.render();
            if view.session.generation.get() == 0 {
                view.session.capture();
            }
            glib::idle_add_local_once(glib::clone!(@weak view => move || {
                if view.search.is_mapped() {
                    view.search.grab_focus();
                }
            }));
        });
        root.upcast()
    }
}

fn preferred_target<T: AsRef<str>>(names: impl IntoIterator<Item = T>) -> Option<T> {
    let formats = [
        "text/uri-list",
        "UTF8_STRING",
        "text/plain;charset=utf-8",
        "text/plain",
        "TEXT",
        "STRING",
        "image/png",
    ];
    // Retain one candidate at a time. Reject the entire offer if any
    // privacy hint may be hidden beyond the work limits.
    let mut best = None;
    let mut rank = formats.len();
    for (index, name) in names.into_iter().enumerate() {
        if index >= MAX_TARGETS || name.as_ref().len() > 4096 {
            return None;
        }
        let lower = name.as_ref().to_ascii_lowercase();
        if [
            "password",
            "keepass",
            "sensitive",
            "secret",
            "concealedtype",
            "excludeclipboardcontentfrommonitorprocessing",
        ]
        .iter()
        .any(|hint| lower.contains(hint))
        {
            return None;
        }
        if let Some(next) = formats[..rank]
            .iter()
            .position(|format| name.as_ref().eq_ignore_ascii_case(format))
        {
            rank = next;
            best = Some(name);
        }
    }
    best
}

fn decode(data: &gtk::SelectionData) -> Option<Clip> {
    // GTK reports failed transfers with a negative length. Never call data()
    // for those. Also avoid copying an oversized GTK buffer into history.
    let length = usize::try_from(data.length()).ok()?;
    let name = data.target().name().to_ascii_lowercase();
    match name.as_str() {
        "image/png" if length <= PNG_LIMIT => Some(Clip::Png(data.data())),
        "text/uri-list" if length <= TEXT_LIMIT => {
            Some(Clip::Uris(String::from_utf8(data.data()).ok()?))
        }
        _ if length <= TEXT_LIMIT => data.text().map(|s| Clip::Text(s.to_string())),
        _ => None,
    }
}

impl Clip {
    /// Expose the exact MIME type, rather than silently converting file
    /// selections into plain text. Clipboard recall never restores a "cut"
    /// hint, so pasting recalled files does not request deletion of originals.
    fn offer(self: &Rc<Self>, board: &gtk::Clipboard) -> bool {
        let target = match self.as_ref() {
            Clip::Text(text) => {
                board.set_text(text);
                return true;
            }
            Clip::Uris(_) => "text/uri-list",
            Clip::Png(_) => "image/png",
        };
        let targets = [gtk::TargetEntry::new(target, gtk::TargetFlags::empty(), 0)];
        let item = self.clone();
        board.set_with_data(&targets, move |_, data, _| {
            let bytes = match item.as_ref() {
                Clip::Uris(s) => s.as_bytes(),
                Clip::Png(png) => png.as_slice(),
                Clip::Text(_) => return,
            };
            data.set(&data.target(), 8, bytes);
        })
    }
}

struct View {
    session: Rc<Session>,
    search: gtk::SearchEntry,
    count: gtk::Label,
    rows: Row,
    scroll: gtk::ScrolledWindow,
    visible: RefCell<Vec<ClipRow>>,
    pause: gtk::Button,
    clear: gtk::Button,
    status: gtk::Label,
    close: Rc<dyn Fn()>,
}

/// Restoring focus by row position after a new copy could make Enter
/// copy or remove the wrong item. Keep only weak references to clips.
struct ClipRow {
    clip: Weak<Clip>,
    recall: gtk::Button,
    remove: gtk::Button,
}

impl View {
    fn bind(self: &Rc<Self>) {
        self.search
            .connect_changed(glib::clone!(@weak self as view => move |_| view.render()));
        self.search.connect_activate(glib::clone!(@weak self as view => move |search| {
            if !search.is_mapped() { return; }
            let query = view.query();
            let first = view.session.history.borrow().items.iter().find(|item| item.matches(&query)).cloned();
            if let Some(item) = first {
                view.recall(&item);
            }
        }));
        self.pause
            .connect_clicked(glib::clone!(@weak self as view => move |button| {
                if !button.is_mapped() { return; }
                view.session.set_paused(!view.session.paused.get());
            }));
        self.clear
            .connect_clicked(glib::clone!(@weak self as view => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                view.session.invalidate();
                view.session.history.borrow_mut().items.clear();
                if view.search.text().is_empty() {
                    view.render();
                } else {
                    view.search.set_text(""); // changed renders the empty history
                }
                view.search.grab_focus();
            }));
    }

    fn query(&self) -> String {
        self.search.text().trim().to_lowercase()
    }

    fn recall(&self, item: &Rc<Clip>) {
        let Some(board) = &self.session.board else {
            return;
        };
        if item.offer(board) {
            self.session.history.borrow_mut().remember(item.clone());
            (self.close)();
        } else {
            self.status.set_text(tr("Copy failed. Try again."));
        }
    }

    fn render(self: &Rc<Self>) {
        let focused = self.visible.take().into_iter().find_map(|row| {
            let removing = row.remove.is_focus();
            (removing || row.recall.is_focus()).then_some((row.clip, removing))
        });
        let mut restore = None;
        for child in self.rows.children() {
            self.rows.remove(&child);
        }
        let paused = self.session.paused.get();
        let (glyph, tip, status) = if paused {
            (
                "media-playback-start-symbolic",
                "Resume Clipboard History",
                "History paused",
            )
        } else {
            (
                "media-playback-pause-symbolic",
                "Pause Clipboard History",
                "In memory this session",
            )
        };
        self.pause.set_image(Some(&icon(glyph, 16)));
        self.pause.set_tooltip_text(Some(tr(tip)));
        accessible_name(&self.pause, tr(tip));
        self.status.set_text(tr(if self.session.save_failed.get() {
            "Setting applies until exit"
        } else {
            status
        }));
        let history = self.session.history.borrow();
        self.clear.set_sensitive(!history.items.is_empty());
        self.count.set_text(&history.items.len().to_string());
        let query = self.query();
        for item in history.items.iter().filter(|item| item.matches(&query)) {
            let line = Row::new(Axis::Horizontal, 3);
            let recall = gtk::Button::new();
            recall.style_context().add_class("tray-row");
            let copy_tip = tr("Copy to Clipboard");
            recall.set_tooltip_text(Some(copy_tip));
            let (symbol, title, subtitle) = item.description();
            accessible_name(&recall, &format!("{copy_tip} · {title} · {subtitle}"));
            recall.add(&row(symbol, &title, &subtitle));
            // A click can arrive after a clear, filter change or newer copy.
            // Detached rows must neither hold the old payload alive nor put
            // it back onto the system clipboard. The clipboard provider can
            // still own the item, so the weak reference alone is insufficient.
            recall.connect_clicked(
                glib::clone!(@weak self as view, @weak item => move |button| {
                    if button.is_mapped() { view.recall(&item); }
                }),
            );
            line.pack_start(&recall, true, true, 0);
            let remove_tip = tr("Remove from Aster History");
            let remove = icon_button("window-close-symbolic", remove_tip);
            accessible_name(&remove, &format!("{remove_tip} · {title} · {subtitle}"));
            remove.set_valign(gtk::Align::Center);
            remove.connect_clicked(glib::clone!(@weak self as view, @weak item => move |button| {
                if !button.is_mapped() { return; }
                view.session.history.borrow_mut().items.retain(|other| !Rc::ptr_eq(other, &item));
                view.render();
            }));
            line.add(&remove);
            self.rows.add(&line);
            let clip = Rc::downgrade(item);
            if let Some((previous, removing)) = &focused {
                if previous.ptr_eq(&clip) {
                    restore = Some(if *removing {
                        remove.clone()
                    } else {
                        recall.clone()
                    });
                }
            }
            self.visible.borrow_mut().push(ClipRow {
                clip,
                recall,
                remove,
            });
        }
        if self.rows.children().is_empty() {
            let (title, detail) = if !query.is_empty() {
                (
                    "No Matching Items",
                    "Try another word or clear your search.",
                )
            } else if paused {
                ("History paused", "Resume to collect new copies.")
            } else {
                (
                    "Clipboard history is empty",
                    "Copy text, files or a PNG to see them here.",
                )
            };
            empty(&self.rows, "edit-copy-symbolic", tr(title), tr(detail));
        }
        drop(history);
        self.rows.show_all();
        // Show whole two-line rows at either end of the history. The
        // actual text height depends on the user's font and text size.
        let limit = self
            .visible
            .borrow()
            .first()
            .map_or(PREVIEW_HEIGHT, |first| {
                let gap = self.rows.spacing();
                let step = first
                    .recall
                    .preferred_height()
                    .1
                    .max(first.remove.preferred_height().1)
                    + gap;
                let count = ((PREVIEW_HEIGHT + gap) / step).max(1);
                (count * step - gap).max(self.scroll.min_content_height())
            });
        self.scroll.set_max_content_height(limit);
        if let Some(button) = restore {
            self.reveal_focus(&button);
            button.grab_focus();
        } else if focused.is_some() {
            // The clip was removed or evicted. Return to the search field
            // instead of leaving focus on a different Remove button.
            self.search.grab_focus();
        }
    }

    // When a batch of new items arrives the focused clip may now be
    // several rows below the viewport. Wait for GTK to allocate its row
    // before scrolling, and ignore any meanwhile-detached controls.
    fn reveal_focus(&self, button: &gtk::Button) {
        let scroll = &self.scroll;
        let rows = &self.rows;
        let pending = Cell::new(true);
        button.connect_size_allocate(glib::clone!(@weak rows, @weak scroll => move |button, _| {
            if pending.replace(false) {
                glib::idle_add_local_once(glib::clone!(@weak button, @weak rows, @weak scroll => move || {
                    if !button.is_mapped() || !button.is_focus() { return; }
                    let Some(row) = button.parent() else { return };
                    if let Some((_, y)) = row.translate_coordinates(&rows, 0, 0) {
                        scroll.vadjustment().clamp_page(y.into(), (y + row.allocated_height()).into());
                    }
                }));
            }
        }));
    }
}

fn is_plasma() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("KDE"))
}

#[cfg(test)]
impl super::Tray {
    pub(crate) fn sample_copy(&self, text: &str) {
        assert!(self.clipboard.board.is_none(), "use the fixture tray");
        self.clipboard.remember(Clip::Text(text.to_owned()));
    }
}

async fn show_klipper() -> Result<glib::Variant, glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    bus.call_future(
        Some("org.kde.klipper"),
        "/klipper",
        "org.kde.klipper.klipper",
        "showKlipperPopupMenu",
        None,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1500,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{paused_at_start, preferred_target, Preferences, Session, MAX_TARGETS};

    #[test]
    fn unreadable_choice_never_resumes_clipboard_collection() {
        use std::{fs, os::unix::fs::symlink};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("tray.json");
        assert!(!paused_at_start(&path));
        for paused in [true, false] {
            crate::config::write(&path, &Preferences { paused }).unwrap();
            assert_eq!(paused_at_start(&path), paused);
        }
        let link = root.path().join("alias");
        symlink(&path, &link).unwrap();
        assert!(paused_at_start(&link));
        fs::write(&path, "{").unwrap();
        assert!(paused_at_start(&path));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::write(&path, format!(r#"{{"paused":false}}{}"#, " ".repeat(4096))).unwrap();
        assert!(paused_at_start(&path));
    }

    #[test]
    fn reflecting_a_history_toggle_does_not_cancel_a_later_transfer() {
        let session = Session::new(false);
        let before = session.generation.get();
        session.set_paused(true);
        let paused = session.generation.get();
        assert_ne!(before, paused);
        session.set_paused(true);
        assert_eq!(paused, session.generation.get());
        session.set_paused(false);
        let transfer = session.invalidate();
        session.set_paused(false);
        assert_eq!(transfer, session.generation.get());
        assert!(!session.paused.get() && !session.save_failed.get());
    }

    #[test]
    fn sensitive_target_beats_even_a_preferred_file_or_text_offer() {
        let mut names = vec!["UTF8_STRING", "text/uri-list"];
        assert_eq!(
            preferred_target(names.iter().copied()),
            Some("text/uri-list")
        );
        names.push("application/x-kde-passwordManagerHint");
        assert_eq!(preferred_target(names), None);
        for hint in [
            "org.nspasteboard.ConcealedType",
            "ExcludeClipboardContentFromMonitorProcessing",
        ] {
            assert_eq!(preferred_target(["text/plain", hint]), None);
        }
        let mut many = vec!["text/plain"; MAX_TARGETS];
        assert_eq!(preferred_target(many.iter().copied()), Some("text/plain"));
        many.push("application/unknown");
        assert_eq!(preferred_target(many), None);
        assert_eq!(
            preferred_target(["text/plain".to_string(), "x".repeat(4097)]),
            None
        );
        assert_eq!(preferred_target(["application/unknown"]), None);
    }
}
