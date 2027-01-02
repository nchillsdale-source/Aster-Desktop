//! The preview pane follows one explicit selection. Visible file icons
//! share its isolated decoders, with separate cancellation and size limits.
mod decode;
mod detail;
pub(crate) use detail::{review_attachment, review_screenshot, screenshot_preferences};
mod inspect;
mod player;
pub(crate) mod process;
mod stage;
#[cfg(test)]
mod tests;
mod thumbnail;

use crate::{locale::tr, lumen::icons, ui};
pub(super) use decode::Pixels;
use gtk::prelude::*;
use inspect::{Item, Visual};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
pub(super) use {
    inspect::{filesystem, pin},
    process::reader,
    thumbnail::{local, thumbnail, thumbnail_candidate},
};

/// Construct the GTK image on the main thread, after accepting the result.
pub(super) fn pixbuf(pixels: Pixels) -> gdk_pixbuf::Pixbuf {
    stage::pixbuf(pixels)
}

type Result<T> = std::result::Result<T, &'static str>;

/// Each selection, seek and playback session gets its own token. A worker
/// can finish after cancellation, but its result can never replace a newer
/// selection (even if the user has selected that same path again).
#[derive(Clone, Default)]
pub(crate) struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub(crate) fn flag(&self) -> &AtomicBool {
        &self.0
    }

    pub(crate) fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub(crate) fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub(super) struct Preview {
    pub(super) root: gtk::Box,
    body: gtk::Box,
    hint_label: gtk::Label,
    icons: Rc<RefCell<icons::Cache>>,
    selected: RefCell<Option<PathBuf>>,
    delay: Cell<Option<glib::SourceId>>,
    load: Cell<Cancel>,
    player: RefCell<Option<Rc<player::Transport>>>,
    detail: RefCell<Option<Rc<detail::Detail>>>,
}

impl Preview {
    pub(super) fn new(icons: Rc<RefCell<icons::Cache>>) -> Rc<Self> {
        let root = ui::vbox(16);
        root.set_widget_name("lumen-preview");
        root.style_context().add_class("lumen-preview");
        root.set_width_request(super::model::PREVIEW_MIN);
        root.add(&ui::label(tr("Preview"), "lumen-preview-heading"));
        let body = ui::vbox(14);
        // Keep right-aligned metadata away from the high-contrast thumb.
        body.set_margin_end(4);
        let scroll = ui::scroll(&body);
        // A photo's height follows its width. Letting the scrollbar take
        // width from the photo can make it fit, hide the bar, then overflow
        // again. Reserve the same 12px inset with and without the thumb.
        // Only the outer preview shares this adjustment. Text excerpts
        // keep their own scrollbars, wheel navigation and selection.
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::External);
        scroll.set_propagate_natural_width(false);
        let content = ui::hbox(0);
        content.pack_start(&scroll, true, true, 0);
        let gutter = ui::vbox(0);
        gutter.set_width_request(12);
        let range = scroll.vadjustment();
        let bar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&range));
        bar.set_widget_name("lumen-preview-vertical");
        ui::accessible_name(&bar, tr("Preview"));
        // show_all runs on initial map and when the pane reopens. A bar
        // without a scroll range should stay hidden and unfocusable.
        bar.set_no_show_all(true);
        range.connect_changed(glib::clone!(@weak bar => move |a| {
            bar.set_visible(a.page_size() > 0. && a.upper() - a.lower() > a.page_size());
        }));
        gutter.pack_start(&bar, true, true, 0);
        content.add(&gutter);
        root.pack_start(&content, true, true, 0);
        // Reuse this accessible label when the list refreshes. A reader
        // can still hold its handle after the preview has changed.
        let hint_label = ui::paragraph("", "muted");
        hint_label.set_xalign(0.5);
        hint_label.set_justify(gtk::Justification::Center);
        let pane = Rc::new(Self {
            root,
            body,
            hint_label,
            icons,
            selected: RefCell::default(),
            delay: Cell::default(),
            load: Cell::default(),
            player: RefCell::default(),
            detail: RefCell::default(),
        });
        pane.root
            .connect_map(glib::clone!(@weak pane => move |_| pane.refresh()));
        pane.root
            .connect_unmap(glib::clone!(@weak pane => move |_| pane.clear()));
        pane
    }

    pub(super) fn show(self: &Rc<Self>, path: Option<&Path>) {
        // A directory monitor can repopulate the list without changing
        // this item. Keep its stream and seek position in that case. The
        // owner calls stop() first to invalidate an updated file in place.
        if self.selected.borrow().as_deref() == path
            && (path.is_some() || self.hint_label.parent().is_some())
        {
            return;
        }
        self.selected.replace(path.map(Path::to_owned));
        self.refresh();
    }

    /// The directory monitor supplies both sides of a move. Keep unrelated
    /// files playing, but release a changed or removed file immediately.
    /// The next listing refresh reopens it if it is still selected.
    pub(super) fn invalidate(&self, path: &Path) {
        if self.selected.borrow().as_deref() == Some(path) {
            self.stop();
        }
    }

    pub(crate) fn stop(&self) {
        self.selected.take();
        self.clear();
    }

    fn clear(&self) {
        if let Some(timer) = self.delay.take() {
            timer.remove();
        }
        self.load.take().stop();
        self.player.take();
        self.detail.take();
        for widget in self.body.children() {
            self.body.remove(&widget);
        }
    }

    fn refresh(self: &Rc<Self>) {
        self.clear();
        if !self.root.is_mapped() {
            return;
        }
        let Some(path) = self.selected.borrow().clone() else {
            self.hint(
                ui::symbolic::PREVIEW_PANE,
                "Select one item to preview it here.",
            );
            return;
        };
        // Keyboard navigation often crosses dozens of files. Wait for a
        // settled selection before touching the filesystem or a codec.
        let weak = Rc::downgrade(self);
        let delay = glib::timeout_add_local_once(Duration::from_millis(145), move || {
            let Some(pane) = weak.upgrade() else { return };
            pane.delay.take();
            let cancel = Cancel::default();
            pane.load.set(cancel.clone());
            let spinner = gtk::Spinner::new();
            spinner.set_margin_top(52);
            pane.body.add(&spinner);
            spinner.show();
            spinner.start();
            glib::MainContext::default().spawn_local(async move {
                let token = cancel.clone();
                let item = gio::spawn_blocking(move || inspect::load(&path, &token))
                    .await
                    .unwrap_or(Err("Unable to load this preview."));
                if cancel.stopped() {
                    return;
                }
                let Some(pane) = weak.upgrade() else { return };
                pane.body.remove(&spinner);
                match item {
                    Ok(item) => pane.display(item),
                    Err(reason) => pane.hint("dialog-information-symbolic", reason),
                }
            });
        });
        self.delay.set(Some(delay));
    }

    fn hint(&self, name: &str, message: &str) {
        let icon = ui::icon(name, 38);
        icon.set_margin_top(55);
        icon.style_context().add_class("lumen-preview-idle");
        self.hint_label.set_text(tr(message));
        self.body.add(&icon);
        self.body.add(&self.hint_label);
        self.body.show_all();
    }

    fn display(&self, item: Item) {
        let mut image = None;
        match item.visual {
            Visual::Icon(symbol) => {
                // Use the same surface as the grid, without a second
                // rendering or access to the selected file's contents.
                let pixels = self.icons.borrow_mut().get(symbol, icons::Size::Grid);
                let icon = gtk::Image::from_pixbuf(pixels.as_ref());
                icon.set_widget_name("lumen-preview-symbol");
                icon.style_context().add_class("lumen-preview-icon");
                self.body.add(&icon);
            }
            Visual::Picture(pixels) => {
                let poster = stage::Poster::new(pixels);
                if let Some(still) = item.still {
                    let detail = detail::Detail::new(poster, still, &item.name);
                    self.body.add(&detail.root);
                    self.detail.replace(Some(detail));
                } else {
                    self.body.add(&poster.area);
                    image = Some(poster);
                }
            }
            Visual::Wave(peaks) => self.body.add(&stage::waveform(peaks)),
            Visual::Text(text) => self.body.add(&stage::text(&text)),
        }
        if let Some(clip) = item.playback {
            let transport = player::Transport::new(clip, image);
            self.body.add(&transport.root);
            self.player.replace(Some(transport));
        }
        let title = ui::vbox(4);
        let name = ui::short(&item.name, "lumen-preview-name", 26);
        name.set_widget_name("lumen-preview-name");
        name.set_ellipsize(pango::EllipsizeMode::Middle);
        title.add(&name);
        title.add(&ui::short(&item.kind, "muted", 24));
        self.body.add(&title);
        if !item.rows.is_empty() {
            self.body
                .add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let details = ui::vbox(9);
            for (key, value) in item.rows {
                let row = ui::hbox(8);
                row.add(&ui::label(tr(key), "lumen-preview-key"));
                let value = ui::short(&value, "lumen-preview-value", 18);
                value.set_xalign(1.);
                row.pack_end(&value, true, true, 0);
                details.add(&row);
            }
            self.body.add(&details);
        }
        if let Some(note) = item.note {
            self.body.add(&ui::paragraph(tr(note), "caption"));
        }
        self.body.show_all();
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.load.take().stop();
        if let Some(timer) = self.delay.take() {
            timer.remove();
        }
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}
