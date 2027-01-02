//! A separate path for people using a GUI chat or an unsupported CLI.
//! The only side effect is an explicit clipboard write. Keep this screen
//! out of the job queue so a manual copy can never become a live send.
use super::*;

impl Desk {
    fn copy_text(&self) -> Result<String, String> {
        let draft = self.draft.borrow();
        if !self.project.borrow().access.external_ai || draft.client.is_none() {
            return Err("Enable external AI clients for this workspace to prepare a copy.".into());
        }
        // Shares the direct handoff's ban on attachments and private context.
        // A CLI's input restrictions apply only when Aster launches that CLI.
        draft.review()
    }

    pub(super) fn copy_view(self: &Rc<Self>, body: &gtk::Box) {
        body.add(&ui::label("Review Before Copying", "title"));
        let edit = self.action("Edit Task", "secondary", |d| d.go(Screen::New));
        match self.copy_text() {
            Ok(expected) => {
                body.add(&ui::paragraph(
                    "Copy the task and Aster guide to paste into your chosen app. Clipboard managers can save this text. Check app permissions and costs before sending it yourself.",
                    "muted",
                ));
                let preview = self.draft_preview(body, &expected, "agent-copy-text");
                let foot = ui::hbox(8);
                foot.add(&edit);
                let copy = self.action("Copy Prompt", "primary", move |desk| {
                    // Use the actual preview, so revoking the report also
                    // clears what a retained button could otherwise hold.
                    let (start, end) = preview.bounds();
                    let expected = preview.text(&start, &end, true).unwrap_or_default();
                    if desk.screen.get() != Screen::Copy
                        || desk.copy_text().as_deref() != Ok(expected.as_str())
                    {
                        desk.go(Screen::New);
                        desk.warn("The draft changed. Review it again before copying.".into());
                        return;
                    }
                    if desk.draft.borrow().report_pending() {
                        if !crate::support::copy_text(expected.into()) {
                            desk.warn(tr("Could not copy to the clipboard.").into());
                            return;
                        }
                    } else {
                        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&expected);
                    }
                    desk.go(Screen::New);
                    if let Some(shell) = desk.shell() {
                        shell.message("Prompt copied · Nothing sent");
                    }
                });
                copy.set_widget_name("agent-copy-prompt");
                foot.pack_end(&copy, false, false, 0);
                body.add(&foot);
            }
            Err(error) => {
                body.add(&ui::paragraph(&error, "warning"));
                body.add(&edit);
            }
        }
        glib::idle_add_local_once(
            glib::clone!(@weak edit=>move||if edit.is_mapped(){edit.grab_focus();}),
        );
    }
}
