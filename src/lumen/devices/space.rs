//! Device rows show the space available to this user, in the same units as
//! the file list. Only the worker enumerates mounts and reads filesystem data.
//! A hidden pane has no timer and a drive is never mounted to obtain a size.
use super::*;
mod status;
use std::{
    collections::{hash_map::Entry, HashMap},
    rc::Weak,
    sync::LazyLock,
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Capacity {
    free: u64,
    total: u64,
}

impl Capacity {
    fn from_info(info: &gio::FileInfo) -> Option<Self> {
        // Missing data and an actually full disk need different displays.
        if !info.has_attribute("filesystem::size") || !info.has_attribute("filesystem::free") {
            return None;
        }
        let total = info.attribute_uint64("filesystem::size");
        let free = info.attribute_uint64("filesystem::free");
        (total > 0 && free <= total).then_some(Self { free, total })
    }

    fn text(self) -> String {
        tr("{free} free of {total}")
            .replace("{free}", &glib::format_size(self.free))
            .replace("{total}", &glib::format_size(self.total))
    }
}

// A path on the machine can still name a network share, GVfs bridge or
// automounter. Never probe one just because it has a local-looking address.
fn local(kind: &str, source: &Path, root: &Path) -> bool {
    match kind {
        "overlay" => root == Path::new("/"),
        "fuseblk" => source.starts_with("/dev"),
        "ext2" | "ext3" | "ext4" | "xfs" | "btrfs" | "bcachefs" | "zfs" | "f2fs" | "vfat"
        | "msdos" | "exfat" | "ntfs" | "ntfs3" | "hfs" | "hfsplus" | "udf" | "iso9660"
        | "squashfs" | "erofs" | "jfs" | "reiserfs" => true,
        _ => false,
    }
}

type Readings = HashMap<PathBuf, Option<Capacity>>;

// Navigation and file-monitor signals must not wake every other disk.
// Compare the already resolved location to mount roots lexically. No stat
// or realpath on an idle mount. F5 and explicit file jobs can resample all.
fn targets(roots: Vec<PathBuf>, folder: &Path, known: &Readings) -> Vec<PathBuf> {
    let active = roots
        .iter()
        .filter(|root| folder.starts_with(root))
        .max_by_key(|root| root.components().count())
        .cloned();
    roots
        .into_iter()
        .filter(|root| Some(root) == active.as_ref() || !known.contains_key(root))
        .collect()
}

fn read(path: &Path, token: &gio::Cancellable) -> Option<Capacity> {
    // An unplugged drive may leave an ordinary directory behind. Require
    // the exact, current mount entry, never its parent filesystem.
    let (mount, stamp) = gio::UnixMountEntry::for_mount_path(path);
    let mount = mount?;
    if !local(&mount.fs_type(), &mount.device_path(), path) {
        return None;
    }
    // The same label, device path and mount point may be reused during
    // hotplug. Check the kernel's mount identity as well as GIO's entry.
    let id = || mount::mount_id(path, libc::AT_SYMLINK_NOFOLLOW).ok();
    let before = id()?;
    if let (Some(parent), Some(before)) = (path.parent(), before) {
        if mount::mount_id(parent, libc::AT_SYMLINK_NOFOLLOW).ok()? == Some(before) {
            return None;
        }
    }
    let info = gio::File::for_path(path)
        .query_filesystem_info("filesystem::size,filesystem::free", Some(token))
        .ok()?;
    if id()? != before
        || (gio::UnixMountEntry::is_changed_since(stamp)
            && gio::UnixMountEntry::for_mount_path(path).0.as_ref() != Some(&mount))
    {
        return None;
    }
    Capacity::from_info(&info)
}

// Use a bounded pool separate from folder scans. Never wait on one slow
// disk before showing the others, or on any disk during window shutdown.
static WORKERS: LazyLock<Option<glib::ThreadPool>> =
    LazyLock::new(|| glib::ThreadPool::shared(Some(4)).ok());
thread_local! {
    static REQUESTS: RefCell<HashMap<PathBuf, Request>> = RefCell::default();
}

struct Request {
    listeners: Vec<Listener>,
    token: gio::Cancellable,
    timer: Option<glib::SourceId>,
    retry: Option<Probe>,
}

type Probe = Box<dyn FnOnce(&Path, &gio::Cancellable) -> Option<Capacity> + Send>;

struct Listener {
    browser: Weak<Browser>,
    epoch: u64,
}

impl Listener {
    fn current(&self) -> Option<Rc<Browser>> {
        self.browser
            .upgrade()
            .filter(|b| b.drive_space.epoch.get() == self.epoch && !b.closed.get())
    }
    fn publish(&self, path: &Path, value: Option<Capacity>) {
        if let Some(browser) = self.current() {
            let space = &browser.drive_space;
            if space.readings.borrow_mut().insert(path.to_owned(), value) != Some(value) {
                space.update(Some(path));
            }
        }
    }
}

impl Request {
    fn start(path: &Path, check: Probe) -> Option<Self> {
        let token = gio::Cancellable::new();
        let work = token.clone();
        let target = path.to_owned();
        let job = WORKERS
            .as_ref()?
            .push_future(move || {
                if work.is_cancelled() {
                    None
                } else {
                    check(&target, &work)
                }
            })
            .ok()?;
        let target = path.to_owned();
        let timer = glib::timeout_add_local_once(Duration::from_secs(2), move || {
            let listeners = REQUESTS.with_borrow_mut(|requests| {
                let Some(req) = requests.get_mut(&target) else {
                    return Vec::new();
                };
                req.timer.take();
                req.token.cancel();
                std::mem::take(&mut req.listeners)
            });
            for listener in listeners {
                listener.publish(&target, None);
            }
        });
        let target = path.to_owned();
        glib::spawn_future_local(async move {
            let mut result = job.await.ok().flatten();
            if let Some(mut request) = REQUESTS.with_borrow_mut(|requests| requests.remove(&target))
            {
                if let Some(timer) = request.timer {
                    timer.remove();
                }
                if let Some(check) = request.retry {
                    request.listeners.retain(|old| old.current().is_some());
                    if request.listeners.is_empty() {
                        return;
                    }
                    if let Some(mut next) = Self::start(&target, check) {
                        next.listeners = request.listeners;
                        REQUESTS.with_borrow_mut(|requests| requests.insert(target, next));
                        return;
                    }
                    result = None;
                }
                for listener in request.listeners {
                    listener.publish(&target, result);
                }
            }
        });
        Some(Self {
            listeners: Vec::new(),
            token,
            timer: Some(timer),
            retry: None,
        })
    }
}

fn request(
    browser: &Rc<Browser>,
    path: PathBuf,
    check: impl FnOnce(&Path, &gio::Cancellable) -> Option<Capacity> + Send + 'static,
) {
    let listener = Listener {
        browser: Rc::downgrade(browser),
        epoch: browser.drive_space.epoch.get(),
    };
    // A kernel I/O call may outlive cancellation. Keep its slot until it
    // actually returns so refreshing or opening more windows cannot stack
    // blocked workers on this same mount.
    let unavailable = REQUESTS.with_borrow_mut(|requests| {
        let request = match requests.entry(path.clone()) {
            Entry::Occupied(slot) => {
                let request = slot.into_mut();
                // An explicit refresh or hotplug invalidates the old reading.
                // Coalesce those listeners behind one fresh query once the
                // old worker exits, even if the mount path has been reused.
                if request.listeners.iter().any(|old| old.current().is_none()) {
                    request.retry = Some(Box::new(check));
                }
                request
            }
            Entry::Vacant(slot) => match Request::start(&path, Box::new(check)) {
                Some(job) => slot.insert(job),
                None => return Some(listener),
            },
        };
        if request.token.is_cancelled() {
            return Some(listener);
        }
        request
            .listeners
            .retain(|old| old.current().is_some() && !old.browser.ptr_eq(&listener.browser));
        request.listeners.push(listener);
        None
    });
    if let Some(listener) = unavailable {
        listener.publish(&path, None);
    }
}

pub(super) fn label() -> gtk::Label {
    let label = ui::paragraph("", "lumen-drive-space");
    label.set_widget_name("lumen-drive-space");
    label.set_width_chars(1);
    label.set_no_show_all(true);
    label.style_context().add_class("caption");
    label
}

struct Row {
    root: Option<PathBuf>,
    hint: String,
    button: gtk::Button,
    label: gtk::Label,
}

impl Row {
    fn update(&self, readings: &Readings, enabled: bool) {
        let mut hint = self.hint.clone();
        if enabled {
            let text = match &self.root {
                None => tr("Not mounted").to_owned(),
                Some(path) => match readings.get(path) {
                    Some(Some(value)) => value.text(),
                    Some(None) => tr("Space unavailable").to_owned(),
                    None => tr("Loading…").to_owned(),
                },
            };
            if self.label.text() != text {
                self.label.set_text(&text);
            }
            if !hint.is_empty() {
                hint.push('\n');
            }
            hint.push_str(&text);
        }
        self.label.set_visible(enabled);
        self.button
            .set_tooltip_text((!hint.is_empty()).then_some(hint.as_str()));
        if let Some(info) = self.button.accessible() {
            info.set_description(&hint);
        }
    }
}

#[derive(Default)]
pub(in crate::lumen) struct Space {
    status: RefCell<Option<status::Pending>>,
    rows: RefCell<Vec<Row>>,
    readings: RefCell<Readings>,
    enabled: Cell<bool>,
    epoch: Cell<u64>,
    timer: RefCell<Option<glib::SourceId>>,
    sampled: Cell<Option<Instant>>,
}

impl Space {
    pub(super) fn clear_rows(&self) {
        self.rows.borrow_mut().clear();
    }

    pub(super) fn add(&self, root: Option<PathBuf>, button: &gtk::Button, label: gtk::Label) {
        let row = Row {
            root,
            hint: button.tooltip_text().unwrap_or_default().into(),
            button: button.clone(),
            label,
        };
        row.update(&self.readings.borrow(), self.enabled.get());
        self.rows.borrow_mut().push(row);
    }

    fn update(&self, changed: Option<&Path>) {
        let readings = self.readings.borrow();
        for row in &*self.rows.borrow() {
            if changed.is_none() || changed == row.root.as_deref() {
                row.update(&readings, self.enabled.get());
            }
        }
    }

    pub(in crate::lumen) fn invalidate(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        self.sampled.take();
        self.readings.borrow_mut().clear();
    }

    pub(in crate::lumen) fn close(&self) {
        self.invalidate();
        self.clear_rows();
    }
}

impl Browser {
    pub(in crate::lumen) fn show_drive_space(self: &Rc<Self>, enabled: bool) {
        if self.drive_space.enabled.replace(enabled) != enabled {
            self.drive_space.invalidate();
            self.drive_space.update(None);
            self.refresh_space();
        }
    }

    pub(super) fn connect_space(self: &Rc<Self>) {
        self.view
            .sidebar
            .connect_map(glib::clone!(@weak self as browser => move |_| {
                browser.drive_space.update(None);
                browser.refresh_space();
            }));
        self.view
            .sidebar
            .connect_unmap(glib::clone!(@weak self as browser => move |_| {
                browser.drive_space.invalidate();
            }));
        self.operations
            .connect_busy_changed(glib::clone!(@weak self as browser => move || {
                if !browser.operations.busy() {
                    // Moves and copies can affect a second, inactive drive.
                    browser.refresh_all_space();
                }
            }));
        if let Some(window) = self.window.upgrade() {
            window.connect_focus_in_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |_,_| {
                browser.refresh_space();
                glib::Propagation::Proceed
            }));
        }
    }

    pub(in crate::lumen) fn refresh_all_space(self: &Rc<Self>) {
        self.drive_space.invalidate();
        self.refresh_space();
    }

    /// Coalesce navigation, focus and directory-change bursts. No polling.
    pub(in crate::lumen) fn refresh_space(self: &Rc<Self>) {
        let space = &self.drive_space;
        if self.closed.get()
            || !space.enabled.get()
            || !self.view.sidebar.is_mapped()
            || space.timer.borrow().is_some()
            || space.rows.borrow().is_empty()
        {
            return;
        }
        if let Some(start) = space.sampled.get() {
            if let Some(wait) = Duration::from_secs(2).checked_sub(start.elapsed()) {
                space.timer.replace(Some(glib::timeout_add_local_once(
                    wait.max(Duration::from_millis(1)),
                    glib::clone!(@weak self as browser => move || {
                        browser.drive_space.timer.take();
                        browser.refresh_space();
                    }),
                )));
                return;
            }
        }
        let paths: Vec<_> = space
            .rows
            .borrow()
            .iter()
            .filter_map(|row| row.root.clone())
            .collect();
        let paths = targets(
            paths,
            &self.physical(&self.folder()),
            &space.readings.borrow(),
        );
        space.sampled.set(Some(Instant::now()));
        for path in paths {
            request(self, path, read);
        }
    }
}

#[cfg(test)]
mod tests;
