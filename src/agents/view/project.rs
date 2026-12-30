use super::*;

impl Desk {
    pub(super) fn sources(self: &Rc<Self>, body: &gtk::Box) {
        let project = self.project.borrow();
        let screen = self.screen.get();
        let pick = screen == Screen::Files;
        let head = ui::hbox(6);
        let title = match screen {
            Screen::Files => "Choose a File",
            Screen::Preview => "Preview Attachment",
            _ => "Project Overview",
        };
        head.pack_start(&ui::label(title, "chat-heading"), true, true, 0);
        if screen == Screen::Overview && self.overview.borrow().is_some() {
            let page = body.downgrade();
            let search = self.action(tr("Search Files"), "secondary", move |desk| {
                if let Some(page) = page.upgrade() {
                    desk.open_search(&page);
                }
            });
            search.set_widget_name("agent-project-search");
            head.add(&search);
        }
        if project.access.overview && screen != Screen::Preview && self.reader.borrow().is_none() {
            let refresh = ui::icon_button("view-refresh-symbolic", "Rescan Project");
            self.bind(&refresh, move |d| d.scan(screen));
            head.add(&refresh);
        }
        body.add(&head);

        if project.root.is_none() {
            body.add(&ui::paragraph("Home has no linked folder. Open a project to see its structure and choose context for a task.","muted"));
            body.add(&self.action("Open Project Workspaces", "secondary", |d| {
                if let Some(s) = d.shell() {
                    s.show(Page::Workspaces)
                }
            }));
            return;
        }
        if !project.access.overview || (pick && !project.access.files) {
            body.add(&ui::paragraph(if project.access.overview {
                "File previews are off in this workspace. Turn them on to browse eligible text files, or use the project overview to share names only."
            }else{
                "Project reading is off. Enable Project Overview to inspect names and folder structure."
            },"muted"));
            body.add(&self.action("Workspace Permissions", "primary", |d| d.permissions()));
            if project.access.overview {
                body.add(&self.action("Use Project Overview", "secondary", |d| {
                    d.scan(Screen::Overview)
                }));
            }
            return;
        }

        if self.reader.borrow().is_some() {
            let wait = ui::hbox(10);
            let spinner = gtk::Spinner::new();
            spinner.start();
            wait.add(&spinner);
            wait.add(&ui::label("Reading local project…", "muted"));
            body.add(&wait);
            body.add(&self.action("Cancel", "secondary", |d| d.go(Screen::New)));
            return;
        }
        let foot = ui::hbox(6);
        if screen == Screen::Preview {
            let preview = self.preview.borrow();
            if let Some(item) = preview.as_ref() {
                body.add(&ui::short(
                    &format!("{}  ·  {} bytes", item.name, item.text.len()),
                    "accent",
                    40,
                ));
                body.pack_start(&plain(&item.text, "agent-preview"), true, true, 0);
                body.add(&ui::paragraph("This copy stays in memory. Check the full text for secrets before attaching it.","caption"));
                foot.add(&self.action("Back", "secondary", |d| d.go(Screen::Files)));
                foot.pack_end(
                    &self.action("Attach File", "primary", |d| d.attach(true)),
                    false,
                    false,
                    0,
                );
            }
        } else if let Some(overview) = self.overview.borrow().as_ref() {
            if pick {
                body.add(&ui::paragraph("Select a UTF-8 file to preview it locally. Only eligible files up to 16 KiB appear here.","caption"));
                self.file_list(body, &overview.files);
                foot.add(&self.action("Back to Task", "secondary", |d| d.go(Screen::New)));
                foot.pack_end(
                    &self.action("Overview", "secondary", |d| d.go(Screen::Overview)),
                    false,
                    false,
                    0,
                );
            } else {
                body.add(&ui::short(&project.location(), "caption", 46));
                body.pack_start(&plain(&overview.report, "agent-overview"), true, true, 0);
                body.add(&ui::paragraph(
                    "Local scan · No contents read or sent. Only Ollama tasks can include these names.",
                    "caption",
                ));
                if project.access.local_ai && self.draft.borrow().client.is_none() {
                    foot.add(&self.action("Choose File", "secondary", |d| d.choose()));
                    foot.pack_end(
                        &self.action("Attach Overview", "primary", |d| d.attach(false)),
                        false,
                        false,
                        0,
                    );
                }
            }
        } else {
            foot.add(&self.action("Try Again", "secondary", move |d| d.scan(screen)));
        }
        body.add(&foot);
    }

    /// Build each row only once. Filtering the bounded candidate list never
    /// touches disk, and hitting Return opens a preview, never an upload.
    fn file_list(self: &Rc<Self>, body: &gtk::Box, files: &[String]) {
        let search = gtk::SearchEntry::new();
        search.set_widget_name("agent-file-search");
        search.style_context().add_class("aster-search");
        search.set_placeholder_text(Some("Filter by file name or path"));
        body.add(&search);
        let list = ui::vbox(2);
        let mut rows = Vec::new();
        for path in files {
            let row = gtk::Button::new();
            row.set_widget_name(&format!("agent-file-{path}"));
            row.add(&ui::short(path, "tool-text", 38));
            row.set_tooltip_text(Some(path));
            let target = path.clone();
            self.bind(&row, move |d| d.read(Some(target.clone())));
            list.add(&row);
            rows.push((path.to_lowercase(), row.downgrade()));
        }
        let empty = ui::paragraph("No eligible files found.", "muted");
        empty.set_no_show_all(true);
        empty.set_visible(rows.is_empty());
        list.add(&empty);
        search.connect_changed(glib::clone!(@weak empty=>move |search|{
            let filter=search.text().to_lowercase();
            let mut shown=0;
            for (path,button) in &rows {
                if let Some(b)=button.upgrade(){
                    let hit=path.contains(&filter);
                    b.set_visible(hit);
                    shown+=usize::from(hit);
                }
            }
            empty.set_visible(shown==0);
        }));
        search.connect_activate(glib::clone!(@weak list=>move |_|{
            if let Some(button)=list.children().into_iter().filter_map(|c|c.downcast::<gtk::Button>().ok()).find(|b|b.get_visible()){
                button.clicked();
            }
        }));
        body.pack_start(&ui::scroll(&list), true, true, 0);
        glib::idle_add_local_once(
            glib::clone!(@weak search=>move||if search.is_mapped(){search.grab_focus();}),
        );
    }
}
