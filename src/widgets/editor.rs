//! A small no-code widget builder. The gallery, editor and confirmation all
//! use the same popup. Only the active view is mounted. Closing an editor
//! discards the draft, so an unfinished template never rewrites live notes.
use super::{
    data,
    model::{Kind, Recipe, Size, Tint},
    Workspace,
};
use crate::{config, ui};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

type Close = Rc<dyn Fn()>;

impl Workspace {
    pub fn panel(self: &Rc<Self>, index: Option<usize>, close: Close) -> gtk::Widget {
        let page = ui::vbox(12);
        page.set_width_request(436);
        if let Some(index) = index {
            let recipe = self.desktop.borrow().widgets[index].recipe.clone();
            self.edit(&page, Some(index), recipe, close);
        } else {
            self.library(&page, close);
        }
        page.upcast()
    }

    pub(super) fn library(self: &Rc<Self>, page: &gtk::Box, close: Close) {
        clear(page);
        let head = ui::hbox(8);
        head.pack_start(&ui::label("Widgets", "title"), true, true, 0);
        let create = ui::button("Create widget", "primary");
        create.connect_clicked(
            glib::clone!(@weak page, @weak self as board, @strong close => move |_| {
                board.edit(&page,None,Recipe::default(),close.clone());
            }),
        );
        head.add(&create);
        page.add(&head);
        let presets = ui::hbox(7);
        presets.set_homogeneous(true);
        for kind in [Kind::Clock, Kind::Monitor, Kind::Note] {
            let add = gtk::Button::new();
            add.set_tooltip_text(Some(&format!("Add {}", kind.name())));
            add.style_context().add_class("preset");
            let column = ui::vbox(7);
            let icon = ui::icon(kind.icon(), 20);
            icon.style_context().add_class("accent");
            column.add(&icon);
            column.add(&gtk::Label::new(Some(kind.name())));
            add.add(&column);
            add.connect_clicked(
                glib::clone!(@weak self as board, @strong close => move |_| {
                    board.apply(None,Recipe::new(kind));
                    close();
                }),
            );
            presets.add(&add);
        }
        page.add(&presets);
        let deck = self.desktop.borrow();
        let status = ui::hbox(6);
        status.pack_start(&ui::label("On this desktop", "widget-title"), true, true, 0);
        let lock = gtk::CheckButton::with_label("Lock positions");
        lock.set_active(deck.locked);
        lock.connect_toggled(glib::clone!(@weak self as board => move |item| {
            board.desktop.borrow_mut().locked=item.is_active();
            board.save();
        }));
        status.add(&lock);
        page.add(&status);

        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_min_content_height(144);
        let list = ui::vbox(3);
        if deck.widgets.is_empty() {
            list.add(&ui::label("Choose a widget above to get started.", "muted"));
        }
        for (index, card) in deck.widgets.iter().enumerate() {
            let item = row(&card.recipe, "Edit");
            item.connect_clicked(
                glib::clone!(@weak self as board, @weak page,@strong close => move |_| {
                    let draft=board.desktop.borrow().widgets[index].recipe.clone();
                    board.edit(&page,Some(index),draft,close.clone());
                }),
            );
            list.add(&item);
        }
        // A template is simply a portable copy of the recipe without position.
        // It never changes when a particular installed copy is edited.
        let templates: Vec<Recipe> = config::load("templates");
        if !templates.is_empty() {
            list.add(&ui::label("Saved templates", "widget-title"));
        }
        for (index, recipe) in templates.into_iter().enumerate() {
            let controls = ui::hbox(4);
            let add = row(&recipe, "Add");
            add.connect_clicked(glib::clone!(@weak self as board,@strong close => move |_| {
                board.apply(None,recipe.clone());
                close();
            }));
            controls.pack_start(&add, true, true, 0);
            let forget = ui::icon_button("edit-delete-symbolic", "Remove template");
            forget.connect_clicked(glib::clone!(@weak self as board, @weak page, @strong close => move |_| {
                confirm(&page,"Remove this saved template?", "Existing widgets on the desktop will stay in place.",
                  glib::clone!(@weak board, @weak page, @strong close => move || {
                    let mut saved:Vec<Recipe>=config::load("templates");
                    if index<saved.len() { saved.remove(index); }
                    if let Err(err)=config::save("templates",&saved) { (board.report)(&format!("Could not remove template. {err}")); }
                    board.library(&page,close.clone());
                  }), glib::clone!(@weak board, @weak page, @strong close => move || board.library(&page,close.clone())));
            }));
            controls.add(&forget);
            list.add(&controls);
        }
        scroll.add(&list);
        page.add(&scroll);
        page.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.wallpaper_row(page, close);
        page.add(&ui::label(
            "Drag a title to move a widget. Right-click it to edit.",
            "caption",
        ));
        page.show_all();
    }

    fn edit(self: &Rc<Self>, page: &gtk::Box, index: Option<usize>, recipe: Recipe, close: Close) {
        clear(page);
        let head = ui::hbox(8);
        let back = ui::icon_button("go-previous-symbolic", "Back to widgets");
        back.connect_clicked(glib::clone!(@weak self as board, @weak page, @strong close => move |_| board.library(&page,close.clone())));
        head.add(&back);
        head.add(&ui::label(
            if index.is_some() {
                "Edit widget"
            } else {
                "Create widget"
            },
            "title",
        ));
        page.add(&head);
        let custom = recipe.kind == Kind::Custom;
        let clock = recipe.kind == Kind::Clock;
        let title = gtk::Entry::new();
        title.set_placeholder_text(Some("Widget name"));
        title.set_max_length(52);
        title.set_text(&recipe.title);
        if !clock {
            page.add(&title);
        }
        let body = gtk::TextBuffer::new(gtk::TextTagTable::NONE);
        let reusable = gtk::CheckButton::with_label("Save a reusable template");
        if custom {
            let editor = gtk::TextView::with_buffer(&body);
            editor.set_wrap_mode(gtk::WrapMode::WordChar);
            body.set_text(&recipe.text);
            let scroller = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
            scroller.set_min_content_height(65);
            scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            scroller.style_context().add_class("field");
            scroller.add(&editor);
            page.add(&scroller);
            let tokens = ui::hbox(5);
            tokens.set_homogeneous(true);
            for (label, token) in data::FIELDS {
                let insert = ui::button(label, "token");
                insert.set_tooltip_text(Some(&format!("Insert live {label}")));
                insert.connect_clicked(glib::clone!(@weak editor,@strong body => move |_| {
                    body.delete_selection(true,true);
                    body.insert_at_cursor(token);
                    editor.grab_focus();
                }));
                tokens.add(&insert);
            }
            page.add(&tokens);
            let preview = ui::label("", "caption");
            preview.set_max_width_chars(52);
            preview.set_ellipsize(pango::EllipsizeMode::End);
            let display = glib::clone!(@weak preview, @weak self as board => move |body:&gtk::TextBuffer| {
                let expanded=data::expand(&contents(body),&board.metrics.borrow());
                preview.set_text(&format!("Preview  ·  {}",expanded.replace('\n',"   ")));
            });
            display(&body);
            body.connect_changed(display);
            page.add(&preview);
        }

        let size = Rc::new(Cell::new(recipe.size));
        page.add(&choices(
            "Size",
            &[
                ("Small", Size::Small),
                ("Medium", Size::Medium),
                ("Large", Size::Large),
            ],
            recipe.size,
            glib::clone!(@strong size => move |v| size.set(v)),
        ));
        let tint = Rc::new(Cell::new(recipe.tint));
        let format = Rc::new(Cell::new(recipe.twenty_four_hour));
        if clock {
            page.add(&choices(
                "Time format",
                &[("12 hour", false), ("24 hour", true)],
                format.get(),
                glib::clone!(@strong format => move |v|format.set(v)),
            ));
        } else {
            page.add(&choices(
                "Accent",
                &[
                    ("Peach", Tint::Peach),
                    ("Sky", Tint::Sky),
                    ("Mint", Tint::Mint),
                    ("Lilac", Tint::Lilac),
                ],
                tint.get(),
                glib::clone!(@strong tint => move |v|tint.set(v)),
            ));
        }
        if custom {
            page.add(&reusable);
        }
        let foot = ui::hbox(9);
        if let Some(i) = index {
            let remove = ui::button("Remove", "danger");
            remove.connect_clicked(glib::clone!(@weak self as board,@weak page,@strong close => move |_| {
                confirm(&page,"Remove this widget?", "This also removes any text stored in this widget.",
                  glib::clone!(@weak board,@strong close => move || {
                      board.desktop.borrow_mut().widgets.remove(i);
                      board.rebuild();
                      board.save();
                      close();
                  }), glib::clone!(@weak board, @weak page, @strong close => move || {
                      let current = board.desktop.borrow().widgets[i].recipe.clone();
                      board.edit(&page,Some(i),current,close.clone());
                  }));
            }));
            foot.add(&remove);
        }
        let save = ui::button(
            if index.is_none() {
                "Add widget"
            } else {
                "Save changes"
            },
            "primary",
        );
        let cancel = ui::button("Cancel", "secondary");
        cancel.connect_clicked(glib::clone!(@strong close => move |_| close()));
        save.connect_clicked(glib::clone!(@weak self as board, @strong title => move |_| {
            let mut draft=recipe.clone();
            let name=title.text();
            draft.title=if name.trim().is_empty() {recipe.kind.name().into()} else {name.trim().into()};
            draft.size=size.get();
            draft.tint=tint.get();
            draft.twenty_four_hour=format.get();
            if custom {
                draft.text=contents(&body);
                if reusable.is_active() {
                    let mut saved:Vec<Recipe>=config::load("templates");
                    if !saved.contains(&draft) {
                        saved.push(draft.clone());
                        if let Err(err)=config::save("templates",&saved) {
                            (board.report)(&format!("Could not save template. {err}"));
                            return;
                        }
                    }
                }
            }
            board.apply(index,draft);
            close();
        }));
        foot.pack_end(&save, false, false, 0);
        foot.pack_end(&cancel, false, false, 0);
        page.add(&foot);
        page.show_all();
        if !clock {
            glib::idle_add_local_once(
                glib::clone!(@weak self as _current, @weak title => move || {
                    title.grab_focus();
                    title.select_region(0,-1);
                }),
            );
        }
    }
}

fn contents(text: &gtk::TextBuffer) -> String {
    text.text(&text.start_iter(), &text.end_iter(), true)
        .unwrap_or_default()
        .to_string()
}

fn row(recipe: &Recipe, action: &str) -> gtk::Button {
    let item = gtk::Button::new();
    let row = ui::hbox(10);
    let icon = ui::icon(recipe.kind.icon(), 17);
    icon.style_context().add_class("tint");
    icon.style_context().add_class(recipe.tint.class());
    row.add(&icon);
    let label = ui::label(&recipe.title, "widget-title");
    label.set_max_width_chars(27);
    label.set_ellipsize(pango::EllipsizeMode::End);
    row.pack_start(&label, true, true, 0);
    row.add(&ui::label(action, "caption"));
    item.add(&row);
    item
}

pub(super) fn clear(page: &gtk::Box) {
    for child in page.children() {
        page.remove(&child);
    }
}

fn confirm(
    page: &gtk::Box,
    title: &str,
    detail: &str,
    accept: impl Fn() + 'static,
    cancel: impl Fn() + 'static,
) {
    clear(page);
    page.add(&ui::label(title, "title"));
    page.add(&ui::label(detail, "muted"));
    let actions = ui::hbox(7);
    let yes = ui::button("Remove", "danger");
    yes.connect_clicked(move |_| accept());
    let no = ui::button("Keep", "secondary");
    no.connect_clicked(move |_| cancel());
    actions.pack_end(&no, false, false, 0);
    actions.pack_end(&yes, false, false, 0);
    page.add(&actions);
    page.show_all();
    no.grab_focus();
}

pub(super) fn choices<T: Copy + PartialEq + 'static>(
    name: &str,
    options: &[(&str, T)],
    current: T,
    update: impl Fn(T) + 'static,
) -> gtk::Box {
    let row = ui::hbox(6);
    row.pack_start(&ui::label(name, "widget-title"), true, true, 0);
    let group = ui::hbox(2);
    group.set_width_request(292);
    group.set_homogeneous(true);
    group.style_context().add_class("widget-options");
    let update = Rc::new(update);
    let mut first = None;
    for &(text, value) in options {
        let toggle = gtk::RadioButton::with_label(text);
        toggle.set_mode(false);
        toggle.join_group(first.as_ref());
        if first.is_none() {
            first = Some(toggle.clone());
        }
        toggle.set_active(value == current);
        toggle.connect_toggled(glib::clone!(@strong update => move |toggle| {
            if toggle.is_active() { update(value); }
        }));
        group.add(&toggle);
    }
    row.add(&group);
    row
}
