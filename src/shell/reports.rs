//! The report shortcut and palette only navigate. Access is checked again
//! at handoff, before a separate model/client review becomes available.
use super::*;
use crate::{
    locale::tr,
    support::{self, Mode},
};

impl Shell {
    /// A mapped Wayland toplevel may be covered or minimized. Pending
    /// clipboard operations and AI preflight must still own the active host.
    pub(crate) fn sensitive_action(&self, widget: &impl IsA<gtk::Widget>) -> bool {
        widget.is_sensitive()
            && self.in_front(widget)
            && widget
                .toplevel()
                .and_then(|host| host.downcast::<gtk::Window>().ok())
                .is_some_and(|host| host.is_active())
    }

    pub(crate) fn report_bug(self: &Rc<Self>) {
        // A second shortcut should raise the draft, not discard its edits.
        self.show(Page::Support(Mode::Bug));
    }

    pub(super) fn support_panel(self: &Rc<Self>, mode: Mode) -> gtk::Widget {
        let current = self.workspace_session.get();
        let source = Rc::downgrade(self);
        let owner = move || {
            source
                .upgrade()
                .filter(|s| {
                    s.workspace_session.get() == current
                        && !s.quitting.get()
                        && s.active_page() == Some(Page::Support(mode))
                })
                .ok_or_else(|| tr("Reopen this report in the current workspace."))
        };
        let ask = owner.clone();
        support::panel(
            self,
            mode,
            move |text| {
                let shell = ask()?;
                shell.review_evidence(text)
            },
            move |text| {
                let shell = owner()?;
                shell.agents.codex_report(&shell.project(), &text)?;
                shell.show(Page::Agents);
                Ok(())
            },
        )
    }

    pub(crate) fn review_evidence(self: &Rc<Self>, text: String) -> Result<(), &'static str> {
        self.explanation.stage(self, text)?;
        self.show(Page::Explanation);
        Ok(())
    }

    pub(crate) fn lock_private_tools(&self) {
        self.end_cycle();
        self.end_transitions();
        self.hide_performance_overlay();
        self.bridge.interrupt_reviews();
        self.revoke_support();
        crate::portals::stop();
    }

    pub(crate) fn revoke_support(&self) {
        self.agents.revoke_reports();
        support::revoke();
        self.explanation.revoke();
        self.close_page(Page::Explanation);
        let old_count = self.minimized.borrow().len();
        self.minimized
            .borrow_mut()
            .retain(|p| p.page != Page::Explanation);
        let count = self.minimized.borrow().len();
        if count != old_count {
            self.taskbar().restore_count(count);
        }
    }
}
