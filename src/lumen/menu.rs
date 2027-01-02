//! GTK 3 paints these popovers inside the owning Lumen window. Work out
//! the available space in *that window*, including scrolled file views.
//! A large monitor says nothing about the space under the pointer.
use super::{actions::Action, tools::Tool, Browser};
use crate::{launcher::actions as menus, ui};
use gdk::{keys::constants as key, ModifierType as Mod, Rectangle};
use gtk::{prelude::*, PositionType as Side};

/// Leave room for client-side window shadows, the arrow and the frame.
const EDGE: i32 = 22;
const CHROME: i32 = 42;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Context,
    Commands,
    Options,
    Device,
}

pub(super) fn context(anchor: &gtk::Widget, point: Option<(i32, i32)>) -> gtk::Popover {
    let popup = menus::popup(anchor, anchor);
    let (w, h) = (anchor.allocated_width(), anchor.allocated_height());
    let center = (w / 2, h / 2);
    let (x, y) = if let Some(grid) = anchor.downcast_ref::<gtk::IconView>() {
        if let Some((x, y)) = point {
            // Button events use bin coordinates. GtkPopover expects widget
            // coordinates even when the scroll adjustment is nonzero.
            let (dx, dy) = grid.convert_widget_to_bin_window_coords(0, 0);
            (x - dx, y - dy)
        } else {
            let cursor = grid
                .tooltip_context(&mut 0, &mut 0, true)
                .map(|(_, path, _)| path)
                .filter(|p| grid.path_is_selected(p));
            cursor
                .or_else(|| grid.selected_items().into_iter().next())
                .and_then(|p| grid.cell_rect(&p, gtk::CellRenderer::NONE))
                .map(|r| (r.x() + r.width() / 2, r.y() + r.height() / 2))
                .unwrap_or(center)
        }
    } else if let Some(table) = anchor.downcast_ref::<gtk::TreeView>() {
        if let Some((x, y)) = point {
            table.convert_bin_window_to_widget_coords(x, y)
        } else {
            let selection = table.selection();
            let cursor = table.cursor().0.filter(|p| selection.path_is_selected(p));
            cursor
                .or_else(|| {
                    table
                        .model()
                        .and_then(|_| selection.selected_rows().0.into_iter().next())
                })
                .map(|p| {
                    let r = table.background_area(Some(&p), gtk::TreeViewColumn::NONE);
                    table.convert_bin_window_to_widget_coords(
                        (w / 3).min(200),
                        r.y() + r.height() / 2,
                    )
                })
                .unwrap_or(center)
        }
    } else {
        point.unwrap_or(center)
    };
    let x = x.clamp(0, (w - 1).max(0));
    let y = y.clamp(0, (h - 1).max(0));
    popup.set_pointing_to(&Rectangle::new(x, y, 1, 1));
    popup
}

struct Space {
    above: i32,
    below: i32,
    left: i32,
    right: i32,
    height: i32,
}

impl Space {
    fn around(menu: &gtk::Popover, window: &gtk::Window) -> Option<Self> {
        let anchor = menu.relative_to()?;
        let rect = menu.pointing_to()?;
        let (x, y) = anchor.translate_coordinates(window, rect.x(), rect.y())?;
        let (w, h) = (window.allocated_width(), window.allocated_height());
        Some(Self {
            above: y - EDGE,
            below: h - (y + rect.height()) - EDGE,
            left: x - EDGE,
            right: w - (x + rect.width()) - EDGE,
            height: h - 2 * EDGE,
        })
    }

    fn place(&self, kind: Kind, width: i32, height: i32) -> (Side, i32) {
        let side = if self.right >= self.left {
            (Side::Right, self.right)
        } else {
            (Side::Left, self.left)
        };
        let across = side.1 >= width + CHROME;
        let down = (Side::Bottom, self.below);
        let up = (Side::Top, self.above);
        let best = if self.above > self.below { up } else { down };
        // Toolbars open down. At the bottom of a pane the menu opens up.
        // Near the middle, a side placement often fits every command.
        if matches!(kind, Kind::Device) && across {
            (side.0, self.height)
        } else if !matches!(kind, Kind::Context) && down.1 >= height + CHROME {
            down
        } else if best.1 >= height + CHROME || !across {
            best
        } else {
            (side.0, self.height)
        }
    }
}

impl Browser {
    pub(super) fn present_menu(&self, menu: &gtk::Popover, body: &gtk::Box, kind: Kind) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some(space) = Space::around(menu, &window) else {
            return;
        };
        if let Some(previous) = self.frame.popup.upgrade().filter(|p| p != menu) {
            previous.popdown();
        }
        menu.set_constrain_to(gtk::PopoverConstraint::Window);
        menu.style_context().add_class("lumen-popover");
        body.show_all();
        let base = match kind {
            Kind::Context | Kind::Commands => 278,
            Kind::Device => 212,
            Kind::Options => 316,
        };
        let width = body
            .preferred_width()
            .1
            .max(base)
            .min((window.allocated_width() - 2 * EDGE - CHROME).clamp(160, 426));
        let natural = body.preferred_height_for_width(width).1;
        let (side, room) = space.place(kind, width, natural);
        menu.set_position(side);
        let frame = ui::menu_scroll(body, room - (CHROME - 32));
        frame.set_width_request(width);
        frame.set_max_content_width((window.allocated_width() - 2 * EDGE - CHROME).clamp(160, 426));
        frame.set_margin(5);
        menu.add(&frame);
        frame.show_all();
        if !matches!(kind, Kind::Options) {
            bind_navigation(body, &frame);
        }
        self.frame.popup.set(Some(menu));
        menu.popup();
    }
}

/// Use native buttons and check boxes. Headings,
/// separators and disabled actions have no stops in keyboard navigation.
fn bind_navigation(body: &gtk::Box, frame: &gtk::ScrolledWindow) {
    // Intercept before GtkScrolledWindow's default Home/End/Page bindings
    // scroll the viewport independently of the focused command.
    let body = body.downgrade();
    frame.connect_key_press_event(move |frame, event| {
        let Some(body) = body.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let key = event.keyval();
        if !frame.is_mapped()
            || event
                .state()
                .intersects(Mod::CONTROL_MASK | Mod::MOD1_MASK | Mod::SUPER_MASK | Mod::SHIFT_MASK)
            || !matches!(
                key,
                key::Up | key::Down | key::Home | key::End | key::Page_Up | key::Page_Down
            )
        {
            return glib::Propagation::Proceed;
        }
        let items: Vec<_> = body
            .children()
            .into_iter()
            .filter(|w| w.can_focus() && w.is_sensitive() && w.is_mapped())
            .collect();
        let n = items.len();
        if n == 0 {
            return glib::Propagation::Proceed;
        }
        let index = items.iter().position(|i| i.is_focus());
        let i = match key {
            key::End => n - 1,
            key::Up => index.map_or(n - 1, |i| (i + n - 1) % n),
            key::Down => index.map_or(0, |i| (i + 1) % n),
            key::Page_Down | key::Page_Up => {
                let current = index.unwrap_or(0);
                let y = |i: usize| items[i].allocation().y();
                let distance =
                    (frame.allocated_height() - items[current].allocated_height()).max(1);
                if key == key::Page_Down {
                    (current + 1..n)
                        .find(|&i| y(i) - y(current) >= distance)
                        .unwrap_or(n - 1)
                } else {
                    (0..current)
                        .rev()
                        .find(|&i| y(current) - y(i) >= distance)
                        .unwrap_or(0)
                }
            }
            _ => 0,
        };
        let target = &items[i];
        target.grab_focus();
        if let Some((_, y)) = target.translate_coordinates(&body, 0, 0) {
            frame
                .vadjustment()
                .clamp_page(y as f64, (y + target.allocated_height()) as f64);
        }
        glib::Propagation::Stop
    });
}

pub(super) fn style(button: &gtk::Button, action: Action) {
    use Action::*;
    if matches!(action, Trash | EmptyBin) {
        button.style_context().add_class("lumen-destructive");
    }
    let shortcut = match action {
        Copy => "Ctrl+C",
        Cut => "Ctrl+X",
        CopyPath => "Ctrl+Shift+C",
        Paste => "Ctrl+V",
        NewFolder => "Ctrl+Shift+N",
        NewFile => "Ctrl+Shift+F",
        Rename | Extra(Tool::Batch) => "F2",
        EditLocation => "Ctrl+L",
        Bookmark => "Ctrl+D",
        Preview => "F4",
        Sidebar => "F9",
        Hidden => "Ctrl+H",
        Help => "F1",
        FileTools => "F8",
        Extra(Tool::Split) => "F3",
        Extra(Tool::Switch) => "F6",
        Extra(Tool::Server) => "Ctrl+K",
        Extra(Tool::Transfers) => "Ctrl+J",
        Extra(Tool::Add) => "Ctrl+Shift+A",
        Extra(Tool::Tags) => "Ctrl+Shift+T",
        Extra(Tool::Shelf) => "Ctrl+Shift+S",
        _ => return,
    };
    if let Some(row) = button
        .child()
        .and_then(|child| child.downcast::<gtk::Box>().ok())
    {
        let keys = ui::label(shortcut, "lumen-shortcut");
        keys.set_xalign(1.);
        row.pack_end(&keys, false, false, 0);
    }
}
