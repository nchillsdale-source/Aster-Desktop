//! Only a visible Browser tab polls active hosts. Reuse rows by connection
//! and download generation so an in-flight confirmation keeps its focus.
use super::{
    link::{self, Source},
    registration,
    row::Row,
    setup,
};
use crate::{
    locale::tr,
    ui::{self, preferences::form},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::Duration,
};

#[cfg(test)]
mod tests;

type Key = (String, String, u32, String);

struct View {
    rows: RefCell<BTreeMap<Key, Rc<Row>>>,
    items: gtk::Box,
    header: gtk::Label,
    message: gtk::Label,
    setup: gtk::Expander,
    generation: Cell<u64>,
    watcher: RefCell<Option<gio::FileMonitor>>,
}

impl View {
    fn render(&self, sources: Vec<Source>, partial: bool, enabled: bool) {
        let mut old = self.rows.take();
        let mut current = BTreeMap::new();
        let mut ordered = Vec::new();
        let mut refocus = false;
        let mut total = 0;
        let mut warning = partial;
        let mut overflow = false;
        let mut connected = Vec::new();
        for (index, source) in sources.iter().enumerate() {
            let browser = source.browser.name();
            let name = if sources
                .iter()
                .filter(|s| s.browser == source.browser)
                .count()
                > 1
            {
                let number = sources[..index]
                    .iter()
                    .filter(|s| s.browser == source.browser)
                    .count()
                    + 1;
                format!("{browser} ({number})")
            } else {
                browser.to_owned()
            };
            connected.push(name.clone());
            warning |= source.snapshot.unavailable;
            overflow |= source.snapshot.more;
            for item in &source.snapshot.items {
                let key = (
                    source.owner.clone(),
                    item.token.clone(),
                    item.id,
                    item.name.clone(),
                );
                let row = match old.remove(&key) {
                    Some(row) => {
                        let focused = row.root.focus_child().is_some();
                        row.update(item, &name);
                        refocus |= focused && row.root.focus_child().is_none();
                        row
                    }
                    None => {
                        let row = Row::new(&source.owner, source.browser, item, &name);
                        self.items.add(&row.root);
                        row
                    }
                };
                if self.items.child_position(&row.root) != total {
                    self.items.reorder_child(&row.root, total);
                }
                ordered.push(row.clone());
                total += 1;
                current.insert(key, row);
            }
        }
        for row in old.into_values() {
            refocus |= row.root.focus_child().is_some();
            self.items.remove(&row.root);
        }
        self.rows.replace(current);
        if refocus && !ordered.iter().any(|row| row.focus()) {
            self.setup.grab_focus();
        }
        let title = if !enabled {
            tr("Browser sharing is off").to_owned()
        } else if connected.is_empty() {
            tr("Waiting for a browser").to_owned()
        } else {
            format!("{} · {}", tr("Connected"), connected.join(", "))
        };
        if self.header.text().as_str() != title {
            self.header.set_text(&title);
        }
        let text = if !enabled {
            ""
        } else if warning {
            "Some downloads could not be refreshed. Check Lumen Downloads in your browser."
        } else if overflow {
            "Showing up to 64 downloads per browser. Open the browser to see the rest."
        } else if sources.is_empty() {
            "Open Browser setup or click Lumen Downloads in your browser to reconnect."
        } else if total == 0 {
            "Active and new downloads will appear here."
        } else {
            "Your browser manages speed, recovery and safety checks."
        };
        if self.message.text().as_str() != tr(text) {
            self.message.set_text(tr(text));
        }
        self.message.set_visible(!text.is_empty());
    }

    fn update(self: &Rc<Self>) {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        if !registration::enabled() {
            self.render(vec![], false, false);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (sources, partial) = link::list().await.unwrap_or((Vec::new(), true));
            let Some(view) = weak.upgrade() else {
                return;
            };
            if view.generation.get() != generation || !view.items.is_mapped() {
                return;
            }
            if !registration::enabled() {
                view.render(vec![], false, false);
                return;
            }
            let delay = if sources.is_empty() { 2 } else { 1 };
            view.render(sources, partial, true);
            glib::timeout_add_local_once(Duration::from_secs(delay), move || {
                if let Some(view) = weak.upgrade() {
                    if view.generation.get() == generation && view.items.is_mapped() {
                        view.update();
                    }
                }
            });
        });
    }

    fn unmap(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(m) = self.watcher.take() {
            m.cancel();
        }
        for row in self.rows.take().into_values() {
            self.items.remove(&row.root);
        }
        self.message.set_text("");
        self.header.set_text("");
    }
}

fn build() -> (gtk::ScrolledWindow, Rc<View>) {
    let root = ui::vbox(12);
    root.set_widget_name("browser-downloads");
    root.style_context().add_class("browser-downloads");
    let header = ui::paragraph("", "pref-title");
    header.set_widget_name("downloads-state");
    if let Some(info) = header.accessible() {
        info.set_role(gtk::atk::Role::Statusbar);
    }
    let message = form::note("");
    let items = ui::vbox(10);
    let setup = gtk::Expander::new(Some(tr("Browser setup")));
    setup.set_widget_name("download-setup");
    if let Some(title) = setup.label_widget().and_downcast::<gtk::Label>() {
        title.set_line_wrap(true);
        title.set_line_wrap_mode(pango::WrapMode::WordChar);
    }
    setup.set_expanded(!registration::enabled());
    setup.add(&setup::setup(false));
    root.add(&header);
    root.add(&message);
    root.add(&items);
    root.add(&setup);
    let view = Rc::new(View {
        rows: RefCell::default(),
        items,
        header,
        message,
        setup,
        generation: Cell::new(0),
        watcher: RefCell::default(),
    });
    let scroll = ui::scroll(&root);
    scroll.set_vexpand(true);
    scroll.set_hexpand(true);
    (scroll, view)
}

pub(crate) fn panel() -> gtk::Widget {
    let (scroll, view) = build();
    scroll.connect_map(glib::clone!(@strong view=>move |_|{
        view.watcher.replace(crate::lumen::thumbnail_settings::observe(registration::PERMISSION,
            glib::clone!(@weak view=>move ||view.update())));
        view.update();
    }));
    scroll.connect_unmap(move |_| view.unmap());
    scroll.upcast()
}
