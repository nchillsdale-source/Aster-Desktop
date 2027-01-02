//! Native commands have their own review surface. They are matched only
//! against the user's current edit, never against model output, the previous
//! conversation or an agent's result. No transcript entry is produced.
use super::*;
use crate::{
    guidance::intent,
    shell::{actions::Plan, Page},
};

impl Chat {
    pub(super) fn local_ai(&self) -> bool {
        self.shell.upgrade().is_some_and(|shell| {
            let project = shell.project();
            project.id == self.workspace && project.access.local_ai
        })
    }

    /// Turning off Ollama leaves a useful, entirely offline assistant.
    /// A command without a recognized shape has no implicit fallback in
    /// this mode, even if the local service becomes available mid-session.
    pub(super) fn offline(&self) -> bool {
        self.desktop_only.get() || self.models.borrow().is_empty() || !self.local_ai()
    }

    pub(super) fn handle_command(self: &Rc<Self>, prompt: &str) -> bool {
        if ["/aster", "/aster help"]
            .iter()
            .any(|word| prompt.eq_ignore_ascii_case(word))
        {
            self.examples();
            return true;
        }
        let Some(shell) = self.shell.upgrade() else {
            return true;
        };
        if shell.project().id != self.workspace {
            return true;
        }
        let result = match intent::parse(prompt) {
            Ok(Some(command)) => shell.plan_action(command),
            Ok(None) if !self.offline() => return false,
            Ok(None) => Err(tr(
                "No matching desktop action. Choose Actions for examples or make an agent task.",
            )
            .into()),
            Err(message) => Err(message),
        };
        match result {
            Ok(plan) => self.review_action(plan),
            Err(message) => self.warn(message),
        }
        true
    }

    pub(super) fn warn(self: &Rc<Self>, message: String) {
        self.warning.replace(Some(message));
        self.render();
    }

    /// This is a draft transfer, not another model transport. Only the text
    /// currently visible in the editor is copied. If the target draft is
    /// occupied the user's text remains intact in both places.
    pub(super) fn task(self: &Rc<Self>, editor: &gtk::TextBuffer) {
        if self.request.borrow().is_some() {
            return;
        }
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        if shell.project().id != self.workspace {
            return;
        }
        let text = self.draft.borrow().trim().to_owned();
        if let Err(message) = shell.stage_agent_task(&text) {
            self.warn(message);
        } else {
            // Assistant stays open underneath Agent Center. Use its
            // normal changed handler to clear both the model and the
            // visible editor, including the Send button's sensitivity.
            editor.set_text("");
        }
    }

    fn back(self: &Rc<Self>, title: &str) -> gtk::Button {
        let cancel = ui::button(tr(title), "secondary");
        cancel.set_widget_name("assistant-action-back");
        cancel.connect_clicked(glib::clone!(@weak self as chat => move |button| {
            if button.is_mapped() { chat.render(); }
        }));
        cancel
    }

    fn sheet(&self, title: &str) -> Option<gtk::Box> {
        let root = self.view.upgrade().filter(|v| v.is_mapped())?;
        for child in root.children() {
            root.remove(&child);
        }
        let head = ui::window::header(tr(title), "system-users-symbolic", tr("Close Assistant"));
        head.add(&ui::label(tr("On This Desktop"), "action-scope"));
        Some(ui::window::body(&root, &head, 12))
    }

    /// Examples populate the editor. Even a direct click on an example
    /// cannot commit a change. Preserve any existing draft by making the
    /// list read-only until the user clears it.
    pub(super) fn examples(self: &Rc<Self>) {
        if self.request.borrow().is_some() {
            return;
        }
        let Some(root) = self.sheet("Desktop Actions") else {
            return;
        };
        // The command parser accepts these literal examples. Translate the
        // surrounding labels, but show exactly what the editor will receive.
        let phrases = [
            ("Panel", "Change my taskbar to a centered Dock"),
            ("Wallpaper", "Switch my wallpaper to Emberfall"),
            ("Projects", "Open Project Workspaces"),
            ("Terminal", "Open three terminal tabs in this project"),
            ("Widgets", "Add a Git overview widget"),
            ("Agents", "Show me which agents are currently working"),
        ];
        let content = ui::vbox(9);
        content.set_margin_end(6);
        let current = self.draft.borrow().trim().to_owned();
        let empty = current.is_empty()
            || current.eq_ignore_ascii_case("/aster")
            || current.eq_ignore_ascii_case("/aster help");
        let subtitle = if empty {
            "Choose an example to edit. Review each change before applying it. No AI service is needed."
        } else {
            "Your current draft is safe. Clear it to insert an example, or go back to edit it."
        };
        content.add(&wrapped(tr(subtitle), "muted"));
        let diagnose = ui::button(tr("Troubleshoot with Assistant"), "secondary");
        diagnose.set_widget_name("assistant-evidence");
        diagnose.connect_clicked(glib::clone!(@weak self as chat=>move |b| {
            if let Some(shell)=chat.shell.upgrade().filter(|s|s.in_front(b)){
                shell.show(crate::shell::Page::Support(crate::support::Mode::Explain));
            }
        }));
        content.add(&diagnose);
        for (section, phrase) in phrases {
            let button = gtk::Button::new();
            button.set_sensitive(empty);
            button.style_context().add_class("action-example");
            let text = ui::vbox(3);
            text.add(&ui::label(tr(section), "caption"));
            text.add(&wrapped(phrase, "workspace-title"));
            if section == "Wallpaper" {
                text.add(&wrapped(
                    tr(crate::widgets::wallpaper::PRESET_HELP),
                    "caption",
                ));
            }
            button.add(&text);
            button.set_tooltip_text(Some(phrase));
            button.connect_clicked(glib::clone!(@weak self as chat => move |button| {
                if !button.is_mapped() || !empty { return; }
                chat.warning.take();
                chat.draft.replace(phrase.to_owned());
                chat.render();
            }));
            content.add(&button);
        }
        content.add(&wrapped(tr("To open a saved project, type “Open workspace” followed by its name. Start any request with /aster to keep it on this desktop."), "caption"));
        root.pack_start(&ui::scroll(&content), true, true, 0);
        let foot = ui::hbox(8);
        let back = self.back("Back");
        foot.add(&back);
        let help = ui::button(tr("Aster User Guide"), "secondary");
        help.connect_clicked(glib::clone!(@weak self as chat=>move |_| {
            if let Some(shell) = chat.shell.upgrade() { shell.show(Page::Guide(crate::shell::GuideOrigin::Assistant)); }
        }));
        foot.pack_end(&help, false, false, 0);
        root.add(&foot);
        root.show_all();
        back.grab_focus();
    }

    fn review_action(self: &Rc<Self>, plan: Plan) {
        let Some(root) = self.sheet("Review Action") else {
            return;
        };
        let content = ui::vbox(13);
        content.set_margin_end(6);
        let question = wrapped(self.draft.borrow().trim(), "chat-text");
        question.set_selectable(true);
        content.add(&question);
        let card = ui::vbox(9);
        card.set_widget_name("assistant-action-review");
        card.style_context().add_class("action-card");
        card.add(&wrapped(&plan.title, "chat-heading"));
        let summary = wrapped(&plan.detail, "muted");
        summary.set_selectable(true);
        card.add(&summary);
        if let Some(message) = &plan.warning {
            card.add(&wrapped(message, "warning"));
        }
        content.add(&card);
        content.add(&wrapped(
            tr("This request stays in Aster. It is excluded from AI chat history."),
            "caption",
        ));
        root.pack_start(&ui::scroll(&content), true, true, 0);
        let foot = ui::hbox(8);
        let back = self.back("Cancel");
        // A second click at the original Review location can only cancel.
        foot.pack_end(&back, false, false, 0);
        let approve = ui::button(tr(plan.accept), "primary");
        approve.set_widget_name("assistant-action-approve");
        approve.connect_clicked(glib::clone!(@weak self as chat => move |button| {
            if !chat.active(button) { return; }
            let Some(shell) = chat.shell.upgrade() else { return };
            button.set_sensitive(false);
            // The action can itself switch projects. Charge the approval
            // to the workspace where the user reviewed it.
            let source = shell.project().id;
            let result = shell.apply_action(&plan);
            shell.record_approval(source, "Assistant", plan.audit_title(), result.is_ok());
            match result {
                Ok(()) => {
                    chat.draft.take();
                    chat.warning.take();
                    if button.is_mapped() { chat.render(); }
                }
                Err(reason) => chat.warn(reason),
            }
        }));
        foot.add(&approve);
        root.add(&foot);
        root.show_all();
        // A key repeat from submitting the editor must never approve.
        back.grab_focus();
    }
}
