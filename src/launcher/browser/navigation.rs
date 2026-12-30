//! Start's view switcher shares a row with a breadcrumb when a folder
//! is open. This keeps the search field and pager at the same height.

use super::{mark, Browser, Folder, Hit, View};
use crate::{locale::tr, ui};
use gdk::{keys::constants as key, ModifierType};
use glib::clone;
use gtk::prelude::*;
use std::rc::Rc;

pub(super) struct Navigation {
    stack: gtk::Stack,
    tabs: [gtk::RadioButton; 4],
    back: gtk::Button,
    title: gtk::Label,
}

impl Navigation {
    pub fn new() -> Self {
        let stack = gtk::Stack::new();
        stack.set_homogeneous(false);
        let views = ui::hbox(2);
        let tabs = View::VIEWS.map(|view| {
            let button = gtk::RadioButton::with_label(tr(view.label()));
            button.set_mode(false);
            button.set_focus_on_click(false);
            button.set_tooltip_text(Some(view.hint()));
            if let Some(accessible) = button.accessible() {
                accessible.set_description(view.hint());
            }
            button.style_context().add_class("launch-tab");
            button.style_context().add_class("launch-view");
            views.add(&button);
            button
        });
        for tab in &tabs[1..] {
            tab.join_group(Some(&tabs[0]));
        }
        stack.add_named(&views, "views");
        let breadcrumb = ui::hbox(8);
        let back = gtk::Button::with_label(tr("Back"));
        back.set_widget_name("start-folder-back");
        back.set_image(Some(&ui::icon("go-previous-symbolic", 16)));
        back.set_always_show_image(true);
        back.set_focus_on_click(false);
        back.style_context().add_class("launch-tab");
        back.style_context().add_class("launch-view");
        back.set_tooltip_text(Some(tr(
            "Back to folders (Alt+Up or Backspace in an empty search)",
        )));
        breadcrumb.add(&back);
        let title = ui::label("", "launch-folder-title");
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_single_line_mode(true);
        title.set_max_width_chars(20);
        breadcrumb.add(&title);
        stack.add_named(&breadcrumb, "inside");
        stack.show_all();
        Self {
            stack,
            tabs,
            back,
            title,
        }
    }

    pub fn connect(&self, browser: &Rc<Browser>) -> &gtk::Stack {
        for (view, button) in View::VIEWS.into_iter().zip(&self.tabs) {
            button.connect_toggled(clone!(@weak browser => move |button| {
                if button.is_active() && button.is_mapped() && browser.view.get() != view {
                    browser.tab(view, !button.has_focus());
                }
            }));
        }
        self.back
            .connect_clicked(clone!(@weak browser => move |button| {
                if button.is_mapped() {browser.back();}
            }));
        &self.stack
    }

    pub fn show(&self, view: View, folder: Option<(Folder, usize)>) {
        if let Some((folder, _)) = folder {
            let label = folder.label();
            if self.title.text().as_str() != label {
                self.title.set_text(&label);
                self.title.set_tooltip_text(Some(&label));
            }
            self.stack.set_visible_child_name("inside");
        } else {
            self.stack.set_visible_child_name("views");
            for (target, button) in View::VIEWS.into_iter().zip(&self.tabs) {
                let active = view == target;
                mark(button, active);
                if active && !button.is_active() {
                    button.set_active(true);
                }
            }
        }
    }
}

impl Browser {
    // Handle these from the entry and the root so they also work after
    // tabbing to a tile, pin, star or page button.
    pub(super) fn view_key(self: &Rc<Self>, event: &gdk::EventKey) -> bool {
        if self.navigation.is_none() {
            return false;
        }
        let modifiers =
            event.state() & (gtk::accelerator_get_default_mod_mask() | ModifierType::MOD4_MASK);
        let key = event.keyval();
        if modifiers == ModifierType::CONTROL_MASK {
            let Some(index) = [key::_1, key::_2, key::_3, key::_4]
                .iter()
                .position(|&k| k == key)
            else {
                return false;
            };
            let view = View::VIEWS[index];
            if self.view.get() == view && self.folder.get().is_some() {
                self.back();
            } else {
                self.tab(view, true);
            }
            return true;
        }
        if self.folder.get().is_some()
            && ((modifiers == ModifierType::MOD1_MASK && matches!(key, key::Up | key::KP_Up))
                || (modifiers.is_empty() && key == key::BackSpace && self.entry.text().is_empty()))
        {
            self.back();
            return true;
        }
        false
    }

    fn tab(self: &Rc<Self>, view: View, focus_search: bool) {
        if !self.current() {
            return;
        }
        self.view.set(view);
        self.folder.set(None);
        self.filter(0);
        if focus_search {
            self.entry.grab_focus();
        }
    }

    pub(super) fn enter(self: &Rc<Self>, hit: Hit, folder: Folder) {
        // A pointer click may choose a different item from the highlighted
        // one. Return to the exact clicked folder, including on later pages.
        let Some(index) = self.matches.borrow().iter().position(|item| *item == hit) else {
            return;
        };
        self.folder.set(Some((folder, index)));
        self.filter(0);
        self.entry.grab_focus();
    }

    fn back(self: &Rc<Self>) {
        if !self.current() {
            return;
        }
        let Some((_, cursor)) = self.folder.take() else {
            return;
        };
        if !self.entry.text().is_empty() {
            self.entry.set_text("");
        }
        self.filter(cursor);
        self.entry.grab_focus();
    }

    pub(super) fn folder_item(self: &Rc<Self>, folder: Folder, count: usize) -> gtk::Overlay {
        let cell = gtk::Overlay::new();
        let layout = self.layout();
        cell.set_size_request(-1, layout.height);
        let open = gtk::Button::new();
        open.style_context().add_class("launch-app");
        open.style_context().add_class("launch-folder");
        open.set_focus_on_click(false);
        let label = folder.label();
        let description = format!("{label}, {}", super::app_count(count));
        open.set_tooltip_text(Some(&description));
        ui::accessible_name(&open, &description);
        open.connect_clicked(clone!(@weak self as ui => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                ui.open(Hit::Folder(folder,count));
            }
        }));
        match folder {
            Folder::Category(category) => {
                let line = ui::hbox(7);
                line.add(&ui::icon(category.icon(), layout.icon));
                let name = ui::short(&label, "launch-folder-name", 1);
                name.set_tooltip_text(None);
                line.pack_start(&name, true, true, 0);
                line.add(&ui::label(&count.to_string(), "launch-folder-count"));
                line.add(&ui::icon("go-next-symbolic", 13));
                open.add(&line);
            }
            Folder::Initial(_) => {
                let name = gtk::Label::new(Some(&label));
                name.style_context().add_class("launch-letter");
                open.add(&name);
            }
        }
        cell.add(&open);
        cell
    }
}
