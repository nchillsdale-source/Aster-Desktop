//! The outgoing value is always read directly from the current review
//! buffer. Never keep the original collected text to regenerate a report.
use super::*;

pub(super) const ISSUE: &str = "https://github.com/nchillsdale-source/Aster-Desktop/issues/new";
const CODEX: usize = 8192;
const LOCAL: usize = 24 * 1024;
const LIMIT: i32 = 65_536;

pub(super) struct Review {
    form: gtk::Box,
    pub editor: Field,
    pub status: gtk::Label,
    count: gtk::Label,
    mask: gtk::Button,
    redact: gtk::Button,
    ask: gtk::Button,
    codex: gtk::Button,
    copy: gtk::Button,
    github: gtk::Button,
    local: bool,
    external: bool,
    pub picture: gtk::Box,
}

impl Desk {
    pub(super) fn review(self: &Rc<Self>, text: String) {
        self.wipe();
        for widget in self.body.children() {
            self.body.remove(&widget);
        }
        let status = field::status("support-review-status");
        let form = ui::vbox(9);
        let title = ui::paragraph(tr("Review and redact"), "title");
        form.add(&title);
        form.add(&note("Select text to replace it with […]. Check names, paths and private details before sharing. The filter can miss sensitive information."));
        let editor = Field::new(self, "support-review", "Draft text", 150, LIMIT, &status);
        title.set_mnemonic_widget(Some(&editor.view));
        let count = note("");
        count.set_widget_name("support-count");
        form.pack_start(&editor.scroll, true, true, 0);
        form.add(&count);
        let redact = action("support-redact", "Redact Selection", false);
        let mask = action("support-mask", "Hide Private Lines", false);
        mask.set_tooltip_text(Some(tr(
            "Replace lines containing common secrets, addresses and personal paths with […].",
        )));
        let edit = row();
        edit.set_homogeneous(true);
        edit.pack_start(&redact, true, true, 0);
        edit.pack_start(&mask, true, true, 0);
        form.add(&edit);
        let picture = ui::vbox(8);
        if self.mode == Mode::Bug {
            form.add(&picture);
        }
        let ask = action(
            "support-ask",
            "Review in Assistant",
            self.mode == Mode::Explain,
        );
        let codex = action("support-codex", "Draft for Codex", false);
        let copy = action("support-copy", "Copy Text", self.mode == Mode::Bug);
        let github = action("support-github", "Open GitHub Issue", false);
        // Changing workspace permissions revokes this review. The shell
        // checks the current policy and workspace again at handoff.
        let (local, external) = match &self.shell {
            Some(shell) => shell.upgrade().map_or((false, false), |shell| {
                let access = shell.project().access;
                (access.local_ai, access.external_ai)
            }),
            None => (cfg!(test), cfg!(test)),
        };
        let actions = row();
        actions.set_homogeneous(true);
        actions.pack_start(&copy, true, true, 0);
        if self.mode == Mode::Bug {
            actions.pack_start(&github, true, true, 0);
            form.add(&note("Copy the text, then paste it into a new GitHub issue. GitHub opens a blank form. Aster never submits it."));
            form.add(&actions);
            let routes = row();
            routes.set_homogeneous(true);
            routes.pack_start(&ask, true, true, 0);
            routes.pack_start(&codex, true, true, 0);
            form.add(&routes);
        } else {
            actions.pack_start(&ask, true, true, 0);
            form.add(&actions);
        }
        let hint = if self.mode == Mode::Bug {
            "Assistant and Codex open separate text reviews. Nothing is sent. Clipboard managers may retain copies."
        } else {
            "Assistant opens a separate review. You decide whether to send it to the local model. Clipboard managers may retain copies."
        };
        form.add(&note(hint));
        if !local || (self.mode == Mode::Bug && !external) {
            form.add(&note("Changing permissions clears this draft and any attached image. Save what you need first."));
        }
        for (button, enabled, reason) in [
            (
                &ask,
                local,
                "Local AI is off. Enable it in Workspace & AI to ask Assistant.",
            ),
            (
                &codex,
                self.mode != Mode::Bug || external,
                "External AI is off. Enable it in Workspace & AI to prepare a Codex draft.",
            ),
        ] {
            if !enabled {
                button.set_tooltip_text(Some(tr(reason)));
                form.add(&note(reason));
            }
        }
        let review = Rc::new(Review {
            form,
            editor,
            status,
            count,
            mask,
            redact,
            ask,
            codex,
            copy,
            github,
            picture,
            local,
            external,
        });
        let page = ui::scroll(&review.form);
        page.set_widget_name("support-review-scroll");
        self.body.pack_start(&page, true, true, 0);
        let restart = action("support-restart", "Start Over", false);
        restart.set_halign(gtk::Align::Start);
        let footer = row();
        footer.add(&restart);
        footer.pack_start(&review.status, true, true, 0);
        self.body.add(&footer);
        review.connect(self, &restart);
        if self.mode == Mode::Bug {
            review.image(self, None);
        }
        review.editor.buffer.set_text(&text);
        review
            .editor
            .buffer
            .place_cursor(&review.editor.buffer.start_iter());
        review.update(self.mode);
        self.body.show_all();
        if self.ready(&review.editor.view) {
            review.editor.view.grab_focus();
        }
        page.connect_destroy(move |_| review.clear());
    }
}

impl Review {
    fn clear(&self) {
        self.editor.buffer.set_text("");
    }

    fn connect(self: &Rc<Self>, desk: &Rc<Desk>, restart: &gtk::Button) {
        let mode = desk.mode;
        let buffer = &self.editor.buffer;
        buffer.connect_changed(glib::clone!(@weak self as review => move |_| review.update(mode)));
        buffer.connect_has_selection_notify(glib::clone!(@weak self as review => move |buffer| {
            review.redact.set_sensitive(buffer.has_selection());
        }));
        self.redact.connect_clicked(
            glib::clone!(@weak self as review, @weak desk => move |button| {
                if !desk.ready(button) { return; }
                let buffer = &review.editor.buffer;
                let Some((mut a, mut b)) = buffer.selection_bounds() else { return };
                if buffer.char_count() - b.offset() + a.offset() > LIMIT - 3 {
                    review.message("Select more text or remove other text to make room for […].");
                    return;
                }
                buffer.delete(&mut a, &mut b);
                buffer.insert(&mut a, "[…]");
                buffer.place_cursor(&a);
                review.editor.view.grab_focus();
                review.message("Selection redacted.");
            }),
        );
        self.mask.connect_clicked(
            glib::clone!(@weak self as review, @weak desk => move |button| {
                if !desk.ready(button) { return; }
                let text = review.editor.text();
                let safe = scrub::mask(&text, "[…]");
                if safe == text {
                    review.message("No common patterns found. Check the text yourself.");
                } else if safe.chars().count() > LIMIT as usize {
                    review.message("Remove some text to make room for the redactions.");
                } else {
                    review.editor.buffer.set_text(&safe);
                    review.editor.buffer.place_cursor(&review.editor.buffer.start_iter());
                    review.editor.view.grab_focus();
                    review.message("Possible private lines hidden. Review what remains.");
                }
            }),
        );
        self.copy.connect_clicked(
            glib::clone!(@weak self as review, @weak desk => move |button| {
                if !desk.ready(button) { return; }
                let value = review.editor.text();
                if value.trim().is_empty() { return; }
                review.message(if copy_text(value) {
                    "Draft text copied. Nothing sent."
                } else { "Could not copy to the clipboard." });
            }),
        );
        self.github.connect_clicked(glib::clone!(@weak self as review, @weak desk => move |button| {
            if !desk.ready(button) || mode != Mode::Bug { return; }
            // Never interpolate a title, query, ID, path or report into
            // the browser address, its history or a process argument.
            let context = button.display().app_launch_context();
            review.github.set_sensitive(false);
            let weak = Rc::downgrade(&review);
            glib::spawn_future_local(async move {
                let result = gio::AppInfo::launch_default_for_uri_future(ISSUE, context.as_ref()).await;
                if let Some(review) = weak.upgrade() {
                    review.github.set_sensitive(true);
                    review.message(if result.is_ok() {
                        "GitHub opened. Paste only what you want to make public."
                    } else { "Could not open GitHub. Visit the Aster Desktop Issues page in your browser." });
                }
            });
        }));
        for (button, codex) in [(&self.ask, false), (&self.codex, true)] {
            button.connect_clicked(glib::clone!(@weak self as review, @weak desk => move |button| {
                if !desk.ready(button) || (codex && mode != Mode::Bug) { return; }
                let text = review.editor.text();
                if text.trim().is_empty() || text.len() > if codex { CODEX } else { LOCAL } { return; }
                let destination = if codex { &desk.codex } else { &desk.ask };
                if let Err(message) = destination(text) { review.message(message); }
            }));
        }
        restart.connect_clicked(glib::clone!(@weak self as review, @weak desk => move |button| {
            if !desk.ready(button) { return; }
            let confirm = ui::vbox(8);
            confirm.add(&note("Discard this draft and any attached image?"));
            let line = row();
            let keep = action("support-keep", "Keep Editing", false);
            let discard = action("support-discard", "Discard Draft", false);
            line.add(&keep);
            line.add(&discard);
            confirm.add(&line);
            desk.body.add(&confirm);
            review.form.set_sensitive(false);
            review.status.hide();
            button.set_no_show_all(true);
            button.hide();
            confirm.show_all();
            keep.grab_focus();
            keep.connect_clicked(glib::clone!(@weak review, @weak desk, @weak button, @weak confirm => move |keep| {
                if desk.ready(keep) {
                    desk.body.remove(&confirm);
                    button.set_no_show_all(false);
                    button.show();
                    review.form.set_sensitive(true);
                    button.grab_focus();
                }
            }));
            discard.connect_clicked(glib::clone!(@weak desk => move |b| if desk.ready(b) { desk.reset(); }));
        }));
    }

    pub fn message(&self, value: &str) {
        self.status.set_text(tr(value));
        self.status.show();
    }

    fn update(&self, mode: Mode) {
        let text = self.editor.text();
        let enabled = !text.trim().is_empty();
        self.status.hide();
        let n = text.len();
        self.copy.set_sensitive(enabled);
        self.redact
            .set_sensitive(self.editor.buffer.has_selection());
        self.mask.set_sensitive(enabled);
        self.ask.set_sensitive(self.local && enabled && n <= LOCAL);
        self.codex
            .set_sensitive(self.external && enabled && n <= CODEX);
        let mut count = tr("{n} bytes").replace("{n}", &n.to_string());
        if self.local && n > LOCAL {
            count.push_str(tr(" · Shorten to 24 KiB for Assistant."));
        }
        if mode == Mode::Bug && self.external && n > CODEX {
            count.push_str(tr(" · Shorten to 8 KiB for Codex."));
        }
        self.count.set_text(&count);
    }
}
