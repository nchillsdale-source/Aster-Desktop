//! Stow sensitive tools without closing them. Keep the actual content
//! unmapped, including its focus targets, while the neutral substitute is
//! visible. A translucent overlay would still expose the underlying pixels.
use super::super::Shell;
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::rc::Rc;

pub(super) struct Shield {
    original: glib::WeakRef<gtk::Widget>,
    replacement: glib::WeakRef<gtk::Widget>,
    no_show_all: bool,
    focus: glib::WeakRef<gtk::Widget>,
}

impl Shield {
    fn cover(shell: &Rc<Shell>, surface: gtk::Box, host: Option<gtk::Window>) -> Option<Self> {
        let content = surface.children().into_iter().next()?;
        let host = host.as_ref().unwrap_or_else(|| shell.controls());
        let focus = glib::WeakRef::new();
        focus.set(
            host.focused_widget()
                .filter(|w| w.is_ancestor(&content))
                .as_ref(),
        );
        let no_show_all = content.is_no_show_all();
        content.set_no_show_all(true);
        content.hide();
        let header = ui::window::header(
            tr("Presentation Mode"),
            "aster-presentation",
            tr("Close Window"),
        );
        let replacement = ui::window::wrap(&header, &shell.presentation_guard());
        surface.pack_start(&replacement, true, true, 0);
        replacement.show_all();
        if focus.upgrade().is_some() {
            replacement.child_focus(gtk::DirectionType::TabForward);
        }
        Some(Self {
            original: content.downgrade(),
            replacement: replacement.upcast::<gtk::Widget>().downgrade(),
            no_show_all,
            focus,
        })
    }

    fn reveal(self) {
        let Some(original) = self.original.upgrade() else {
            return;
        };
        let Some(replacement) = self.replacement.upgrade() else {
            return;
        };
        let Some(box_) = replacement
            .parent()
            .and_then(|w| w.downcast::<gtk::Box>().ok())
        else {
            return;
        };
        let focused = replacement.has_focus()
            || replacement
                .downcast_ref::<gtk::Box>()
                .is_some_and(|container| container.focus_child().is_some());
        box_.remove(&replacement);
        original.set_no_show_all(self.no_show_all);
        original.show();
        if focused {
            if let Some(focus) = self
                .focus
                .upgrade()
                .filter(|w| w.is_mapped() && w.is_sensitive())
            {
                super::super::stack::focus_control(&focus);
            }
        }
    }
}

impl Shell {
    pub(super) fn shield_tools(self: &Rc<Self>, enabled: bool) {
        if enabled {
            // Focus changes and unmap handlers can re-enter the shell.
            // Drop all stack borrows before touching any widgets.
            let tools = self
                .popup
                .borrow()
                .iter()
                .chain(self.background.borrow().iter())
                .chain(self.minimized.borrow().iter())
                .filter(|popup| popup.page.private_when_presenting())
                .map(|popup| (popup.surface.clone(), popup.host.clone()))
                .collect::<Vec<_>>();
            let shields = tools
                .into_iter()
                .filter_map(|(surface, host)| Shield::cover(self, surface, host))
                .collect();
            self.presentation.shields.replace(shields);
        } else {
            for shield in self.presentation.shields.take() {
                shield.reveal();
            }
        }
    }
}
