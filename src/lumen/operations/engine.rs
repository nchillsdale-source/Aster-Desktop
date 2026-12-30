//! The worker only handles owned paths, file identities and a cancellation
//! token. No GTK object, current view, or process working directory is needed
//! to finish a job after its user navigates to a different directory.

use super::copy_tree::Stage;
use gio::prelude::*;
use std::{
    collections::HashSet,
    ffi::{CString, OsString},
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
    sync::atomic::AtomicU64,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Copy,
    Move,
    Rename,
    NewFile,
    NewFolder,
    Trash,
    Restore,
}

impl Action {
    pub fn creating(self) -> bool {
        matches!(self, Self::NewFile | Self::NewFolder)
    }

    pub fn present(self) -> &'static str {
        match self {
            Self::Copy => "Copying",
            Self::Move => "Moving",
            Self::Rename => "Renaming",
            Self::NewFile | Self::NewFolder => "Creating",
            Self::Trash => "Moving to Trash",
            Self::Restore => "Restoring",
        }
    }

    pub fn past(self) -> &'static str {
        match self {
            Self::Copy => "Copied",
            Self::Move => "Moved",
            Self::Rename => "Renamed",
            Self::NewFile | Self::NewFolder => "Created",
            Self::Trash => "Moved to Trash",
            Self::Restore => "Restored",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Cancelled,
    Conflict,
    // Already included in a selected ancestor, or a duplicate URI. It
    // must not be offered as a new cut after the parent has been moved.
    Covered,
    Skip,
    Failed(String),
}

pub(super) type Result<T> = std::result::Result<T, Error>;

pub(super) fn failed(message: &str) -> Error {
    Error::Failed(message.to_owned())
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        if err.kind() == io::ErrorKind::AlreadyExists {
            Self::Conflict
        } else {
            Self::Failed(err.to_string())
        }
    }
}

impl From<glib::Error> for Error {
    fn from(err: glib::Error) -> Self {
        if err.matches(gio::IOErrorEnum::Cancelled) {
            Self::Cancelled
        } else if err.matches(gio::IOErrorEnum::Exists) {
            Self::Conflict
        } else {
            Self::Failed(err.to_string())
        }
    }
}

pub(super) fn checkpoint(cancel: &gio::Cancellable) -> Result<()> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Keep the raw name for filesystem operations. Flattening line breaks or
/// hiding directional controls is appropriate for a label only.
pub(super) fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A typed name is exactly one component. Even "name/" or "name/." must
/// fail, since Path::file_name alone would silently normalize them.
pub(in crate::lumen) fn name_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name.")
    } else if matches!(name, "." | "..") || name.contains('/') || name.chars().any(invisible) {
        Some("Use one name without slashes or control characters.")
    } else if name.len() > 255 {
        Some("Shorten the name to 255 bytes or fewer.")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(in crate::lumen) struct Stamp {
    pub id: (u64, u64),
    changed: (i64, i64),
}

impl Stamp {
    /// Snapshot the object *before* asking for a new name. A replacement
    /// that arrives while the dialog is open must never be renamed instead.
    pub(super) fn before_name(action: Action, path: &Path) -> Result<Self> {
        absolute(path)?;
        let meta = if action.creating() {
            fs::metadata(path)?
        } else {
            fs::symlink_metadata(path)?
        };
        Ok(Self::new(&meta))
    }

    pub fn new(meta: &fs::Metadata) -> Self {
        Self {
            id: (meta.dev(), meta.ino()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }

    pub(super) fn check(self, path: &Path) -> Result<()> {
        if Self::new(&fs::symlink_metadata(path)?) == self {
            Ok(())
        } else {
            Err(failed("The source changed. Refresh and try again."))
        }
    }

    /// Adding a staging directory changes the parent ctime. Its device
    /// and inode must still match the destination chosen by the user.
    pub fn same_directory(self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && self.id == Self::new(&m).id)
    }
}

pub(super) struct Item {
    pub action: Action,
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    original: Stamp,
    parent: Option<Stamp>,
    trash: Option<crate::tray::trash::Entry>,
}

pub(super) struct Planned {
    pub input: PathBuf,
    pub item: Result<Item>,
}

#[derive(Debug)]
pub(super) enum Output {
    Created(PathBuf),
    MovedAcrossVolumes(PathBuf),
    Trashed,
    // KIO runs asynchronously on the main context after the worker
    // rechecks the original location and the identity of this trash ID.
    Restore(String, PathBuf),
    // A cross-device move published a complete copy, but the source was
    // retained. Show that distinction in both the list and the report.
    CopiedOnly(PathBuf, String),
}

fn absolute(path: &Path) -> Result<()> {
    if path.is_absolute() && !path.components().any(|p| p == Component::ParentDir) {
        Ok(())
    } else {
        Err(failed("Choose an absolute local path."))
    }
}

fn file_name(path: &Path) -> Result<&std::ffi::OsStr> {
    path.file_name()
        .ok_or_else(|| failed("Choose an item below the root folder."))
}

/// Resolve *only the parent*: copying or moving a symlink works on the
/// link itself, even when its target is missing. A directory reached via
/// an alias must still fail the copy-into-itself check.
fn source_path(input: &Path) -> Result<PathBuf> {
    absolute(input)?;
    let name = file_name(input)?;
    let parent = input
        .parent()
        .ok_or_else(|| failed("Missing parent folder."))?;
    Ok(parent.canonicalize()?.join(name))
}

fn active(path: &Path, bins: &super::TrashPaths) -> Result<()> {
    if bins.reserved(path) {
        Err(failed("Use Restore for items in Trash."))
    } else {
        Ok(())
    }
}

/// For Copy/Move the target is a directory. For New/Rename it is the exact
/// requested name. The latter cannot introduce an additional path component.
pub(super) fn plan(
    action: Action,
    paths: Vec<PathBuf>,
    target: Option<PathBuf>,
    cancel: &gio::Cancellable,
) -> Vec<Planned> {
    let bins = super::TrashPaths::load();
    let mut selected = HashSet::new();
    let mut plans = Vec::with_capacity(paths.len());
    for input in paths {
        let mut item = checkpoint(cancel)
            .and_then(|()| Item::prepare(action, &input, target.as_deref(), &bins));
        if let Ok(prepared) = &item {
            if !selected.insert(prepared.source.clone()) {
                item = Err(Error::Covered);
            }
        }
        plans.push(Planned { input, item });
    }
    // A search result can contain a directory and its descendants in
    // either order. A child already included in a selected tree must not
    // be moved, copied or sent to Trash again as an independent source.
    for planned in &mut plans {
        if let Ok(item) = &planned.item {
            if item
                .source
                .ancestors()
                .skip(1)
                .any(|p| selected.contains(p))
            {
                planned.item = Err(Error::Covered);
            }
        }
    }
    plans
}

impl Item {
    /// A reviewed directory may gain ordinary children without changing
    /// its identity. Replacing it or redirecting the path invalidates review.
    pub fn targets(&self, directory: &Path, expected: Stamp) -> bool {
        self.target.as_deref().and_then(Path::parent) == Some(directory)
            && self.parent.is_some_and(|parent| expected.id == parent.id)
    }

    pub fn matches_name_prompt(&self, before: Stamp) -> bool {
        if self.action.creating() {
            before.id == self.original.id
        } else {
            before == self.original
        }
    }

    fn prepare(
        action: Action,
        input: &Path,
        target: Option<&Path>,
        bins: &super::TrashPaths,
    ) -> Result<Self> {
        absolute(input)?;
        let source = if action.creating() {
            input.canonicalize()?
        } else {
            source_path(input)?
        };
        let meta = fs::symlink_metadata(&source)?;
        let mut trash = None;
        if action != Action::Restore {
            active(&source, bins)?;
        }
        let destination = match action {
            Action::Trash => None,
            Action::Restore => {
                let entry =
                    super::trash_entry(input).ok_or_else(|| failed("Trash entry unavailable."))?;
                let path = entry
                    .original
                    .clone()
                    .ok_or_else(|| failed("No valid original location."))?;
                trash = Some(entry);
                Some(path)
            }
            Action::Copy | Action::Move => {
                let dir = target.ok_or_else(|| failed("Choose a destination."))?;
                absolute(dir)?;
                let dir = dir.canonicalize()?;
                if meta.is_dir() && dir.starts_with(&source) {
                    return Err(failed("A folder cannot go inside itself."));
                }
                Some(dir.join(file_name(&source)?))
            }
            Action::NewFile | Action::NewFolder | Action::Rename => {
                let name = target
                    .and_then(Path::to_str)
                    .ok_or_else(|| failed("Enter a name."))?;
                if let Some(message) = name_error(name) {
                    return Err(failed(message));
                }
                let dir = if action.creating() {
                    &source
                } else {
                    source
                        .parent()
                        .ok_or_else(|| failed("Missing parent folder."))?
                };
                Some(dir.join(name))
            }
        };
        let parent = match &destination {
            Some(path) => {
                if path == &source && matches!(action, Action::Rename | Action::Move) {
                    return Err(Error::Skip);
                }
                active(path, bins)?;
                let dir = path
                    .parent()
                    .ok_or_else(|| failed("Missing destination folder."))?;
                let meta = fs::metadata(dir)?;
                if !meta.is_dir() {
                    return Err(failed("The destination must be a folder."));
                }
                Some(Stamp::new(&meta))
            }
            None => None,
        };
        Ok(Self {
            action,
            source,
            target: destination,
            original: Stamp::new(&meta),
            parent,
            trash,
        })
    }

    pub fn perform(
        &self,
        keep_both: bool,
        cancel: &gio::Cancellable,
        bytes: &AtomicU64,
    ) -> Result<Output> {
        checkpoint(cancel)?;
        if !self.action.creating() {
            self.original.check(&self.source)?;
        }
        if self.action == Action::Trash {
            gio::File::for_path(&self.source).trash(Some(cancel))?;
            return Ok(Output::Trashed);
        }
        let path = self
            .target
            .as_ref()
            .ok_or_else(|| failed("Missing target."))?;
        let parent = path
            .parent()
            .ok_or_else(|| failed("Missing destination."))?;
        let dir = self.parent.ok_or_else(|| failed("Missing destination."))?;
        if let Some(entry) = &self.trash {
            let bin = super::trash_root();
            let root = bin.parent().ok_or_else(|| failed("Trash unavailable."))?;
            // Preserve KIO's original target path, even if the user reached
            // its parent via a symlink. Recheck the resolved folder too.
            if !dir.same_directory(&parent.canonicalize()?) {
                return Err(failed("The original folder changed."));
            }
            let url = entry.restore_url(root).map_err(failed)?;
            return Ok(Output::Restore(url, path.clone()));
        }

        // Preflight avoids copying a large file for a known conflict.
        // The actual publication also refuses an occupied name atomically.
        // Keep an already-copied tree if a late creation forces a new name.
        let mut stage = None;
        for index in 1..=10_000 {
            checkpoint(cancel)?;
            if !dir.same_directory(parent) {
                return Err(failed("The destination folder changed."));
            }
            let candidate = if index == 1 {
                path.clone()
            } else {
                numbered(path, index)?
            };
            let result = match fs::symlink_metadata(&candidate) {
                Ok(_) => Err(Error::Conflict),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    self.write(&candidate, dir, &mut stage, cancel, bytes)
                }
                Err(e) => Err(e.into()),
            };
            if !matches!(result, Err(Error::Conflict)) || !keep_both {
                return result;
            }
        }
        Err(failed(
            "Unable to find an unused name. Choose another name.",
        ))
    }

    fn write(
        &self,
        path: &Path,
        dir: Stamp,
        stage: &mut Option<Stage>,
        cancel: &gio::Cancellable,
        bytes: &AtomicU64,
    ) -> Result<Output> {
        match self.action {
            Action::NewFile => {
                let file = gio::File::for_path(path);
                file.create(gio::FileCreateFlags::NONE, Some(cancel))?
                    .close(gio::Cancellable::NONE)?;
            }
            Action::NewFolder => gio::File::for_path(path).make_directory(Some(cancel))?,
            Action::Copy | Action::Move | Action::Rename => {
                let moving = self.action != Action::Copy;
                self.original.check(&self.source)?;
                if moving && stage.is_none() {
                    match rename_exclusive(&self.source, path) {
                        Ok(()) => return Ok(Output::Created(path.to_owned())),
                        Err(e)
                            if self.action == Action::Move
                                && e.raw_os_error() == Some(libc::EXDEV) => {}
                        Err(e) => return Err(e.into()),
                    }
                }
                let parent = path
                    .parent()
                    .ok_or_else(|| failed("Missing destination."))?;
                if stage.is_none() {
                    *stage = Some(Stage::copy(&self.source, parent, moving, cancel, bytes)?);
                }
                let copy = stage.as_ref().ok_or_else(|| failed("No staged copy."))?;
                checkpoint(cancel)?;
                self.original.check(&self.source)?;
                if !dir.same_directory(parent) {
                    return Err(failed("The destination folder changed."));
                }
                let published = copy.publish(path)?;
                if moving {
                    // A foreign volume cannot participate in rename(2).
                    // Never recursively unlink a source tree after a copy.
                    // Only retire an unchanged source, to recoverable Trash.
                    if let Err(reason) = copy.retire(&self.source, path, published, cancel) {
                        return Ok(Output::CopiedOnly(path.to_owned(), reason));
                    }
                    return Ok(Output::MovedAcrossVolumes(path.to_owned()));
                }
            }
            Action::Trash | Action::Restore => return Err(failed("Use Trash or Restore.")),
        }
        Ok(Output::Created(path.to_owned()))
    }
}

fn numbered(path: &Path, index: usize) -> Result<PathBuf> {
    let mut name = OsString::from(path.file_stem().ok_or_else(|| failed("No filename."))?);
    name.push(format!(" ({index})"));
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    Ok(path.with_file_name(name))
}

/// std::fs::rename permits replacement. On Linux, NOREPLACE closes the
/// check-then-rename race, including when the target is a dangling link.
/// Failure on a filesystem without support is safer than falling back to
/// an overwriting rename.
pub(in crate::lumen) fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    let source = CString::new(source.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    // SAFETY: both C strings are owned, NUL-terminated, valid for this call,
    // and contain absolute paths, so no directory descriptor is borrowed.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[test]
fn reviewed_destination_survives_edits_but_not_replacement_or_redirection() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("item");
    let target = root.path().join("target");
    let original = root.path().join("original");
    fs::write(&source, b"source").unwrap();
    fs::create_dir(&target).unwrap();
    let expected = Stamp::new(&fs::metadata(&target).unwrap());
    let bins = super::TrashPaths::load();
    let prepare = || Item::prepare(Action::Copy, &source, Some(&target), &bins).unwrap();
    fs::write(target.join("another item"), b"existing").unwrap();
    assert!(prepare().targets(&target, expected));
    fs::rename(&target, &original).unwrap();
    fs::create_dir(&target).unwrap();
    assert!(!prepare().targets(&target, expected));
    fs::remove_dir(&target).unwrap();
    symlink(&original, &target).unwrap();
    assert!(!prepare().targets(&target, expected));
}
