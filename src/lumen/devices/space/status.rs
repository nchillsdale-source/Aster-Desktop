//! Free space for the open folder is independent of the Devices sidebar.
//! A slow share must not delay a listing, occupy its workers or overwrite
//! the status of a later tab, even when the kernel ignores cancellation.
use super::*;

static STATUS_WORKERS: LazyLock<Option<glib::ThreadPool>> =
    LazyLock::new(|| glib::ThreadPool::shared(Some(2)).ok());

pub(super) struct Pending {
    token: gio::Cancellable,
    timer: glib::SourceId,
}

impl Space {
    pub(in crate::lumen) fn cancel_status(&self) {
        if let Some(pending) = self.status.take() {
            pending.timer.remove();
            pending.token.cancel();
        }
    }
}

impl Browser {
    pub(in crate::lumen) fn refresh_status_space(self: &Rc<Self>) {
        self.request_status_space(|path, token| {
            let info = gio::File::for_path(path)
                .query_filesystem_info("filesystem::free", Some(token))
                .ok()?;
            info.has_attribute("filesystem::free")
                .then(|| info.attribute_uint64("filesystem::free"))
        });
    }

    pub(super) fn request_status_space(
        self: &Rc<Self>,
        check: impl FnOnce(&Path, &gio::Cancellable) -> Option<u64> + Send + 'static,
    ) {
        self.drive_space.cancel_status();
        if self.closed.get() || self.listing.borrow().folder_stamp.is_none() {
            self.view.space.set_text("");
            return;
        }
        let target = self.physical(&self.folder());
        let token = gio::Cancellable::new();
        let worker = token.clone();
        // Discard superseded requests before entering the filesystem. A
        // bounded queue also protects rapid navigation across offline shares.
        let job = STATUS_WORKERS
            .as_ref()
            .filter(|pool| pool.unprocessed() < 8)
            .and_then(|pool| {
                pool.push_future(move || {
                    if worker.is_cancelled() {
                        None
                    } else {
                        check(&target, &worker)
                    }
                })
                .ok()
            });
        let Some(job) = job else {
            self.view.space.set_text("");
            return;
        };
        let owner = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(Duration::from_secs(2), move || {
            let Some(browser) = owner.upgrade() else {
                return;
            };
            if let Some(pending) = browser.drive_space.status.take() {
                pending.token.cancel();
                browser.view.space.set_text("");
            }
        });
        self.drive_space.status.replace(Some(Pending {
            token: token.clone(),
            timer,
        }));
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let available = job.await.ok().flatten();
            let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
                return;
            };
            if token.is_cancelled() {
                return;
            }
            if let Some(done) = browser.drive_space.status.take() {
                done.timer.remove();
                let label = available
                    .map(|n| format!("{} {}", glib::format_size(n), tr("free")))
                    .unwrap_or_default();
                browser.view.space.set_text(&label);
            }
        });
    }
}
