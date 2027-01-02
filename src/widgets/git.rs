//! A manual Git overview with explicit opt-in to event-driven refresh.
//! A saved recipe cannot grant access, supply a folder or cache branch names.
pub(super) mod metadata;

use super::{
    model::Kind,
    watch::{Feed, Scope},
    Board, Recipe, Workspace,
};
use crate::{ui, workspaces::Project};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

#[derive(Default)]
pub(super) struct State {
    root: RefCell<Option<PathBuf>>,
    live: Cell<bool>,
    feed: RefCell<Option<Rc<Feed>>>,
    mode: glib::WeakRef<gtk::ToggleButton>,
    status: glib::WeakRef<gtk::Label>,
    // GTK owns the only strong reference. Each explicit snapshot gets
    // its own token, so a removed card or revoked grant invalidates even a
    // response queued before the user returned to the same folder.
    snapshot: RefCell<Option<Arc<()>>>,
    label: glib::WeakRef<gtk::Label>,
    button: glib::WeakRef<gtk::Button>,
}

impl Board {
    pub(crate) fn configure_git(&self, project: &Project) {
        let board = self.active.borrow();
        if board.id != project.id {
            return;
        }
        board.agents.project(&project.name);
        let root = project.root.as_ref().filter(|_| project.access.overview);
        board.changes.configure(root);
        if board.git.root.borrow().as_ref() != root {
            board.library_changed();
            board.git.root.replace(root.cloned());
            board.git.reset();
        }
    }

    pub(crate) fn can_add_git(&self, project: &Project) -> Result<(), String> {
        let active = self.active.borrow();
        if project.id != active.id || project.root.is_none() {
            return Err("Open a project folder in Projects to use Git overview.".into());
        }
        if !project.access.overview || active.git.root.borrow().as_ref() != project.root.as_ref() {
            return Err("Enable Project overview in workspace permissions first.".into());
        }
        active.can_add_git()
    }

    pub(crate) fn add_git(&self, project: &Project) -> Result<(), String> {
        self.can_add_git(project)?;
        self.active.borrow().add_git()
    }
}

impl Workspace {
    pub(super) fn can_add_git(&self) -> Result<(), String> {
        if self.git.root.borrow().is_none() {
            return Err("Git overview needs a project with Project overview enabled.".into());
        }
        if self
            .desktop
            .borrow()
            .widgets
            .iter()
            .any(|c| c.recipe.kind == Kind::GitOverview)
        {
            return Err(
                "Git overview is already on this desktop. Select Refresh to update it.".into(),
            );
        }
        Ok(())
    }

    pub(super) fn add_git(self: &Rc<Self>) -> Result<(), String> {
        self.can_add_git()?;
        self.apply(None, Recipe::new(Kind::GitOverview));
        // The assistant promises a one-time read. Keep this separate from
        // the native gallery's explicit Live Git control.
        self.git.read();
        Ok(())
    }
}

impl State {
    /// Accessibility software can retain a GTK label after it leaves the
    /// canvas. Clear both forms of the snapshot before detaching controls.
    pub(super) fn detach(&self) {
        self.feed.take();
        self.snapshot.take();
        if let Some(toggle) = self.mode.upgrade() {
            toggle.set_sensitive(false);
        }
        self.mode.set(None);
        self.status.set(None);
        if let Some(label) = self.label.upgrade() {
            label.set_text("");
            label.set_tooltip_text(None);
        }
        if let Some(button) = self.button.upgrade() {
            button.set_sensitive(false);
        }
        self.label.set(None);
        self.button.set(None);
    }

    pub(super) fn attach(
        self: &Rc<Self>,
        outer: &gtk::Box,
        board: &Rc<Workspace>,
        index: usize,
        live: bool,
    ) {
        self.live.set(live);
        let row = ui::hbox(6);
        let label = ui::label("", "custom-text");
        label.set_max_width_chars(1);
        label.set_ellipsize(pango::EllipsizeMode::Middle);
        // One line per paragraph keeps a long branch name from pushing
        // the commit and operation out of the card. The tooltip is complete.
        label.set_lines(1);
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
        label.set_widget_name("git-overview-status");
        row.pack_start(&label, true, true, 0);
        let button = ui::icon_button("view-refresh-symbolic", "Refresh Git Overview");
        button.set_widget_name("git-overview-refresh");
        button.connect_clicked(glib::clone!(@weak self as state => move |button| {
            if button.is_mapped()
                && button.is_sensitive()
                && state.button.upgrade().as_ref() == Some(button)
            {
                if state.live.get() && state.feed.borrow().is_none() { state.reset(); }
                else { state.read(); }
            }
        }));
        button.connect_map(glib::clone!(@weak self as state => move |button| {
            if state.live.get() && state.button.upgrade().as_ref() == Some(button) { state.reset(); }
        }));
        button.connect_unmap(glib::clone!(@weak self as state => move |button| {
            if state.live.get() && state.button.upgrade().as_ref() == Some(button) {
                state.feed.take();
                state.snapshot.take();
            }
        }));
        row.add(&button);
        outer.pack_start(&row, true, true, 0);
        let footer = ui::hbox(6);
        let status = ui::label("", "caption");
        self.status.set(Some(&status));
        footer.pack_start(&status, true, true, 0);
        let toggle = gtk::ToggleButton::with_label("Live");
        toggle.style_context().add_class("widget-link");
        toggle.set_widget_name("git-overview-live");
        toggle.set_tooltip_text(Some(
            "Watch branch, commit and operation metadata while this desktop is visible",
        ));
        toggle.set_active(live);
        self.mode.set(Some(&toggle));
        toggle.connect_toggled(glib::clone!(@weak board => move |button| {
            if !button.is_mapped() || !button.is_sensitive() || board.git.mode.upgrade().as_ref() != Some(button) { return; }
            let mut desktop = board.desktop.borrow_mut();
            let Some(card) = desktop.widgets.get_mut(index).filter(|c| c.recipe.kind == Kind::GitOverview) else { return };
            card.recipe.live_git = button.is_active();
            drop(desktop);
            board.git.live.set(button.is_active());
            board.git.reset();
            board.save();
        }));
        footer.add(&toggle);
        outer.add(&footer);
        self.label.set(Some(&label));
        self.button.set(Some(&button));
        self.reset();
    }

    pub(super) fn reset(self: &Rc<Self>) {
        self.feed.take();
        self.snapshot.take();
        let enabled = self.root.borrow().is_some();
        if let Some(mode) = self.mode.upgrade() {
            mode.set_sensitive(enabled);
        }
        if let Some(status) = self.status.upgrade() {
            status.set_text(if !enabled {
                "Access paused"
            } else if self.live.get() {
                "Git metadata only"
            } else {
                "Manual refresh"
            });
        }
        if let Some(button) = self.button.upgrade() {
            button.set_sensitive(enabled);
        }
        if let Some(label) = self.label.upgrade() {
            label.set_tooltip_text(None);
            label.set_text(if enabled {
                "Refresh to read Git metadata"
            } else {
                "Project overview is off"
            });
        }
        if !self.live.get() || !self.button.upgrade().is_some_and(|b| b.is_mapped()) {
            return;
        }
        let Some(root) = self.root.borrow().clone() else {
            return;
        };
        let feed = Feed::start(
            root,
            Scope::Git,
            glib::clone!(@weak self as state => move |result| {
                match result {
                    Ok(batch) if batch.refresh_git => state.read(),
                    Err(reason) => {
                        state.feed.take();
                        state.snapshot.take();
                        if let Some(status) = state.status.upgrade() { status.set_text("Refresh to retry"); }
                        if let Some(label) = state.label.upgrade() {
                            label.set_text(reason);
                            label.set_tooltip_text(None);
                        }
                        if let Some(button) = state.button.upgrade() { button.set_sensitive(true); }
                    }
                    _ => {}
                }
            }),
        );
        self.feed.replace(Some(feed));
    }

    fn read(&self) {
        let (Some(label), Some(button)) = (self.label.upgrade(), self.button.upgrade()) else {
            return;
        };
        if !button.is_mapped() {
            return;
        }
        let Some(root) = self.root.borrow().clone() else {
            return;
        };
        let token = Arc::new(());
        let grant = Arc::downgrade(&token);
        self.snapshot.replace(Some(token));
        button.set_sensitive(false);
        if !self.live.get() || label.tooltip_text().is_none() {
            label.set_tooltip_text(None);
            label.set_text("Reading Git metadata…");
        }
        // A filesystem can stall. Never block GTK or keep a closed card
        // alive while waiting. Late answers carry no permission authority.
        let request = grant.clone();
        let (label, button) = (label.downgrade(), button.downgrade());
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || {
                metadata::overview(&root, || request.strong_count() != 0)
            })
            .await
            .unwrap_or(Err("Git overview unavailable"));
            let (Some(_), Some(label), Some(button)) =
                (grant.upgrade(), label.upgrade(), button.upgrade())
            else {
                return;
            };
            let text = result.as_deref().unwrap_or_else(|err| err);
            label.set_text(text);
            label.set_tooltip_text(Some(text));
            button.set_sensitive(true);
        });
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.detach();
    }
}
