//! The assistant is part of the overlay, not an xdg_toplevel. Keep its
//! position under shell control and resize in the overlay's logical pixels.
//! Both backends share these bounds and the native GTK mouse grab.
use super::Assistant;
use crate::{config, panel::Panel, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc};

const GAP: i32 = 12;
const EDGE: i32 = 12;
const CORNER: i32 = 22;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Size {
    width: i32,
    // Zero means follow the available height, including after a resize.
    height: i32,
    expanded: bool,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: 520,
            height: 0,
            expanded: false,
        }
    }
}

impl Size {
    /// Clamp only the displayed size. Temporarily shrinking the outer
    /// compositor window should not destroy a user's preferred dimensions.
    fn bounds(self, available: (i32, i32), minimum: (i32, i32)) -> (i32, i32) {
        let (w, h) = available;
        let (min_w, min_h) = minimum;
        let width = if self.expanded { w } else { self.width };
        let height = if self.expanded || self.height == 0 {
            h
        } else {
            self.height
        };
        (
            width.clamp(min_w, w.max(min_w)),
            height.clamp(min_h, h.max(min_h)),
        )
    }

    fn save(self) {
        if let Err(error) = config::save("assistant-window", &self) {
            eprintln!("Could not save assistant size: {error}");
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Left,
    Bottom,
    Corner,
}

impl Grip {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "assistant-left",
            Self::Bottom => "assistant-bottom",
            Self::Corner => "assistant-corner",
        }
    }

    fn cursor(self) -> &'static str {
        match self {
            Self::Left => "ew-resize",
            Self::Bottom => "ns-resize",
            Self::Corner => "nesw-resize",
        }
    }
}

impl Assistant {
    pub fn frame(&self, layer: &gtk::Overlay, surface: &gtk::Box, panel: &Rc<Panel>) {
        let chat = self.chat();
        let bar = Rc::downgrade(panel);
        // The surface, its edge targets and its corner use the same measured
        // rectangle. Even a tall taskbar at the top stays completely usable.
        layer.connect_get_child_position(
            glib::clone!(@weak chat, @weak surface => @default-return None, move |host, child| {
                let bar = bar.upgrade()?;
                let top = GAP + if bar.top() { bar.height() } else { 0 };
                let w = host.allocated_width() - 2 * GAP;
                let h = host.allocated_height() - 2 * GAP - bar.height();
                let min_width = surface.preferred_width().0.max(420);
                let min_height = surface.preferred_height_for_width(min_width).0.max(424);
                let (width,height) = chat.size.get().bounds((w,h), (min_width,min_height));
                let x = (host.allocated_width() - GAP - width).max(GAP);
                let rect = match child.widget_name().as_str() {
                    "assistant-left" => (x, top + 16, EDGE, height - CORNER - 16),
                    "assistant-bottom" => (x+CORNER,top+height-EDGE,width-CORNER-16, EDGE),
                    "assistant-corner" => (x, top+height-CORNER, CORNER, CORNER),
                    _ => (x, top, width, height),
                };
                Some(gdk::Rectangle::new(rect.0,rect.1,rect.2,rect.3))
            }),
        );
        for grip in [Grip::Left, Grip::Bottom, Grip::Corner] {
            self.grip(layer, surface, grip);
        }
    }

    fn grip(&self, layer: &gtk::Overlay, surface: &gtk::Box, grip: Grip) {
        let chat = self.chat();
        let handle = gtk::EventBox::new();
        handle.set_widget_name(grip.name());
        handle.style_context().add_class("resize-grip");
        handle.set_tooltip_text(Some("Drag to resize the assistant"));
        handle.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        handle.connect_realize(move |handle| {
            if let Some(window) = handle.window() {
                window
                    .set_cursor(gdk::Cursor::from_name(&handle.display(), grip.cursor()).as_ref());
            }
        });
        handle.connect_draw(move |handle, cr| {
            let (w, h) = (
                handle.allocated_width() as f64,
                handle.allocated_height() as f64,
            );
            let hovered = handle.state_flags().contains(gtk::StateFlags::PRELIGHT);
            cr.set_source_rgba(0.8, 0.83, 0.92, if hovered { 0.9 } else { 0.4 });
            cr.set_line_width(2.);
            cr.set_line_cap(cairo::LineCap::Round);
            match grip {
                Grip::Left => {
                    cr.move_to(6., h / 2. - 15.);
                    cr.line_to(6., h / 2. + 15.);
                }
                Grip::Bottom => {
                    cr.move_to(w / 2. - 15., 6.);
                    cr.line_to(w / 2. + 15., 6.);
                }
                Grip::Corner => {
                    for offset in [0., 5.] {
                        cr.move_to(7. + offset, h - 13.);
                        cr.line_to(13., h - 7. - offset);
                    }
                }
            }
            let _ = cr.stroke();
            glib::Propagation::Proceed
        });
        // Use root coordinates. Measuring relative to a moving left edge
        // makes each update subtract the previous delta a second time.
        let start = Rc::new(Cell::new(None));
        handle.connect_button_press_event(glib::clone!(@strong start, @weak surface => @default-return glib::Propagation::Proceed, move |_,event| {
            if event.button() != 1 {return glib::Propagation::Proceed;}
            start.set(Some((event.root(), surface.allocated_width(),surface.allocated_height())));
            glib::Propagation::Stop
        }));
        handle.connect_motion_notify_event(glib::clone!(@strong start, @weak chat, @weak surface, @weak layer => @default-return glib::Propagation::Proceed, move |_,event| {
            let Some(((sx,sy),width,height)) = start.get() else {return glib::Propagation::Proceed};
            let (px,py) = event.root();
            let mut size = chat.size.get();
            if grip != Grip::Bottom {
                size.width = (width + (sx-px).round() as i32).clamp(420, (layer.allocated_width()-2*GAP).max(420));
            } else if size.expanded {
                size.width = width;
            }
            if grip != Grip::Left {
                size.height = (height + (py-sy).round() as i32).clamp(424,layer.allocated_height().max(424));
            } else if size.expanded {
                size.height = 0;
            }
            size.expanded = false;
            chat.size.set(size);
            chat.sync_expand_button();
            surface.queue_resize();
            glib::Propagation::Stop
        }));
        handle.connect_button_release_event(glib::clone!(@strong start, @weak chat => @default-return glib::Propagation::Proceed, move |_,event| {
            if event.button() == 1 && start.take().is_some() { chat.size.get().save(); }
            glib::Propagation::Stop
        }));
        handle.connect_grab_broken_event(move |_, _| {
            start.take();
            glib::Propagation::Proceed
        });
        layer.add_overlay(&handle);
    }
}

impl super::Chat {
    pub(super) fn expand_button(self: &Rc<Self>) -> gtk::Button {
        let button = gtk::Button::new();
        button.style_context().add_class("icon-button");
        self.expand.set(Some(&button));
        self.sync_expand_button();
        button.connect_clicked(glib::clone!(@weak self as chat => move |button| {
            let mut size = chat.size.get();
            size.expanded = !size.expanded;
            chat.size.set(size);
            size.save();
            chat.sync_expand_button();
            button.queue_resize();
        }));
        button
    }

    fn sync_expand_button(&self) {
        let Some(button) = self.expand.upgrade() else {
            return;
        };
        let (name, hint) = if self.size.get().expanded {
            ("window-restore-symbolic", "Restore assistant size")
        } else {
            ("window-maximize-symbolic", "Expand assistant")
        };
        if button.tooltip_text().as_deref() == Some(hint) {
            return;
        }
        button.set_tooltip_text(Some(hint));
        if let Some(old) = button.child() {
            button.remove(&old);
        }
        button.add(&ui::icon(name, 16));
        button.show_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remembered_size_tracks_usable_area() {
        let mut size = Size::default();
        let bounds = |s: Size, w, h| s.bounds((w, h), (420, 424));
        assert_eq!(bounds(size, 1000, 800), (520, 800));
        size.width = 850;
        size.height = 570;
        assert_eq!(bounds(size, 700, 480), (700, 480));
        assert_eq!(bounds(size, 1200, 740), (850, 570));
        size.expanded = true;
        assert_eq!(bounds(size, 1200, 740), (1200, 740));
    }
}
