//! Live StatusNotifier items for applications in Aster's own session.
//! In a normal Plasma preview the strip remains hidden, without even
//! requesting the default session bus.

mod artwork;
mod bus;
mod data;
mod menu;
mod preferences;
mod strip;

pub(crate) use preferences::{preferences, set_enabled};

use crate::ui;
use data::Info;
use glib::Variant;
use gtk::{prelude::*, subclass::prelude::*};
use menu::Popup;
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};

const VISIBLE: usize = 3;

glib::wrapper! {
    pub struct Strip(ObjectSubclass<strip::State>)
        @extends gtk::Box, gtk::Container, gtk::Widget,
        @implements gtk::Buildable, gtk::Orientable;
}

pub(crate) fn panel(shell: &Rc<crate::shell::Shell>) -> gtk::Widget {
    let strip = glib::Object::new::<Strip>();
    let _ = strip.imp().shell.set(Rc::downgrade(shell));
    strip.imp().preferences.load();
    strip.set_widget_name("app-indicators");
    strip.set_no_show_all(true);
    if let Some(address) = crate::tray::private_address(shell.nested) {
        strip.start(address);
    }
    strip.upcast()
}

pub(crate) fn menu_open(panel: &gtk::Widget) -> bool {
    panel
        .downcast_ref::<Strip>()
        .is_some_and(|s| s.imp().popup.borrow().is_some())
}

pub(crate) fn connect_changed(panel: &gtk::Widget, callback: impl Fn() + 'static) {
    if let Some(strip) = panel.downcast_ref::<Strip>() {
        let _ = strip.imp().changed.set(Box::new(callback));
    }
}

#[derive(Default)]
struct Item {
    service: String,
    path: String,
    owner: OnceCell<String>,
    // An anonymous choice belongs only to this registration. A new
    // process that reuses its bus service and path starts visible.
    hide_for_session: Cell<bool>,
    busy: Cell<bool>,
    dirty: Cell<bool>,
    info: RefCell<Option<Info>>,
    button: OnceCell<gtk::Button>,
    // Only the popover owns overflow rows. Keep a weak handle to update
    // one icon without rebuilding every other row or holding hidden UI.
    extra: glib::WeakRef<gtk::Button>,
}

impl Item {
    fn id(&self) -> String {
        format!("{}{}", self.service, self.path)
    }

    fn matches(&self, sender: &str, path: &str) -> bool {
        self.owner.get().is_some_and(|id| id == sender) && self.path == path
    }

    fn visible(&self) -> bool {
        self.info.borrow().as_ref().is_some_and(|info| info.visible)
    }
}

impl Strip {
    fn start(&self, address: String) {
        // The panel is inserted into its toplevel after construction.
        // Layers::shutdown hides that window but GTK can retain its
        // children. Watch only the window, so auto-hide and empty strips
        // keep listening. Remapping a panel rechecks ownership from scratch.
        glib::idle_add_local_once(glib::clone!(@weak self as strip => move || {
            let Some(window) = strip.toplevel().filter(|w| w.is::<gtk::Window>()) else { return };
            strip.visibility(window.is_visible(), &address);
            window.connect_visible_notify(glib::clone!(@weak strip => move |window| {
                strip.visibility(window.is_visible(), &address);
            }));
        }));
    }

    fn visibility(&self, visible: bool, address: &str) {
        let generation = self.imp().generation.get().wrapping_add(1);
        self.imp().generation.set(generation);
        if visible && !self.imp().closed.get() {
            glib::MainContext::default().spawn_local(bus::start(
                self.downgrade(),
                address.to_owned(),
                generation,
            ));
        } else {
            self.release();
        }
    }

    fn release(&self) {
        self.imp().bus.take();
        self.imp().watcher.take();
        self.imp().items.take();
        self.render();
    }

    fn changed(&self) {
        if let Some(callback) = self.imp().changed.get() {
            callback();
        }
    }

    fn visible_items(&self) -> Vec<Rc<Item>> {
        let prefs = &self.imp().preferences;
        if !prefs.enabled() {
            return Vec::new();
        }
        self.imp()
            .items
            .borrow()
            .iter()
            .filter(|i| i.visible() && prefs.shown(i))
            .cloned()
            .collect()
    }

    fn update(&self, item: &Rc<Item>) {
        // Keep buttons (and keyboard focus) stable across icon changes.
        if let Some(button) = item.button.get() {
            decorate(item, button, false);
        }
        if let Some(row) = item.extra.upgrade() {
            decorate(item, &row, true);
        }
        self.render();
    }

    fn render(&self) {
        if self.imp().closed.get() {
            return;
        }
        let active = self.visible_items();
        let mut buttons: Vec<gtk::Widget> = active
            .iter()
            .take(VISIBLE)
            .map(|item| {
                item.button
                    .get_or_init(|| self.item_button(item, false))
                    .clone()
                    .upcast()
            })
            .collect();
        if active.len() > VISIBLE {
            let more = self.imp().overflow.get_or_init(|| {
                let b = ui::icon_button("view-more-symbolic", "More Application Indicators");
                b.set_widget_name("app-indicators-more");
                b.connect_clicked(glib::clone!(@weak self as strip => move |b| {
                    if b.is_mapped() && b.is_sensitive() && strip.visible_items().len() > VISIBLE {
                        Popup::overflow(&strip,b);
                    }
                }));
                b
            });
            let label = format!("{} more application indicators", active.len() - VISIBLE);
            more.set_tooltip_text(Some(&label));
            if let Some(a) = more.accessible() {
                a.set_name(&label);
            }
            buttons.push(more.clone().upcast());
        }
        if sync_buttons(self.upcast_ref::<gtk::Box>(), &buttons, 0) {
            self.set_visible(!buttons.is_empty());
            self.changed();
        }
        let popup = self.imp().popup.borrow().clone();
        if let Some(menu) = popup {
            menu.reconcile(&active);
        }
        self.imp().preferences.editors.notify();
    }

    fn item_button(&self, item: &Rc<Item>, overflow: bool) -> gtk::Button {
        let button = gtk::Button::new();
        button.set_widget_name(if overflow {
            "app-indicator-extra"
        } else {
            "app-indicator"
        });
        decorate(item, &button, overflow);
        button.connect_clicked(
            glib::clone!(@weak self as strip, @weak item => move |anchor| {
                strip.action(&item,anchor,1);
            }),
        );
        button.connect_popup_menu(
            glib::clone!(@weak self as strip,@weak item => @default-return false, move |anchor| {
                strip.action(&item,anchor,3);
                true
            }),
        );
        button.connect_button_press_event(glib::clone!(@weak self as strip, @weak item => @default-return glib::Propagation::Proceed, move |anchor,event| {
            if matches!(event.button(),2|3) {
                if event.event_type()==gdk::EventType::ButtonPress {
                    strip.action(&item,anchor,event.button());
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));
        // Allow scrolling long overflow lists without changing an app's
        // volume or zoom. Directly visible buttons retain the SNI wheel action.
        if !overflow {
            button.add_events(gdk::EventMask::SCROLL_MASK);
            button.connect_scroll_event(glib::clone!(@weak self as strip,@weak item => @default-return glib::Propagation::Proceed, move |button,event| {
                if !button.is_mapped() || !button.is_sensitive() {
                    return glib::Propagation::Proceed;
                }
                let (delta,axis)=match event.direction(){
                    gdk::ScrollDirection::Up=>(120,"vertical"),
                    gdk::ScrollDirection::Down=>(-120,"vertical"),
                    gdk::ScrollDirection::Left=>(-120,"horizontal"),
                    gdk::ScrollDirection::Right=>(120,"horizontal"),
                    _=>return glib::Propagation::Proceed
                };
                strip.send(&item,&item.path,bus::ITEM,"Scroll",(delta,axis).to_variant());
                glib::Propagation::Stop
            }));
        }
        button
    }

    fn action(&self, item: &Rc<Item>, anchor: &gtk::Button, button: u32) {
        if !anchor.is_mapped()
            || !anchor.is_sensitive()
            || !self.imp().preferences.shown(item)
            || !self.imp().preferences.enabled()
        {
            return;
        }
        let (menu, menu_only) = {
            let info = item.info.borrow();
            let Some(info) = info.as_ref().filter(|info| info.visible) else {
                return;
            };
            (info.menu.clone(), info.menu_only)
        };
        let context = button == 3 || (button == 1 && menu_only);
        if context {
            if let Some(path) = menu {
                Popup::application(self, anchor, item, path);
                return;
            }
        }
        self.close_popup();
        let method = if context {
            "ContextMenu"
        } else if button == 2 {
            "SecondaryActivate"
        } else {
            "Activate"
        };
        self.direct(item, method);
    }

    // Wayland does not expose trustworthy global cursor coordinates. Clients
    // can position their own windows and receive (0, 0) as the location hint.
    fn direct(&self, item: &Item, method: &str) {
        self.send(
            item,
            &item.path,
            bus::ITEM,
            method,
            (0i32, 0i32).to_variant(),
        );
    }

    fn send(&self, item: &Item, path: &str, interface: &str, method: &str, args: Variant) {
        let (Some(conn), Some(owner)) = (self.connection(), item.owner.get()) else {
            return;
        };
        // Scroll and delayed menu callbacks reach this endpoint directly.
        // Recheck the same privacy and visibility decisions as a fresh click.
        if !self.imp().preferences.enabled()
            || !self.imp().preferences.shown(item)
            || !item.visible()
            || (interface == menu::MENU
                && !item
                    .info
                    .borrow()
                    .as_ref()
                    .is_some_and(|info| info.menu.as_deref() == Some(path)))
            || !self
                .imp()
                .items
                .borrow()
                .iter()
                .any(|i| std::ptr::eq(i.as_ref(), item))
        {
            return;
        }
        conn.call(
            Some(owner),
            path,
            interface,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1500,
            gio::Cancellable::NONE,
            |_| {},
        );
    }
}

/// Keep each surviving widget parented across registration, status and
/// overflow changes. Removing and re-adding it drops GTK keyboard focus.
/// The popover reserves a heading. The strip has only buttons. Return
/// whether the panel's width could have changed.
fn sync_buttons(row: &gtk::Box, buttons: &[gtk::Widget], headings: usize) -> bool {
    let children = row.children();
    let previous = &children[headings..];
    if previous == buttons {
        return false;
    }
    for old in previous {
        if !buttons.contains(old) {
            row.remove(old);
        }
    }
    for (index, button) in buttons.iter().enumerate() {
        if !previous.contains(button) {
            row.add(button);
            button.show_all();
        }
        row.reorder_child(button, (headings + index) as i32);
    }
    previous.len() != buttons.len()
}

fn decorate(item: &Item, button: &gtk::Button, overflow: bool) {
    let info = item.info.borrow();
    let Some(info) = info.as_ref() else { return };
    button.set_tooltip_text(Some(&info.tooltip));
    if let Some(a) = button.accessible() {
        a.set_name(&info.title);
        a.set_description(&info.tooltip);
    }
    let style = button.style_context();
    if info.attention {
        style.add_class("indicator-attention");
    } else {
        style.remove_class("indicator-attention");
    }
    if let Some(child) = button.child() {
        button.remove(&child);
    }
    if overflow {
        let row = ui::hbox(9);
        row.add(&info.image());
        row.pack_start(
            &ui::short(&info.title, "indicator-label", 26),
            true,
            true,
            0,
        );
        button.add(&row);
    } else {
        button.add(&info.image());
    }
    button.show_all();
}

// The integration suite supplies a fresh daemon under scripts/test-wayland.
// It still has to pass the same shell-PID and KWin ownership checks.
#[cfg(test)]
pub(crate) fn attach_fixture(widget: &gtk::Widget, address: String) {
    assert_eq!(std::env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    assert_eq!(
        std::env::var("ASTER_TEST_OUTPUT").as_deref(),
        Ok("/case/results")
    );
    assert!(address.starts_with("unix:path=/tmp/dbus-"));
    let strip = widget.downcast_ref::<Strip>().unwrap();
    assert!(strip.imp().bus.borrow().is_none());
    strip.start(address);
}

#[cfg(test)]
pub(crate) fn fixture_popup(widget: &gtk::Widget) -> Option<gtk::Widget> {
    let strip = widget.downcast_ref::<Strip>()?;
    strip
        .imp()
        .popup
        .borrow()
        .as_ref()
        .map(|menu| menu.window.clone().upcast())
}
