//! Read-only taskbar previews are separate from an explicit screenshot or
//! recording. A lock, a permission change or opening Print revokes both a
//! visible strip and any still-pending hover delay.
pub(crate) mod cards;
use super::{
    live::{Feed, View},
    Hub, HUB,
};
use crate::{
    locale::tr,
    ui,
    windows::{Task, Windows},
};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Default)]
pub(super) struct State {
    epoch: Cell<u64>,
    visible: RefCell<Weak<Strip>>,
    cards: RefCell<Weak<cards::Cards>>,
}

impl State {
    pub fn revoke(&self) {
        self.stop_hover();
        if let Some(cards) = self.cards.take().upgrade() {
            cards.revoke();
        }
    }

    fn stop_hover(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        if let Some(strip) = self.visible.take().upgrade() {
            strip.feeds.borrow_mut().clear();
            strip.root.set_no_show_all(true);
            strip.root.hide();
        }
    }
}

fn allowed(hub: &Hub) -> Option<u64> {
    (hub.address.is_some()
        && hub.allowed.get()
        && hub.tool.borrow().is_none()
        && hub.current.borrow().is_none())
    .then(|| hub.previews.epoch.get())
}

pub(crate) fn ticket() -> Option<u64> {
    HUB.with(|hub| allowed(hub))
}

pub(crate) fn stop_hover() {
    HUB.with(|hub| hub.previews.stop_hover());
}

pub(crate) fn stop() {
    HUB.with(|hub| hub.previews.revoke());
}

pub(crate) struct Strip {
    pub root: gtk::Box,
    feeds: RefCell<Vec<Rc<Feed>>>,
    members: Vec<Member>,
}

struct Member {
    id: u32,
    minimized: bool,
    title: gtk::Label,
    canvas: gtk::DrawingArea,
}

impl Member {
    // Keep the label and screen reader name together. A title change
    // should never reopen a capture or replace a reduced-motion still.
    fn refresh_title(&self, task: &Task) {
        let fallback;
        let name = if task.title.is_empty() {
            fallback = crate::windows::caption(&task.app_id);
            if fallback.is_empty() {
                tr("Window")
            } else {
                &fallback
            }
        } else {
            &task.title
        };
        if self.title.text() != name {
            self.title.set_text(name);
            ui::accessible_name(&self.canvas, name);
        }
    }
}

impl Strip {
    pub fn current(&self, windows: &Windows) -> bool {
        let live = windows.list();
        self.members.iter().all(|member| {
            let Some(task) = live
                .iter()
                .find(|task| task.id == member.id && task.minimized == member.minimized)
            else {
                return false;
            };
            member.refresh_title(task);
            true
        })
    }

    fn card(&mut self, task: &Task, source: Option<String>, width: i32) {
        let card = ui::vbox(6);
        card.style_context().add_class("task-preview");
        let heading = ui::hbox(6);
        let app_icon = ui::system_icons::application_icon(&task.app_id);
        let icon = app_icon
            .as_ref()
            .map(|icon| gtk::Image::from_gicon(icon, gtk::IconSize::Menu))
            .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 16));
        icon.set_pixel_size(16);
        heading.add(&icon);
        let title = ui::label("", "task-preview-title");
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_max_width_chars(1);
        title.set_single_line_mode(true);
        heading.pack_start(&title, true, true, 0);
        card.add(&heading);

        let stage = gtk::Overlay::new();
        stage.style_context().add_class("task-preview-image");
        let fallback = ui::vbox(4);
        fallback.set_valign(gtk::Align::Center);
        fallback.set_halign(gtk::Align::Center);
        let large = app_icon
            .map(|icon| gtk::Image::from_gicon(&icon, gtk::IconSize::Dialog))
            .unwrap_or_else(|| ui::icon("application-x-executable-symbolic", 36));
        large.set_pixel_size(36);
        fallback.add(&large);
        if task.minimized {
            fallback.add(&ui::label(tr("Minimized"), "task-preview-meta"));
        }
        let feed = Feed::new();
        feed.canvas.set_size_request(width, width * 9 / 16);
        let member = Member {
            id: task.id,
            minimized: task.minimized,
            title,
            canvas: feed.canvas.clone(),
        };
        member.refresh_title(task);
        self.members.push(member);
        stage.add(&feed.canvas);
        stage.add_overlay(&fallback);
        if let Some(source) = source {
            feed.run(
                source,
                View::Thumbnail,
                glib::clone!(@weak fallback => move |result|{
                    fallback.set_visible(result.is_err());
                }),
            );
            self.feeds.get_mut().push(feed);
        }
        card.add(&stage);
        self.root.add(&card);
    }
}

pub(crate) fn build(ticket: u64, windows: &Windows, ids: &[u32], width: i32) -> Option<Rc<Strip>> {
    HUB.with(|hub| create(hub, ticket, windows, ids, width))
}

fn create(hub: &Hub, ticket: u64, windows: &Windows, ids: &[u32], width: i32) -> Option<Rc<Strip>> {
    // Revealing an auto-hidden panel can leave a task underneath the
    // pointer. A delayed hover must never interrupt keyboard switching.
    if ids.is_empty()
        || width < 200
        || allowed(hub) != Some(ticket)
        || hub.previews.cards.borrow().upgrade().is_some()
    {
        return None;
    }
    // Keep the number of full-size compositor buffers bounded, regardless
    // of how many windows an app owns. Clicking the task still lists all.
    let columns = ((width - 40) / 222).clamp(1, 3) as usize;
    let live = windows.list();
    let group: Vec<_> = ids
        .iter()
        .take(columns)
        .filter_map(|id| live.iter().find(|task| task.id == *id))
        .collect();
    if group.is_empty() {
        return None;
    }
    hub.previews.stop_hover();
    let mut strip = Strip {
        root: ui::hbox(10),
        feeds: RefCell::default(),
        members: Vec::with_capacity(group.len()),
    };
    strip.root.set_widget_name("task-window-previews");
    let extra = ids.len().saturating_sub(group.len());
    let reserve = if extra > 0 { 92 } else { 0 };
    let card_width = ((width - 46 - reserve) / group.len() as i32 - 12).clamp(112, 248);
    for task in group {
        strip.card(task, windows.preview_source(task.id), card_width);
    }
    if extra > 0 {
        strip
            .root
            .add(&ui::label(&format!("+{extra}"), "task-preview-meta"));
    }
    let strip = Rc::new(strip);
    hub.previews.visible.replace(Rc::downgrade(&strip));
    Some(strip)
}

#[test]
#[ignore = "requires the isolated Aster capture seat"]
fn live_task_previews() {
    use std::time::{Duration, Instant};
    assert!(super::frames::test_guest());
    gtk::init().unwrap();
    crate::install_styles();
    fn wait(what: &str, ready: impl Fn() -> bool) {
        let start = Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "waiting for {what}"
            );
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    let windows = Windows::new(true);
    assert!(windows.supported());
    let switch = Rc::new(Cell::new(false));
    let create_source = |i: u8| {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        // Every source has an identical title and app ID. The preview
        // connection must nevertheless select the exact intended window.
        window.set_title("Same title");
        window.set_default_size(480, 306);
        let canvas = gtk::DrawingArea::new();
        canvas.connect_draw(glib::clone!(@strong switch => move |_,cr|{
            if i==1 && switch.get(){cr.set_source_rgb(0.,1.,0.);}
            else if i==1{cr.set_source_rgb(0.,0.,1.);}
            else {cr.set_source_rgb(1.,0.,0.);}
            cr.paint().unwrap();
            glib::Propagation::Stop
        }));
        window.add(&canvas);
        window.show_all();
        (window, canvas)
    };
    let (first, canvas) = create_source(1);
    let ids = || {
        windows
            .list()
            .into_iter()
            .filter(|w| w.title == "Same title")
            .map(|w| w.id)
            .collect::<Vec<_>>()
    };
    wait("one visible source", || ids().len() == 1);
    let first_id = ids()[0];
    let (second, _) = create_source(2);
    wait("two visible sources", || ids().len() == 2);
    let other = *ids().iter().find(|id| **id != first_id).unwrap();
    let requested = [first_id, other];
    let hub = Hub::new(Some("private preview test".into()));
    assert!(super::HUB.with(|ordinary| allowed(ordinary).is_none()));
    let stale = allowed(&hub).unwrap();
    hub.stop();
    assert!(create(&hub, stale, &windows, &requested, 800).is_none());
    let strip = create(&hub, allowed(&hub).unwrap(), &windows, &requested, 800).unwrap();
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.add(&strip.root);
    parent.show_all();
    let centers = || {
        strip
            .feeds
            .borrow()
            .iter()
            .map(|f| f.center())
            .collect::<Vec<_>>()
    };
    wait("two distinct thumbnails", || {
        centers() == [Some([0, 0, 255]), Some([255, 0, 0])]
    });
    let original = Rc::downgrade(&strip.feeds.borrow()[0]);
    first.set_title("New page");
    wait("new title on the original card", || {
        strip.current(&windows) && strip.members[0].title.text() == "New page"
    });
    assert_eq!(
        strip.members[0]
            .canvas
            .accessible()
            .unwrap()
            .name()
            .as_deref(),
        Some("New page")
    );
    assert_eq!(strip.members[1].title.text(), "Same title");
    assert!(Rc::ptr_eq(
        &original.upgrade().unwrap(),
        &strip.feeds.borrow()[0]
    ));
    switch.set(true);
    canvas.queue_draw();
    wait("a new window frame", || {
        centers() == [Some([0, 255, 0]), Some([255, 0, 0])]
    });
    parent.check_resize();
    ui::capture_widget(&strip.root, "live-task-previews");
    hub.stop();
    assert!(!strip.root.is_mapped());
    assert!(strip.feeds.borrow().is_empty());
    hub.allowed.set(false);
    assert!(allowed(&hub).is_none());
    windows.minimize(first_id);
    wait("first minimized", || {
        windows
            .list()
            .iter()
            .any(|t| t.id == first_id && t.minimized)
    });
    assert!(!strip.current(&windows));
    assert!(windows.preview_source(first_id).is_none());
    hub.allowed.set(true);
    let fallback = create(&hub, allowed(&hub).unwrap(), &windows, &requested, 760).unwrap();
    assert_eq!(fallback.feeds.borrow().len(), 1);
    assert_eq!(
        fallback
            .members
            .iter()
            .map(|m| (m.id, m.minimized))
            .collect::<Vec<_>>(),
        [(first_id, true), (other, false)]
    );
    parent.remove(&strip.root);
    parent.add(&fallback.root);
    parent.show_all();
    wait("one remaining stream", || {
        fallback.feeds.borrow()[0].center().is_some()
    });
    parent.check_resize();
    ui::capture_widget(&fallback.root, "live-task-minimized");
    first.close();
    wait("removed source", || !fallback.current(&windows));
    hub.stop();
    parent.close();
    second.close();
}
