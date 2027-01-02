//! Keep edits local to this Settings window. Switching sections preserves
//! a draft. Only Apply changes the running profile, including after import.
mod colors;
mod files;
mod glass;

use super::{decorations, model::*, preview};
use crate::{locale::tr, shell::Shell, ui, ui::preferences as pref};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

struct Studio {
    shell: Weak<Shell>,
    root: glib::WeakRef<gtk::Stack>,
    library: RefCell<Library>,
    draft: Cell<Design>,
    imported: RefCell<Option<Named>>,
    syncing: Cell<bool>,
    colors: colors::Colors,
    glass: glass::Controls,
    windows: decorations::Editor,
    sample: gtk::DrawingArea,
    status: gtk::Label,
    apply: gtk::Button,
    revert: gtk::Button,
}

pub(crate) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let root = gtk::Stack::new();
    root.set_widget_name("theme-studio");
    root.set_homogeneous(false);
    let main = ui::vbox(10);
    main.set_margin_end(8);
    root.add_named(&main, "studio");
    let library = Library::load();
    let initial = library.current;
    let editor = Rc::new_cyclic(|owner: &Weak<Studio>| {
        let sample = pref::preview(
            "theme-sample",
            tr("Theme preview"),
            glib::clone!(@strong owner => move |cr,w,h|{
                if let Some(e)=owner.upgrade(){preview::draw(cr,w,h,e.draft.get());}
            }),
        );
        sample.set_height_request(preview::HEIGHT);
        let colors = colors::Colors::new(owner);
        let glass = glass::Controls::new(owner, initial.glass);
        let windows = decorations::Editor::new(
            initial.decorations,
            glib::clone!(@strong owner => move |value|{
                if let Some(e)=owner.upgrade(){e.edit(|d|d.decorations=value);}
            }),
        );
        let cards = gtk::Stack::new();
        cards.set_homogeneous(false);
        for (id, child) in [
            ("colors", &colors.root),
            ("glass", &glass.root),
            ("windows", &windows.root),
        ] {
            cards.add_named(child, id);
        }
        let body = ui::vbox(10);
        body.set_margin_end(6);
        body.add(&sample);
        body.add(&cards);
        let scroll = ui::scroll(&body);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        // Each tab opens at the top. Keep its first control in view even
        // with large text. Watch the viewport, not the scrolling content,
        // and resize outside allocation only when crossing the breakpoint.
        let compact = Cell::new(false);
        scroll.connect_size_allocate(glib::clone!(@weak sample => move |_, area| {
            let short = area.height() < 300;
            if compact.replace(short) != short {
                glib::idle_add_local_once(glib::clone!(@weak sample => move || {
                    sample.set_height_request(if short { 90 } else { preview::HEIGHT });
                }));
            }
        }));
        let (tabs, buttons) = pref::choice_buttons(
            "",
            &[tr("Themes"), tr("Glass"), tr("Windows")],
            0,
            glib::clone!(@weak cards, @weak scroll => move |i|{
                cards.set_visible_child_name(["colors","glass","windows"][i]);
                scroll.vadjustment().set_value(0.);
            }),
        );
        for (btn, id) in buttons.iter().zip(["themes", "glass", "windows"]) {
            btn.set_widget_name(&format!("theme-tab-{id}"));
        }
        main.add(&tabs);
        main.pack_start(&scroll, true, true, 0);
        let footer = ui::hbox(8);
        let status = ui::paragraph("", "pref-help");
        status.set_widget_name("theme-status");
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        let apply = ui::button(tr("Apply"), "primary");
        let revert = ui::button(tr("Revert"), "secondary");
        apply.set_widget_name("theme-apply");
        revert.set_widget_name("theme-revert");
        revert.set_tooltip_text(Some(tr("Return to the current theme")));
        apply.connect_clicked(glib::clone!(@strong owner => move |button|{
            if let Some(e)=Studio::active(&owner, button){ e.apply(); }
        }));
        revert.connect_clicked(glib::clone!(@strong owner => move |button|{
            if let Some(e)=Studio::active(&owner, button){e.reset();}
        }));
        footer.pack_start(&status, true, true, 0);
        footer.add(&revert);
        footer.add(&apply);
        main.add(&footer);
        Studio {
            shell: Rc::downgrade(shell),
            root: root.downgrade(),
            library: RefCell::new(library),
            draft: Cell::new(initial),
            imported: RefCell::new(None),
            syncing: Cell::new(false),
            colors,
            glass,
            windows,
            sample,
            status,
            apply,
            revert,
        }
    });
    editor.reset();
    let contrast = Cell::new(crate::accessibility::high_contrast());
    main.connect_map(glib::clone!(@weak editor => move |_|{
        let current=crate::accessibility::high_contrast();
        if contrast.replace(current)!=current {editor.refresh();}
    }));
    // The page owns the editor. Child signals use Weak so a closed
    // Settings window releases the editor and all its controls together.
    root.connect_destroy(move |_| {
        let _ = &editor;
    });
    root.upcast()
}

impl Studio {
    // Settings keeps the draft alive across pages. An activation queued
    // before leaving the editor must not commit or discard that draft.
    fn active(owner: &Weak<Self>, control: &impl IsA<gtk::Widget>) -> Option<Rc<Self>> {
        let editor = owner.upgrade()?;
        let shell = editor.shell.upgrade()?;
        (control.is_sensitive() && !shell.presenting() && shell.in_front(control)).then_some(editor)
    }

    fn edit(&self, update: impl FnOnce(&mut Design)) {
        if self.syncing.get() {
            return;
        }
        let mut next = self.draft.get();
        update(&mut next);
        self.draft.set(next);
        self.refresh();
    }

    fn refresh(&self) {
        if self.syncing.get() {
            return;
        }
        let valid = self.colors.valid();
        let pending = self.draft.get() != self.library.borrow().current;
        self.revert.set_sensitive(pending || !valid);
        self.apply.set_sensitive(pending && valid);
        self.glass
            .sliders
            .set_sensitive(self.draft.get().glass.enabled);
        self.colors.refresh(self);
        self.sample.queue_draw();
        self.status.set_text(tr(if !valid {
            "Enter six hex digits, like #7dd0ff."
        } else if crate::accessibility::high_contrast() {
            "High contrast overrides colors and glass."
        } else if pending {
            "Preview only · Apply to use this theme."
        } else {
            "Current theme"
        }));
    }

    fn select(&self, index: usize) {
        if self.syncing.get() {
            return;
        }
        let defaults = presets();
        if index == 0 {
            let current = self.library.borrow().current;
            self.display(current, "");
        } else if let Some((_, d)) = defaults.get(index - 1) {
            self.display(*d, "");
        } else {
            let saved = self
                .library
                .borrow()
                .saved
                .get(index - 1 - defaults.len())
                .cloned();
            if let Some(theme) = saved.or_else(|| self.imported.borrow().clone()) {
                self.display(theme.design, &theme.name);
            }
        }
    }

    fn display(&self, d: Design, name: &str) {
        self.syncing.set(true);
        self.draft.set(d);
        self.colors.sync(d, name);
        self.glass.sync(d.glass);
        self.windows.sync(d.decorations);
        self.syncing.set(false);
        self.refresh();
    }

    fn reset(&self) {
        self.rebuild_choices(0);
        self.select(0);
    }

    fn rebuild_choices(&self, index: usize) {
        self.syncing.set(true);
        let list = &self.colors.themes;
        list.remove_all();
        list.append_text(tr("Current theme"));
        for (name, _) in presets() {
            list.append_text(name);
        }
        for saved in &self.library.borrow().saved {
            list.append_text(&format!("{} · {}", tr("Saved"), saved.name));
        }
        if self.imported.borrow().is_some() {
            list.append_text(tr("Imported theme"));
        }
        list.set_active(Some(index as u32));
        self.syncing.set(false);
    }

    fn write(&self, lib: Library) -> bool {
        if lib.write().is_err() {
            self.status
                .set_text(tr("Could not save themes. No changes were applied."));
            return false;
        }
        self.library.replace(lib);
        true
    }

    fn apply(&self) {
        if !self.colors.valid() {
            return;
        }
        let mut lib = self.library.borrow().clone();
        lib.current = self.draft.get();
        if self.write(lib) {
            super::activate(self.draft.get());
            if let Some(shell) = self.shell.upgrade() {
                if let Some(panel) = shell.panel.get() {
                    panel.refresh_accessibility();
                }
            }
            self.refresh();
            if !crate::accessibility::high_contrast() {
                self.status.set_text(tr("Theme applied"));
            }
        }
    }
}
