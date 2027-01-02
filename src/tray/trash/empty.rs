//! Empty only the home bin that Lumen and the tray actually display.
//!
//! Both UIs ask for a fresh plan on demand. No caller supplies a list of
//! paths, and the tray preview, current selection and search filter never
//! define what gets removed. Dropping a plan (Cancel) changes nothing.
//! Only the consuming `empty` call may delete a reviewed item.

use super::files::{info_name, Identity};
use crate::locale::tr;
use gio::prelude::*;
use std::{
    ffi::{CString, OsStr, OsString},
    fs::{self, File},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
};

/// Pin the two storage directories for the duration of one worker operation.
/// The XDG data directory itself may be relocated. Below it, reject symlinks
/// and mount transitions, even bind mounts to another part of the same disk.
pub(super) struct Storage {
    data: File,
    files: File,
    info: Option<File>,
}

/// The shell and Lumen run in different processes. Serialize Aster's
/// Empty and Restore operations across both, including the time KIO spends
/// moving a folder. Other file managers need not honor an advisory lock,
/// so all of the identity checks below are still required.
pub(crate) struct BinLock {
    directory: File,
}

impl Drop for BinLock {
    fn drop(&mut self) {
        // A concurrent launch can temporarily share our open file
        // description between fork and exec. Release the advisory lock
        // at the end of the operation even if that child is still starting.
        let _ = self.directory.unlock();
    }
}

#[derive(PartialEq, Eq)]
struct Version {
    files: Identity,
    info: Option<Identity>,
}

struct Item {
    name: OsString,
    file: Identity,
    info: Option<Identity>,
    links: Option<(u64, i64, i64)>,
}

impl Item {
    fn matches(&self, current: &fs::Metadata) -> bool {
        if self.file == Identity::from(current) {
            return true;
        }
        // Removing an earlier hard link changes ctime on *all* its names.
        // Permit a lower link count only for the same, unedited inode.
        self.links.is_some_and(|(count, sec, nsec)| {
            self.file.same_node(current)
                && current.nlink() < count
                && (current.mtime(), current.mtime_nsec()) == (sec, nsec)
        })
    }
}

pub(crate) struct EmptyPlan {
    data: PathBuf,
    version: Option<Version>,
    items: Vec<Item>,
    missing_info: bool,
}

// Bound the fixed-size identity records and the separately allocated names.
// Keep the same entry ceiling as Lumen's listing. Never offer a partial
// review that would imply the rest of the home bin was also examined.
const MAX_ITEMS: usize = 50_000;
const MAX_NAME_BYTES: usize = 8 * 1024 * 1024;

pub(crate) struct EmptyReport {
    pub(crate) changed: bool,
    pub(crate) message: String,
    pub(crate) details: String,
}

/// The one path argument is internal so tests can exercise the same code in
/// a temporary directory. Neither a .trashinfo Path nor a visible label can
/// become a deletion target.
fn directory(parent: &File, name: &OsStr) -> io::Result<File> {
    let name = CString::new(name.as_bytes())?;
    // SAFETY: Zero is the documented default for every field in open_how.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC) as _;
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_SYMLINKS | libc::RESOLVE_NO_XDEV;
    // SAFETY: Both arguments point to live storage for the entire syscall.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            parent.as_raw_fd(),
            name.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat2 returned a new descriptor owned by this File.
    Ok(unsafe { File::from_raw_fd(fd as _) })
}

/// Keep the parent File alive while using this path. All child components
/// come directly from read_dir and retain their original, possibly non-UTF8
/// bytes. Symlinks at the leaf are unlinked, never opened or followed.
fn anchored(folder: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", folder.as_raw_fd()))
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) fn trusted(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid reads the process's effective UID without arguments.
    meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o022 == 0
}

impl Storage {
    fn open(data: &Path) -> io::Result<Option<Self>> {
        Self::for_preview(&data.join("Trash"))
    }

    /// The tray, Lumen and a restore review use the same checked folders
    /// as Empty. The selected XDG data directory itself may be relocated.
    pub(super) fn for_preview(root: &Path) -> io::Result<Option<Self>> {
        let data = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let name = root.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let Some(data) = optional(
            File::options()
                .read(true)
                .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
                .open(data),
        )?
        else {
            return Ok(None);
        };
        let Some(root) = optional(directory(&data, name))? else {
            return Ok(None);
        };
        let Some(files) = optional(directory(&root, "files".as_ref()))? else {
            return Ok(None);
        };
        let info = optional(directory(&root, "info".as_ref()))?;
        for folder in [&root, &files].into_iter().chain(info.iter()) {
            if !trusted(&folder.metadata()?) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        Ok(Some(Self { data, files, info }))
    }

    pub(super) fn files_path(&self) -> PathBuf {
        anchored(&self.files)
    }

    pub(super) fn info_path(&self, id: &OsStr) -> Option<PathBuf> {
        Some(anchored(self.info.as_ref()?).join(info_name(id)))
    }

    fn try_lock(&self) -> io::Result<BinLock> {
        // O_PATH cannot be locked. Reopen the already checked directory,
        // never a new path or a lock file in the user's home. Each open
        // gets a distinct file description, so even two Lumen windows
        // contend. Dropping the guard also releases it after an error.
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC)
            .open(anchored(&self.files))?;
        dir.try_lock()?;
        Ok(BinLock { directory: dir })
    }

    fn version(&self) -> io::Result<Version> {
        let stamp = |dir: &File| dir.metadata().map(|m| Identity::from(&m));
        Ok(Version {
            files: stamp(&self.files)?,
            info: self.info.as_ref().map(stamp).transpose()?,
        })
    }

    fn record(&self, name: &OsStr) -> io::Result<Option<Identity>> {
        let Some(info) = &self.info else {
            return Ok(None);
        };
        let path = anchored(info).join(info_name(name));
        // A broken entry can have a storage name too long for .trashinfo.
        // It still occupies space in files/ and is counted in the warning.
        match fs::symlink_metadata(path) {
            Err(e) if e.raw_os_error() == Some(libc::ENAMETOOLONG) => Ok(None),
            Ok(m) if m.is_dir() => Err(io::ErrorKind::InvalidData.into()),
            other => optional(other).map(|m| m.as_ref().map(Identity::from)),
        }
    }

    fn contents(&self, version: &Version) -> BinFolder<'_> {
        BinFolder {
            data: &self.data,
            relative: Path::new("Trash/files"),
            id: version.files,
        }
    }

    fn remove(&self, version: &Version, item: &Item, cancel: &gio::Cancellable) -> io::Result<()> {
        // A restore or re-trash may reuse an ID after the prompt opens.
        // Check the pair again before touching either half.
        if self.record(&item.name)? != item.info {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.contents(version)
            .remove(&item.name, Some(item), cancel, 0)?;
        // Keep restore information until the corresponding item is gone.
        // Once removed, complete this pair even if Cancel just arrived.
        if let (Some(folder), Some(id)) = (version.info, item.info) {
            let info = BinFolder {
                data: &self.data,
                relative: Path::new("Trash/info"),
                id: folder,
            }
            .open()?;
            let path = anchored(&info).join(info_name(&item.name));
            if Identity::from(&fs::symlink_metadata(&path)?) != id {
                return Err(io::ErrorKind::InvalidData.into());
            }
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

fn check_cancel(cancel: &gio::Cancellable) -> io::Result<()> {
    if cancel.is_cancelled() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// A directory handle remains valid even after a different app restores
/// the folder. Reopen its path beneath the original data directory for
/// every removal so we stop if it moved, was replaced or became a mount.
struct BinFolder<'a> {
    data: &'a File,
    relative: &'a Path,
    id: Identity,
}

impl BinFolder<'_> {
    fn open(&self) -> io::Result<File> {
        let handle = directory(self.data, self.relative.as_os_str())?;
        // Removing children changes the directory timestamp.
        if !self.id.same_node(&handle.metadata()?) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(handle)
    }

    /// Only the reviewed top-level item has an expected file stamp. Its
    /// contents are enumerated here, after confirmation, never in a preview.
    fn remove(
        &self,
        name: &OsStr,
        expected: Option<&Item>,
        cancel: &gio::Cancellable,
        depth: usize,
    ) -> io::Result<()> {
        check_cancel(cancel)?;
        let parent = self.open()?;
        let path = anchored(&parent).join(name);
        let meta = fs::symlink_metadata(&path)?;
        if expected.is_some_and(|item| !item.matches(&meta)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if !meta.is_dir() {
            return fs::remove_file(path);
        }
        // Bound stack and descriptor use. Leave an incomplete item and its
        // restore record visible for manual recovery.
        if depth >= 128 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        drop(parent);
        let child = BinFolder {
            data: self.data,
            relative: &self.relative.join(name),
            id: Identity::from(&meta),
        };
        let handle = child.open()?;
        for entry in fs::read_dir(anchored(&handle))? {
            child.remove(&entry?.file_name(), None, cancel, depth + 1)?;
        }
        check_cancel(cancel)?;
        let parent = self.open()?;
        let path = anchored(&parent).join(name);
        if !child.id.same_node(&fs::symlink_metadata(&path)?) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        fs::remove_dir(path)
    }
}

fn read_failure(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::WouldBlock => tr("Recycle Bin is busy. Try again."),
        io::ErrorKind::PermissionDenied => tr("Check Recycle Bin permissions."),
        io::ErrorKind::FileTooLarge => tr("Too many items to review safely."),
        _ => tr("Could not read the Recycle Bin."),
    }
}

impl BinLock {
    fn for_restore(data: &Path) -> io::Result<Self> {
        // A restore without a files directory is stale. A first-use
        // empty scan instead returns zero items without creating it.
        Storage::open(data)?
            .ok_or(io::ErrorKind::NotFound)?
            .try_lock()
    }

    /// Acquire after confirmation and before revalidating restore URLs.
    /// Opening a relocated XDG directory belongs on a worker even though
    /// the lock itself never waits for a competing operation.
    pub(crate) async fn acquire() -> Result<Self, &'static str> {
        let data = glib::user_data_dir();
        match gio::spawn_blocking(move || Self::for_restore(&data)).await {
            Ok(Ok(lock)) => Ok(lock),
            Ok(Err(error)) => Err(read_failure(&error)),
            Err(_) => Err(tr("Could not read the Recycle Bin.")),
        }
    }
}

pub(crate) async fn plan_empty(cancel: &gio::Cancellable) -> Result<EmptyPlan, &'static str> {
    let token = cancel.clone();
    let data = glib::user_data_dir();
    let result = gio::spawn_blocking(move || EmptyPlan::scan(data, &token)).await;
    match result {
        Ok(Ok(plan)) if !cancel.is_cancelled() => Ok(plan),
        _ if cancel.is_cancelled() => Err(tr("Cancelled")),
        Ok(Err(e)) => Err(read_failure(&e)),
        _ => Err(tr("Could not read the Recycle Bin.")),
    }
}

impl EmptyPlan {
    fn scan(data: PathBuf, cancel: &gio::Cancellable) -> io::Result<Self> {
        Self::scan_limited(data, cancel, MAX_ITEMS, MAX_NAME_BYTES)
    }

    fn scan_limited(
        data: PathBuf,
        cancel: &gio::Cancellable,
        max_items: usize,
        mut remaining_bytes: usize,
    ) -> io::Result<Self> {
        let mut plan = Self {
            data,
            version: None,
            items: Vec::new(),
            missing_info: false,
        };
        check_cancel(cancel)?;
        let Some(bin) = Storage::open(&plan.data)? else {
            return Ok(plan);
        };
        // Do not present a snapshot of an in-progress restore or deletion.
        // The returned plan holds no lock while the user decides.
        let _lock = bin.try_lock()?;
        let version = bin.version()?;
        for entry in fs::read_dir(anchored(&bin.files))? {
            check_cancel(cancel)?;
            let entry = entry?;
            if plan.items.len() >= max_items {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let name = entry.file_name();
            remaining_bytes = remaining_bytes
                .checked_sub(name.as_bytes().len())
                .ok_or(io::ErrorKind::FileTooLarge)?;
            let meta = entry.metadata()?;
            let info = bin.record(&name)?;
            plan.missing_info |= info.is_none();
            plan.items.push(Item {
                info,
                file: Identity::from(&meta),
                links: (!meta.is_dir() && meta.nlink() > 1)
                    .then(|| (meta.nlink(), meta.mtime(), meta.mtime_nsec())),
                name,
            });
        }
        if version != bin.version()? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        plan.version = Some(version);
        Ok(plan)
    }

    pub(crate) fn count(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn question(&self) -> String {
        let text = if self.count() == 1 {
            tr("Permanently delete the only item in the Recycle Bin on your home drive?")
        } else {
            tr("Permanently delete all {count} items in the Recycle Bin on your home drive?")
        };
        let mut message = text.replace("{count}", &self.count().to_string());
        message.push(' ');
        message.push_str(tr("This includes folder contents and cannot be undone."));
        if self.missing_info {
            message.push(' ');
            message.push_str(tr("Some items have no restore information."));
        }
        message
    }

    /// Consuming the plan ensures a repeated activation cannot reuse it.
    /// Keep I/O and traversal off the GTK thread even for unusually big bins.
    pub(crate) async fn empty(self, cancel: &gio::Cancellable) -> EmptyReport {
        let token = cancel.clone();
        let result = gio::spawn_blocking(move || self.apply(&token)).await;
        match result {
            Ok(Ok(outcome)) => outcome.report(),
            _ => EmptyReport {
                changed: true,
                message: tr("Could not empty the Recycle Bin.").into(),
                details: tr("Refresh the bin and check the remaining items.").into(),
            },
        }
    }

    fn apply(self, cancel: &gio::Cancellable) -> io::Result<Outcome> {
        if cancel.is_cancelled() {
            return Ok(Outcome::Cancelled(false));
        }
        if self.items.is_empty() {
            return Ok(Outcome::AlreadyEmpty);
        }
        let Some(bin) = Storage::open(&self.data)? else {
            return Ok(Outcome::Changed);
        };
        let _lock = match bin.try_lock() {
            Ok(lock) => lock,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(Outcome::Busy),
            Err(error) => return Err(error),
        };
        let version = bin.version()?;
        if Some(&version) != self.version.as_ref() {
            return Ok(Outcome::Changed);
        }
        let mut failed = 0;
        for (index, item) in self.items.iter().enumerate() {
            if cancel.is_cancelled() {
                return Ok(Outcome::Cancelled(index > 0));
            }
            if bin.remove(&version, item, cancel).is_err() {
                if cancel.is_cancelled() {
                    return Ok(Outcome::Cancelled(true));
                }
                failed += 1;
            }
        }
        // Never sweep again. A new arrival belongs to a different review.
        if failed == 0 {
            let current = bin.contents(&version).open()?;
            if fs::read_dir(anchored(&current))?
                .next()
                .transpose()?
                .is_some()
            {
                return Ok(Outcome::NewItems);
            }
        }
        Ok(Outcome::Finished(failed))
    }
}

#[derive(Debug, Eq, PartialEq)]
enum Outcome {
    AlreadyEmpty,
    Busy,
    Changed,
    NewItems,
    Cancelled(bool),
    Finished(usize),
}

impl Outcome {
    /// Translation is tied to the GTK thread's language, not the worker's.
    fn report(self) -> EmptyReport {
        let (changed, message, details) = match self {
            Self::AlreadyEmpty => (false, tr("The Recycle Bin is empty."), ""),
            Self::Busy => (
                true,
                tr("Recycle Bin is busy. Try again."),
                tr("Nothing was deleted. Review the updated bin and try again."),
            ),
            Self::Changed => (
                true,
                tr("Bin changed. Try again."),
                tr("Nothing was deleted. Review the updated bin and try again."),
            ),
            Self::NewItems => (
                true,
                tr("New items arrived while emptying the bin."),
                tr("Review the remaining items before trying again."),
            ),
            Self::Cancelled(false) => (false, tr("Cancelled"), ""),
            Self::Cancelled(true) => (
                true,
                tr("Stopped emptying the bin."),
                tr("Items already deleted cannot be recovered."),
            ),
            Self::Finished(0) => (true, tr("Recycle Bin emptied."), ""),
            Self::Finished(_) => (
                true,
                tr("Some items could not be removed."),
                tr("Check for changed files, restricted folders or mounted drives. Review the bin before trying again."),
            ),
        };
        EmptyReport {
            changed,
            message: message.into(),
            details: details.into(),
        }
    }
}

#[cfg(test)]
mod tests;
