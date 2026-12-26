//! One row owns the built-in tools, user pins and transient running windows.
//! Only shortcuts have persistent identities. Live client handles are never
//! written to disk, and the project switcher always stays at the far end.
use super::*;
use crate::launcher::Shortcut;
use std::collections::HashMap;

pub(super) struct Builtins {
    buttons: Vec<(&'static str, gtk::Button)>,
    divider: gtk::Separator,
}

impl Tasks {
    pub(super) fn can_anchor(room: i32) -> bool {
        // At exceptionally small widths give scrolling the full space.
        // Otherwise reserve enough for Start, the arrows and a task icon.
        room >= 200
    }

    pub(crate) fn tools(&self, buttons: Vec<(&'static str, gtk::Button)>, divider: gtk::Separator) {
        for (key, button) in &buttons {
            self.draggable(button, Shortcut::Tool((*key).into()));
            self.content.add(button);
        }
        divider.set_no_show_all(true);
        self.content.add(&divider);
        self.builtins
            .set(Builtins { buttons, divider })
            .unwrap_or_else(|_| unreachable!("one toolbar per panel"));
        self.render();
    }

    fn tool_ids(&self) -> Vec<&'static str> {
        self.builtins
            .get()
            .map(|tools| tools.buttons.iter().map(|t| t.0).collect())
            .unwrap_or_default()
    }

    pub(super) fn native(&self, child: &gtk::Widget) -> bool {
        self.builtins.get().is_some_and(|tools| {
            child == tools.divider.upcast_ref::<gtk::Widget>()
                || tools
                    .buttons
                    .iter()
                    .any(|(_, b)| child == b.upcast_ref::<gtk::Widget>())
        })
    }

    fn candidates(&self) -> Vec<(Shortcut, gtk::Widget)> {
        let mut entries = Vec::new();
        if let Some(builtins) = self.builtins.get() {
            entries.extend(
                builtins.buttons.iter().map(|(name, widget)| {
                    (Shortcut::Tool((*name).into()), widget.clone().upcast())
                }),
            );
        }
        entries.extend(self.tiles.borrow().iter().filter_map(|tile| {
            tile.pin()
                .map(|id| (Shortcut::App(id.into()), tile.cell.clone().upcast()))
        }));
        entries
    }

    pub(super) fn apply_order(&self) {
        let Some(builtins) = self.builtins.get() else {
            return;
        };
        let slots = self.candidates().into_iter().collect::<HashMap<_, _>>();
        let sequence = self.launcher.shortcuts(&self.tool_ids());
        // Keep the original Start/Search rule only while the two really do
        // form the first group. A user-created arrangement has no fixed rule.
        let rule = matches!(&sequence[..], [Shortcut::Tool(a), Shortcut::Tool(b),..] if a == "start" && b == "search");
        builtins.divider.set_visible(rule);
        // Move the original widget only when its place in the saved order
        // changes. Keeping the very same button preserves drag targets,
        // keyboard navigation, the settings menu and accessibility names.
        let anchor = Self::can_anchor(self.max_width.get())
            && matches!(sequence.first(), Some(Shortcut::Tool(id)) if id == "start");
        if self.start.get_visible() != anchor {
            if let Some((_, button)) = builtins.buttons.iter().find(|(id, _)| *id == "start") {
                let (from, to) = if anchor {
                    (&self.content, &self.start)
                } else {
                    (&self.start, &self.content)
                };
                let focused = button.is_focus();
                from.remove(button);
                to.add(button);
                self.start.set_visible(anchor);
                if focused {
                    button.grab_focus();
                }
            }
        }
        let mut position = 0;
        for (index, key) in sequence.iter().enumerate().skip(usize::from(anchor)) {
            if let Some(widget) = slots.get(key) {
                self.content.reorder_child(widget, position);
                position += 1;
                if index == 1 && rule {
                    self.content.reorder_child(&builtins.divider, position);
                    position += 1;
                }
            }
        }
    }

    pub(super) fn draggable(&self, button: &gtk::Button, source: Shortcut) {
        ui::reorder::bind(
            button,
            self.order_revision.clone(),
            clone!(@strong self.owner as owner => move || owner.upgrade().map(|tasks| tasks.candidates()).unwrap_or_default()),
            clone!(@strong self.owner as owner => move |target| {
                let Some(tasks) = owner.upgrade() else { return };
                let saved = tasks.launcher.move_shortcut(&tasks.tool_ids(), &source, &target);
                tasks.save_status(saved);
            }),
        );
    }
}
