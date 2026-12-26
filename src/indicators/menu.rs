//! Render one DBusMenu level at a time, in a single transient popover.
//! A submenu is lazy. Calling AboutToShow first lets the app populate it.
//! Only an explicit click sends Event. Text never becomes markup or code.

use super::{bus, data, ui, Item, Strip, VISIBLE};
use glib::Variant;
use gtk::{prelude::*, subclass::prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::{Rc, Weak},
    time::Duration,
};

pub(super) const MENU: &str = "com.canonical.dbusmenu";
const PROPERTIES: [&str; 8] = [
    "type",
    "label",
    "visible",
    "enabled",
    "children-display",
    "toggle-type",
    "toggle-state",
    "icon-name",
];
const DEPTH: usize = 8;

#[derive(PartialEq, Eq)]
struct Row {
    id: i32,
    label: String,
    enabled: bool,
    separator: bool,
    submenu: bool,
    icon: Option<String>,
    toggle: Option<&'static str>,
}

/// A single underscore marks a mnemonic. Applications encode a literal
/// underscore as a pair. GTK's markup and accelerator parsers stay off.
fn label(value: &str) -> String {
    let mut text = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            if let Some(next) = chars.next() {
                text.push(next);
            }
        } else {
            text.push(ch);
        }
    }
    text
}

fn rows(reply: &Variant, parent: i32) -> Option<Vec<Row>> {
    if reply.size() > 512 * 1024 || reply.type_().as_str() != "(u(ia{sv}av))" {
        return None;
    }
    let root = reply.child_value(1);
    if root.child_value(0).get::<i32>()? != parent {
        return None;
    }
    let children = root.child_value(2);
    if children.n_children() > 128 {
        return None;
    }
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for child in children.iter() {
        let node = child.as_variant()?;
        if node.type_().as_str() != "(ia{sv}av)" {
            return None;
        }
        let id = node.child_value(0).get::<i32>()?;
        let props = data::properties(&node.child_value(1))?;
        if !props.lookup::<bool>("visible").ok()?.unwrap_or(true) {
            continue;
        }
        let separator = data::text(&props, "type").as_deref() == Some("separator");
        let label = label(&data::text(&props, "label").unwrap_or_default());
        if !separator && (label.is_empty() || id == parent || !seen.insert(id)) {
            continue;
        }
        let submenu = data::text(&props, "children-display").as_deref() == Some("submenu")
            || node.child_value(2).n_children() > 0;
        let icon = data::text(&props, "icon-name").filter(|name| data::icon_name(name).is_some());
        let state = props.lookup::<i32>("toggle-state").ok()?.unwrap_or(-1);
        let toggle = match (data::text(&props, "toggle-type").as_deref(), state) {
            (Some("checkmark"), 1) => Some("☑"),
            (Some("checkmark"), 0) => Some("☐"),
            (Some("radio"), 1) => Some("◉"),
            (Some("radio"), 0) => Some("○"),
            (Some("checkmark" | "radio"), _) => Some("−"),
            _ => None,
        };
        result.push(Row {
            id,
            label,
            separator,
            submenu,
            icon,
            toggle,
            enabled: props.lookup::<bool>("enabled").ok()?.unwrap_or(true),
        });
    }
    Some(result)
}

struct Remote {
    item: Weak<Item>,
    path: String,
    levels: Vec<(i32, String)>,
}

pub(super) struct Popup {
    pub(super) window: gtk::Popover,
    strip: glib::WeakRef<Strip>,
    body: gtk::Box,
    remote: RefCell<Option<Remote>>,
    // Bounded by the 128-row wire limit and cleared on each level change.
    // Repeated LayoutUpdated signals can concern another submenu entirely.
    rendered: RefCell<Vec<Row>>,
    overflow: bool,
    busy: Cell<bool>,
    dirty: Cell<bool>,
}

impl Strip {
    pub(super) fn close_popup(&self) {
        let menu = self.imp().popup.take();
        if let Some(menu) = menu {
            menu.window.popdown();
            self.changed();
        }
    }
}

impl Popup {
    fn new(strip: &Strip, anchor: &gtk::Button, overflow: bool) -> Rc<Self> {
        strip.close_popup();
        // The strip outlives buttons that a dynamic app list may remove.
        let window = gtk::Popover::new(Some(strip));
        window.set_widget_name("app-indicator-menu");
        window.set_position(gtk::PositionType::Top);
        window.set_constrain_to(gtk::PopoverConstraint::None);
        if let Some((x, y)) = anchor.translate_coordinates(strip, 0, 0) {
            window.set_pointing_to(&gdk::Rectangle::new(
                x,
                y,
                anchor.allocated_width(),
                anchor.allocated_height(),
            ));
        }
        let body = ui::vbox(2);
        body.set_margin(6);
        let frame = ui::scroll(&body);
        frame.set_width_request(246);
        frame.set_max_content_height(320);
        frame.set_propagate_natural_height(true);
        window.add(&frame);
        let menu = Rc::new(Self {
            window,
            strip: strip.downgrade(),
            body,
            remote: RefCell::default(),
            rendered: RefCell::default(),
            overflow,
            busy: Cell::default(),
            dirty: Cell::default(),
        });
        menu.window
            .connect_closed(glib::clone!(@weak strip => move |window| {
                let active=strip.imp().popup.borrow().as_ref().is_some_and(|m|m.window==*window);
                if active {
                    strip.imp().popup.take();
                    strip.changed();
                }
            }));
        menu.window.connect_hide(|window| {
            glib::idle_add_local_once(glib::clone!(@weak window => move || {
                window.set_relative_to(gtk::Widget::NONE);
            }));
        });
        strip.imp().popup.replace(Some(menu.clone()));
        strip.changed();
        frame.show_all();
        menu
    }

    pub(super) fn overflow(strip: &Strip, anchor: &gtk::Button) {
        let menu = Self::new(strip, anchor, true);
        menu.extras(strip, &strip.visible_items());
        menu.window.popup();
    }

    fn clear(&self) {
        self.rendered.take();
        for child in self.body.children() {
            self.body.remove(&child);
        }
    }

    fn extras(&self, strip: &Strip, items: &[Rc<Item>]) {
        if self.remote.take().is_some() {
            self.clear();
        }
        if self.body.children().is_empty() {
            let heading = ui::label("Applications", "indicator-heading");
            self.body.add(&heading);
            heading.show();
        }
        let rows = items
            .iter()
            .skip(VISIBLE)
            .map(|item| {
                // A closing popover may still be fading out. Never reparent
                // one of its buttons into a new popover.
                let row = item
                    .extra
                    .upgrade()
                    .filter(|b| b.is_ancestor(&self.body))
                    .unwrap_or_else(|| {
                        let row = strip.item_button(item, true);
                        item.extra.set(Some(&row));
                        row
                    });
                row.upcast()
            })
            .collect::<Vec<_>>();
        super::sync_buttons(&self.body, &rows, 1);
    }

    pub(super) fn application(strip: &Strip, anchor: &gtk::Button, item: &Rc<Item>, path: String) {
        let Some(title) = item.info.borrow().as_ref().map(|info| info.title.clone()) else {
            return;
        };
        // An overflow row uses the existing popup and its stable anchor.
        let existing = strip.imp().popup.borrow().clone();
        let menu = existing
            .filter(|m| anchor.is_ancestor(&m.window))
            .unwrap_or_else(|| Self::new(strip, anchor, false));
        menu.remote.replace(Some(Remote {
            item: Rc::downgrade(item),
            path,
            levels: vec![(0, title)],
        }));
        menu.load(true);
        menu.window.popup();
    }

    pub(super) fn reconcile(&self, items: &[Rc<Item>]) {
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        // Release the page borrow before refreshing overflow. Another
        // application can finish registering while this popup is open.
        let live = self.remote.borrow().as_ref().map(|remote| {
            remote.item.upgrade().is_some_and(|item| {
                items.iter().any(|i| Rc::ptr_eq(i, &item))
                    && item
                        .info
                        .borrow()
                        .as_ref()
                        .is_some_and(|info| info.menu.as_ref() == Some(&remote.path))
            })
        });
        match live {
            Some(true) => {}
            None if items.len() > VISIBLE => self.extras(&strip, items),
            _ => strip.close_popup(),
        }
    }

    pub(super) fn updated(self: &Rc<Self>, sender: &str, path: &str) {
        let relevant = self.remote.borrow().as_ref().is_some_and(|remote| {
            remote.path == path
                && remote
                    .item
                    .upgrade()
                    .is_some_and(|i| i.owner.get().is_some_and(|id| id == sender))
        });
        if relevant {
            self.load(false);
        }
    }

    fn load(self: &Rc<Self>, enter: bool) {
        if self.busy.replace(true) {
            self.dirty.set(true);
            return;
        }
        let Some((name, path, id)) = self.remote.borrow().as_ref().and_then(|remote| {
            Some((
                remote.item.upgrade()?.owner.get()?.clone(),
                remote.path.clone(),
                remote.levels.last()?.0,
            ))
        }) else {
            return;
        };
        let Some(conn) = self.strip.upgrade().and_then(|s| s.connection()) else {
            return;
        };
        if enter {
            self.clear();
            self.body
                .add(&ui::label("Loading menu…", "indicator-heading"));
            self.body.show_all();
        }
        let pending = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            if enter {
                let _ =
                    bus::call(&conn, &name, &path, MENU, "AboutToShow", (id,).to_variant()).await;
            } else {
                glib::timeout_future(Duration::from_millis(75)).await;
            }
            let Some(menu) = pending.upgrade() else {
                return;
            };
            menu.dirty.set(false);
            drop(menu);
            let result = bus::call(
                &conn,
                &name,
                &path,
                MENU,
                "GetLayout",
                (id, 1i32, PROPERTIES.as_slice()).to_variant(),
            )
            .await;
            let Some(menu) = pending.upgrade() else {
                return;
            };
            menu.busy.set(false);
            if let Some(rows) = result.and_then(|v| rows(&v, id)) {
                menu.draw(rows);
                if menu.dirty.replace(false) {
                    menu.load(false);
                }
            } else if let Some(strip) = menu.strip.upgrade() {
                // Some apps publish a menu path but implement only the
                // older native ContextMenu call. Never synthesize an action
                // on a background update or a failed submenu refresh.
                strip.close_popup();
                if enter && id == 0 {
                    if let Some(item) = menu.remote.borrow().as_ref().and_then(|r| r.item.upgrade())
                    {
                        strip.direct(&item, "ContextMenu");
                    }
                }
            }
        });
    }

    fn back(self: &Rc<Self>) {
        if self.busy.get() {
            return;
        }
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        let root = self
            .remote
            .borrow()
            .as_ref()
            .is_some_and(|m| m.levels.len() == 1);
        if root {
            self.extras(&strip, &strip.visible_items());
        } else {
            if let Some(page) = self.remote.borrow_mut().as_mut() {
                page.levels.pop();
            }
            self.load(true);
        }
    }

    fn choose(self: &Rc<Self>, id: i32, submenu: bool, label: &str) {
        if self.busy.get() {
            return;
        }
        let Some(strip) = self.strip.upgrade() else {
            return;
        };
        if submenu {
            if let Some(page) = self.remote.borrow_mut().as_mut() {
                if page.levels.len() >= DEPTH || page.levels.iter().any(|(prev, _)| *prev == id) {
                    return;
                }
                page.levels.push((id, label.to_owned()));
            }
            self.load(true);
        } else if let Some(page) = self.remote.borrow().as_ref() {
            if let Some(item) = page.item.upgrade() {
                let args =
                    (id, "clicked", 0i32.to_variant(), gtk::current_event_time()).to_variant();
                strip.send(&item, &page.path, MENU, "Event", args);
            }
            strip.close_popup();
        }
    }

    fn draw(self: &Rc<Self>, rows: Vec<Row>) {
        let remote = self.remote.borrow();
        let Some(page) = remote.as_ref() else {
            return;
        };
        let Some((_, title)) = page.levels.last() else {
            return;
        };
        // Reuse unchanged controls. A music player, for instance, may
        // update its track or play/pause command while the user is tabbing
        // through other actions. Never reuse an ID with changed semantics.
        let previous = self.rendered.take();
        if !previous.is_empty() && !rows.is_empty() {
            if rows != previous {
                let mut actions: std::collections::HashMap<_, _> = previous
                    .into_iter()
                    .zip(self.body.children().into_iter().skip(1))
                    .filter(|(r, _)| !r.separator)
                    .map(|(r, w)| (r.id, (r, w)))
                    .collect();
                let buttons = rows
                    .iter()
                    .map(|row| {
                        actions
                            .remove(&row.id)
                            .filter(|(old, _)| old == row)
                            .map_or_else(
                                || self.action_widget(row, page.levels.len()),
                                |(_, widget)| widget,
                            )
                    })
                    .collect::<Vec<_>>();
                super::sync_buttons(&self.body, &buttons, 1);
            }
            self.rendered.replace(rows);
            return;
        }
        self.clear();
        let head = ui::hbox(4);
        if page.levels.len() > 1 || self.overflow {
            let back = ui::icon_button("go-previous-symbolic", "Back");
            back.connect_clicked(glib::clone!(@weak self as menu => move |_|menu.back()));
            head.add(&back);
        }
        head.pack_start(&ui::short(title, "indicator-heading", 23), true, true, 0);
        self.body.add(&head);
        if rows.is_empty() {
            self.body.add(&ui::label("No actions available", "muted"));
        }
        for row in &rows {
            self.body.add(&self.action_widget(row, page.levels.len()));
        }
        self.rendered.replace(rows);
        self.body.show_all();
    }

    fn action_widget(self: &Rc<Self>, row: &Row, depth: usize) -> gtk::Widget {
        if row.separator {
            return gtk::Separator::new(gtk::Orientation::Horizontal).upcast();
        }
        let button = gtk::Button::new();
        button.set_widget_name("app-indicator-action");
        button.set_sensitive(row.enabled && (!row.submenu || depth < DEPTH));
        if let Some(a) = button.accessible() {
            a.set_name(&row.label);
        }
        let line = ui::hbox(8);
        if let Some(toggle) = row.toggle {
            line.add(&ui::label(toggle, "indicator-toggle"));
        } else if let Some(icon) = &row.icon {
            line.add(&ui::icon(icon, 16));
        }
        line.pack_start(&ui::short(&row.label, "indicator-label", 24), true, true, 0);
        if row.submenu {
            line.add(&ui::icon("go-next-symbolic", 14));
        }
        button.add(&line);
        let (id, submenu, label) = (row.id, row.submenu, row.label.clone());
        button.connect_clicked(
            glib::clone!(@weak self as menu => move |_|menu.choose(id,submenu,&label)),
        );
        button.upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn menu_limits_control_visibility_and_activation() {
        let child = (
            42i32,
            HashMap::from([
                ("label", "_Open __ document".to_variant()),
                ("enabled", false.to_variant()),
            ]),
            Vec::<Variant>::new(),
        )
            .to_variant();
        let tree =
            |children| (1u32, (0i32, HashMap::<String, Variant>::new(), children)).to_variant();
        let layout = tree(vec![child.clone()]);
        let first = rows(&layout, 0).unwrap().pop().unwrap();
        assert_eq!(first.label, "Open _ document");
        assert!(!first.enabled);
        assert!(rows(&layout, 1).is_none());
        assert!(rows(&tree(vec![child; 129]), 0).is_none());
        assert!(rows(&tree(vec!["malformed".to_variant()]), 0).is_none());
    }
}
