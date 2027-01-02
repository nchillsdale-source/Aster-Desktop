//! Window geometry for Aster tools drawn on an overlay. Layer-shell windows
//! cannot ask a compositor to move a child inside their surface. Keep a single
//! work area in logical pixels and use it for placement, drag and resize.
pub(super) mod animation;
mod native;
use super::*;
use crate::{
    config,
    ui::window::{DEFAULT_HEIGHT, DEFAULT_WIDTH},
};
use serde::{Deserialize, Serialize};

const GAP: i32 = 12;
const EDGE: i32 = 8;
const CORNER: i32 = 20;

#[derive(Clone, Copy)]
pub(super) struct Spec {
    pub(super) key: &'static str,
    pub title: &'static str,
    initial: (i32, i32),
    minimum: (i32, i32),
}

impl Page {
    /// Popovers, quick search and the calendar stay attached to their
    /// triggers. Tools with a title bar all use the same window behavior.
    pub(super) fn frame(self) -> Option<Spec> {
        let app = (DEFAULT_WIDTH, DEFAULT_HEIGHT + 51);
        let dialog = (840, 630);
        let editor = (700, 610);
        let (key, title, initial, minimum) = match self {
            Self::Support(crate::support::Mode::Bug) => {
                ("report-window", "Report a Bug", (740, 690), (410, 360))
            }
            Self::Support(crate::support::Mode::Explain) => (
                "diagnose-window",
                "Troubleshoot with Assistant",
                (740, 690),
                (410, 360),
            ),
            Self::Explanation => (
                "explanation-window",
                "Assistant · Evidence",
                (690, 650),
                (400, 340),
            ),
            Self::Handoff => ("handoff-window", "Session Handoff", (720, 602), (470, 385)),
            Self::Welcome => ("welcome-window", "Quick Setup", (710, 625), (500, 406)),
            Self::ModelMonitor => (
                "model-monitor-window",
                "Model Monitor",
                (680, 560),
                (440, 340),
            ),
            Self::Agents => ("agents-window", "Agent Center", app, (700, 455)),
            Self::Settings => ("settings-window", "Aster Settings", app, (700, 450)),
            Self::Workspaces => ("projects-window", "Project Workspaces", dialog, (610, 428)),
            Self::WorkspaceSettings(..) => {
                ("access-window", "Workspace Settings", dialog, (610, 428))
            }
            Self::Guide(_) => ("guide-window", "Aster User Guide", dialog, (520, 400)),
            Self::LocalMcp => ("mcp-window", "Local MCP", dialog, (600, 442)),
            Self::Assistant => ("assistant-window", "Assistant", (520, 0), (420, 424)),
            Self::Taskbar => ("taskbar-window", "Taskbar & Dock", editor, (524, 400)),
            Self::Widgets(_) => ("widgets-window", "Widgets", editor, (472, 400)),
            Self::MenuSettings => ("start-window", "Start Menu", (560, 446), (484, 400)),
            _ => return None,
        };
        Some(Spec {
            key,
            title,
            initial,
            minimum,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
struct Placement {
    // The original assistant file already contains width, height and
    // expanded. Remaining fields are optional for an in-place upgrade.
    width: i32,
    height: i32,
    expanded: bool,
    position: Option<(i32, i32)>,
    snapped: Option<Side>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn to_gdk(self) -> gdk::Rectangle {
        gdk::Rectangle::new(self.x, self.y, self.w.max(1), self.h.max(1))
    }
}

fn load_placement(spec: Spec) -> Placement {
    if super::settings::windows::remember_enabled() {
        config::load(spec.key)
    } else {
        Placement::default()
    }
}

impl Placement {
    fn fit(
        self,
        spec: Spec,
        room: Rect,
        content_width: i32,
        height_for_width: impl FnOnce(i32) -> i32,
    ) -> Rect {
        if self.expanded {
            return room;
        }
        let min_w = content_width.max(spec.minimum.0).min(room.w);
        if let Some(side) = self.snapped {
            let w = ((room.w - GAP) / 2).max(min_w);
            return Rect {
                x: if side == Side::Right {
                    room.x + room.w - w
                } else {
                    room.x
                },
                w,
                ..room
            };
        }
        // Leave some wallpaper around a newly opened tool for moving it.
        // A saved size takes priority, and shrinking the host never overwrites
        // the larger preferred dimensions.
        let width = if self.width > 0 && self.width <= room.w {
            self.width
        } else {
            spec.initial.0.min(room.w - room.w / 8)
        };
        let height = if self.height > 0 && self.height <= room.h {
            self.height
        } else if spec.initial.1 == 0 {
            room.h
        } else if spec.key == "settings-window" {
            // Leave the complete three-column Settings index in view on
            // a laptop, including the second row of device controls.
            spec.initial.1.min(room.h - room.h / 20)
        } else {
            spec.initial.1.min(room.h - room.h / 10)
        };
        let w = width.clamp(min_w, room.w);
        // GTK wrapping depends on the width we actually allocate. Asking
        // how tall an expanded sidebar and its footer would be at the
        // narrowest width can add hundreds of pixels to a wide window.
        // Tiled and maximized frames fill the work area without measuring.
        let min_h = height_for_width(w).max(spec.minimum.1).min(room.h);
        let h = height.clamp(min_h, room.h);
        let (dx, dy) = self.position.unwrap_or_else(|| {
            if spec.initial.1 == 0 {
                (room.w - w, 0)
            } else {
                ((room.w - w) / 2, (room.h - h) / 2)
            }
        });
        Rect {
            x: room.x + dx.clamp(0, room.w - w),
            y: room.y + dy.clamp(0, room.h - h),
            w,
            h,
        }
    }
}

#[derive(Clone, Copy)]
struct Motion {
    origin: (f64, f64),
    rect: Rect,
    edge: (i32, i32),
    before: Placement,
}

#[derive(Clone, Copy, PartialEq)]
enum Snap {
    Left,
    Right,
    Full,
}

/// Hold no strong references to GTK ancestors. Removing a tool frees its
/// gesture state, including any half-finished pointer operation.
struct Frame {
    spec: Spec,
    shell: Weak<Shell>,
    surface: glib::WeakRef<gtk::Box>,
    layer: glib::WeakRef<gtk::Overlay>,
    panel: Weak<Panel>,
    placement: Cell<Placement>,
    motion: Cell<Option<Motion>>,
    preview: Cell<Option<Snap>>,
    maximize: gio::SimpleAction,
}

impl Frame {
    fn room(&self) -> Option<Rect> {
        let host = self.layer.upgrade()?;
        let panel = self.panel.upgrade()?;
        let w = host.allocated_width() - 2 * GAP;
        let h = host.allocated_height() - 2 * GAP - panel.height();
        // Protect the first layer-shell configure (usually a 1 px surface).
        if w < 100 || h < 100 {
            return None;
        }
        let y = GAP + if panel.top() { panel.height() } else { 0 };
        Some(Rect { x: GAP, y, w, h })
    }

    fn area(&self) -> Option<Rect> {
        self.measure(self.placement.get(), self.room()?)
    }

    fn measure(&self, placement: Placement, room: Rect) -> Option<Rect> {
        let surface = self.surface.upgrade()?;
        Some(
            placement.fit(self.spec, room, surface.preferred_width().0, |width| {
                surface.preferred_height_for_width(width).0
            }),
        )
    }

    fn apply(&self, placement: Placement, save: bool) {
        let old = self.placement.replace(placement);
        if placement.expanded != old.expanded {
            self.maximize.set_state(&placement.expanded.to_variant());
        }
        if old != placement {
            if let Some(layer) = self.layer.upgrade() {
                layer.queue_resize();
            }
        }
        if save && super::settings::windows::remember_enabled() {
            if let Err(error) = config::save(self.spec.key, &placement) {
                eprintln!("Could not save {} layout. {error}", self.spec.title);
            }
        }
    }

    fn begin(&self, origin: (f64, f64), edge: (i32, i32)) {
        if let Some(shell) = self.shell.upgrade() {
            shell.cancel_flight();
        }
        if let Some(rect) = self.area() {
            self.motion.set(Some(Motion {
                origin,
                rect,
                edge,
                before: self.placement.get(),
            }));
        }
    }

    fn preview_snap(&self, next: Option<Snap>) {
        if self.preview.replace(next) == next {
            return;
        }
        let Some(surface) = self.surface.upgrade() else {
            return;
        };
        // Change only the existing outline. A separate preview surface
        // would add compositor work on every pointer motion.
        let style = surface.style_context();
        for (zone, class) in [
            (Snap::Left, "snap-left"),
            (Snap::Right, "snap-right"),
            (Snap::Full, "snap-full"),
        ] {
            if next == Some(zone) {
                style.add_class(class);
            } else {
                style.remove_class(class);
            }
        }
    }

    fn drag(&self, pointer: (f64, f64)) {
        let Some(motion) = self.motion.get() else {
            return;
        };
        let Some(room) = self.room() else { return };
        let dx = (pointer.0 - motion.origin.0).round() as i32;
        let dy = (pointer.1 - motion.origin.1).round() as i32;
        if dx == 0 && dy == 0 && motion.before == self.placement.get() {
            return;
        }
        let mut target = self.placement.get();
        let mut rect = motion.rect;
        let (ex, ey) = motion.edge;
        if (ex, ey) == (0, 0) {
            // A pointer must reach the edge, not just the window border.
            // Pulling away before release cancels the pending snap.
            let x = pointer.0.round() as i32;
            let y = pointer.1.round() as i32;
            self.preview_snap(if !super::settings::windows::snap_enabled() {
                None
            } else if dy < 0 && y <= room.y + 4 {
                Some(Snap::Full)
            } else if dx < 0 && x <= room.x + 4 {
                Some(Snap::Left)
            } else if dx > 0 && x >= room.x + room.w - 4 {
                Some(Snap::Right)
            } else {
                None
            });
            if target.expanded || target.snapped.is_some() {
                target.expanded = false;
                target.snapped = None;
                // The restored size can be smaller than the tiled size.
                // Use the same wrapping rules before anchoring the title.
                let Some(restored) = self.measure(target, room) else {
                    return;
                };
                rect = restored;
                // Keep the same fraction of the restored title under the pointer.
                let ratio =
                    ((motion.origin.0 - motion.rect.x as f64) / motion.rect.w as f64).clamp(0., 1.);
                rect.x = (motion.origin.0 - ratio * rect.w as f64).round() as i32;
                rect.y = motion.rect.y;
                self.motion.set(Some(Motion { rect, ..motion }));
            }
            rect.x += dx;
            rect.y += dy;
        } else {
            let (min_w, min_h) = self.spec.minimum;
            if ex < 0 {
                let right = rect.x + rect.w;
                rect.x = (rect.x + dx).clamp(room.x, (right - min_w).max(room.x));
                rect.w = right - rect.x;
            } else if ex > 0 {
                rect.w = (rect.w + dx).clamp(min_w, (room.x + room.w - rect.x).max(min_w));
            }
            if ey < 0 {
                let bottom = rect.y + rect.h;
                rect.y = (rect.y + dy).clamp(room.y, (bottom - min_h).max(room.y));
                rect.h = bottom - rect.y;
            } else if ey > 0 {
                rect.h = (rect.h + dy).clamp(min_h, (room.y + room.h - rect.y).max(min_h));
            }
            target.width = rect.w;
            target.height = rect.h;
            target.expanded = false;
            target.snapped = None;
        }
        target.position = Some((
            (rect.x - room.x).clamp(0, (room.w - rect.w).max(0)),
            (rect.y - room.y).clamp(0, (room.h - rect.h).max(0)),
        ));
        if target == self.placement.get() {
            return;
        }
        if motion.edge == (0, 0) {
            if let (Some(shell), Some(tool)) = (self.shell.upgrade(), self.surface.upgrade()) {
                let (left, top) = target.position.unwrap();
                let to = Rect {
                    x: room.x + left,
                    y: room.y + top,
                    ..rect
                };
                let (x, y) = tool
                    .translate_coordinates(&shell.stage, 0, 0)
                    .unwrap_or((rect.x, rect.y));
                let from = Rect {
                    x,
                    y,
                    w: tool.allocated_width(),
                    h: tool.allocated_height(),
                };
                shell.drag_flight(&tool, from, to);
            }
        }
        self.apply(target, false);
    }

    fn end(&self) {
        if let Some(motion) = self.motion.take() {
            if motion.edge == (0, 0) {
                if let (Some(shell), Some(tool)) = (self.shell.upgrade(), self.surface.upgrade()) {
                    shell.drop_flight(&tool, self.preview.get().is_some());
                }
            }
            let mut placement = self.placement.get();
            if let Some(zone) = self.preview.get() {
                placement = motion.before;
                placement.expanded = zone == Snap::Full;
                placement.snapped = match zone {
                    Snap::Left => Some(Side::Left),
                    Snap::Right => Some(Side::Right),
                    Snap::Full => None,
                };
            }
            self.preview_snap(None);
            if placement != motion.before || placement != self.placement.get() {
                self.apply(placement, true);
            }
        }
    }
}

/// Raised resize edges never cover the title buttons or a scrollbar.
/// The lower-left target preserves the Assistant's existing grab point.
const GRIPS: [(&str, i32, i32, &str); 8] = [
    ("frame-n", 0, -1, "ns-resize"),
    ("frame-s", 0, 1, "ns-resize"),
    ("frame-w", -1, 0, "ew-resize"),
    ("frame-e", 1, 0, "ew-resize"),
    ("frame-nw", -1, -1, "nwse-resize"),
    ("frame-ne", 1, -1, "nesw-resize"),
    ("frame-sw", -1, 1, "nesw-resize"),
    ("frame-se", 1, 1, "nwse-resize"),
];

impl Frame {
    fn grip(
        self: &Rc<Self>,
        layer: &gtk::Overlay,
        key: &str,
        x: i32,
        y: i32,
        cursor: &'static str,
    ) {
        let handle = gtk::EventBox::new();
        let key = if key == "frame-sw" && self.spec.key == "assistant-window" {
            "assistant-corner"
        } else {
            key
        };
        handle.set_widget_name(key);
        handle.style_context().add_class("resize-grip");
        handle.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        handle.connect_realize(move |handle| {
            if let Some(window) = handle.window() {
                window.set_cursor(gdk::Cursor::from_name(&handle.display(), cursor).as_ref());
            }
        });
        handle.connect_button_press_event(glib::clone!(@weak self as frame => @default-return glib::Propagation::Proceed, move |_,event|{
            if event.button()==1 {frame.begin(event.root(),(x,y));}
            glib::Propagation::Stop
        }));
        handle.connect_motion_notify_event(glib::clone!(@weak self as frame => @default-return glib::Propagation::Proceed, move |_,event|{
            if event.state().contains(Mod::BUTTON1_MASK){frame.drag(event.root());}
            glib::Propagation::Stop
        }));
        handle.connect_button_release_event(glib::clone!(@weak self as frame => @default-return glib::Propagation::Proceed, move |_,event|{
            if event.button()==1 {frame.end();}
            glib::Propagation::Stop
        }));
        handle.connect_grab_broken_event(glib::clone!(@weak self as frame => @default-return glib::Propagation::Proceed, move |_,_|{
            frame.motion.take();
            frame.preview_snap(None);
            glib::Propagation::Proceed
        }));
        layer.add_overlay(&handle);
    }

    fn position(&self, child: &gtk::Widget) -> Option<gdk::Rectangle> {
        let r = self.area()?;
        let name = child.widget_name();
        let name = if name == "assistant-corner" {
            "frame-sw"
        } else {
            name.as_str()
        };
        let Some((_, x, y, _)) = GRIPS.iter().find(|g| g.0 == name) else {
            return Some(r.to_gdk());
        };
        let side = if *x != 0 && *y != 0 { CORNER } else { EDGE };
        let dim = |start: i32, size: i32, edge: i32| match edge {
            -1 => (start - 3, side),
            1 => (start + size - side + 3, side),
            _ => (start + CORNER - 3, size - 2 * CORNER + 6),
        };
        let (a, w) = dim(r.x, r.w, *x);
        let (b, h) = dim(r.y, r.h, *y);
        Some(gdk::Rectangle::new(a, b, w, h))
    }

    fn bind(self: &Rc<Self>, shell: &Rc<Shell>, surface: &gtk::Box) {
        let group = gio::SimpleActionGroup::new();
        let maximize = self.maximize.clone();
        maximize.connect_activate(glib::clone!(@weak self as frame=>move|_,_|{
            frame.motion.take();
            frame.preview_snap(None);
            let mut p=frame.placement.get();
            p.expanded = !p.expanded;
            if let (Some(shell), Some(tool), Some(room)) = (frame.shell.upgrade(), frame.surface.upgrade(), frame.room()) {
                shell.cancel_flight();
                tool.set_opacity(1.);
                if let (Some(from),Some(to)) = (frame.area(),frame.measure(p, room)) {
                    shell.resize_flight(&tool,from,to);
                }
            }
            frame.apply(p,true);
        }));
        group.add_action(&maximize);
        for name in [
            "move-start",
            "move",
            "move-end",
            "minimize",
            "close",
            "snap-left",
            "snap-right",
            "restore",
        ] {
            let tuple = <(f64, f64)>::static_variant_type();
            let ty = matches!(name, "move" | "move-start").then_some(tuple.as_ref());
            let action = gio::SimpleAction::new(name, ty);
            action.connect_activate(glib::clone!(@weak self as frame,@weak shell=>move |_,arg|{
                if !frame.surface.upgrade().is_some_and(|s|s.is_mapped()){return;}
                let point=arg.and_then(glib::Variant::get::<(f64,f64)>);
                match name {
                    "move-start"=> if let Some(p)=point {frame.begin(p,(0,0));},
                    "move"=>if let Some(p)=point{frame.drag(p);},
                    "move-end"=>frame.end(),
                    "minimize"=>shell.minimize_animated(),
                    "close" if shell.active_page()==Some(Page::Welcome) => shell.skip_welcome(),
                    "close"=>shell.close(),
                    _=>{
                        shell.cancel_flight();
                        let mut p=frame.placement.get();
                        p.expanded=false;
                        p.snapped=match name {"snap-left"=>Some(Side::Left),"snap-right"=>Some(Side::Right),_=>None};
                        frame.apply(p,true);
                    }
                }
            }));
            group.add_action(&action);
        }
        surface.insert_action_group("aster-frame", Some(&group));
    }
}

impl Shell {
    pub(super) fn frame_window(
        self: &Rc<Self>,
        layer: &gtk::Overlay,
        surface: &gtk::Box,
        spec: Spec,
    ) {
        let placement = load_placement(spec);
        let frame = Rc::new(Frame {
            spec,
            shell: Rc::downgrade(self),
            layer: layer.downgrade(),
            surface: surface.downgrade(),
            panel: Rc::downgrade(self.taskbar()),
            placement: Cell::new(placement),
            motion: Cell::default(),
            preview: Cell::default(),
            maximize: gio::SimpleAction::new_stateful(
                "maximize",
                None,
                &placement.expanded.to_variant(),
            ),
        });
        surface.style_context().add_class("aster-window");
        surface.connect_unmap(glib::clone!(@weak frame => move |tool| {
            tool.set_opacity(1.);
            if let Some(motion) = frame.motion.take() {
                frame.preview_snap(None);
                frame.apply(motion.before, false);
            }
        }));
        // Each GtkOverlay child has a private GDK parent window that
        // normally consumes clicks across its entire allocation. Restrict
        // that window to this frame, including its grips. Setting the whole
        // layer pass-through also loses the GTK 3 titlebar's input window.
        let shape = glib::clone!(@weak layer => move |tool:&gtk::Box| {
            let Some(parent) = layer.parent_window() else {return;};
            let Some((x,y)) = tool.translate_coordinates(&layer,0,0) else {return;};
            let r = cairo::RectangleInt::new(x - EDGE, y - EDGE,
                tool.allocated_width() + 2*EDGE, tool.allocated_height() + 2*EDGE);
            parent.input_shape_combine_region(&cairo::Region::create_rectangle(&r),0,0);
        });
        surface.connect_map(shape.clone());
        surface.connect_size_allocate(move |tool, _| shape(tool));
        frame.bind(self, surface);
        for (id, x, y, cursor) in GRIPS {
            frame.grip(layer, id, x, y, cursor);
        }
        layer.connect_get_child_position(move |_, child| frame.position(child));
    }

    // Only a user-initiated minimize gets an animation. An automatic switch
    // to a new tool, overview or session lock must retire old content now.
    fn minimize_animated(self: &Rc<Self>) {
        let surface = self.popup.borrow().as_ref().map(|p| p.surface.clone());
        if let Some(surface) = surface {
            self.taskbar()
                .restore_count(self.minimized.borrow().len() + 1);
            self.minimize_flight(&surface, false);
            self.stow();
        }
    }

    /// Keep a minimized form in memory only for this workspace. Unmapping
    /// invalidates file reviews exactly as closing would. The original taskbar
    /// icon, keyboard shortcut and restore menu all lead to the same view.
    pub(super) fn minimize(self: &Rc<Self>) {
        self.cancel_flight();
        self.stow();
    }

    fn stow(self: &Rc<Self>) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        if let Some(host) = &popup.host {
            popup.remember_focus(host);
            if popup.page == Page::Agents {
                self.agents.minimized(self.project().id);
            }
            host.iconify();
            self.background.borrow_mut().push(popup);
            self.taskbar().refresh();
            return;
        }
        popup.remember_focus(self.controls());
        if popup.page == Page::Settings {
            if let Some(browser) = self.settings_browser.borrow().upgrade() {
                browser.remember_input(self.controls(), &popup.surface);
            }
        }
        self.hide_hint();
        self.stage.remove(&popup.layer);
        self.minimized.borrow_mut().push(popup);
        self.uncover_preview();
        self.update_overlays();
        self.taskbar().restore_count(self.minimized.borrow().len());
        self.taskbar().refresh();
    }

    pub(crate) fn minimized_menu(self: &Rc<Self>, button: &gtk::Button) {
        let pages = self
            .minimized
            .borrow()
            .iter()
            .map(|v| v.page)
            .collect::<Vec<_>>();
        if let [only] = pages.as_slice() {
            self.show(*only);
            return;
        }
        let menu = gtk::Popover::new(Some(button));
        let list = ui::vbox(3);
        list.set_margin(5);
        for page in pages {
            let Some(spec) = page.frame() else { continue };
            let row = ui::button(crate::locale::tr(spec.title), "restore-task");
            row.connect_clicked(glib::clone!(@weak self as shell,@weak menu=>move |_|{
                menu.popdown();
                shell.show(page);
            }));
            list.add(&row);
        }
        menu.add(&list);
        menu.connect_hide(|popover| {
            glib::idle_add_local_once(
                glib::clone!(@weak popover => move || popover.set_relative_to(gtk::Widget::NONE)),
            );
        });
        menu.show_all();
        menu.popup();
    }

    pub(super) fn restore_tool(
        self: &Rc<Self>,
        page: Page,
        setting: settings::Destination,
    ) -> bool {
        let mut saved = self.minimized.borrow_mut();
        let Some(index) = saved
            .iter()
            .position(|v| v.page.frame().map(|f| f.key) == page.frame().map(|f| f.key))
        else {
            return false;
        };
        let popup = saved.remove(index);
        let count = saved.len();
        drop(saved);
        // A different widget editor needs new content. Settings deep links
        // can navigate in place, keeping a pending permissions draft.
        if popup.page != page {
            self.taskbar().restore_count(count);
            return false;
        }
        popup
            .previous
            .set(self.controls().focused_widget().as_ref());
        if page == Page::Settings {
            self.controls().set_focus(gtk::Widget::NONE);
            if let Some(target) = setting {
                if let Some(browser) = self.settings_browser.borrow().upgrade() {
                    browser.go(Some(target));
                }
            }
        }
        self.stage.add_overlay(&popup.layer);
        let layer = popup.layer.clone();
        let tool = popup.surface.clone();
        let focus = popup.focus.upgrade();
        self.popup.replace(Some(popup));
        // Content was already shown. Preserve intentionally hidden controls
        // (e.g. a canceled review) when reattaching this window.
        layer.show();
        self.update_overlays();
        self.minimize_flight(&tool, true);
        self.taskbar().restore_count(count);
        if page == Page::Settings {
            if let Some(browser) = self.settings_browser.borrow().upgrade() {
                browser.restore_input(self.controls());
            }
        } else if let Some(widget) = focus.filter(|w| w.is_mapped() && w.is_sensitive()) {
            super::stack::focus_control(&widget);
        } else {
            tool.child_focus(gtk::DirectionType::TabForward);
        }
        self.taskbar().refresh();
        true
    }

    pub(super) fn clear_minimized(&self) {
        self.cancel_flight();
        self.minimized.take();
        self.taskbar().restore_count(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_uses_the_allocated_width_and_respects_work_area() {
        let spec = Page::Settings.frame().unwrap();
        let room = Rect {
            x: 12,
            y: 12,
            w: 1256,
            h: 712,
        };
        let wide = Placement {
            width: 1120,
            height: 690,
            ..Placement::default()
        };
        // A translation at 125% can wrap into many lines beside a wide
        // sidebar when probed at 700px. The selected size still fits.
        let wraps = |width| if width < 900 { 820 } else { 350 };
        let fitted = wide.fit(spec, room, 630, wraps);
        assert_eq!((fitted.w, fitted.h), (1120, 690));
        assert_eq!((fitted.x, fitted.y), (80, 23));

        // Clamp to the widget minimum before measuring. Apply the page's
        // own height floor even when the content alone could be smaller.
        let small = Placement {
            width: 620,
            height: 330,
            ..wide
        };
        let fitted = small.fit(spec, room, 915, wraps);
        assert_eq!((fitted.w, fitted.h), (915, 450));
        let fitted = small.fit(spec, room, 540, wraps);
        assert_eq!((fitted.w, fitted.h), (700, room.h));

        // Also clamp when the entire host is smaller than both minima.
        let tiny = Rect {
            w: 550,
            h: 310,
            ..room
        };
        let fitted = wide.fit(spec, tiny, 915, |width| {
            assert_eq!(width, tiny.w);
            820
        });
        assert_eq!(fitted, tiny);
        let snap = Placement {
            snapped: Some(Side::Right),
            ..wide
        };
        let fitted = snap.fit(spec, room, 0, |_| panic!("tile has fixed height"));
        assert_eq!((fitted.w, fitted.h), (700, room.h));
        assert_eq!(fitted.x + fitted.w, room.x + room.w);
    }

    #[test]
    fn old_assistant_sizes_and_positions_fit_after_host_resizes() {
        let spec = Page::Assistant.frame().unwrap();
        let fit =
            |placement: Placement, w, h| placement.fit(spec, Rect { x: 12, y: 12, w, h }, 0, |_| 0);
        assert_eq!(
            fit(Placement::default(), 1000, 800),
            Rect {
                x: 492,
                y: 12,
                w: 520,
                h: 800
            }
        );
        // Configuration from the original Assistant has no snap state or
        // coordinates. Its missing position means anchored to the right.
        let mut saved: Placement =
            serde_json::from_str(r#"{"width":850,"height":570,"expanded":false}"#).unwrap();
        assert_eq!(
            fit(saved, 1200, 740),
            Rect {
                x: 362,
                y: 12,
                w: 850,
                h: 570
            }
        );
        saved.position = Some((i32::MAX, i32::MIN));
        assert_eq!(
            fit(saved, 700, 480),
            Rect {
                x: 192,
                y: 12,
                w: 520,
                h: 480
            }
        );
        assert_eq!(
            fit(saved, 1200, 740),
            Rect {
                x: 362,
                y: 12,
                w: 850,
                h: 570
            }
        );
        saved.expanded = true;
        assert_eq!(
            fit(saved, 1200, 740),
            Rect {
                x: 12,
                y: 12,
                w: 1200,
                h: 740
            }
        );
        saved.expanded = false;
        saved.snapped = Some(Side::Right);
        assert_eq!(
            fit(saved, 360, 250),
            Rect {
                x: 12,
                y: 12,
                w: 360,
                h: 250
            }
        );
    }
}
