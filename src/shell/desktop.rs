//! Pointer and keyboard menu for empty wallpaper. Keep the actual board
//! widget-only. All actions use the normal shell routes (including policy,
//! per-workspace selection and focus), never a string passed to a shell.

use super::*;
use crate::locale::tr;

#[derive(Clone, Copy)]
enum Choice {
    Tool(Page),
    Settings(&'static str),
    Files,
    Terminal,
}

struct Item(&'static str, &'static str, &'static str, Choice);

const MENU: &[Item] = &[
    Item("files", "Lumen", "aster-files", Choice::Files),
    Item("terminal", "Terminal", "aster-terminal", Choice::Terminal),
    Item(
        "projects",
        "Project Workspaces",
        "aster-projects",
        Choice::Tool(Page::Workspaces),
    ),
    Item(
        "widgets",
        "Widgets",
        crate::widgets::ICON,
        Choice::Tool(Page::Widgets(None)),
    ),
    Item(
        "wallpaper",
        "Wallpaper",
        "aster-wallpaper",
        Choice::Settings("wallpaper"),
    ),
    Item(
        "effects",
        "Desktop Effects",
        "aster-effects",
        Choice::Settings("effects"),
    ),
    Item(
        "settings",
        "Aster Settings",
        "aster-settings",
        Choice::Tool(Page::Settings),
    ),
    Item(
        "guide",
        "Aster User Guide",
        "aster-user-guide",
        Choice::Tool(Page::Guide(crate::shell::GuideOrigin::Desktop)),
    ),
];

impl Shell {
    pub(super) fn desktop_menu(self: &Rc<Self>) -> gtk::Widget {
        let rows = ui::vbox(2);
        rows.set_widget_name("desktop-menu");
        if let Some(access) = rows.accessible() {
            access.set_role(gtk::atk::Role::Menu);
            access.set_name(tr("Desktop Menu"));
        }
        let buttons: Vec<_> = MENU.iter().map(|_| gtk::Button::new()).collect();
        let keys: Rc<Vec<_>> = Rc::new(buttons.iter().map(|b| b.downgrade()).collect());
        for (i, Item(id, label, icon, choice)) in MENU.iter().enumerate() {
            if matches!(i, 3 | 6) {
                rows.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            let button = &buttons[i];
            button.set_widget_name(&format!("desktop-menu-{id}"));
            button.set_focus_on_click(false);
            ui::accessible_name(button, tr(label));
            if let Some(access) = button.accessible() {
                access.set_role(gtk::atk::Role::MenuItem);
            }
            let row = ui::hbox(12);
            row.add(&ui::icon(icon, 18));
            row.pack_start(&ui::label(tr(label), "desktop-menu-label"), true, true, 0);
            if *id == "guide" {
                row.add(&ui::label("F1", "muted"));
            }
            button.add(&row);
            let choice = *choice;
            button.connect_clicked(glib::clone!(@weak self as shell => move |button| {
                if !shell.in_front(button) { return; }
                match choice {
                    Choice::Tool(page) => shell.show(page),
                    Choice::Settings(id) => shell.show_setting(id),
                    Choice::Files => shell.files(),
                    Choice::Terminal => shell.terminal(),
                }
            }));
            let targets = keys.clone();
            button.connect_key_press_event(move |_, event| {
                let next = match event.keyval() {
                    key::Up => (i + targets.len() - 1) % targets.len(),
                    key::Down => (i + 1) % targets.len(),
                    key::Home => 0,
                    key::End => targets.len() - 1,
                    _ => return glib::Propagation::Proceed,
                };
                if let Some(button) = targets[next].upgrade() {
                    button.grab_focus();
                }
                glib::Propagation::Stop
            });
            rows.add(button);
        }
        let scroll = ui::scroller();
        scroll.set_propagate_natural_height(true);
        scroll.set_propagate_natural_width(true);
        scroll.set_can_focus(false);
        scroll.add(&rows);
        scroll.upcast()
    }

    pub(super) fn anchor_desktop_menu(&self, layer: &gtk::Overlay, x: i32, y: i32) {
        let bar = Rc::downgrade(self.taskbar());
        layer.connect_get_child_position(move |host, child| {
            let bar = bar.upgrade()?;
            let w = host.allocated_width();
            let h = host.allocated_height();
            let top = 8 + if bar.top() { bar.height() } else { 0 };
            let bottom = h - 8 - if bar.top() { 0 } else { bar.height() };
            if w < 100 || bottom - top < 100 {
                return None;
            }
            let width = child.preferred_width().1.max(235).min(w - 16);
            let height = child.preferred_height_for_width(width).1.min(bottom - top);
            // Open towards the roomier side when clicked near an edge.
            let left = if x + width + 8 > w { x - width } else { x };
            let upper = if y + height > bottom { y - height } else { y };
            Some(gdk::Rectangle::new(
                left.clamp(8, w - 8 - width),
                upper.clamp(top, bottom - height),
                width,
                height,
            ))
        });
    }
}
