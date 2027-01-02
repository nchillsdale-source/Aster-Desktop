//! The dashboard is optional. Jobs outlive this window. Keep one set of
//! controls per job so progress updates don't steal keyboard focus.
mod row;
mod saved;

use super::{queue, summary, wrap_button, Job, Record, State};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use row::Row;
use saved::Saved;
use std::{cell::RefCell, path::Path, rc::Rc};

thread_local! {
    static OPEN:RefCell<Option<Rc<Manager>>>=const{RefCell::new(None)};
}

fn current() -> Option<Rc<Manager>> {
    OPEN.with_borrow(Clone::clone)
}

pub(in crate::lumen) fn present(app: Option<&gtk::Application>, browser: bool) {
    open(app, browser, (780, 668));
}

pub(super) fn open(app: Option<&gtk::Application>, browser: bool, size: (i32, i32)) {
    let manager = current().unwrap_or_else(|| {
        let manager = Manager::new(app, size);
        OPEN.set(Some(manager.clone()));
        manager.window.show_all();
        manager.update();
        manager.saved.reload();
        manager
    });
    manager.select(browser);
    manager.window.present();
}

pub(super) fn refresh() {
    if let Some(manager) = current() {
        manager.update();
    }
}

// The queue already announces additions, reorders, policy changes and
// removals synchronously. A speed sample doesn't need to reconcile the
// whole list, especially while a user is on the Browser tab.
pub(super) fn refresh_progress() {
    if let Some(manager) = current().filter(|manager| manager.list.is_mapped()) {
        for row in manager.rows.borrow().iter() {
            row.update_progress();
        }
    }
}

pub(super) fn refresh_saved() {
    if let Some(manager) = current() {
        manager.saved.reload();
    }
}
pub(super) fn resuming(record: &Record) {
    if let Some(manager) = current() {
        manager.clear_recovery_warning(record);
        manager.saved.resuming(record);
    }
}
pub(super) fn notice(message: &str) {
    show_notice(message, None);
}
pub(super) fn show_notice(message: &str, record: Option<&Record>) {
    if let Some(manager) = current() {
        manager.recovery_warning.replace(record.cloned());
        manager.message.set_text(message);
        manager.alert.show();
    }
}

fn button(id: &str, title: &str) -> gtk::Button {
    let button = ui::button(tr(title), "secondary");
    button.set_widget_name(id);
    button.set_height_request(44);
    wrap_button(&button);
    button
}

fn icon(id: &str, symbol: &str, title: &str) -> gtk::Button {
    let button = ui::icon_button(symbol, tr(title));
    button.set_widget_name(id);
    button.set_size_request(44, 44);
    button
}

fn text(label: &gtk::Label, value: &str) {
    if label.text().as_str() != value {
        label.set_text(value);
    }
}

fn heading(title: &str) -> gtk::Label {
    let label = ui::paragraph(tr(title), "transfer-heading");
    if let Some(info) = label.accessible() {
        info.set_role(gtk::atk::Role::Heading);
    }
    label
}

struct Manager {
    window: gtk::Window,
    stack: gtk::Stack,
    tabs: gtk::StackSwitcher,
    message: gtk::Label,
    alert: gtk::Box,
    recovery_warning: RefCell<Option<Record>>,
    status: gtk::Label,
    policy: gtk::Label,
    space: gtk::Label,
    list: gtk::Box,
    empty: gtk::Box,
    rows: RefCell<Vec<Row>>,
    saved: Saved,
}

impl Manager {
    // Retrying a failed copy should retire only its own warning. An error
    // for another drive or while saving history is still actionable.
    fn clear_recovery_warning(&self, record: &Record) {
        if self.recovery_warning.borrow().as_ref() == Some(record) {
            self.recovery_warning.take();
            self.alert.hide();
            self.message.set_text("");
        }
    }

    fn new(app: Option<&gtk::Application>, size: (i32, i32)) -> Rc<Self> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_application(app);
        window.set_widget_name("lumen-transfer-manager");
        let title = tr("Transfer Manager");
        window.set_title(title);
        window.style_context().add_class("lumen");
        ui::window::native(&window, title, "folder-download-symbolic", false).show_all();
        ui::window::native_size(&window, size, (320, 300));

        let root = ui::vbox(0);
        root.style_context().add_class("transfers");
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        let top = ui::hbox(8);
        top.style_context().add_class("transfer-top");
        let tabs = gtk::StackSwitcher::new();
        ui::accessible_name(&tabs, tr("Transfer categories"));
        tabs.set_stack(Some(&stack));
        tabs.set_homogeneous(true);
        top.pack_start(&tabs, true, true, 0);
        let settings = icon(
            "lumen-transfers-settings",
            "preferences-system-symbolic",
            "Transfer Settings",
        );
        settings.connect_clicked(|_| {
            if crate::launch_view("--transfer-settings", Path::new("transfers")).is_err() {
                notice(tr("Could not open transfer settings."));
            }
        });
        top.add(&settings);
        root.add(&top);
        let alert = ui::hbox(8);
        alert.set_border_width(8);
        let message = ui::paragraph("", "warning");
        message.set_widget_name("lumen-transfer-message");
        if let Some(info) = message.accessible() {
            info.set_role(gtk::atk::Role::Alert);
        }
        alert.pack_start(&message, true, true, 0);
        let dismiss = icon(
            "lumen-transfers-dismiss",
            "window-close-symbolic",
            "Dismiss message",
        );
        dismiss.connect_clicked(glib::clone!(@weak alert=>move |_|alert.hide()));
        alert.add(&dismiss);
        alert.set_no_show_all(true);
        for child in alert.children() {
            child.show_all();
        }
        root.add(&alert);

        let files = ui::vbox(14);
        files.set_widget_name("lumen-transfers-queue");
        files.set_border_width(14);
        let summary = ui::vbox(5);
        let status = heading("File Transfers");
        let policy = ui::paragraph("", "transfer-detail");
        summary.add(&status);
        let space = ui::paragraph(
            tr("Not enough space at the destination. Free up space and try again."),
            "warning",
        );
        space.set_widget_name("lumen-transfer-space");
        space.set_no_show_all(true);
        if let Some(info) = space.accessible() {
            info.set_role(gtk::atk::Role::Alert);
        }
        summary.add(&space);
        summary.add(&policy);
        files.add(&summary);
        let empty = ui::vbox(10);
        empty.style_context().add_class("transfer-empty");
        empty.add(&ui::icon("folder-download-symbolic", 32));
        let title = heading("No transfers in progress");
        title.set_xalign(0.5);
        title.set_justify(gtk::Justification::Center);
        empty.add(&title);
        let help=ui::paragraph(tr("Copy or move files in Lumen to see them here. You can use local folders, external drives and mounted network shares."),"transfer-detail");
        help.set_xalign(0.5);
        help.set_justify(gtk::Justification::Center);
        empty.add(&help);
        files.add(&empty);
        let list = ui::vbox(10);
        files.add(&list);
        let saved = Saved::new(&files);
        let scroll = ui::scroll(&files);
        // A retry starts from a card that can be several screens down.
        // Reveal the warning once, without moving a focused control offscreen.
        space.connect_show(glib::clone!(@weak window, @weak scroll => move |_| {
            if !window.focused_widget().is_some_and(|w| w.is_ancestor(&scroll)) {
                scroll.vadjustment().set_value(0.);
            }
        }));
        stack.add_titled(&scroll, "files", tr("Files"));
        stack.add_titled(&crate::downloads::panel(), "browser", tr("Browser"));
        for (tab, id) in tabs.children().into_iter().zip(["files", "browser"]) {
            tab.set_widget_name(&format!("lumen-transfers-{id}"));
            tab.set_height_request(44);
            tab.set_can_focus(true);
            if let Some(button) = tab.downcast_ref::<gtk::Button>() {
                wrap_button(button);
            }
        }
        // The two labels can outgrow a compact header at large text
        // scales. Stack them before either word would need truncating.
        root.connect_size_allocate(glib::clone!(@weak tabs=>move |_,allocation|{
            let widest=tabs.children().iter().map(|button|button.preferred_width().1).max().unwrap_or(0);
            let vertical=allocation.width()<2*widest+80;
            let orientation=if vertical{gtk::Orientation::Vertical}else{gtk::Orientation::Horizontal};
            if tabs.orientation()!=orientation{
                glib::idle_add_local_once(glib::clone!(@weak tabs=>move||tabs.set_orientation(orientation)));
            }
        }));
        root.pack_start(&stack, true, true, 0);
        window.add(&root);
        let manager = Rc::new(Self {
            window,
            stack,
            tabs,
            message,
            alert,
            recovery_warning: RefCell::default(),
            status,
            policy,
            space,
            list,
            empty,
            rows: RefCell::default(),
            saved,
        });
        scroll.connect_map(|_| refresh_progress());
        manager.window.connect_destroy(|window| {
            if current().is_some_and(|manager| manager.window == *window) {
                OPEN.set(None);
            }
        });
        manager.window.connect_key_press_event(glib::clone!(@weak manager=>@default-return glib::Propagation::Proceed,move |window,event|{
            use gdk::keys::constants as key;
            let modifiers=event.state()&gtk::accelerator_get_default_mod_mask();
            let k=event.keyval().to_lower();
            let ctrl=modifiers==gdk::ModifierType::CONTROL_MASK;
            if k==key::Escape && window.focused_widget().is_some_and(|focus|matches!(focus.widget_name().as_str(),"download-keep"|"download-stop")){
                return glib::Propagation::Proceed
            }
            if (modifiers.is_empty()&&k==key::Escape)||(ctrl&&k==key::w){
                window.close();
            }else if ctrl && matches!(k,key::_1|key::_2){
                manager.select(k==key::_2);
            }else if modifiers-gdk::ModifierType::SHIFT_MASK==gdk::ModifierType::CONTROL_MASK &&
                matches!(k,key::Tab|key::ISO_Left_Tab){
                manager.select(manager.stack.visible_child_name().as_deref()!=Some("browser"));
            }else{return glib::Propagation::Proceed}
            glib::Propagation::Stop
        }));
        manager
    }

    fn select(&self, browser: bool) {
        self.stack
            .set_visible_child_name(if browser { "browser" } else { "files" });
        if let Some(button) = self.tabs.children().get(usize::from(browser)) {
            button.grab_focus();
        }
    }

    fn update(&self) {
        let queue = queue();
        let jobs = queue.jobs.borrow().clone();
        let (running, queued, paused, waiting, _, _) = summary(&jobs);
        let mut counts = Vec::new();
        for (n, label) in [
            (running, "Running"),
            (queued, "Queued"),
            (paused, "Paused"),
            (waiting, "Needs review"),
        ] {
            if n > 0 {
                counts.push(format!("{} {n}", tr(label)));
            }
        }
        if counts.is_empty() {
            counts.push(tr("File Transfers").to_owned());
        }
        text(&self.status, &counts.join("  ·  "));
        let prefs = queue.prefs.get();
        let speed = if prefs.limit_mib == 0 {
            tr("Unlimited speed").to_owned()
        } else {
            format!("{} MiB/s", prefs.limit_mib)
        };
        let verify = if prefs.verify {
            "Verification on for new copies"
        } else {
            "Verification off for new copies"
        };
        text(
            &self.policy,
            &format!(
                "{} {}  ·  {speed}  ·  {}",
                prefs.concurrency,
                tr("at a time"),
                tr(verify)
            ),
        );
        let focus = self.window.focused_widget();
        self.empty
            .set_visible(jobs.is_empty() && !self.saved.has_interruptions());
        self.list.set_visible(!jobs.is_empty());

        let mut rows = self.rows.borrow_mut();
        let refocus = rows.iter().position(|row| {
            focus.as_ref().is_some_and(|w| w.is_ancestor(&row.widget))
                && !jobs.iter().any(|job| Rc::ptr_eq(&row.job, job))
        });
        rows.retain(|row| {
            if jobs.iter().any(|job| Rc::ptr_eq(&row.job, job)) {
                return true;
            }
            self.list.remove(&row.widget);
            false
        });
        for (index, job) in jobs.iter().enumerate() {
            if let Some(old) = rows.iter().position(|row| Rc::ptr_eq(job, &row.job)) {
                if old != index {
                    let row = rows.remove(old);
                    self.list.reorder_child(&row.widget, index as i32);
                    rows.insert(index, row);
                }
            } else {
                let row = Row::new(job);
                self.list.add(&row.widget);
                row.widget.show_all();
                self.list.reorder_child(&row.widget, index as i32);
                rows.insert(index, row);
            }
            rows[index].update();
        }
        if let Some(index) = refocus {
            if let Some(row) = rows.get(index).or_else(|| rows.last()) {
                row.focus();
            } else {
                self.select(false);
            }
        }
        self.space.set_visible(queue.space_warning.get());
    }
}
