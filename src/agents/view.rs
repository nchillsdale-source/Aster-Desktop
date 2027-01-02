//! Two panes share one GTK overlay. Closing the overlay releases its widgets.
//! The Desk keeps only the draft and task state, not a hidden second window.
mod actions_page;
mod activity_page;
mod activity_settings;
mod compose;
mod destination;
mod manual;
mod project;
mod results;
mod search;

use super::*;
use crate::{locale::tr, shell::Page, ui};
use gtk::prelude::*;

/// GTK can finish activating a button *after* the user switched windows.
/// Native Wayland tools remain mapped while minimized, and preview tools
/// share one toplevel. Require both the exact foreground layer and active
/// GTK window before acting on any decision, including Copy or Cancel.
fn active_button(shell: &Shell, project: u64, button: &impl IsA<gtk::Button>) -> bool {
    shell.sensitive_action(button.as_ref()) && shell.project().id == project
}

impl Desk {
    pub(super) fn retire_report(&self) -> bool {
        if !self.draft.borrow_mut().retire_report() {
            return false;
        }
        self.reviewed.take();
        self.reset_probe();
        // Removed editors can survive in asynchronous clipboard callbacks.
        // Erase their copies too, after retiring the draft marker.
        for buffer in self.report_buffers.take() {
            if let Some(buffer) = buffer.upgrade() {
                buffer.set_text("");
            }
        }
        true
    }

    pub(super) fn clear_draft(&self) {
        if !self.retire_report() {
            let mut draft = self.draft.borrow_mut();
            draft.prompt.clear();
            draft.context.clear();
        }
    }

    /// Keep the original report editor's clipboard protections throughout
    /// the handoff, including the two read-only review screens.
    fn protect_report(self: &Rc<Self>, view: &gtk::TextView, body: &gtk::Box) {
        if !self.draft.borrow().report_pending() {
            return;
        }
        let buffer = view.buffer().expect("GTK text buffer");
        {
            let mut buffers = self.report_buffers.borrow_mut();
            buffers.retain(|buffer| buffer.upgrade().is_some());
            buffers.push(buffer.downgrade());
        }
        // The entire request, including the Aster guide, has already been
        // inserted into read-only views. Limit edits only in the task editor.
        let limit = if view.is_editable() {
            8192
        } else {
            buffer.char_count()
        };
        let error = ui::paragraph("", "warning");
        error.set_no_show_all(true);
        body.add(&error);
        let weak = Rc::downgrade(self);
        crate::support::protect(view, limit, &error, move |item| {
            weak.upgrade().is_some_and(|desk| {
                desk.draft.borrow().report_pending()
                    && desk
                        .view
                        .upgrade()
                        .is_some_and(|root| item.is_ancestor(&root))
                    && desk
                        .shell()
                        .is_some_and(|s| s.sensitive_action(item) && s.project().id == desk.id())
            })
        });
    }

    fn draft_preview(self: &Rc<Self>, body: &gtk::Box, data: &str, name: &str) -> gtk::TextBuffer {
        let view = plain_view(data, name);
        self.protect_report(&view, body);
        body.pack_start(&scroll_preview(&view), true, true, 0);
        view.buffer().expect("GTK text buffer")
    }

    pub(super) fn panel(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.style_context().add_class("agent-center");
        self.view.set(Some(&root));
        // On restore remove any stale Apply button or cancelled spinner.
        // Leave unaffected pages intact, including their current text focus.
        let refresh = Rc::new(Cell::new(false));
        root.connect_map(
            glib::clone!(@weak self as desk, @strong refresh => move |root| {
                if refresh.replace(false) && desk.view.upgrade().as_ref() == Some(root) {
                    desk.render();
                }
            }),
        );
        root.connect_unmap(glib::clone!(@weak self as desk => move |root| {
            // Closing the overlay, even briefly during a project switch,
            // invalidates any project approval or read still in flight.
            if desk.view.upgrade().as_ref() == Some(root) {
                refresh.set(desk.reader.borrow().is_some() || desk.actions.borrow().review.is_some());
                desk.release_review();
            }
        }));
        self.render_destination(true);
        root.upcast()
    }

    /// Deep links can open Activity or Project actions before the task
    /// editor has ever been visited. Discover the local models on the first
    /// visit to New task, keeping the other pages free of service requests.
    /// A failed lookup waits for Refresh or a fresh panel, not every click.
    fn render_destination(self: &Rc<Self>, fresh_panel: bool) {
        let needs_models = self.screen.get() == Screen::New
            && self.draft.borrow().client.is_none()
            && self.project.borrow().access.local_ai
            && self.discovery.borrow().is_none()
            && self.models.borrow().is_empty()
            && (fresh_panel || self.model_error.borrow().is_none());
        if needs_models {
            self.discover();
        } else {
            self.render();
        }
    }

    fn valid(&self) -> bool {
        self.view.upgrade().is_some() && self.shell().is_some_and(|s| s.project().id == self.id())
    }

    /// Buttons hold a weak reference to their own project. A queued GTK
    /// click from a closed overlay must not act on the next workspace.
    fn bind(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(&Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |b| {
            if let Some(desk) = weak.upgrade().filter(|d| {
                d.view.upgrade().is_some_and(|view| b.is_ancestor(&view))
                    && d.shell().is_some_and(|s| active_button(&s, d.id(), b))
            }) {
                run(&desk);
            }
        });
    }

    fn action(
        self: &Rc<Self>,
        title: &str,
        class: &str,
        run: impl Fn(&Rc<Self>) + 'static,
    ) -> gtk::Button {
        let button = ui::button(title, class);
        self.bind(&button, run);
        button
    }

    pub(super) fn go(self: &Rc<Self>, screen: Screen) {
        self.go_with_notice(screen, None);
    }

    pub(super) fn go_with_notice(self: &Rc<Self>, screen: Screen, notice: Option<&str>) {
        self.release_review();
        self.notice.replace(notice.map(str::to_owned));
        if screen != Screen::Review {
            self.reviewed.take();
        }
        if screen != Screen::Preview {
            self.preview.take();
        }
        self.screen.set(screen);
        // A closed panel has no GTK widgets. Its first map will handle both
        // rendering and discovery, including a draft staged from elsewhere.
        if self.view.upgrade().is_some() {
            self.render_destination(false);
        }
    }

    pub(super) fn warn(self: &Rc<Self>, error: String) {
        self.notice.replace(Some(error));
        self.render();
    }

    pub(super) fn render(self: &Rc<Self>) {
        let Some(root) = self.view.upgrade() else {
            return;
        };
        for child in root.children() {
            root.remove(&child);
        }
        let header = ui::window::header(
            tr("Agent Center"),
            "system-run-symbolic",
            tr("Close Agent Center"),
        );
        let project = gtk::Button::new();
        project.set_widget_name("agent-workspace");
        project.set_tooltip_text(Some(tr("Switch Workspace · Ctrl+Alt+W")));
        project.style_context().add_class("project-chip");
        let chip = ui::hbox(7);
        chip.add(&ui::icon("folder-symbolic", 16));
        chip.add(&ui::short(
            &self.project.borrow().name,
            "workspace-title",
            24,
        ));
        chip.add(&ui::icon("pan-down-symbolic", 12));
        project.add(&chip);
        self.bind(&project, |d| {
            if let Some(s) = d.shell() {
                s.show(Page::Workspaces)
            }
        });
        header.add(&project);
        let mcp = self.action(tr("Local MCP"), "secondary", |d| {
            if let Some(s) = d.shell() {
                s.show(Page::LocalMcp)
            }
        });
        mcp.set_tooltip_text(Some(tr("Local MCP · Ctrl+Alt+M")));
        header.add(&mcp);
        let guide = ui::icon_button("help-browser-symbolic", tr("Aster User Guide · F1"));
        self.bind(&guide, |d| {
            if let Some(s) = d.shell() {
                s.show(Page::Guide(crate::shell::GuideOrigin::Agents))
            }
        });
        header.add(&guide);
        let settings = ui::icon_button("preferences-system-symbolic", tr("Workspace Permissions"));
        self.bind(&settings, |d| d.permissions());
        header.add(&settings);
        let root = ui::window::body(&root, &header, 12);
        let panes = ui::hbox(16);
        // Leave room for a complete task row at 125% on the 455 px frame.
        let aside = ui::vbox(6);
        aside.style_context().add_class("agent-rail");
        aside.set_width_request(190);
        let new = self.action(&format!("+  {}", tr("New Task")), "agent-nav", |d| {
            d.go(Screen::New)
        });
        new.set_widget_name("agent-new");
        if self.screen.get() == Screen::New {
            new.style_context().add_class("chosen");
        }
        aside.add(&new);
        let overview = self.action(tr("Project Overview"), "agent-nav", |d| {
            if d.overview.borrow().is_some() {
                d.go(Screen::Overview);
            } else {
                d.scan(Screen::Overview);
            }
        });
        if self.screen.get() == Screen::Overview {
            overview.style_context().add_class("chosen");
        }
        aside.add(&overview);
        let actions = self.action(tr("Project Actions"), "agent-nav", |d| {
            d.go(Screen::Actions)
        });
        actions.set_widget_name("agent-actions");
        if self.screen.get() == Screen::Actions {
            actions.style_context().add_class("chosen");
        }
        aside.add(&actions);
        let activity = self.action(tr("Activity"), "agent-nav", |d| d.go(Screen::Activity));
        activity.set_widget_name("agent-activity");
        if self.screen.get() == Screen::Activity {
            activity.style_context().add_class("chosen");
        }
        aside.add(&activity);
        let recent = ui::label(tr("Recent Tasks"), "eyebrow");
        recent.set_margin_start(8);
        recent.set_margin_top(4);
        aside.add(&recent);
        let jobs = ui::vbox(4);
        self.sidebar.set(Some(&jobs));
        self.fill_jobs();
        aside.pack_start(&ui::scroll(&jobs), true, true, 0);
        let privacy = if self.project.borrow().access.keep_results {
            tr("History saved locally")
        } else {
            tr("Session Only")
        };
        let policy = self.action(privacy, "agent-privacy", |d| d.permissions());
        policy.set_tooltip_text(Some(tr("History and permissions for this workspace")));
        aside.add(&policy);
        panes.pack_start(&aside, false, false, 0);
        let body = ui::vbox(11);
        body.set_margin_top(3);
        body.set_margin_end(2);
        match self.screen.get() {
            Screen::Actions => self.actions_page(&body),
            Screen::Activity => self.activity_page(&body),
            Screen::New => self.compose(&body),
            Screen::Review => self.review_view(&body),
            Screen::Copy => self.copy_view(&body),
            Screen::Overview | Screen::Preview | Screen::Files => self.sources(&body),
            Screen::Task(id) => self.result(&body, id),
        }
        if let Some(note) = self.notice.borrow().as_ref() {
            let text = ui::paragraph(note, "warning");
            text.set_widget_name("agent-notice");
            body.add(&text);
        }
        panes.pack_start(&body, true, true, 0);
        root.pack_start(&panes, true, true, 0);
        root.show_all();
    }

    fn permissions(&self) {
        if let Some(shell) = self.shell() {
            shell.show(Page::WorkspaceSettings(self.id(), true));
        }
    }

    pub(super) fn fill_jobs(self: &Rc<Self>) {
        let Some(list) = self.sidebar.upgrade() else {
            return;
        };
        for child in list.children() {
            list.remove(&child);
        }
        let jobs = self.jobs.borrow();
        if jobs.is_empty() {
            let empty = ui::label(tr("No tasks yet"), "caption");
            empty.set_margin(8);
            list.add(&empty);
        }
        for job in jobs.iter() {
            let id = job.id;
            let line = gtk::Button::new();
            line.set_widget_name(&format!("agent-job-{id}"));
            line.style_context().add_class("agent-job");
            if self.screen.get() == Screen::Task(id) {
                line.style_context().add_class("chosen");
            }
            let item = ui::vbox(4);
            let title = job.prompt.lines().next().unwrap_or_default();
            item.add(&ui::short(title, "workspace-title", 16));
            let caption = ui::hbox(5);
            if job.status == Status::Running {
                let spin = gtk::Spinner::new();
                spin.start();
                caption.add(&spin);
            }
            caption.add(&ui::short(tr(job.role.name()), "caption", 12));
            caption.add(&ui::label("·", "caption"));
            caption.add(&ui::label(tr(job.status.label()), status_class(job.status)));
            item.add(&caption);
            line.add(&item);
            self.bind(&line, move |d| d.go(Screen::Task(id)));
            list.add(&line);
        }
        list.show_all();
    }
}

fn status_class(status: Status) -> &'static str {
    match status {
        Status::Queued | Status::Running => "task-running",
        Status::Completed => "task-done",
        Status::Stopped => "caption",
        Status::Failed => "warning",
    }
}

/// Present the exact UTF-8 attachment or message in a plain, selectable
/// view. Unlike a rendered answer this never interprets Markdown delimiters.
fn plain(data: &str, name: &str) -> gtk::ScrolledWindow {
    scroll_preview(&plain_view(data, name))
}

fn scroll_preview(view: &gtk::TextView) -> gtk::ScrolledWindow {
    let scroller = ui::wrapped_scroll(view);
    scroller.style_context().add_class("review-text");
    scroller
}

fn plain_view(data: &str, name: &str) -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_widget_name(name);
    view.set_monospace(true);
    view.set_editable(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_pixels_below_lines(2);
    view.buffer().unwrap().set_text(data);
    view
}
