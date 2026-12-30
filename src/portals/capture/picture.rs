//! A movable, read-only monitor for a window or a selected region. It
//! belongs to the active Print job, so revoking captures also closes it.
mod layout;

use super::{
    super::live::{Feed, Region, View},
    *,
};
use crate::nested;
use gdk::{keys::constants as key, ModifierType};
use glib::Propagation::{Proceed, Stop};
use layout::{Layout, Rect, EDGE, NO_ROOM};

const UNAVAILABLE: &str = "A floating view is unavailable on this display.";
const HELP: &str = "Drag or use arrows to move. Use + or − to resize, P to pause and Esc to close.";

#[derive(Debug, PartialEq)]
enum Action {
    Close,
    Pause,
    Zoom(bool),
    Move(i32, i32),
}

fn shortcut(key: gdk::keys::Key, modifiers: ModifierType) -> Option<Action> {
    let plain = modifiers.is_empty();
    let ctrl = modifiers == ModifierType::CONTROL_MASK;
    let shift = modifiers == ModifierType::SHIFT_MASK;
    let step = if ctrl { 128 } else { 20 };
    Some(match key {
        key::Escape if plain => Action::Close,
        key::plus | key::equal if plain || shift => Action::Zoom(true),
        key::KP_Add if plain => Action::Zoom(true),
        key::minus | key::KP_Subtract if plain => Action::Zoom(false),
        key::p | key::P if plain => Action::Pause,
        key::Left if plain || ctrl => Action::Move(-step, 0),
        key::Right if plain || ctrl => Action::Move(step, 0),
        key::Up if plain || ctrl => Action::Move(0, -step),
        key::Down if plain || ctrl => Action::Move(0, step),
        _ => return None,
    })
}

pub(super) struct Picture {
    pub window: gtk::Window,
    feed: Rc<Feed>,
    tool: Weak<Tool>,
    monitor: gdk::Monitor,
    layout: Layout,
    position: Cell<Rect>,
    aspect: Cell<(i32, i32)>,
    smaller: gtk::Button,
    larger: gtk::Button,
    pause: gtk::Button,
    status: gtk::Label,
    changes: Option<(gdk::Screen, glib::SignalHandlerId)>,
}

impl Picture {
    pub(super) fn show(
        tool: &Rc<Tool>,
        source: String,
        region: Option<Region>,
    ) -> Result<Rc<Self>, &'static str> {
        let screen = gdk::Screen::default().ok_or(UNAVAILABLE)?;
        let display = screen.display();
        let preferred = nested::panel_monitor()
            .or_else(|| display.primary_monitor())
            .or_else(|| display.monitor(0))
            .ok_or(UNAVAILABLE)?;
        // Only output captures can contain this separate layer surface.
        // Resolve the connector freshly, without relying on monitor order.
        let blocked = if let Some(id) = source.strip_prefix("display:") {
            let (_, name) = id.split_once(':').ok_or(UNAVAILABLE)?;
            let monitor = (0..display.n_monitors())
                .find(|&i| crate::displays::connector(i).as_deref() == Some(name))
                .and_then(|i| display.monitor(i))
                .ok_or(UNAVAILABLE)?;
            Some((monitor, region.ok_or(NO_ROOM)?))
        } else {
            None
        };
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_widget_name("capture-floating-view");
        let title = tr("Picture-in-Picture");
        window.set_title(title);
        ui::accessible_name(&window, title);
        window.set_skip_taskbar_hint(true);
        window.set_resizable(false);
        window.set_default_size(1, 1);
        if !nested::floating(&window, c"aster-picture-in-picture", true) {
            window.close();
            return Err(UNAVAILABLE);
        }

        let body = ui::vbox(0);
        let header = ui::hbox(2);
        header.style_context().add_class("picture-header");
        let handle = gtk::EventBox::new();
        let status = ui::label(title, "picture-title");
        status.set_ellipsize(pango::EllipsizeMode::End);
        status.set_single_line_mode(true);
        status.set_max_width_chars(1);
        handle.add(&status);
        header.pack_start(&handle, true, true, 0);
        let action = |name: &str, icon: &str, hint: &'static str| {
            let button = ui::icon_button(icon, tr(hint));
            button.set_widget_name(name);
            button.set_focus_on_click(false);
            header.add(&button);
            button
        };
        let pause = action(
            "picture-pause",
            "media-playback-pause-symbolic",
            "Pause Live View (P)",
        );
        let smaller = action("picture-smaller", "zoom-out-symbolic", "Smaller View (−)");
        let larger = action("picture-larger", "zoom-in-symbolic", "Larger View (+)");
        let close = action(
            "picture-close",
            "window-close-symbolic",
            "Close Picture-in-Picture (Esc)",
        );
        body.add(&header);
        let feed = Feed::new();
        feed.canvas.set_widget_name("picture-canvas");
        feed.canvas.set_can_focus(true);
        ui::accessible_name(&feed.canvas, title);
        body.add(&feed.canvas);
        window.add(&body);
        body.show_all();

        let metrics = (header.preferred_width().0, header.preferred_height().1);
        let aspect = region
            .map(|((_, _, w, h), _)| (w as i32, h as i32))
            .unwrap_or((16, 9));
        let placement = std::iter::once(preferred)
            .chain((0..display.n_monitors()).filter_map(|i| display.monitor(i)))
            .find_map(|monitor| {
                let geometry = monitor.geometry();
                let size = (geometry.width(), geometry.height());
                let excluded = blocked
                    .as_ref()
                    .filter(|(target, _)| *target == monitor)
                    .map(|(_, crop)| Layout::reserved(size, *crop));
                let layout = Layout {
                    size,
                    header: metrics,
                    excluded,
                };
                let width = (size.0 / 4).clamp(316, 468);
                let target = layout.fit(
                    size.0 - width - 22,
                    size.1 - width * aspect.1 / aspect.0.max(1) - metrics.1 - 82,
                    width,
                    aspect,
                )?;
                Some((monitor, layout, target))
            });
        let Some((monitor, layout, target)) = placement else {
            window.close();
            return Err(NO_ROOM);
        };
        let changed = screen.connect_monitors_changed(glib::clone!(@weak tool => move |_| {
            if tool.phase.get() == Phase::Picture {
                tool.complete(tr("The display layout changed. Select the source again.").into());
            }
        }));
        let view = Rc::new(Self {
            window,
            feed,
            tool: Rc::downgrade(tool),
            monitor,
            layout,
            position: Cell::new(target),
            aspect: Cell::new(aspect),
            smaller,
            larger,
            pause,
            status,
            changes: Some((screen, changed)),
        });
        view.controls(&handle, &close);
        view.apply(target);
        view.window.show();
        view.feed.canvas.grab_focus();
        view.feed.run(
            source,
            View::Picture(region),
            glib::clone!(@weak view => move |result| view.frame_changed(result)),
        );
        Ok(view)
    }

    fn frame_changed(&self, result: Result<(i32, i32), &'static str>) {
        match result {
            Ok(size) => {
                self.aspect.set(size);
                self.resize(self.position.get().w);
            }
            Err(message) => {
                if let Some(tool) = self
                    .tool
                    .upgrade()
                    .filter(|t| t.phase.get() == Phase::Picture)
                {
                    tool.complete(tr(message).into());
                }
            }
        }
    }

    fn controls(self: &Rc<Self>, handle: &gtk::EventBox, close: &gtk::Button) {
        self.drag(&self.feed.canvas);
        self.drag(handle);
        let mut help = tr(HELP).to_owned();
        if self.layout.excluded.is_some() {
            help.push('\n');
            help.push_str(tr(
                "At the edge of the selected area, press the arrow again to cross if there’s room.",
            ));
        }
        handle.set_tooltip_text(Some(&help));
        if let Some(info) = self.feed.canvas.accessible() {
            info.set_description(&help);
        }
        close.connect_clicked(glib::clone!(@weak self as view => move |_|view.close()));
        self.pause
            .connect_clicked(glib::clone!(@weak self as view => move |_|view.toggle_pause()));
        self.smaller
            .connect_clicked(glib::clone!(@weak self as view => move |_|view.zoom(false)));
        self.larger
            .connect_clicked(glib::clone!(@weak self as view => move |_|view.zoom(true)));
        self.window.connect_delete_event(
            glib::clone!(@weak self as view => @default-return Proceed,move |_,_|{
                view.close();
                Stop
            }),
        );
        self.window.connect_key_press_event(
            glib::clone!(@weak self as view => @default-return Proceed, move |_, event| {
                let mods = event.state() & (gtk::accelerator_get_default_mod_mask() | ModifierType::MOD4_MASK);
                match shortcut(event.keyval(), mods) {
                    Some(Action::Close) => view.close(),
                    Some(Action::Pause) => view.toggle_pause(),
                    Some(Action::Zoom(larger)) => view.zoom(larger),
                    Some(Action::Move(dx, dy)) => {
                        if let Some(next) = view.layout.arrow(view.position.get(), dx, dy) {
                            view.move_to(next);
                        }
                    }
                    None => return Proceed,
                }
                Stop
            }),
        );
    }

    fn drag(self: &Rc<Self>, target: &impl IsA<gtk::Widget>) {
        let target = target.as_ref();
        target.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON1_MOTION_MASK);
        target.connect_realize(|widget| {
            if let Some(win) = widget.window() {
                win.set_cursor(gdk::Cursor::from_name(&win.display(), "move").as_ref());
            }
        });
        let hold = Rc::new(Cell::new((0., 0.)));
        target.connect_button_press_event(
            glib::clone!(@weak self as view, @strong hold => @default-return Proceed, move |_,event| {
                if event.button() != 1 { return Proceed; }
                view.feed.canvas.grab_focus();
                hold.set(event.position());
                Stop
            }),
        );
        target.connect_motion_notify_event(
            glib::clone!(@weak self as view => @default-return Proceed, move |_, event| {
                if !event.state().contains(ModifierType::BUTTON1_MASK) { return Proceed; }
                let (x, y) = event.position();
                let (start_x, start_y) = hold.get();
                view.shift((x - start_x).round() as i32, (y - start_y).round() as i32);
                Stop
            }),
        );
    }

    fn close(&self) {
        if let Some(tool) = self.tool.upgrade() {
            tool.stop();
        }
    }
    fn toggle_pause(&self) {
        let paused = !self.feed.paused.get();
        self.feed.paused.set(paused);
        let (icon, hint, status) = if paused {
            (
                "media-playback-start-symbolic",
                "Resume Live View (P)",
                "Paused",
            )
        } else {
            (
                "media-playback-pause-symbolic",
                "Pause Live View (P)",
                "Picture-in-Picture",
            )
        };
        self.status.set_text(tr(status));
        self.pause.set_tooltip_text(Some(tr(hint)));
        ui::accessible_name(&self.pause, tr(hint));
        if let Some(image) = self
            .pause
            .child()
            .and_then(|child| child.downcast::<gtk::Image>().ok())
        {
            image.set_from_icon_name(Some(icon), gtk::IconSize::Button);
        }
    }

    fn shift(&self, dx: i32, dy: i32) {
        let p = self.position.get();
        if let Some(next) = self.layout.place(Rect {
            x: p.x + dx,
            y: p.y + dy,
            ..p
        }) {
            self.move_to(next);
        }
    }
    fn move_to(&self, p: Rect) {
        self.position.set(p);
        nested::position_float(&self.window, &self.monitor, false, false, p.x, p.y);
    }

    fn zoom(&self, larger: bool) {
        let w = self.position.get().w;
        self.resize(if larger { w * 5 / 4 } else { w * 4 / 5 });
    }

    fn resize(&self, width: i32) {
        let p = self.position.get();
        let (x, y) = self.layout.size;
        // Preserve the nearest corner when the view grows or shrinks.
        if let Some(mut next) = self.layout.fit(p.x, p.y, width, self.aspect.get()) {
            if p.x + p.w / 2 > x / 2 {
                next.x = p.x + p.w - next.w;
            }
            if p.y + p.h / 2 > y / 2 {
                next.y = p.y + p.h - next.h;
            }
            if let Some(next) = self.layout.place(next) {
                self.apply(next);
            }
        }
    }
    fn apply(&self, p: Rect) {
        self.feed
            .canvas
            .set_size_request(p.w, p.h - self.layout.header.1);
        self.window.resize(p.w, p.h);
        self.move_to(p);
        self.smaller
            .set_sensitive(p.w > self.layout.header.0.max(196));
        self.larger.set_sensitive(
            p.w < (self.layout.size.0 - 2 * EDGE).min(1280)
                && self
                    .layout
                    .fit(p.x, p.y, p.w * 5 / 4, self.aspect.get())
                    .is_some_and(|fit| fit.w > p.w),
        );
    }
}

#[test]
fn picture_shortcuts_leave_desktop_combinations_alone() {
    let ctrl = ModifierType::CONTROL_MASK;
    let shift = ModifierType::SHIFT_MASK;
    assert_eq!(shortcut(key::P, ctrl | shift), None);
    assert_eq!(shortcut(key::P, ModifierType::MOD4_MASK), None);
    assert_eq!(shortcut(key::plus, ctrl), None);
    assert_eq!(shortcut(key::Left, ModifierType::MOD1_MASK), None);
    assert_eq!(shortcut(key::p, ModifierType::empty()), Some(Action::Pause));
    assert_eq!(shortcut(key::plus, shift), Some(Action::Zoom(true)));
    assert_eq!(shortcut(key::Left, ctrl), Some(Action::Move(-128, 0)));
    assert_eq!(shortcut(key::Down, ctrl), Some(Action::Move(0, 128)));
    assert_eq!(
        shortcut(key::Right, ModifierType::empty()),
        Some(Action::Move(20, 0))
    );
}

impl Drop for Picture {
    fn drop(&mut self) {
        if let Some((screen, handler)) = self.changes.take() {
            screen.disconnect(handler);
        }
        self.window.hide();
        let window = self.window.clone();
        glib::idle_add_local_once(move || window.close());
    }
}

#[cfg(test)]
impl Picture {
    pub(super) fn center(&self) -> Option<[u8; 3]> {
        self.feed.center()
    }
    pub(super) fn rect(&self) -> (i32, i32, i32, i32) {
        let p = self.position.get();
        (p.x, p.y, p.w, p.h)
    }
}
