use super::{protocol, Hub, Kind, TEST_SECONDS};
use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

// The page holds the controller, but the controller keeps only a weak
// reference back. There is no hidden view left behind after navigation.
pub(super) struct Page {
    hub: Rc<Hub>,
    refresh: gtk::Button,
    banner: gtk::Box,
    state: gtk::Label,
    stop: gtk::Button,
    tools: gtk::Box,
    live_actions: Vec<gtk::Button>,
    shot: gtk::Button,
    cast: gtk::Button,
    shot_info: gtk::Label,
    cast_info: gtk::Label,
    support: Cell<protocol::Support>,
    query: RefCell<Option<glib::JoinHandle<()>>>,
    deadline: RefCell<Option<glib::SourceId>>,
}

fn tools_row(
    parent: &gtk::Box,
    title: &str,
    icon: &str,
    action: &str,
    name: &str,
    description: &str,
) -> (gtk::Button, gtk::Label) {
    let card = ui::preferences::group("");
    let row = ui::hbox(9);
    row.add(&ui::icon(icon, 22));
    row.pack_start(&ui::label(title, "pref-title"), true, true, 0);
    let button = ui::button(action, "portal-action");
    button.set_widget_name(name);
    button.set_sensitive(false);
    row.add(&button);
    card.add(&row);
    card.add(&ui::paragraph(description, "pref-help"));
    let info = ui::paragraph("", "portal-info");
    card.add(&info);
    parent.add(&card);
    (button, info)
}

pub(super) fn page(hub: Rc<Hub>, launch: Option<Box<dyn Fn(super::Mode)>>) -> gtk::Widget {
    let body = ui::vbox(14);
    body.style_context().add_class("portal-page");
    if hub.address.is_none() {
        let card = ui::preferences::group(tr("Preview Mode"));
        card.set_widget_name("portal-preview");
        card.add(&ui::paragraph(tr("Use your current desktop’s screenshot and sharing controls. This preview never asks to see your host screen."), "pref-help"));
        body.add(&card);
        body.add(&super::capture::settings(None).0);
        let login = ui::preferences::group(tr("Available after signing in to Aster"));
        for (icon, title, help) in [
            (
                "aster-capture",
                "Take a Screenshot",
                "Choose a screen, area or window. Review the result before saving.",
            ),
            (
                "aster-share",
                "Test Sharing",
                "Check the sharing connection for 30 seconds without reading frames.",
            ),
        ] {
            let row = ui::hbox(12);
            row.add(&ui::icon(icon, 24));
            let detail = ui::vbox(3);
            detail.add(&ui::label(tr(title), "pref-value"));
            detail.add(&ui::paragraph(tr(help), "pref-help"));
            row.pack_start(&detail, true, true, 0);
            login.add(&row);
        }
        body.add(&login);
        return body.upcast();
    }
    let heading = ui::hbox(14);
    let refresh = ui::button(tr("Refresh"), "secondary");
    let icon = ui::icon("view-refresh-symbolic", 16);
    icon.set_margin_end(6);
    refresh.set_image(Some(&icon));
    refresh.set_always_show_image(true);
    refresh.set_valign(gtk::Align::Start);
    refresh.set_tooltip_text(Some(tr("Refresh Portal Status")));
    refresh.set_widget_name("portal-refresh");
    let access = ui::vbox(4);
    // GtkCheckButton's built-in label refuses to wrap at larger text
    // sizes. A normal wrapping label keeps Refresh and the switch visible.
    let allow = gtk::CheckButton::new();
    let label = tr("Allow Aster capture tools this session");
    allow.add(&ui::paragraph(label, "pref-title"));
    if let Some(info) = allow.accessible() {
        info.set_name(label);
    }
    allow.set_active(hub.allowed.get());
    allow.set_widget_name("portal-allow");
    access.add(&allow);
    access.add(&ui::paragraph(
        tr("Turn off to stop capture, recording and Picture-in-Picture, and disable Print and live window previews for this session."),
        "pref-help",
    ));
    heading.pack_start(&access, true, true, 0);
    heading.add(&refresh);
    body.add(&heading);

    let banner = ui::hbox(10);
    banner.style_context().add_class("portal-banner");
    let state = ui::paragraph("", "portal-state");
    state.set_widget_name("portal-state");
    banner.pack_start(&state, true, true, 0);
    let stop = ui::button(tr("Cancel"), "portal-stop");
    stop.set_valign(gtk::Align::Center);
    stop.set_widget_name("portal-stop");
    stop.set_no_show_all(true);
    banner.add(&stop);
    body.add(&banner);

    let tools = ui::vbox(14);
    let (capture, live_actions) = super::capture::settings(launch);
    tools.add(&capture);
    let (shot, shot_info) = tools_row(&tools, tr("System Screenshot Picker"), "aster-capture",
        tr("Open Picker"), "portal-shot",
        tr("Use the desktop portal instead. It may save or copy immediately without Aster’s markup tools."));
    let (cast, cast_info) = tools_row(&tools, tr("Sharing Test"), "aster-share",
        tr("Test Sharing"), "portal-cast",
        tr("Choose one screen or window. Aster checks the PipeWire connection for 30 seconds without reading or sending frames."));
    tools.show_all();
    tools.set_no_show_all(true);
    body.add(&tools);
    body.add(&ui::paragraph(tr("Other apps manage their own requests. Stop sharing in the app that started your call or recording."), "pref-help"));

    let page = Rc::new(Page {
        hub,
        refresh,
        banner,
        state,
        stop,
        tools,
        live_actions,
        shot,
        cast,
        shot_info,
        cast_info,
        support: Cell::default(),
        query: RefCell::default(),
        deadline: RefCell::default(),
    });
    allow.connect_toggled(clone!(@weak page => move |button| {
        if !button.is_mapped() { return; }
        page.hub.allowed.set(button.is_active());
        if !button.is_active() {
            page.hub.revoke();
        }
        page.hub.notice.set(None);
        page.update();
    }));
    for (button, kind) in [(&page.shot, Kind::Screenshot), (&page.cast, Kind::Test)] {
        button.connect_clicked(clone!(@weak page => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                let keyboard = button.is_focus();
                if let Err(reason) = page.hub.begin(kind, None) {
                    page.state.set_text(reason);
                } else if keyboard && page.stop.is_mapped() {
                    // These controls are replaced by a single Cancel /
                    // Stop action. Preserve keyboard access across the swap.
                    page.stop.grab_focus();
                }
            }
        }));
    }
    page.stop
        .connect_clicked(clone!(@weak page => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                // Explicit Stop opens a replay decision. Revoking capture
                // via the permission switch always discards a replay.
                let tool=page.hub.tool.borrow().clone();
                if let Some(tool)=tool {tool.stop();}else{page.hub.stop();}
            }
        }));
    page.refresh
        .connect_clicked(clone!(@weak page => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                page.hub.notice.set(None);
                page.refresh();
            }
        }));
    body.connect_map(clone!(@strong page => move |_| {
        page.hub.page.replace(Rc::downgrade(&page));
        page.hub.notice.set(None);
        page.refresh();
    }));
    body.connect_unmap(move |_| {
        page.cancel_query();
        if page.hub.page.borrow().ptr_eq(&Rc::downgrade(&page)) {
            page.hub.page.take();
            let owns = page
                .hub
                .current
                .borrow()
                .as_ref()
                .is_some_and(|j| j.done.is_none());
            if owns {
                page.hub.stop();
            }
        }
    });
    body.upcast()
}

impl Page {
    fn cancel_query(&self) {
        if let Some(query) = self.query.take() {
            query.abort();
        }
        if let Some(deadline) = self.deadline.take() {
            deadline.remove();
        }
    }

    fn refresh(self: &Rc<Self>) {
        self.cancel_query();
        self.support.set(protocol::Support::default());
        let Some(address) = self.hub.address.clone() else {
            return;
        };
        let weak = Rc::downgrade(self);
        self.query
            .replace(Some(glib::MainContext::default().spawn_local(async move {
                let support = protocol::inspect(&address).await;
                if let Some(page) = weak.upgrade() {
                    page.query.take();
                    if let Some(deadline) = page.deadline.take() {
                        deadline.remove();
                    }
                    match support {
                        Ok(info) => page.support.set(info),
                        Err(message) => page.hub.notice.set(Some(message)),
                    }
                    page.update();
                }
            })));
        self.deadline.replace(Some(glib::timeout_add_local_once(
            Duration::from_secs(15),
            clone!(@weak self as page => move || {
                page.deadline.take();
                page.cancel_query();
                page.hub.notice.set(Some("The desktop portal took too long. Try Refresh."));
                page.update();
            }),
        )));
        self.update();
    }

    pub(super) fn update(&self) {
        let job = self.hub.current.borrow();
        let tool = self.hub.tool.borrow().clone();
        let busy = job.is_some() || tool.is_some();
        let loading = self.query.borrow().is_some();
        let allow = self.hub.allowed.get();
        let info = self.support.get();

        let stop_had_focus = self.stop.is_focus();
        self.refresh.set_sensitive(!busy && !loading);
        self.tools.set_visible(!busy);
        self.stop.set_visible(busy);
        if stop_had_focus && !busy && !loading && self.refresh.is_mapped() {
            self.refresh.grab_focus();
        }
        let css = self.banner.style_context();
        for button in &self.live_actions {
            button.set_sensitive(allow);
        }
        self.stop.set_sensitive(true);
        if let Some(tool) = tool {
            css.add_class("portal-busy");
            let (message, action) = tool.status();
            self.state.set_text(tr(message));
            self.stop.set_label(tr(action));
            self.stop
                .set_sensitive(!matches!(action, "Saving…" | "Canceling…"));
            return;
        }
        if let Some(job) = job.as_ref() {
            // Collapse the normal cards so even a small scrolled Settings
            // pane keeps Stop within reach after the picker is dismissed.
            css.add_class("portal-busy");
            if let Some(started) = job.live {
                let left = TEST_SECONDS.saturating_sub(started.elapsed().as_secs());
                self.state.set_text(&format!(
                    "Sharing test active · {left} s left\nClose this page to stop now."
                ));
                self.stop.set_label("Stop Test");
            } else {
                self.state.set_text(match job.kind {
                    Kind::Screenshot => "Screenshot requested. Complete the system dialog.",
                    Kind::Test => "Sharing requested. Choose a source in the system dialog.",
                });
                self.stop.set_label(tr("Cancel"));
            }
            return;
        }
        css.remove_class("portal-busy");
        self.shot.set_sensitive(allow && info.shot >= 2);
        self.cast.set_sensitive(allow && info.sources != 0);
        let status = if !allow {
            "Aster capture tools and Print are off for this session."
        } else if loading {
            "Checking desktop services…"
        } else if let Some(message) = self.hub.notice.get() {
            message
        } else if info.shot < 2 && info.sources == 0 {
            "System picker and sharing test unavailable. Print uses Aster’s capture tools."
        } else if info.legacy {
            "This portal lacks app registration. Its picker may show Unknown Application."
        } else {
            "Ready · Press Print to open Screen Capture."
        };
        self.state.set_text(tr(status));
        let shot = match info.shot {
            _ if loading => "Checking…".into(),
            0 => "Screenshot portal unavailable".into(),
            1 => "Version 2 or newer required for interactive mode".into(),
            version => format!("Screenshot v{version} · Interactive"),
        };
        self.shot_info.set_text(&shot);
        let source = match info.sources {
            1 => "Screen",
            2 => "Window",
            _ => "Screen or Window",
        };
        let cast = match info.sources {
            _ if loading => "Checking…".into(),
            _ if info.cast == 0 => "ScreenCast portal unavailable".into(),
            0 => "No supported sources".into(),
            _ => format!("ScreenCast v{} · {source} · No saved access", info.cast),
        };
        self.cast_info.set_text(&cast);
    }
}
