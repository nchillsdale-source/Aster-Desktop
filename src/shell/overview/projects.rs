//! Use the same local GTK gesture as the task strip. Aster keeps the
//! entire operation inside Overview, including the original window ID,
//! project membership and the destination buttons under the pointer.
use super::*;
use glib::clone;

struct Destination {
    button: gtk::Button,
    icon: gtk::Image,
    name: String,
    id: Option<u64>,
}

pub(super) struct Moves {
    destinations: Vec<Destination>,
    source: glib::WeakRef<gtk::Button>,
    epoch: Rc<Cell<u64>>,
    revision: u64,
}

impl Grid {
    pub(super) fn add_move_bar(self: &Rc<Self>, root: &gtk::Box, shell: &Shell) {
        if !shell.taskbar().windows().supported() {
            return;
        }
        let tasks = shell.taskbar().tasks();
        let bar = ui::hbox(7);
        bar.set_widget_name("overview-move-bar");
        bar.add(&ui::label(tr("Move to"), "caption"));
        let row = ui::hbox(5);
        let scroll = ui::scroll(&row);
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        let choices = std::iter::once((None, tr("All Workspaces").to_owned())).chain(
            tasks
                .project_choices()
                .into_iter()
                .map(|(id, name)| (Some(id), name)),
        );
        let mut destinations = Vec::new();
        for (index, (id, name)) in choices.enumerate() {
            let button = gtk::Button::new();
            button.set_widget_name(&format!(
                "overview-target-{}",
                id.map_or_else(|| "all".into(), |id| id.to_string())
            ));
            button.style_context().add_class("overview-target");
            let line = ui::hbox(6);
            let icon = ui::icon("folder-symbolic", 15);
            line.add(&icon);
            // Preserve the distinguishing end of similarly named projects.
            // A minimum width keeps GTK from squeezing every button down
            // to just an ellipsis before allowing the row to scroll.
            let label = ui::short(&name, "caption", 18);
            label.set_width_chars(name.chars().count().min(18) as i32);
            label.set_ellipsize(pango::EllipsizeMode::Middle);
            line.add(&label);
            button.add(&line);
            button.connect_clicked(clone!(@weak self as view => move |button| {
                if button.is_mapped() && !view.dragging() {
                    if let Some(target) = view.selection() {
                        view.assign_to(target, index);
                    }
                }
            }));
            button.connect_key_press_event(clone!(@weak self as view => @default-return glib::Propagation::Proceed, move |_, event| {
                let Some(moves) = view.moves.get() else { return glib::Propagation::Proceed };
                let last = moves.destinations.len() - 1;
                let next = match event.keyval() {
                    key::Left => index.saturating_sub(1),
                    key::Right => (index + 1).min(last),
                    key::Home => 0,
                    key::End => last,
                    key::Down => {
                        if let Some(entry) = view.entry.upgrade() {
                            entry.grab_focus_without_selecting();
                        }
                        return glib::Propagation::Stop;
                    }
                    _ => return glib::Propagation::Proceed,
                };
                moves.destinations[next].button.grab_focus();
                glib::Propagation::Stop
            }));
            row.add(&button);
            destinations.push(Destination {
                button,
                icon,
                id,
                name,
            });
        }
        // Keep the row on one line. Tab and arrow focus scroll with it.
        let adjustment = scroll.hadjustment();
        let arrow = |forward: bool| {
            let button = if forward {
                ui::icon_button("go-next-symbolic", tr("More workspaces"))
            } else {
                ui::icon_button("go-previous-symbolic", tr("Previous workspaces"))
            };
            button.show_all();
            button.set_no_show_all(true);
            button.hide();
            let offset = if forward { 0.7 } else { -0.7 };
            button.connect_clicked(clone!(@weak adjustment => move |_| {
                adjustment.set_value(adjustment.value() + adjustment.page_size() * offset);
            }));
            button
        };
        let back = arrow(false);
        let next = arrow(true);
        let update = clone!(@weak back, @weak next => move |a: &gtk::Adjustment| {
            let overflow = a.upper() > a.page_size() + 1.0;
            back.set_visible(overflow);
            next.set_visible(overflow);
            back.set_sensitive(a.value() > 0.);
            next.set_sensitive(a.value() + a.page_size() < a.upper() - 1.);
        });
        adjustment.connect_changed(update.clone());
        adjustment.connect_value_changed(update);
        bar.add(&back);
        bar.pack_start(&scroll, true, true, 0);
        bar.add(&next);
        root.add(&bar);
        root.reorder_child(&bar, 1);
        let _ = self.moves.set(Moves {
            destinations,
            source: glib::WeakRef::new(),
            epoch: Rc::default(),
            revision: shell.workspace_revision.get(),
        });
    }

    pub(super) fn describe_moves(&self) {
        let Some(moves) = self.moves.get() else {
            return;
        };
        let selected = self.results.borrow().get(self.cursor.get()).copied();
        let items = self.items.borrow();
        let card = selected.and_then(|i| items.get(i)).filter(|c| c.assignable);
        for target in &moves.destinations {
            let button = &target.button;
            button.set_sensitive(card.is_some());
            let assigned = card.is_some_and(
                |item| matches!(item.target, Target::Window(_, project) if project == target.id),
            );
            let symbol = if assigned {
                button.style_context().add_class("assigned");
                "object-select-symbolic"
            } else {
                button.style_context().remove_class("assigned");
                if target.id.is_some() {
                    "folder-symbolic"
                } else {
                    "view-grid-symbolic"
                }
            };
            target
                .icon
                .set_from_icon_name(Some(symbol), gtk::IconSize::Menu);
            if let Some(item) = card {
                let hint = format!(
                    "{} · {} · {}",
                    item.title,
                    if assigned {
                        tr("Current assignment")
                    } else {
                        tr("Move to")
                    },
                    target.name
                );
                button.set_tooltip_text(Some(&hint));
                ui::accessible_name(button, &hint);
            }
        }
    }

    pub(super) fn focus_moves(&self) -> bool {
        let Some(moves) = self.moves.get() else {
            return false;
        };
        let Some(Target::Window(_, assigned)) = self.selection() else {
            return false;
        };
        if let Some(target) = moves
            .destinations
            .iter()
            .find(|t| t.id == assigned && t.button.is_sensitive())
        {
            target.button.grab_focus();
            return true;
        }
        false
    }

    pub(super) fn move_button(self: &Rc<Self>, item: &Card, index: usize) -> gtk::Button {
        let button = gtk::Button::new();
        button.set_widget_name(&format!("overview-move-{index}"));
        let line = ui::hbox(5);
        line.add(&ui::icon("folder-symbolic", 14));
        line.pack_start(&ui::short(&item.workspace, "caption", 20), true, true, 0);
        button.add(&line);
        let hint = format!(
            "{} · {} · {}",
            tr("Move window · Ctrl+M"),
            item.title,
            item.workspace
        );
        button.set_tooltip_text(Some(&hint));
        ui::accessible_name(&button, &hint);
        button.connect_clicked(clone!(@weak self as view => move |button| {
            if button.is_mapped() {
                view.select(index);
                view.focus_moves();
            }
        }));
        button
    }

    pub(super) fn dragging(&self) -> bool {
        self.moves
            .get()
            .and_then(|m| m.source.upgrade())
            .is_some_and(|button| {
                button.is_mapped() && button.style_context().has_class("task-moving")
            })
    }

    pub(super) fn invalidate_drag(&self) {
        if let Some(moves) = self.moves.get() {
            moves.epoch.set(moves.epoch.get().wrapping_add(1));
            moves.source.set(None);
        }
    }

    pub(super) fn enable_drag(self: &Rc<Self>, button: &gtk::Button, item: &Card, index: usize) {
        let Some(moves) = self.moves.get() else {
            return;
        };
        let target = item.target;
        ui::reorder::bind(
            button,
            moves.epoch.clone(),
            clone!(@weak self as view, @weak button => @default-return vec![], move || {
                let Some(moves) = view.moves.get() else { return vec![] };
                view.select(index);
                moves.source.set(Some(&button));
                moves.destinations.iter().enumerate()
                    .map(|(i, item)| (i, item.button.clone().upcast())).collect()
            }),
            clone!(@weak self as view => move |index| view.assign_to(target, index)),
        );
    }

    fn assign_to(self: &Rc<Self>, target: Target, index: usize) {
        let Some(shell) = self.shell.upgrade().filter(|_| self.content.is_mapped()) else {
            return;
        };
        let Some(moves) = self.moves.get() else {
            return;
        };
        let Some(destination) = moves.destinations.get(index) else {
            return;
        };
        let Target::Window(id, previous) = target else {
            return;
        };
        let tasks = shell.taskbar().tasks();
        if shell.workspace_revision.get() == moves.revision
            && tasks.matches_window(id, previous)
            && (previous == destination.id || tasks.assign(id, destination.id))
        {
            shell.message(&format!("{} · {}", tr("Show Window On"), destination.name));
        } else {
            shell.message(tr("This window changed. Select it again."));
        }
        if let Some(entry) = self.entry.upgrade() {
            entry.grab_focus_without_selecting();
        }
        self.queue_refresh();
    }
}
