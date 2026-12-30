//! A bounded, searchable family menu for the panel and terminal. Long
//! native GTK combo menus try to center the active row on the anchor,
//! leaving large gaps and forcing the menu beyond a small window.
use crate::{locale::tr, ui};
use gtk::prelude::*;
use pango::prelude::FontFamilyExt;
use std::{cell::RefCell, rc::Rc};

struct Names {
    default: (&'static str, &'static str),
    others: Vec<String>,
    missing: fn(&str) -> String,
}

impl Names {
    fn caption(&self, current: &str) -> String {
        if current == self.default.0 {
            self.default.1.into()
        } else if self
            .others
            .binary_search_by(|s| s.as_str().cmp(current))
            .is_ok()
        {
            current.to_owned()
        } else {
            (self.missing)(current)
        }
    }

    /// Prefer an exact search over a partial match on the current font.
    fn filtered(&self, current: &str, query: &str) -> (Vec<(&str, &str)>, Option<usize>) {
        let query = query.trim().to_lowercase();
        let mut rows = vec![];
        let mut selected = None;
        let mut exact = None;
        for (id, title) in std::iter::once(self.default).chain(
            self.others
                .iter()
                .map(|name| (name.as_str(), name.as_str())),
        ) {
            let lower = title.to_lowercase();
            if !lower.contains(&query) {
                continue;
            }
            if id == current {
                selected = Some(rows.len());
            }
            if !query.is_empty() && lower == query {
                exact = Some(rows.len());
            }
            rows.push((id, title));
        }
        let first = exact
            .or(selected)
            .or_else(|| (!rows.is_empty()).then_some(0));
        (rows, first)
    }
}

fn populate(
    tree: &gtk::TreeView,
    store: &gtk::ListStore,
    empty: &gtk::Label,
    names: &Names,
    current: &str,
    query: &str,
) {
    store.clear();
    let (rows, first) = names.filtered(current, query);
    for (id, title) in rows {
        store.insert_with_values(None, &[(0, &title), (1, &id)]);
    }
    empty.set_visible(first.is_none());
    if let Some(index) = first {
        let path = gtk::TreePath::from_indicesv(&[index as i32]);
        TreeViewExt::set_cursor(tree, &path, gtk::TreeViewColumn::NONE, false);
        tree.scroll_to_cell(Some(&path), gtk::TreeViewColumn::NONE, true, 0.5, 0.);
    }
}

pub(crate) struct FontPicker {
    pub button: gtk::MenuButton,
    display: gtk::Label,
    reflect: Box<dyn Fn(&str)>,
}

impl FontPicker {
    /// Reflect edits from other forms without committing another change.
    pub fn reflect(&self, family: &str) {
        (self.reflect)(family);
    }

    /// Keep a visual sample in sync after selection, reset or another form's edit.
    pub fn on_reflect(&self, update: impl Fn() + 'static) {
        self.display.connect_label_notify(move |_| update());
    }

    pub fn new(
        prefix: &str,
        title: &str,
        default: (&'static str, &'static str),
        include: impl Fn(&pango::FontFamily, &str) -> bool,
        missing: fn(&str) -> String,
        changed: impl Fn(String) + 'static,
    ) -> Self {
        let picker = gtk::MenuButton::new();
        picker.set_widget_name(&format!("{prefix}-font-family"));
        picker.style_context().add_class("secondary");
        picker.set_height_request(38);
        ui::accessible_name(&picker, title);
        let display = ui::short("", &format!("{prefix}-font-name"), 24);
        display.set_width_chars(20);
        let button = ui::hbox(8);
        button.pack_start(&display, true, true, 0);
        button.add(&ui::icon("pan-down-symbolic", 14));
        picker.add(&button);

        let mut others: Vec<_> = picker
            .pango_context()
            .list_families()
            .into_iter()
            .filter_map(|font| {
                let name = font.name();
                (!name.eq_ignore_ascii_case(default.0) && include(&font, &name))
                    .then(|| name.to_string())
            })
            .collect();
        others.sort_unstable();
        others.dedup();
        let names = Rc::new(Names {
            default,
            others,
            missing,
        });
        let active = Rc::new(RefCell::new(String::new()));
        let reflect = glib::clone!(@strong active, @strong names, @weak display, @weak picker => move |family: &str| {
            let title = names.caption(family);
            display.set_text(&title);
            display.set_tooltip_text(Some(&title));
            picker.set_tooltip_text(Some(&title));
            if let Some(info) = picker.accessible() { info.set_description(&title); }
            active.replace(family.to_owned());
        });
        let popup = gtk::Popover::new(gtk::Widget::NONE);
        picker.set_popover(Some(&popup));
        popup.set_widget_name(&format!("{prefix}-font-popup"));
        popup.set_constrain_to(gtk::PopoverConstraint::Window);
        ui::accessible_name(&popup, title);
        let body = ui::vbox(6);
        body.set_margin(9);
        body.set_width_request(278);
        let search = gtk::Entry::new();
        search.set_widget_name(&format!("{prefix}-font-search"));
        search.style_context().add_class("aster-search");
        search.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("edit-find-symbolic"));
        search.set_icon_activatable(gtk::EntryIconPosition::Primary, false);
        search.set_placeholder_text(Some(tr("Search fonts")));
        ui::accessible_name(&search, tr("Search fonts"));
        body.add(&search);
        let store = gtk::ListStore::new(&[String::static_type(), String::static_type()]);
        let tree = gtk::TreeView::with_model(&store);
        tree.set_widget_name(&format!("{prefix}-font-list"));
        tree.style_context().add_class("font-family-list");
        ui::accessible_name(&tree, title);
        tree.set_headers_visible(false);
        tree.set_enable_search(false);
        tree.set_activate_on_single_click(true);
        let text = gtk::CellRendererText::new();
        text.set_ellipsize(pango::EllipsizeMode::End);
        text.set_max_width_chars(24);
        text.set_padding(10, 8);
        let column = gtk::TreeViewColumn::new();
        column.set_expand(true);
        column.set_title(tr("Font Family"));
        TreeViewColumnExt::pack_start(&column, &text, true);
        TreeViewColumnExt::add_attribute(&column, &text, "text", 0);
        tree.append_column(&column);
        let scroll = ui::scroll(&tree);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(260);
        body.add(&scroll);
        let empty = ui::paragraph(tr("No matching fonts"), "pref-help");
        empty.set_no_show_all(true);
        empty.set_margin(8);
        if let Some(info) = empty.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        body.add(&empty);
        popup.add(&body);
        body.show_all();
        let filter = glib::clone!(@weak tree, @weak empty, @strong store, @strong active, @strong names => move |entry: &gtk::Entry| {
            populate(&tree, &store, &empty, &names, &active.borrow(), &entry.text());
        });
        search.connect_changed(filter.clone());
        popup.connect_show(
            glib::clone!(@weak picker, @weak search, @weak scroll => move |popup| {
                // Reserve space for the entry, margins, arrow and focus ring.
                let (top, bottom) = picker.toplevel().and_then(|w| {
                    let (_, y) = picker.translate_coordinates(&w, 0, 0)?;
                    Some((y, w.allocated_height() - y - picker.allocated_height()))
                }).unwrap_or((380, 380));
                popup.set_position(if bottom >= 380 || bottom > top {
                    gtk::PositionType::Bottom
                } else {
                    gtk::PositionType::Top
                });
                let room = top.max(bottom) - search.preferred_height().1 - 64;
                scroll.set_max_content_height(room.clamp(50, 260));
                if search.text().is_empty() {
                    filter(&search);
                } else {
                    search.set_text(""); // The changed signal refills the list.
                }
            }),
        );
        popup.connect_hide(glib::clone!(@weak picker => move |_| {
            if picker.is_mapped() && picker.is_sensitive() { picker.grab_focus(); }
        }));
        popup.connect_map(glib::clone!(@weak search => move |_| search.grab_focus()));
        search.connect_key_press_event(glib::clone!(@weak tree, @weak popup => @default-return glib::Propagation::Proceed, move |_, key| {
            if key.keyval() == gdk::keys::constants::Escape {
                popup.popdown();
                return glib::Propagation::Stop;
            }
            if matches!(key.keyval(), gdk::keys::constants::Down | gdk::keys::constants::KP_Down) {
                if tree.selection().selected().is_some() {
                    tree.grab_focus();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));

        tree.connect_key_press_event(glib::clone!(@weak search, @weak popup => @default-return glib::Propagation::Proceed, move |tree, event| {
            use gdk::keys::constants as key;
            if event.keyval() == key::Escape {
                popup.popdown();
                return glib::Propagation::Stop;
            }
            let first = tree.selection().selected()
                .and_then(|(model, iter)| model.path(&iter))
                .is_some_and(|p| p.indices() == [0]);
            let modifiers = event.state() & gtk::accelerator_get_default_mod_mask();
            if (first && matches!(event.keyval(), key::Up | key::KP_Up))
                || (event.keyval().to_lower() == key::f && modifiers == gdk::ModifierType::CONTROL_MASK)
            {
                search.grab_focus();
                search.select_region(0, -1);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));
        // Filtering, scrolling and moving the highlight never edit settings.
        let changed = Rc::new(changed);
        let choose = glib::clone!(@weak picker, @weak popup, @strong reflect => move |family: String| {
            if picker.is_mapped() && picker.is_active() && popup.is_mapped() {
                popup.popdown();
                changed(family.clone());
                reflect(&family);
            }
        });
        search.connect_activate(glib::clone!(@weak tree, @strong choose => move |_| {
            if let Some((model, iter)) = tree.selection().selected() {
                if let Ok(name) = model.value(&iter, 1).get::<String>() { choose(name); }
            }
        }));
        tree.connect_row_activated(move |_, path, _| {
            if let Some(iter) = store.iter(path) {
                if let Ok(name) = store.value(&iter, 1).get::<String>() {
                    choose(name);
                }
            }
        });

        Self {
            button: picker,
            display,
            reflect: Box::new(reflect),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_prioritizes_exact_font_without_replacing_a_missing_family() {
        let names = Names {
            default: ("Monospace", "Monospace"),
            others: vec!["Mono".into(), "Mono Medium".into()],
            missing: |name| format!("{name} (fallback)"),
        };
        assert_eq!(names.caption("Offline"), "Offline (fallback)");
        assert_eq!(names.caption("Monospace"), "Monospace");
        assert_eq!(names.filtered("Mono Medium", "").1, Some(2));
        assert_eq!(names.filtered("Mono Medium", " MONO ").1, Some(1));
        assert_eq!(names.filtered("Mono Medium", "med").1, Some(0));
        assert_eq!(names.filtered("Offline", "offline"), (Vec::new(), None));
    }
}
