//! Search belongs to the open Overview page. Leaving it drops the query,
//! result lines and unapproved excerpt. Only Attach Excerpt edits the draft.
use super::*;
use crate::agents::context::search::{Hit, Results, Scope, QUERY_LIMIT};

const HELP: &str = "Search up to 128 eligible files (16 KiB each) locally. Nothing is sent.";

struct Pane {
    desk: Weak<Desk>,
    scope: Scope,
    query: gtk::SearchEntry,
    case: gtk::CheckButton,
    run: gtk::Button,
    status: gtk::Label,
    output: gtk::Box,
    results: RefCell<Option<Results>>,
}

fn clear(container: &gtk::Box) {
    for child in container.children() {
        container.remove(&child);
    }
}

impl Desk {
    pub(super) fn open_search(self: &Rc<Self>, body: &gtk::Box) {
        if self.screen.get() != Screen::Overview || self.reader.borrow().is_some() {
            return;
        }
        clear(body);
        let header = ui::hbox(6);
        let back = ui::icon_button("go-previous-symbolic", tr("Back to Project Overview"));
        self.bind(&back, |d| d.go(Screen::Overview));
        header.add(&back);
        header.pack_start(
            &ui::label(tr("Search Project Files"), "chat-heading"),
            true,
            true,
            0,
        );
        body.add(&header);
        let scope = self
            .overview
            .borrow()
            .as_ref()
            .and_then(|o| Scope::new(&self.project.borrow(), o));
        let Some(scope) = scope else {
            body.add(&ui::paragraph(tr("Turn on File Previews and Search Project Files in Workspace Permissions to find text in this project. Searches run locally, only when you ask."), "muted"));
            let settings = self.action(tr("Workspace Permissions"), "primary", |d| d.permissions());
            body.add(&settings);
            body.show_all();
            settings.grab_focus();
            return;
        };

        let pane = Rc::new(Pane {
            desk: Rc::downgrade(self),
            scope,
            query: gtk::SearchEntry::new(),
            case: gtk::CheckButton::with_label(tr("Match Case")),
            run: ui::button(tr("Search"), "primary"),
            status: ui::paragraph(tr(HELP), "caption"),
            output: ui::vbox(6),
            results: RefCell::default(),
        });
        pane.query.set_widget_name("agent-search-query");
        ui::accessible_name(&pane.query, tr("Text to find in project files"));
        pane.query.style_context().add_class("aster-search");
        pane.query
            .set_placeholder_text(Some(tr("Find text in files")));
        pane.query.set_max_length(QUERY_LIMIT as i32);
        pane.case.set_widget_name("agent-search-case");
        pane.case.style_context().add_class("pref-check");
        header.add(&pane.case);
        let row = ui::hbox(8);
        row.pack_start(&pane.query, true, true, 0);
        pane.run.set_widget_name("agent-search-run");
        pane.run.set_sensitive(false);
        row.add(&pane.run);
        body.add(&row);
        pane.status.set_widget_name("agent-search-status");
        if let Some(info) = pane.status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        body.add(&pane.status);
        body.pack_start(&pane.output, true, true, 0);
        pane.query
            .connect_changed(glib::clone!(@weak pane => move |_| pane.reset()));
        pane.case
            .connect_toggled(glib::clone!(@weak pane => move |_| pane.reset()));
        pane.query
            .connect_activate(glib::clone!(@weak pane => move |_| pane.run.clicked()));
        self.bind(
            &pane.run,
            glib::clone!(@weak pane => move |desk| {
                if desk.reader.borrow().is_some() {
                    desk.stop_read();
                    pane.busy(false);
                    pane.status.set_text(tr("Cancelled. No changes were made."));
                    pane.query.grab_focus();
                    return;
                }
                let query = pane.query.text().to_string();
                let case = pane.case.is_active();
                pane.clear_results();
                pane.worker("Searching project files…",
                    move |scope, cancelled| scope.search(&query, case, cancelled),
                    |pane, desk, results| {
                        pane.results.replace(Some(results));
                        pane.list(desk, 0);
                    });
            }),
        );
        // The page alone owns a strong reference. None of the child handlers
        // can keep the page or its local search results alive after closing.
        let focus = pane.query.clone();
        body.connect_map(move |_| pane.query.grab_focus());
        body.show_all();
        focus.grab_focus();
    }
}

impl Pane {
    fn active(&self) -> Option<Rc<Desk>> {
        self.desk.upgrade().filter(|d| {
            self.query.is_mapped()
                && d.valid()
                && d.screen.get() == Screen::Overview
                && self.scope.applies_to(&d.project.borrow())
                && d.shell()
                    .is_some_and(|s| self.scope.applies_to(&s.project()))
        })
    }

    fn clear_results(&self) {
        self.results.take();
        clear(&self.output);
    }

    fn reset(&self) {
        let Some(desk) = self.active() else { return };
        desk.stop_read();
        self.clear_results();
        self.busy(false);
        self.status.set_text(tr(HELP));
    }

    fn busy(&self, busy: bool) {
        self.run
            .set_label(if busy { tr("Cancel") } else { tr("Search") });
        self.run
            .set_sensitive(busy || !self.query.text().trim().is_empty());
        self.output.set_sensitive(!busy);
    }

    /// Share Desk's cancellation token with the existing overview reader.
    /// In particular, a permission change or workspace switch invalidates a
    /// completed worker before it can present text or touch a different draft.
    fn worker<T: Send + 'static>(
        self: &Rc<Self>,
        status: &str,
        job: impl FnOnce(&Scope, &AtomicBool) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&Rc<Self>, &Rc<Desk>, T) + 'static,
    ) {
        let Some(desk) = self.active() else { return };
        if desk.reader.borrow().is_some() {
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        desk.reader.replace(Some(flag.clone()));
        self.status.set_text(tr(status));
        self.busy(true);
        let weak = Rc::downgrade(self);
        let owner = Rc::downgrade(&desk);
        let scope = self.scope.clone();
        glib::MainContext::default().spawn_local(async move {
            let worker = flag.clone();
            let result = gio::spawn_blocking(move || job(&scope, &worker))
                .await
                .unwrap_or_else(|_| Err("Project search failed. Please try again.".into()));
            // Release only this read, even when the visible page changed
            // while it was in flight. Never publish into a newer search.
            let Some(desk) = owner.upgrade() else { return };
            if !desk
                .reader
                .borrow()
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, &flag))
            {
                return;
            }
            desk.reader.take();
            if flag.load(Ordering::Acquire) {
                return;
            }
            let Some(pane) = weak.upgrade() else { return };
            let Some(desk) = pane.active() else { return };
            pane.busy(false);
            match result {
                Ok(value) => done(&pane, &desk, value),
                Err(message) => {
                    pane.clear_results();
                    pane.status.set_text(tr(&message));
                    pane.query.grab_focus();
                }
            }
        });
    }

    fn list(self: &Rc<Self>, desk: &Rc<Desk>, focus: usize) {
        clear(&self.output);
        let results = self.results.borrow();
        let Some(results) = results.as_ref() else {
            return;
        };
        self.status.set_text(&results.message());
        if results.hits.is_empty() {
            self.query.grab_focus();
            return;
        }
        let rows = ui::vbox(3);
        let mut selected = None;
        for (index, hit) in results.hits.iter().enumerate() {
            let row = gtk::Button::new();
            row.style_context().add_class("agent-job");
            row.set_widget_name(&format!("agent-search-hit-{index}"));
            let labels = ui::vbox(2);
            let link = ui::short(&hit.label(), "accent", 48);
            link.set_ellipsize(pango::EllipsizeMode::Middle);
            labels.add(&link);
            labels.add(&ui::short(&hit.snippet, "caption", 55));
            row.add(&labels);
            ui::accessible_name(
                &row,
                &format!(
                    "{} {}, {} {}. {}",
                    tr("Preview"),
                    hit.path,
                    tr("line"),
                    hit.line,
                    hit.snippet
                ),
            );
            desk.bind(
                &row,
                glib::clone!(@weak self as pane => move |_| pane.preview(index)),
            );
            rows.add(&row);
            if index == focus {
                selected = Some(row);
            }
        }
        self.output.pack_start(&ui::scroll(&rows), true, true, 0);
        self.output.show_all();
        if let Some(row) = selected {
            row.grab_focus();
        }
    }

    fn preview(self: &Rc<Self>, index: usize) {
        let Some(hit) = self
            .results
            .borrow()
            .as_ref()
            .and_then(|r| r.hits.get(index))
            .cloned()
        else {
            return;
        };
        self.worker(
            "Checking file…",
            move |scope, cancelled| {
                let text = scope.preview(&hit, cancelled)?;
                Ok((hit, text))
            },
            move |pane, desk, (hit, text)| pane.excerpt(desk, index, hit, text),
        );
    }

    fn excerpt(self: &Rc<Self>, desk: &Rc<Desk>, index: usize, hit: Hit, text: String) {
        clear(&self.output);
        self.status.set_text(&hit.label());
        let view = plain_view(&text, "agent-search-preview");
        view.set_accepts_tab(false);
        let (row, column) = hit.excerpt_position();
        ui::accessible_name(
            &view,
            &format!(
                "{} {}, {} {}",
                tr("Excerpt from"),
                hit.path,
                tr("match on line"),
                hit.line
            ),
        );
        let scroll = ui::wrapped_scroll(&view);
        scroll.style_context().add_class("review-text");
        self.output.pack_start(&scroll, true, true, 0);
        let foot = ui::hbox(6);
        let back = ui::button(tr("Back to Results"), "secondary");
        desk.bind(
            &back,
            glib::clone!(@weak self as pane => move |desk| pane.list(desk, index)),
        );
        foot.add(&back);
        if self.scope.project.access.local_ai && desk.draft.borrow().client.is_none() {
            self.output.add(&ui::paragraph(tr("Review these lines for secrets. Attaching adds only this excerpt to your Ollama draft."), "caption"));
            let attach = ui::button(tr("Attach Excerpt"), "primary");
            attach.set_widget_name("agent-search-attach");
            desk.bind(
                &attach,
                glib::clone!(@weak self as pane => move |_| pane.attach(hit.clone(), text.clone())),
            );
            foot.pack_end(&attach, false, false, 0);
        } else {
            self.output.add(&ui::paragraph(
                tr("Preview only. Excerpts can be attached to local Ollama tasks."),
                "caption",
            ));
        }
        self.output.add(&foot);
        self.output.show_all();
        view.grab_focus();
        // Surrounding lines can wrap to several screens. Focus the exact
        // matching text even when the excerpt has just been allocated.
        if let Some(buffer) = view.buffer() {
            buffer.place_cursor(&buffer.iter_at_line_offset(row, column));
            if let Some(mark) = buffer.get_insert() {
                view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.5);
            }
        }
    }

    fn attach(self: &Rc<Self>, hit: Hit, reviewed: String) {
        self.worker(
            "Rechecking excerpt…",
            move |scope, cancelled| {
                if scope.preview(&hit, cancelled)? != reviewed {
                    return Err("The excerpt changed. Search again.".into());
                }
                Ok(Attachment {
                    name: hit.label(),
                    text: reviewed,
                    source: Source::File,
                })
            },
            |_, desk, item| {
                if !desk.project.borrow().access.local_ai || desk.draft.borrow().client.is_some() {
                    return;
                }
                let result = desk.draft.borrow_mut().attach(item);
                desk.go(Screen::New);
                if let Err(error) = result {
                    desk.warn(error);
                }
            },
        );
    }
}
