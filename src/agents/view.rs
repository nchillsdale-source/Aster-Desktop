//! Two panes share one GTK overlay. Closing the overlay releases its widgets.
//! The Desk keeps only the draft and task state, not a hidden second window.
mod compose;
mod project;
mod results;

use super::*;
use crate::{shell::Page, ui};
use gtk::prelude::*;

impl Desk {
    pub(super) fn panel(self: &Rc<Self>) -> gtk::Widget {
        let root = ui::vbox(12);
        root.style_context().add_class("agent-center");
        self.view.set(Some(&root));
        let needs_models = self.project.borrow().access.local_ai
            && self.discovery.borrow().is_none()
            && self.models.borrow().is_empty()
            && self.screen.get() == Screen::New;
        if needs_models {
            self.discover();
        } else {
            self.render();
        }
        root.upcast()
    }

    fn valid(&self) -> bool {
        self.view.upgrade().is_some() && self.shell().is_some_and(|s| s.project().id == self.id())
    }

    /// Buttons hold a weak reference to their own project. A queued GTK
    /// click from a closed overlay must not act on the next workspace.
    fn bind(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(&Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |b| {
            if let Some(desk) = weak.upgrade().filter(|d| d.valid() && b.is_mapped()) {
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
        self.stop_read();
        self.notice.take();
        if screen != Screen::Review {
            self.reviewed.take();
        }
        if screen != Screen::Preview {
            self.preview.take();
        }
        self.screen.set(screen);
        self.render();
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
        let header = ui::hbox(8);
        header.pack_start(&ui::label("Agent Center", "title"), true, true, 0);
        let project = gtk::Button::new();
        project.set_widget_name("agent-workspace");
        project.set_tooltip_text(Some("Switch workspace · Ctrl+Alt+W"));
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
        let mcp = self.action("Local MCP", "secondary", |d| {
            if let Some(s) = d.shell() {
                s.show(Page::LocalMcp)
            }
        });
        mcp.set_tooltip_text(Some("Local MCP · Ctrl+Alt+M"));
        header.add(&mcp);
        let guide = ui::icon_button("help-browser-symbolic", "Aster guide · F1");
        self.bind(&guide, |d| {
            if let Some(s) = d.shell() {
                s.show(Page::Guide(true))
            }
        });
        header.add(&guide);
        let settings = ui::icon_button("preferences-system-symbolic", "Workspace permissions");
        self.bind(&settings, |d| d.permissions());
        header.add(&settings);
        let close = ui::icon_button("window-close-symbolic", "Close Agent Center");
        self.bind(&close, |d| {
            if let Some(s) = d.shell() {
                s.close()
            }
        });
        header.add(&close);
        root.add(&header);
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let panes = ui::hbox(16);
        let aside = ui::vbox(9);
        aside.style_context().add_class("agent-rail");
        aside.set_width_request(190);
        let new = self.action("+  New task", "agent-nav", |d| d.go(Screen::New));
        new.set_widget_name("agent-new");
        if self.screen.get() == Screen::New {
            new.style_context().add_class("chosen");
        }
        aside.add(&new);
        let overview = self.action("Project overview", "agent-nav", |d| {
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
        let recent = ui::label("RECENT TASKS", "eyebrow");
        recent.set_margin_start(8);
        recent.set_margin_top(10);
        aside.add(&recent);
        let jobs = ui::vbox(4);
        self.sidebar.set(Some(&jobs));
        self.fill_jobs();
        aside.pack_start(&ui::scroll(&jobs), true, true, 0);
        let privacy = if self.project.borrow().access.keep_results {
            "History saved locally"
        } else {
            "Session only"
        };
        let policy = self.action(privacy, "agent-privacy", |d| d.permissions());
        policy.set_tooltip_text(Some("History and permissions for this workspace"));
        aside.add(&policy);
        panes.pack_start(&aside, false, false, 0);
        let body = ui::vbox(11);
        body.set_margin_top(3);
        body.set_margin_end(2);
        match self.screen.get() {
            Screen::New => self.compose(&body),
            Screen::Review => self.review_view(&body),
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
            let empty = ui::label("No tasks yet", "caption");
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
            caption.add(&ui::label(job.role.name(), "caption"));
            caption.add(&ui::label("·", "caption"));
            caption.add(&ui::label(job.status.label(), status_class(job.status)));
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
    let view = gtk::TextView::new();
    view.set_widget_name(name);
    view.set_monospace(true);
    view.set_editable(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_pixels_below_lines(2);
    view.buffer().unwrap().set_text(data);
    let scroller = ui::scroll(&view);
    scroller.style_context().add_class("review-text");
    scroller
}
