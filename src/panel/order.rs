//! The tray stays in a visually separate group from project shortcuts.
//! Its contents are session-wide settings, so switching a workspace cannot
//! unexpectedly move a clock or a clipboard button under the pointer.
use super::*;

impl Glyph {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Logo => "start",
            Self::Search => "search",
            Self::Projects => "projects",
            Self::Agents => "agents",
            Self::Terminal => "terminal",
            Self::Assistant => "assistant",
            Self::Widgets => "widgets",
            Self::Files => "files",
            Self::Clipboard => "clipboard",
            Self::Bin => "trash",
            Self::System => "system",
            Self::Status => "status",
            Self::Settings => "settings",
            Self::Keyboard => "keyboard",
            Self::Power | Self::Expand => "session",
        }
    }
}

impl Panel {
    fn tray_buttons(&self) -> Vec<(&'static str, gtk::Button)> {
        let mut buttons = self
            .tools
            .iter()
            .filter(|item| item.button.parent().as_ref() == Some(self.tray.upcast_ref()))
            .map(|item| (item.mark.key(), item.button.clone()))
            .collect::<Vec<_>>();
        buttons.insert(
            buttons.len().saturating_sub(1),
            ("clock", self.clock.clone()),
        );
        buttons
    }

    pub(super) fn setup_tray_order(self: &Rc<Self>) {
        let buttons = self.tray_buttons();
        let mut order = crate::config::load::<Vec<String>>("tray-order");
        let mut seen = std::collections::HashSet::new();
        order.retain(|key| buttons.iter().any(|(id, _)| *id == key) && seen.insert(key.clone()));
        // Keep existing custom orders. The former joint control becomes
        // the bell, with the new monitor beside it on the first upgrade.
        if let Some(bell) = order.iter().position(|id| id == "status") {
            if seen.insert("system".to_owned()) {
                order.insert(bell, "system".to_owned());
            }
        }
        for (id, _) in &buttons {
            if seen.insert((*id).into()) {
                order.push((*id).into());
            }
        }
        self.position_tray(&order);
        let order = Rc::new(RefCell::new(order));
        let revision = Rc::new(Cell::new(0u64));
        for (source, button) in buttons {
            ui::reorder::bind(
                &button,
                revision.clone(),
                glib::clone!(@weak self as panel => @default-return vec![], move || panel.tray_buttons().into_iter()
                    .map(|(id,button)|(id.to_owned(),button.upcast())).collect()),
                glib::clone!(@weak self as panel, @strong order, @strong revision => move |target| {
                    let mut next = order.borrow().clone();
                    if !ui::reorder::relocate(&mut next,&source.to_owned(),&target) { return; }
                    if crate::config::save("tray-order",&next).is_err() {
                        if let Some(shell) = panel.shell.upgrade() { shell.message("Could not save tray order."); }
                        return;
                    }
                    panel.position_tray(&next);
                    revision.set(revision.get().wrapping_add(1));
                    order.replace(next);
                }),
            );
        }
    }

    fn position_tray(&self, order: &[String]) {
        // The application-owned status area stays grouped before the
        // rearrangeable Aster controls and is never serialized as a pin.
        self.tray.reorder_child(&self.indicators, 0);
        let buttons = self.tray_buttons();
        for (i, key) in order.iter().enumerate() {
            if let Some((_, widget)) = buttons.iter().find(|(id, _)| *id == key) {
                self.tray.reorder_child(widget, i as i32 + 1);
            }
        }
        // Keep the divider immediately before the clock for the default
        // ending. A hidden button can come back without changing the order.
        if let Some(rule) = self
            .tray
            .children()
            .iter()
            .find(|w| w.is::<gtk::Separator>())
        {
            rule.set_no_show_all(true);
            self.tray.reorder_child(rule, (order.len() - 1) as i32);
        }
        self.refresh_tray_visibility();
    }

    pub(super) fn refresh_tray_visibility(&self) {
        let children = self.tray.children();
        let icons: Vec<_> = children
            .iter()
            .filter(|w| !w.is::<gtk::Separator>() && w.get_visible())
            .collect();
        let Some(rule) = children.iter().find(|w| w.is::<gtk::Separator>()) else {
            return;
        };
        let clock = self.clock.upcast_ref::<gtk::Widget>();
        let session = self
            .tools
            .last()
            .map(|tool| tool.button.upcast_ref::<gtk::Widget>());
        // Reordering the clock or hiding one side must not leave an orphan
        // divider. Preserve the tray's own position when all items are hidden.
        let mut end = children.iter().rev();
        let suffix = end.next() == session && end.next() == Some(clock) && end.next() == Some(rule);
        rule.set_visible(
            suffix
                && icons.len() > 2
                && self.clock.get_visible()
                && session.is_some_and(|w| w.get_visible()),
        );
        self.tray.set_no_show_all(true);
        self.tray.set_visible(!icons.is_empty());
    }
}
