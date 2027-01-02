//! A small no-code widget builder. The gallery, editor and confirmation all
//! use the same popup. Only the active view is mounted. Closing an editor
//! discards the draft, so an unfinished template never rewrites live notes.
use super::{
    data,
    model::{Kind, Recipe, Size, Tint},
    templates::{self, Edit},
    Workspace,
};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

type Close = Rc<dyn Fn()>;

/// Keep the route with the active visit. The same editor can be opened
/// directly, from Widgets in Settings, or from the separate Wallpaper
/// section. Rebuilding a page must preserve both its frame and Back target.
#[derive(Clone)]
pub(super) enum Origin {
    Window(Close),
    WidgetsInSettings(Close),
    WallpaperInSettings,
}

impl Origin {
    pub(super) fn done(&self) {
        match self {
            Self::Window(close) | Self::WidgetsInSettings(close) => close(),
            // The shell supplies navigation for this top-level page.
            Self::WallpaperInSettings => {}
        }
    }

    pub(super) fn standalone(&self) -> bool {
        matches!(self, Self::Window(_))
    }

    /// Only the standalone editor needs a title bar. Embedded forms retain
    /// their section heading inside the existing Settings detail pane.
    pub(super) fn frame(&self, page: &gtk::Box, title: &str, icon: &str) -> (gtk::Box, gtk::Box) {
        clear(page);
        if self.standalone() {
            let head = ui::window::header(tr(title), icon, tr("Close Widgets"));
            let body = ui::window::body(page, &head, 12);
            (head, body)
        } else {
            let head = ui::hbox(8);
            if !matches!(self, Self::WallpaperInSettings) {
                let label = if title == "Widgets" {
                    "Add a Widget"
                } else {
                    title
                };
                head.pack_start(&ui::label(tr(label), "pref-title"), true, true, 0);
                page.add(&head);
            }
            (head, page.clone())
        }
    }

    /// Settings already has a scrolling detail pane. Detached window
    /// content needs to scroll independently of the header and action row.
    pub(super) fn fields(&self, body: &gtk::Box) -> gtk::Box {
        if !self.standalone() {
            return body.clone();
        }
        let fields = ui::vbox(12);
        let scroll = ui::scroll(&fields);
        scroll.set_propagate_natural_height(true);
        body.pack_start(&scroll, true, true, 0);
        fields
    }
}

impl super::Board {
    /// Reviewed additions follow the gallery's permission and uniqueness
    /// checks. They never supply a recipe, overwrite a note or enable live
    /// Git. The separate Git plan pins the folder and reads it once.
    pub(crate) fn can_add_builtin(&self, id: u64, kind: Kind) -> bool {
        let board = self.active.borrow();
        board.id == id
            && matches!(
                kind,
                Kind::Clock | Kind::Monitor | Kind::Note | Kind::AgentQueue | Kind::FileChanges
            )
            && board.available(kind)
    }

    pub(crate) fn add_builtin(&self, id: u64, kind: Kind) -> Result<(), String> {
        if !self.can_add_builtin(id, kind) {
            return Err("This widget is unavailable in the current workspace.".into());
        }
        let board = self.active.borrow().clone();
        board.apply(None, Recipe::new(kind));
        Ok(())
    }

    /// Settings owns its title bar and scrollable detail pane. Retain the
    /// weak workspace guard used by the independently opened gallery.
    pub fn widget_preferences(&self) -> gtk::Widget {
        let active = self.active.borrow().clone();
        let page = ui::vbox(12);
        page.set_width_request(436);
        active.show_library(&page);
        page.upcast()
    }
}

impl Workspace {
    /// An embedded editor goes back to the refreshed list after save or
    /// cancel. Closing the entire Settings window loses the user's place.
    fn show_library(self: &Rc<Self>, page: &gtk::Box) {
        let refresh = Rc::new(glib::clone!(@weak self as board, @weak page => move || {
            if page.is_mapped() { board.show_library(&page); }
        }));
        self.library(page, Origin::WidgetsInSettings(refresh));
    }

    pub fn panel(self: &Rc<Self>, index: Option<usize>, close: Close) -> gtk::Widget {
        let page = ui::vbox(0);
        page.set_width_request(472);
        let origin = Origin::Window(close);
        let desktop = self.desktop.borrow();
        if let Some(card) = index.and_then(|i| desktop.widgets.get(i)) {
            self.edit(
                &page,
                Some(card.version.clone()),
                card.recipe.clone(),
                origin,
            );
        } else {
            self.library(&page, origin);
        }
        page.upcast()
    }

    pub(super) fn library_changed(&self) {
        self.library_revision
            .set(self.library_revision.get().wrapping_add(1));
    }

    /// Look up the original card at the time of the action. Positions can
    /// shift while another window is editing the same desktop.
    fn target(
        self: &Rc<Self>,
        version: &Rc<()>,
        page: &gtk::Box,
        origin: &Origin,
    ) -> Option<usize> {
        let index = self.desktop.borrow().locate(version);
        if index.is_none() {
            self.library(page, origin.clone());
            (self.report)(tr(
                "This widget changed or was removed. Select a widget to edit.",
            ));
        }
        index
    }

    fn available(&self, kind: Kind) -> bool {
        if kind == Kind::GitOverview {
            return self.can_add_git().is_ok();
        }
        if kind == Kind::FileChanges && !self.changes.enabled() {
            return false;
        }
        !kind.unique()
            || !self
                .desktop
                .borrow()
                .widgets
                .iter()
                .any(|card| card.recipe.kind == kind)
    }

    pub(super) fn library(self: &Rc<Self>, page: &gtk::Box, origin: Origin) {
        let (head, body) = origin.frame(page, "Widgets", super::ICON);
        let fields = origin.fields(&body);
        let placement = self.placement(page);
        if !origin.standalone() {
            fields.add(&placement);
            fields.reorder_child(&placement, 0);
        }
        let available = ui::vbox(9);
        if !origin.standalone() {
            available.style_context().add_class("pref-group");
            available.add(&ui::paragraph(
                tr("Choose a preset, or create a widget with your own text and live values."),
                "pref-help",
            ));
        }
        fields.add(&available);
        let create = ui::button(tr("Create Widget"), "primary");
        create.set_valign(gtk::Align::Center);
        create.connect_clicked(
            glib::clone!(@weak page, @weak self as board, @strong origin => move |button| {
                if button.is_mapped() {
                    let draft = Recipe { text: tr("Today is {day}\n{date}").into(), ..Recipe::default() };
                    board.edit(&page,None,draft,origin.clone());
                }
            }),
        );
        head.add(&create);
        for kinds in [
            &[Kind::Clock, Kind::Monitor, Kind::Note][..],
            &[Kind::Checklist, Kind::FocusTimer],
            &[Kind::Calculator, Kind::Converter],
            &[Kind::AgentQueue, Kind::FileChanges, Kind::GitOverview],
        ] {
            let presets = ui::hbox(7);
            presets.set_homogeneous(true);
            for &kind in kinds {
                if !self.available(kind) {
                    continue;
                }
                let add = gtk::Button::new();
                let (id, label, hint) = match kind {
                    Kind::Checklist => ("add-checklist", kind.name(), "Tasks and progress"),
                    Kind::FocusTimer => ("add-focus-timer", kind.name(), "Focus and break intervals"),
                    Kind::Converter => ("add-unit-converter", kind.name(), "Length, mass and more"),
                    Kind::Calculator => ("add-calculator", kind.name(), "Standard and scientific"),
                    Kind::AgentQueue => ("add-agent-queue", kind.name(), "Show running and queued tasks in this workspace"),
                    Kind::FileChanges => ("add-file-changes", kind.name(), "Watch direct file changes in the project root, src, app, lib and tests. Filenames only."),
                    Kind::GitOverview => ("add-git-overview", "Live Git", "Show Git overview and watch local branch, commit and operation metadata. Turn off Live for manual refresh."),
                    _ => ("", kind.name(), ""),
                };
                if !id.is_empty() {
                    add.set_widget_name(id);
                }
                let label = tr(label);
                let action = tr("Add {widget}").replace("{widget}", label);
                ui::accessible_name(&add, &action);
                let help = if hint.is_empty() { &action } else { tr(hint) };
                add.set_tooltip_text(Some(help));
                if let Some(accessible) = add.accessible() {
                    accessible.set_description(tr(hint));
                }
                add.style_context().add_class("preset");
                let utility = !hint.is_empty() && !kind.unique();
                let content = if utility {
                    ui::hbox(10)
                } else if kind.unique() {
                    add.style_context().add_class("widget-development-preset");
                    let line = ui::hbox(7);
                    line.set_halign(gtk::Align::Center);
                    line
                } else {
                    ui::vbox(6)
                };
                let icon = ui::icon(kind.icon(), if utility { 23 } else { 19 });
                let title = ui::paragraph(label, "widget-preset-name");
                title.set_max_width_chars(if kind.unique() { 24 } else { 10 });
                if utility {
                    let caption = ui::paragraph(tr(hint), "widget-preset-hint");
                    caption.set_max_width_chars(14);
                    icon.style_context().add_class("tint");
                    icon.style_context()
                        .add_class(Recipe::new(kind).tint.class());
                    add.style_context().add_class("widget-utility-preset");
                    content.add(&icon);
                    let text = ui::vbox(2);
                    text.add(&title);
                    text.add(&caption);
                    content.pack_start(&text, true, true, 0);
                } else {
                    icon.style_context().add_class("accent");
                    title.set_xalign(0.5);
                    title.set_justify(gtk::Justification::Center);
                    content.add(&icon);
                    content.add(&title);
                }
                add.add(&content);
                add.connect_clicked(glib::clone!(@weak self as board, @strong origin => move |button| {
                    // A previously visible control cannot add a second
                    // watcher or read after revocation or dismissal.
                    if !button.is_mapped() || !button.is_sensitive() || !board.available(kind) { return; }
                    let mut recipe = Recipe::new(kind);
                    recipe.live_git = kind == Kind::GitOverview;
                    board.apply(None, recipe);
                    origin.done();
                }));
                presets.add(&add);
            }
            if !presets.children().is_empty() {
                available.add(&presets);
            }
        }
        if origin.standalone() {
            fields.add(&placement);
        }
        let deck = self.desktop.borrow();
        let status = ui::hbox(6);
        status.pack_start(
            &ui::label(tr("On This Desktop"), "widget-title"),
            true,
            true,
            0,
        );
        let lock = gtk::CheckButton::with_label(tr("Lock Positions"));
        lock.set_widget_name("widget-lock");
        lock.set_active(deck.locked);
        lock.connect_toggled(glib::clone!(@weak self as board => move |item| {
            if !item.is_mapped() { return; }
            board.desktop.borrow_mut().locked=item.is_active();
            board.library_changed();
            board.save();
        }));
        status.add(&lock);
        let installed = ui::vbox(10);
        if !origin.standalone() {
            installed.style_context().add_class("pref-group");
        }
        fields.add(&installed);
        installed.add(&status);
        // Reconcile the library after a minimized Settings or Widgets
        // window returns. Ignore an idle callback after navigating away.
        let shown = self.library_revision.get();
        installed.connect_map(glib::clone!(@weak self as board, @weak page, @strong origin => move |installed| {
            if board.library_revision.get() != shown {
                glib::idle_add_local_once(glib::clone!(@weak board, @weak page, @weak installed, @strong origin => move || {
                    if installed.is_mapped() && installed.is_ancestor(&page) {
                        board.library(&page, origin);
                    }
                }));
            }
        }));

        let list = ui::vbox(3);
        if deck.widgets.is_empty() {
            list.add(&ui::paragraph(
                tr("Choose a widget above to get started."),
                "muted",
            ));
        }
        for card in &deck.widgets {
            let item = row(&card.recipe, "Edit");
            let version = card.version.clone();
            item.connect_clicked(
                glib::clone!(@weak self as board, @weak page,@strong origin => move |button| {
                    if !button.is_mapped() { return; }
                    let Some(index) = board.target(&version, &page, &origin) else { return };
                    let draft = board.desktop.borrow().widgets[index].recipe.clone();
                    board.edit(&page,Some(version.clone()),draft,origin.clone());
                }),
            );
            list.add(&item);
        }
        // A template is simply a portable copy of the recipe without position.
        // It never changes when a particular installed copy is edited.
        let templates = templates::load().unwrap_or_else(|_| {
            list.add(&ui::paragraph(
                tr("Could not read saved templates. Check templates.json before saving another template."),
                "muted",
            ));
            Vec::new()
        });
        // A hand-edited template file cannot bypass the native project
        // control above or add a second copy of a single-project card.
        if templates.iter().any(|recipe| !recipe.kind.unique()) {
            list.add(&ui::label(tr("Saved Templates"), "widget-title"));
        }
        for (index, recipe) in templates.into_iter().enumerate() {
            if recipe.kind.unique() {
                continue;
            }
            let controls = ui::hbox(4);
            let add = row(&recipe, "Add");
            let recipe = Rc::new(recipe);
            add.connect_clicked(
                glib::clone!(@weak self as board, @weak page, @strong origin, @strong recipe => move |button| {
                    if !button.is_mapped() { return; }
                    if !templates::load().is_ok_and(|current| current.get(index) == Some(&*recipe)) {
                        (board.report)(tr("The template library changed. Select a template again."));
                        board.library(&page,origin.clone());
                        return;
                    }
                    board.apply(None,(*recipe).clone());
                    origin.done();
                }),
            );
            controls.pack_start(&add, true, true, 0);
            let forget = ui::icon_button("edit-delete-symbolic", tr("Remove Template"));
            forget.connect_clicked(glib::clone!(@weak self as board, @weak page, @strong origin => move |button| {
                if !button.is_mapped() { return; }
                confirm(&page,&origin,"Remove this saved template?", "Existing widgets on the desktop will stay in place.",
                  glib::clone!(@weak board, @weak page, @strong origin, @strong recipe => move || {
                    if Edit::Remove(index, &recipe).save().is_err() {
                        (board.report)(tr("Could not remove template."));
                    } else {
                        board.library_changed();
                    }
                    board.library(&page,origin.clone());
                  }), glib::clone!(@weak board, @weak page, @strong origin => move || board.library(&page,origin.clone())));
            }));
            controls.add(&forget);
            list.add(&controls);
        }
        installed.pack_start(&list, true, true, 0);
        body.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        body.add(&self.wallpaper_row(page, origin));
        body.add(&ui::paragraph(
            tr("Drag a title or clock face to move it. You can also focus it with Tab and use the arrow keys. Right-click or press Enter to edit."),
            "caption",
        ));
        page.show_all();
    }

    fn edit(
        self: &Rc<Self>,
        page: &gtk::Box,
        version: Option<Rc<()>>,
        recipe: Recipe,
        origin: Origin,
    ) {
        let name = if version.is_some() {
            "Edit Widget"
        } else {
            "Create Widget"
        };
        let (head, controls) = origin.frame(page, name, super::ICON);
        let fields = origin.fields(&controls);
        let back = ui::icon_button("go-previous-symbolic", tr("Back to Widgets"));
        back.set_valign(gtk::Align::Center);
        back.connect_clicked(
            glib::clone!(@weak self as board, @weak page, @strong origin => move |button| {
                if button.is_mapped() { board.library(&page,origin.clone()); }
            }),
        );
        head.add(&back);
        if !origin.standalone() {
            head.reorder_child(&back, 0);
        }
        let custom = recipe.kind == Kind::Custom;
        let clock = recipe.kind == Kind::Clock;
        let title = gtk::Entry::new();
        title.style_context().add_class("aster-search");
        title.set_placeholder_text(Some(tr("Widget name")));
        ui::accessible_name(&title, tr("Widget name"));
        title.set_max_length(templates::TITLE_CHARS);
        title.set_text(recipe.display_title());
        if !clock {
            fields.add(&title);
        }
        let body = gtk::TextBuffer::new(gtk::TextTagTable::NONE);
        let reusable = gtk::CheckButton::with_label(tr("Save a Reusable Template"));
        if custom {
            let editor = gtk::TextView::with_buffer(&body);
            ui::accessible_name(&editor, tr("Widget text"));
            editor.set_wrap_mode(gtk::WrapMode::WordChar);
            body.set_text(&recipe.display_text());
            let scroller = crate::ui::scroller();
            scroller.set_min_content_height(65);
            scroller.style_context().add_class("field");
            scroller.add(&editor);
            fields.pack_start(&scroller, true, true, 0);
            let tokens = ui::hbox(5);
            tokens.set_homogeneous(true);
            for (label, token) in data::FIELDS {
                let insert = ui::button(tr(label), "token");
                insert.set_tooltip_text(Some(
                    &tr("Insert Live {field}").replace("{field}", tr(label)),
                ));
                insert.connect_clicked(glib::clone!(@weak editor,@strong body => move |_| {
                    body.delete_selection(true,true);
                    body.insert_at_cursor(token);
                    editor.grab_focus();
                }));
                tokens.add(&insert);
            }
            fields.add(&tokens);
            let preview = ui::label("", "caption");
            preview.set_max_width_chars(52);
            preview.set_ellipsize(pango::EllipsizeMode::End);
            let display = glib::clone!(@weak preview, @weak self as board => move |body:&gtk::TextBuffer| {
                let expanded=data::expand(&contents(body),&board.metrics.borrow());
                preview.set_text(&format!("{}  ·  {}",tr("Preview"),expanded.replace('\n',"   ")));
            });
            display(&body);
            body.connect_changed(display);
            fields.add(&preview);
        }

        // Keep per-card data out of this draft. The controls on the
        // desktop remain usable while this form is open.
        let durations = (recipe.kind == Kind::FocusTimer)
            .then(|| super::focus::fields(&fields, recipe.durations));
        let help = match recipe.kind {
            Kind::Checklist => Some(
                "Enter adds a task. Check it off or use Undo to restore the last task you removed.",
            ),
            Kind::Converter => Some(
                "Choose the units on the widget. It remembers your last pair in this workspace.",
            ),
            Kind::Calculator => {
                Some("Switch between standard and scientific controls on the widget.")
            }
            _ => None,
        };
        if let Some(help) = help {
            fields.add(&ui::paragraph(tr(help), "pref-help"));
        }
        let size = Rc::new(Cell::new(recipe.size));
        fields.add(&choices(
            tr("Size"),
            &[
                (tr("Small"), Size::Small),
                (tr("Medium"), Size::Medium),
                (tr("Large"), Size::Large),
            ],
            recipe.size,
            glib::clone!(@strong size => move |v| size.set(v)),
        ));
        let tint = Rc::new(Cell::new(recipe.tint));
        let format = Rc::new(Cell::new(recipe.twenty_four_hour));
        if clock {
            fields.add(&choices(
                tr("Time Format"),
                &[
                    (crate::locale::tr("12-Hour"), false),
                    (crate::locale::tr("24-Hour"), true),
                ],
                format.get(),
                glib::clone!(@strong format => move |v|format.set(v)),
            ));
        } else {
            fields.add(&choices(
                tr("Accent"),
                &[
                    (tr("Peach"), Tint::Peach),
                    (tr("Sky"), Tint::Sky),
                    (tr("Mint"), Tint::Mint),
                    (tr("Lilac"), Tint::Lilac),
                ],
                tint.get(),
                glib::clone!(@strong tint => move |v|tint.set(v)),
            ));
        }
        if custom {
            fields.add(&reusable);
        }
        let foot = ui::hbox(9);
        if let Some(version) = version.clone() {
            let remove = ui::button(tr("Remove"), "danger");
            remove.connect_clicked(glib::clone!(@weak self as board,@weak page,@strong origin => move |button| {
                if !button.is_mapped() || board.target(&version, &page, &origin).is_none() { return; }
                confirm(&page,&origin,"Remove this widget?", "This also removes any data saved in this widget.",
                  glib::clone!(@weak board, @weak page, @strong origin, @strong version => move || {
                      let Some(i) = board.target(&version, &page, &origin) else { return };
                      board.desktop.borrow_mut().widgets.remove(i);
                      board.rebuild();
                      board.save();
                      origin.done();
                  }), glib::clone!(@weak board, @weak page, @strong origin, @strong version => move || {
                      let Some(i) = board.target(&version, &page, &origin) else { return };
                      let current = board.desktop.borrow().widgets[i].recipe.clone();
                      board.edit(&page,Some(version.clone()),current,origin.clone());
                  }));
            }));
            foot.add(&remove);
        }
        let save = ui::button(
            tr(if version.is_none() {
                "Add Widget"
            } else {
                "Save Changes"
            }),
            "primary",
        );
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.connect_clicked(glib::clone!(@strong origin => move |button| {
            if button.is_mapped() { origin.done(); }
        }));
        save.connect_clicked(glib::clone!(@weak self as board, @weak page, @strong title => move |button| {
            if !button.is_mapped() { return; }
            let index = match &version {
                Some(version) => {
                    let Some(index) = board.target(version, &page, &origin) else { return };
                    Some(index)
                }
                None => None,
            };
            let mut draft=recipe.clone();
            let name=title.text();
            // A translated default stays a default across language changes.
            if name.trim() != recipe.display_title() {
                draft.title=if name.trim().is_empty() {recipe.kind.name().into()} else {name.trim().into()};
            }
            if let Some(fields) = &durations {
                draft.durations=fields.read();
            }
            draft.size=size.get();
            draft.tint=tint.get();
            draft.twenty_four_hour=format.get();
            if custom {
                draft.text=contents(&body);
                if reusable.is_active() && Edit::Remember(&draft).save().is_err() {
                    (board.report)(tr("Could not save template. Check templates.json or clear Save a Reusable Template to keep this widget only."));
                    return;
                }
            }
            board.apply(index,draft);
            origin.done();
        }));
        foot.pack_end(&save, false, false, 0);
        foot.pack_end(&cancel, false, false, 0);
        controls.add(&foot);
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
    ui::accessible_name(
        &item,
        &format!("{} · {}", tr(action), recipe.display_title()),
    );
    let row = ui::hbox(10);
    let icon = ui::icon(recipe.kind.icon(), 17);
    icon.style_context().add_class("tint");
    icon.style_context().add_class(recipe.tint.class());
    row.add(&icon);
    let label = ui::label(recipe.display_title(), "widget-title");
    label.set_max_width_chars(27);
    label.set_ellipsize(pango::EllipsizeMode::End);
    row.pack_start(&label, true, true, 0);
    row.add(&ui::label(tr(action), "caption"));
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
    origin: &Origin,
    title: &str,
    detail: &str,
    accept: impl Fn() + 'static,
    cancel: impl Fn() + 'static,
) {
    let (_, body) = origin.frame(page, title, "edit-delete-symbolic");
    body.add(&ui::paragraph(tr(detail), "muted"));
    let actions = ui::hbox(7);
    let yes = ui::button(tr("Remove"), "danger");
    yes.connect_clicked(move |button| {
        if button.is_mapped() {
            accept();
        }
    });
    let no = ui::button(tr("Keep"), "secondary");
    no.connect_clicked(move |button| {
        if button.is_mapped() {
            cancel();
        }
    });
    actions.pack_end(&no, false, false, 0);
    actions.pack_end(&yes, false, false, 0);
    body.add(&actions);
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
    group.style_context().add_class("pref-segments");
    let update = Rc::new(update);
    let mut first = None;
    for &(text, value) in options {
        let toggle = gtk::RadioButton::with_label(text);
        toggle.set_mode(false);
        if let Some(info) = toggle.accessible() {
            info.set_name(&format!("{name} · {text}"));
        }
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
