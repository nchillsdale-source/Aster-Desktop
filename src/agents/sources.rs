//! Project reads never block GTK. The UI stores a text snapshot chosen by the
//! user, not an open file or a path that could later point to different bytes.
use super::*;

enum Read {
    Overview(Overview),
    File(Attachment),
}

impl Desk {
    pub(super) fn stop_read(&self) {
        if let Some(flag) = self.reader.take() {
            flag.store(true, Ordering::Release);
        }
    }

    pub(super) fn scan(self: &Rc<Self>, screen: Screen) {
        self.go(screen);
        if self.project.borrow().access.overview {
            self.read(None);
        }
    }

    pub(super) fn choose(self: &Rc<Self>) {
        if self.overview.borrow().is_none() && self.project.borrow().access.files {
            self.scan(Screen::Files);
        } else {
            self.go(Screen::Files);
        }
    }

    pub(super) fn read(self: &Rc<Self>, name: Option<String>) {
        let project = self.project.borrow().clone();
        let Some(root) = project.root.clone() else {
            return;
        };
        if !project.access.overview
            || name.as_ref().is_some_and(|path| {
                !project.access.files
                    || !self
                        .overview
                        .borrow()
                        .as_ref()
                        .is_some_and(|o| o.files.contains(path))
            })
        {
            return;
        }
        self.stop_read();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.reader.replace(Some(cancelled.clone()));
        if name.is_none() {
            self.overview.take();
        }
        self.notice.take();
        self.render();

        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let flag = cancelled.clone();
            let result = gio::spawn_blocking(move || {
                if flag.load(Ordering::Acquire) {
                    return Err("Cancelled.".into());
                }
                project.check_folder()?;
                if let Some(name) = name {
                    let text = context::attachment(&root, &name)?;
                    Ok(Read::File(Attachment {
                        name,
                        text,
                        source: Source::File,
                    }))
                } else {
                    context::inspect(&root, &flag).map(Read::Overview)
                }
            })
            .await
            .unwrap_or_else(|_| Err("Project inspection failed.".into()));
            let Some(desk) = weak.upgrade() else { return };
            // Opening a different page, revoking permission, or retrying
            // invalidates the old worker even if it had just finished.
            if cancelled.load(Ordering::Acquire) {
                return;
            }
            desk.reader.take();
            match result {
                Ok(Read::Overview(report)) => {
                    desk.overview.replace(Some(report));
                }
                Ok(Read::File(file)) => {
                    desk.preview.replace(Some(file));
                    desk.screen.set(Screen::Preview);
                }
                Err(error) => {
                    desk.notice.replace(Some(error));
                }
            }
            desk.render();
        });
    }

    pub(super) fn attach(self: &Rc<Self>, file: bool) {
        let attachment = if file {
            if !self.project.borrow().access.files {
                return;
            }
            self.preview.borrow().clone()
        } else {
            if !self.project.borrow().access.overview {
                return;
            }
            self.overview.borrow().as_ref().map(|o| Attachment {
                name: "Project overview".into(),
                text: o.report.clone(),
                source: Source::Overview,
            })
        };
        if let Some(item) = attachment {
            let result = self.draft.borrow_mut().attach(item);
            self.go(Screen::New);
            if let Err(error) = result {
                self.warn(error);
            }
        }
    }
}
