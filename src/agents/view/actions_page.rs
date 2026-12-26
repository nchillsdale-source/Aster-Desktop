//! Project actions have their own review page. No executable markup,
//! hidden command parameters or automatic approval on Return. The editor
//! holds a draft only. A second read creates the immutable approval.
use super::*;
use crate::agents::actions::{Form, Kind, Plan, Read, Tool};

impl Desk {
    pub(super) fn actions_page(self: &Rc<Self>, body: &gtk::Box) {
        let project = self.project.borrow();
        let edit = Kind::Edit.allowed(&project);
        let check = Kind::Check.allowed(&project);
        if !edit && !check {
            body.add(&ui::label("Project Actions", "title"));
            if project.root.is_none() {
                body.add(&ui::paragraph(
                    "Home has no project folder. Open a workspace to edit files or run checks.",
                    "muted",
                ));
                body.add(&self.action("Open Workspaces", "secondary", |desk| {
                    if let Some(shell) = desk.shell() {
                        shell.show(Page::Workspaces);
                    }
                }));
            } else {
                body.add(&ui::paragraph("Choose File previews, then enable Reviewed file edits or Sandboxed commands for this project. You approve each change or check separately.", "muted"));
                body.add(&self.action("Workspace Permissions", "primary", |desk| {
                    desk.permissions()
                }));
            }
            return;
        }
        let kind = {
            let mut state = self.actions.borrow_mut();
            if !state.form.kind.allowed(&project) {
                state.form.kind = if edit { Kind::Edit } else { Kind::Check };
            }
            state.form.kind
        };
        let state = self.actions.borrow();
        if let Some(run) = &state.running {
            let line = ui::hbox(8);
            let spinner = gtk::Spinner::new();
            spinner.start();
            line.add(&spinner);
            let checking = run.kind == Kind::Check;
            line.add(&ui::label(
                if checking {
                    "Running isolated check…"
                } else {
                    "Applying edit…"
                },
                "chat-heading",
            ));
            body.add(&line);
            body.add(&ui::paragraph("You can close Agent Center. Return to Project actions in this workspace to see the result.", "muted"));
            if checking {
                let token = run.cancel.clone();
                let stop = self.action("Stop Check", "danger", move |_| {
                    token.store(true, Ordering::Release)
                });
                stop.set_widget_name("action-stop");
                stop.set_halign(gtk::Align::Start);
                body.add(&stop);
            }
            return;
        }
        if let Some(plan) = state.review.as_ref() {
            self.action_review(body, plan);
            return;
        }
        if self.reader.borrow().is_some() {
            body.add(&ui::label("Reading project files…", "chat-heading"));
            body.add(&self.action("Cancel", "secondary", |d| d.go(Screen::Actions)));
            return;
        }
        if let Some((outcome, text)) = state.result.as_ref() {
            let (status, class) = match outcome {
                Status::Completed => ("Action complete", "task-done"),
                Status::Stopped => ("Action stopped", "warning"),
                _ => ("Action failed", "warning"),
            };
            body.add(&ui::label(status, class));
            body.pack_start(&plain(text, "action-output"), true, true, 0);
            let footer = ui::hbox(7);
            let back = self.action("Back to Actions", "secondary", |desk| {
                desk.actions.borrow_mut().result.take();
                desk.go(Screen::Actions);
            });
            back.set_widget_name("action-back");
            footer.add(&back);
            if let Some((id, _)) = state.undo.entries().next() {
                self.undo_button(&footer, id);
            }
            body.add(&footer);
            return;
        }

        let row = ui::hbox(6);
        for (option, id) in [(Kind::Edit, "action-edit"), (Kind::Check, "action-check")] {
            let button = self.action(option.title(), "agent-role", move |desk| {
                desk.actions.borrow_mut().form.kind = option;
                desk.go(Screen::Actions);
            });
            button.set_widget_name(id);
            if kind == option {
                button.style_context().add_class("chosen");
            }
            button.set_sensitive(option.allowed(&project));
            if !option.allowed(&project) {
                button.set_tooltip_text(Some("Enable this action in Workspace permissions"));
            }
            row.add(&button);
        }
        let clear = self.action("Clear", "agent-small", |desk| {
            desk.actions.borrow_mut().form.clear_current();
            desk.go(Screen::Actions);
        });
        clear.set_tooltip_text(Some("Clear only the draft in this tab"));
        clear.set_widget_name("action-clear");
        row.pack_end(&clear, false, false, 0);
        body.add(&row);
        self.action_form(body, &state.form);
        let footer = ui::hbox(6);
        if project.access.local_ai {
            let ask = self.action("Ask Ollama", "secondary", move |desk| {
                desk.ask_proposal(kind)
            });
            ask.set_tooltip_text(Some(
                "Start a local proposal task. No editor content is attached automatically.",
            ));
            ask.set_widget_name("action-ask");
            footer.add(&ask);
        }
        if let Some((id, _)) = state.undo.entries().next() {
            self.undo_button(&footer, id);
        }
        let review = self.action("Review", "primary", |desk| desk.read_action(Read::Review));
        review.set_widget_name("action-review");
        footer.pack_end(&review, false, false, 0);
        body.add(&footer);
    }

    fn undo_button(self: &Rc<Self>, row: &gtk::Box, id: u64) {
        let undo = self.action("Review Undo", "secondary", move |d| {
            d.read_action(Read::Undo(id))
        });
        undo.set_widget_name("action-undo");
        undo.set_tooltip_text(Some("Review the most recent edit in this workspace. Available for this session while the file is unchanged."));
        row.add(&undo);
    }

    fn action_form(self: &Rc<Self>, body: &gtk::Box, form: &Form) {
        let kind = form.kind;
        let row = ui::hbox(7);
        let editor = gtk::TextView::new();
        editor.set_monospace(true);
        editor.set_wrap_mode(gtk::WrapMode::WordChar);
        if let Some(info) = editor.accessible() {
            info.set_name(if kind == Kind::Edit {
                "Replacement Text"
            } else {
                "Project File Paths"
            });
        }
        let buffer = editor.buffer().unwrap();
        if kind == Kind::Edit {
            body.add(&ui::paragraph("Choose a text file or enter a new relative path. Load existing content to edit it, or type the full replacement below. Up to 16 KiB.", "caption"));
            let path = gtk::Entry::new();
            path.set_widget_name("action-path");
            if let Some(info) = path.accessible() {
                info.set_name("Relative Project Path");
            }
            path.set_placeholder_text(Some("src/main.rs"));
            path.set_text(&form.path);
            path.connect_changed(glib::clone!(@weak self as desk => move |entry| {
                desk.actions.borrow_mut().form.path = entry.text().into();
            }));
            row.pack_start(&path, true, true, 0);
            let load = self.action("Load File", "secondary", |desk| {
                desk.read_action(Read::Load)
            });
            load.set_widget_name("action-load");
            load.set_sensitive(form.text.is_empty());
            load.set_tooltip_text(Some(
                "Clear the current draft before loading a different file",
            ));
            row.add(&load);
            editor.set_widget_name("action-content");
            buffer.set_text(&form.text);
            buffer.connect_changed(
                glib::clone!(@weak load => move |buf| load.set_sensitive(buf.char_count()==0)),
            );
        } else {
            let tool = gtk::ComboBoxText::new();
            tool.set_widget_name("action-tool");
            if let Some(info) = tool.accessible() {
                info.set_name("Choose a Sandboxed Check");
            }
            for (i, choice) in Tool::ALL.into_iter().enumerate() {
                tool.append_text(choice.label());
                if choice == form.tool {
                    tool.set_active(Some(i as u32));
                }
            }
            tool.connect_changed(glib::clone!(@weak self as desk => move |combo| {
                let Some(index) = combo.active() else {return};
                desk.actions.borrow_mut().form.tool = Tool::ALL[index as usize];
                desk.go(Screen::Actions);
            }));
            row.pack_start(&tool, true, true, 0);
            body.add(&ui::paragraph(form.tool.hint(), "muted"));
            editor.set_widget_name("action-files");
            buffer.set_text(&form.paths);
        }
        let browse = ui::icon_button("folder-open-symbolic", "List Eligible Project Files");
        browse.set_widget_name("action-browse");
        self.bind(&browse, |d| d.scan(Screen::Actions));
        row.add(&browse);
        body.add(&row);
        if let Some(overview) = self.overview.borrow().as_ref() {
            let choose = gtk::ComboBoxText::new();
            choose.set_widget_name("action-picker");
            choose.append_text(if kind == Kind::Edit {
                "Choose a Project File…"
            } else {
                "Add a Project File…"
            });
            for path in &overview.files {
                let label = if path.chars().count() > 46 {
                    let end = path.chars().rev().take(42).collect::<Vec<_>>();
                    format!("…{}", end.iter().rev().collect::<String>())
                } else {
                    path.clone()
                };
                choose.append(Some(path), &label);
            }
            choose.set_active(Some(0));
            choose.connect_changed(glib::clone!(@weak self as desk => move |combo| {
                let Some(path) = combo.active_id() else { return };
                let mut state = desk.actions.borrow_mut();
                if kind == Kind::Edit {
                    state.form.path = path.to_string();
                } else if !state.form.paths.lines().any(|p| p == path.as_str()) {
                    if !state.form.paths.is_empty() && !state.form.paths.ends_with('\n') {
                        state.form.paths.push('\n');
                    }
                    state.form.paths.push_str(&path);
                }
                drop(state);
                desk.go(Screen::Actions);
            }));
            body.add(&choose);
        }
        body.add(&ui::label(
            if kind == Kind::Edit {
                "Replacement Text"
            } else {
                "Relative paths · One per line · Up to 12 files"
            },
            "workspace-title",
        ));
        buffer.connect_changed(glib::clone!(@weak self as desk => move |buf| {
            let text = buf.text(&buf.start_iter(),&buf.end_iter(),true).unwrap_or_default();
            let mut state = desk.actions.borrow_mut();
            if kind == Kind::Edit { state.form.text = text.into(); } else { state.form.paths = text.into(); }
        }));
        let scroller = ui::scroll(&editor);
        scroller.set_min_content_height(62);
        scroller.style_context().add_class("review-text");
        body.pack_start(&scroller, true, true, 0);
    }

    fn action_review(self: &Rc<Self>, body: &gtk::Box, plan: &Plan) {
        body.add(&ui::label(plan.title(), "chat-heading"));
        let summary = match plan {
            Plan::Check{tool,..} => format!("{} Read-only copies in Bubblewrap. No network. 10 s total, 5 s CPU, 256 MiB address space, 32 KiB output.",tool.hint()),
            Plan::Edit{undo:true,text:None,..} => "Undo removes the file Aster created. Aster checks that it is unchanged before removal.".into(),
            Plan::Edit{undo:true,..} => "Restore the previous text only if the file is unchanged. This consumes the undo copy.".into(),
            Plan::Edit{..} if !self.journal.borrow().prefs.undo => "Undo is off for this workspace. Aster won’t keep a copy to restore.".into(),
            Plan::Edit{..} => "Applies one change. Review undo in Activity while the file is unchanged and its copy is available.".into(),
        };
        body.add(&ui::paragraph(&summary, "muted"));
        let text = format!(
            "Project   {}\n\n{}",
            self.project.borrow().location(),
            plan.details()
        );
        let view = plain_view(&text, "action-preview");
        if let Some(info) = view.accessible() {
            info.set_name(plan.title());
        }
        if plan.kind() == Kind::Edit {
            highlight_diff(&view.buffer().unwrap(), &text);
        }
        let scroller = ui::scroll(&view);
        scroller.style_context().add_class("review-text");
        scroller.style_context().add_class("action-review");
        body.pack_start(&scroller, true, true, 0);
        let buttons = ui::hbox(7);
        let reject = self.action("Reject", "secondary", |desk| desk.go(Screen::Actions));
        reject.set_widget_name("action-reject");
        buttons.pack_end(&reject, false, false, 0);
        // Keep approval away from the original Review button so an
        // accidental double-click cannot both inspect and run an action.
        let approve = self.action(plan.approve(), "primary", |desk| desk.approve_action());
        approve.set_widget_name("action-approve");
        buttons.add(&approve);
        body.add(&buttons);
        glib::idle_add_local_once(glib::clone!(@weak reject => move || {
            if reject.is_mapped() { reject.grab_focus(); }
        }));
    }
}

/// Color complete runs of added and removed lines in a literal text buffer.
/// Keep the leading signs for copying and color-independent communication.
/// One contiguous hunk costs a handful of GTK operations even for long files.
fn highlight_diff(buffer: &gtk::TextBuffer, text: &str) {
    let mut runs = text
        .split_terminator('\n')
        .enumerate()
        .skip_while(|(_, line)| !line.starts_with("@@ "))
        .peekable();
    while let Some((start, line)) = runs.next() {
        let Some(mark) = line.chars().next() else {
            continue;
        };
        let (fg, bg) = match mark {
            '+' => ("#a9efcc", "#1a382f"),
            '-' => ("#ffc0ad", "#40272a"),
            '@' => ("#b9cdee", "#232e43"),
            _ => continue,
        };
        let mut end = start + 1;
        while runs.next_if(|(_, line)| line.starts_with(mark)).is_some() {
            end += 1;
        }
        let tag = gtk::TextTag::new(None);
        tag.set_foreground(Some(fg));
        tag.set_paragraph_background(Some(bg));
        buffer.tag_table().unwrap().add(&tag);
        buffer.apply_tag(
            &tag,
            &buffer.iter_at_line(start as i32),
            &buffer.iter_at_line(end as i32),
        );
    }
}
