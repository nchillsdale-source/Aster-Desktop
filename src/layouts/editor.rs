//! Shared catalog in every mode. A verified Aster login adds an editable
//! draft above it. No change is written by Add, reorder, search or Reset.
use super::{
    catalog::{Catalog, MAX},
    config::{self, Config},
    xkb, Result, Scope,
};
use crate::{locale::tr, ui};
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

type Saved = (Config, Option<String>);
const PAGE: usize = 5;

pub(super) fn build(
    root: &gtk::Box,
    scope: Scope,
    catalog: Catalog,
    loaded: Result<Option<Saved>>,
    refresh: gtk::Button,
) {
    let editable = matches!(loaded, Ok(Some(_)));
    let error = loaded.as_ref().err().copied();
    let baseline = loaded
        .ok()
        .flatten()
        .unwrap_or_else(|| (Config::default_map(&catalog), None));
    let editor = Rc::new(Editor {
        groups: ui::vbox(6),
        refresh,
        badge: ui::label("", "layout-state"),
        switch_help: ui::paragraph("", "pref-help"),
        toggle: gtk::ComboBoxText::new(),
        save: ui::button(tr("Apply Layouts"), "primary"),
        reset: ui::button(tr("Reset Draft"), "secondary"),
        notice: ui::paragraph("", "pref-help"),
        search: gtk::SearchEntry::new(),
        choices: ui::vbox(3),
        pager: ui::hbox(5),
        page: Cell::default(),
        draft: RefCell::new(baseline.0.clone()),
        baseline: RefCell::new(baseline),
        busy: Cell::default(),
        editable,
        scope,
        catalog,
    });
    let header = ui::hbox(14);
    let intro = if editable {
        "Choose up to four layouts. The first starts at login. Apply changes when the order and shortcut are ready."
    } else {
        error.unwrap_or("Browse the installed layouts here. Your current desktop controls typing in this preview. Sign in to Aster to change layouts.")
    };
    header.pack_start(
        &ui::paragraph(
            tr(intro),
            if error.is_some() {
                "warning"
            } else {
                "pref-help"
            },
        ),
        true,
        true,
        0,
    );
    header.add(&editor.refresh);
    root.add(&header);
    if editable {
        editor.form(root);
        editor.groups();
    }
    let available = ui::preferences::group("");
    let title = ui::hbox(9);
    title.add(&ui::icon("aster-language", 22));
    title.pack_start(
        &ui::label(tr("Available Layouts"), "pref-title"),
        true,
        true,
        0,
    );
    title.add(&editor.pager);
    available.add(&title);
    editor
        .search
        .set_placeholder_text(Some(tr("Search by language, code or variant")));
    ui::accessible_name(&editor.search, tr("Search by language, code or variant"));
    editor.search.set_widget_name("layout-search");
    editor.search.style_context().add_class("aster-search");
    editor.search.set_max_length(96);
    editor
        .search
        .connect_search_changed(clone!(@weak editor => move |_| {
            editor.page.set(0);
            editor.results();
        }));
    available.add(&editor.search);
    available.add(&editor.choices);
    root.add(&available);
    editor.results();
    // Keep the controller alive only as long as the page. Its fields hold
    // children, never the root, and child signals capture it weakly.
    root.connect_map(move |_| editor.update());
    root.show_all();
}

struct Editor {
    scope: Scope,
    catalog: Catalog,
    editable: bool,
    baseline: RefCell<Saved>,
    draft: RefCell<Config>,
    busy: Cell<bool>,
    groups: gtk::Box,
    refresh: gtk::Button,
    badge: gtk::Label,
    switch_help: gtk::Label,
    toggle: gtk::ComboBoxText,
    notice: gtk::Label,
    save: gtk::Button,
    reset: gtk::Button,
    search: gtk::SearchEntry,
    choices: gtk::Box,
    pager: gtk::Box,
    page: Cell<usize>,
}

fn clear(row: &gtk::Box) {
    for child in row.children() {
        row.remove(&child);
    }
}

fn next_focus(row: &gtk::Box, preferred: &str) -> Option<gtk::Widget> {
    row.children()
        .into_iter()
        .filter(|w| w.is::<gtk::Button>() && w.is_sensitive())
        .min_by_key(|w| w.widget_name() != preferred)
}

impl Editor {
    fn form(self: &Rc<Self>, root: &gtk::Box) {
        let block = ui::preferences::group("");
        block.set_spacing(10);
        let heading = ui::hbox(9);
        heading.add(&ui::icon("aster-keyboard", 22));
        heading.pack_start(
            &ui::label(tr("Selected Layouts"), "pref-title"),
            true,
            true,
            0,
        );
        self.badge.set_widget_name("layout-state");
        heading.add(&self.badge);
        block.add(&heading);
        block.add(&self.groups);
        block.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let line = ui::hbox(10);
        let shortcut = ui::vbox(3);
        shortcut.add(&ui::label(tr("Switch Layouts"), "pref-title"));
        shortcut.add(&self.switch_help);
        line.pack_start(&shortcut, true, true, 0);
        self.toggle.set_widget_name("layout-toggle");
        ui::accessible_name(&self.toggle, tr("Switch Layouts"));
        self.toggle.set_valign(gtk::Align::Center);
        for &(code, label) in &self.catalog.switches {
            self.toggle.append(Some(code), tr(label));
        }
        self.toggle.set_active_id(Some(&self.draft.borrow().toggle));
        self.toggle
            .connect_changed(clone!(@weak self as editor => move |combo| {
                let Some(choice)=combo.active_id() else {return;};
                if editor.busy.get() || editor.draft.borrow().toggle==choice {return;}
                editor.draft.borrow_mut().toggle=choice.to_string();
                editor.dirty();
            }));
        line.add(&self.toggle);
        block.add(&line);
        root.add(&block);
        let actions = ui::hbox(7);
        self.reset.set_widget_name("layout-reset");
        self.save.set_widget_name("layout-apply");
        self.reset
            .connect_clicked(clone!(@weak self as editor => move |b| {
                if !b.is_mapped() || !b.is_sensitive(){return;}
                editor.draft.replace(editor.baseline.borrow().0.clone());
                editor.toggle.set_active_id(Some(&editor.draft.borrow().toggle));
                editor.groups();
                editor.results();
                editor.status("Draft reset. The saved layout is unchanged.",false);
                editor.search.grab_focus();
            }));
        self.save
            .connect_clicked(clone!(@weak self as editor => move |b| {
                if b.is_mapped() && b.is_sensitive(){editor.apply();}
            }));
        actions.set_halign(gtk::Align::End);
        actions.add(&self.reset);
        actions.add(&self.save);
        self.notice.set_widget_name("layout-status");
        self.status(
            if self.baseline.borrow().1.is_some() {
                "Saved for Aster on this computer. Other desktops keep their own layouts."
            } else {
                "English (US) is the starting suggestion. Apply to save your first Aster keymap."
            },
            false,
        );
        block.add(&self.notice);
        block.add(&actions);
    }

    fn update(&self) {
        let enabled = !self.busy.get();
        let draft = self.draft.borrow();
        let baseline = self.baseline.borrow();
        let changed = self.editable && *draft != baseline.0;
        self.refresh.set_sensitive(enabled && !changed);
        self.refresh.set_tooltip_text(Some(tr(if changed {
            "Apply or reset the draft before refreshing"
        } else {
            "Reload installed layouts and saved settings"
        })));
        let state = if self.busy.get() {
            "Checking"
        } else if changed {
            "Draft"
        } else if baseline.1.is_some() {
            "Saved"
        } else {
            "Suggested"
        };
        self.badge.set_text(&format!(
            "{} · {} {} {MAX}",
            tr(state),
            draft.groups.len(),
            tr("of")
        ));
        self.switch_help.set_text(tr(if draft.groups.len() > 1 {
            "Use this shortcut in any app."
        } else {
            "Add a second layout to enable a shortcut."
        }));
        self.toggle.set_sensitive(enabled && draft.groups.len() > 1);
        self.reset.set_sensitive(enabled && changed);
        // Saving a single US group is meaningful when the inherited host
        // locale would otherwise supply a different default at login.
        self.save
            .set_sensitive(enabled && self.editable && (changed || baseline.1.is_none()));
        self.groups.set_sensitive(enabled);
        self.choices.set_sensitive(enabled);
    }

    fn status(&self, message: &str, warning: bool) {
        self.notice.set_text(tr(message));
        let style = self.notice.style_context();
        if warning {
            style.add_class("warning");
        } else {
            style.remove_class("warning");
        }
    }

    fn dirty(&self) {
        self.update();
        let at_limit = self.draft.borrow().groups.len() == MAX;
        self.status(
            if at_limit {
                "All four slots are in use. Remove a layout to add another."
            } else if self.reset.is_sensitive() {
                "Changes are pending. Apply to save or reset to undo."
            } else if self.baseline.borrow().1.is_some() {
                "No changes to the saved layouts."
            } else {
                "Apply to save the suggested layout for Aster."
            },
            false,
        );
    }

    fn groups(self: &Rc<Self>) {
        clear(&self.groups);
        let draft = self.draft.borrow();
        for (index, key) in draft.groups.iter().enumerate() {
            let row = ui::hbox(7);
            row.add(&ui::label(&(index + 1).to_string(), "layout-rank"));
            row.pack_start(
                &ui::short(&self.catalog.names[key], "layout-name", 25),
                true,
                true,
                0,
            );
            row.add(&ui::short(&key.tag(), "layout-code", 15));
            for (delta, icon, label, allowed) in [
                (-1, "go-up-symbolic", "Move Up", index > 0),
                (
                    1,
                    "go-down-symbolic",
                    "Move Down",
                    index + 1 < draft.groups.len(),
                ),
                (0, "user-trash-symbolic", "Remove", draft.groups.len() > 1),
            ] {
                let button = ui::icon_button(
                    icon,
                    &format!("{} · {}", tr(label), self.catalog.names[key]),
                );
                let op = match delta {
                    -1 => "up",
                    1 => "down",
                    _ => "remove",
                };
                button.set_widget_name(&format!("layout-edit-{index}-{op}"));
                button.set_sensitive(allowed);
                button.connect_clicked(clone!(@weak self as editor => move |b| {
                    if !b.is_mapped() || !b.is_sensitive(){return;}
                    let target = {
                        let mut draft=editor.draft.borrow_mut();
                        if delta == 0 {
                            draft.groups.remove(index);
                            index.min(draft.groups.len().saturating_sub(1))
                        } else {
                            let dest = index.saturating_add_signed(delta);
                            draft.groups.swap(index, dest);
                            dest
                        }
                    };
                    editor.changed();
                    editor.focus_row(target, op);
                }));
                row.add(&button);
            }
            self.groups.add(&row);
        }
        drop(draft);
        self.groups.show_all();
        self.update();
    }

    fn changed(self: &Rc<Self>) {
        self.groups();
        self.results();
        self.dirty();
    }

    // Rebuilding a row removes GTK's focus widget. Follow the moved item
    // or the nearest remaining row, with a safe fallback for a single layout.
    fn focus_row(&self, target: usize, op: &str) {
        let id = format!("layout-edit-{target}-{op}");
        let button = self
            .groups
            .children()
            .get(target)
            .and_then(|w| w.downcast_ref::<gtk::Box>())
            .and_then(|row| next_focus(row, &id));
        if let Some(button) = button {
            button.grab_focus();
        } else {
            self.search.grab_focus();
        }
    }

    fn results(self: &Rc<Self>) {
        clear(&self.choices);
        clear(&self.pager);
        let items = self.catalog.matching(&self.search.text());
        let pages = items.len().div_ceil(PAGE);
        let page = self.page.get().min(pages.saturating_sub(1));
        let start = page * PAGE;
        let draft = self.draft.borrow();
        for &key in items.iter().skip(start).take(PAGE) {
            let row = ui::hbox(8);
            let title = &self.catalog.names[key];
            row.pack_start(&ui::short(title, "layout-name", 32), true, true, 0);
            row.add(&ui::short(&key.tag(), "layout-code", 18));
            if self.editable {
                let present = draft.groups.contains(key);
                let label = tr(if present { "Added" } else { "Add" });
                let add = ui::button(label, "layout-add");
                add.set_sensitive(!present && draft.groups.len() < MAX);
                add.set_widget_name(&if key.variant.is_empty() {
                    format!("layout-add-{}", key.code)
                } else {
                    format!("layout-add-{}-{}", key.code, key.variant)
                });
                let name = format!("{label} {title}");
                add.set_tooltip_text(Some(&name));
                ui::accessible_name(&add, &name);
                let key = key.clone();
                add.connect_clicked(clone!(@weak self as editor => move |b| {
                    if !b.is_mapped() || !b.is_sensitive() {return;}
                    editor.draft.borrow_mut().groups.push(key.clone());
                    editor.changed();
                    editor.search.grab_focus();
                    editor.search.select_region(0, -1);
                }));
                row.add(&add);
            } else {
                row.set_margin_top(5);
                row.set_margin_bottom(5);
            }
            self.choices.add(&row);
        }
        if items.is_empty() {
            self.choices
                .add(&ui::label(tr("No matching keyboard layouts."), "muted"));
        }
        if pages > 1 {
            let info = ui::label(
                &format!(
                    "{}–{} {} {}",
                    start + 1,
                    (start + PAGE).min(items.len()),
                    tr("of"),
                    items.len()
                ),
                "pref-help",
            );
            self.pager.pack_start(&info, true, true, 0);
            for (delta, icon, label, available) in [
                (-1, "go-previous-symbolic", "Previous Layouts", page > 0),
                (1, "go-next-symbolic", "Next Layouts", page + 1 < pages),
            ] {
                let button = ui::icon_button(icon, tr(label));
                let id = if delta < 0 {
                    "layout-previous"
                } else {
                    "layout-next"
                };
                button.set_widget_name(id);
                button.set_sensitive(available);
                button.connect_clicked(clone!(@weak self as editor => move |b| {
                    if b.is_mapped() && b.is_sensitive(){
                        editor.page.set(page.saturating_add_signed(delta));
                        editor.results();
                        if let Some(next) = next_focus(&editor.pager, id) {
                            next.grab_focus();
                        }
                    }
                }));
                self.pager.add(&button);
            }
        }
        self.choices.show_all();
        self.pager.show_all();
    }
}

impl Editor {
    fn apply(self: &Rc<Self>) {
        if !self.editable || self.busy.replace(true) {
            return;
        }
        let draft = self.draft.borrow().clone();
        if let Err(message) = draft.validate(&self.catalog) {
            self.status(message, true);
            self.busy.set(false);
            return;
        }
        let old = self.baseline.borrow().1.clone();
        self.update();
        self.status("Checking the proposed keymap…", false);
        let scope = self.scope.clone();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let proposal=draft.clone();
            let check=gio::spawn_blocking(move||xkb::check(&proposal)).await;
            let Some(active)=weak.upgrade() else {return;};
            if !active.save.is_mapped() {
                active.complete("Apply cancelled. Reopen this page and try again.",true);
                return;
            }
            if let Err(message)=check.unwrap_or(Err("Could not validate the keyboard map.")) {
                active.complete(message,true);
                return;
            }
            // GDK emits this signal when Wayland sends a replacement keymap.
            // Listen only for metadata around a save, never for key presses.
            let updated=Rc::new(Cell::new(false));
            let watcher=gdk::Keymap::for_display(&active.save.display()).map(|map| {
                let id=map.connect_keys_changed(clone!(@strong updated=>move |_| updated.set(true)));
                (map,id)
            });
            active.status("Saving layouts for Aster…",false);
            drop(active);
            let bytes=draft.render();
            let save=gio::spawn_blocking(move||{
                let root=scope.path().ok_or("Only an Aster login can apply layouts.")?;
                config::store(&root,old.as_deref(),&bytes)?;
                Ok::<_,&'static str>(bytes)
            }).await.unwrap_or(Err("Could not save keyboard layouts."));
            if save.is_ok() && !updated.get() {
                glib::timeout_future(Duration::from_millis(1400)).await;
            }
            if let Some((map,id))=watcher {map.disconnect(id);}
            if let Some(editor)=weak.upgrade(){
                match save {
                    Ok(bytes)=>{
                        editor.baseline.replace((draft,Some(bytes)));
                        editor.complete(if updated.get() {
                            "Saved. Wayland reported a keyboard map change."
                        } else {
                            "Saved for Aster. A live update was not confirmed. If needed, sign out and back in."
                        },false);
                    }
                    Err(message)=>editor.complete(message,true),
                }
            }
        });
    }
    fn complete(&self, message: &str, warning: bool) {
        self.busy.set(false);
        self.status(message, warning);
        self.update();
    }
}
