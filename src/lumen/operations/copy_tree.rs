//! Bounded chunks support pausing and cancellation. A folder needs
//! an explicit walk. Build every top-level result privately beside its
//! destination and publish it in one no-replacement rename. A cancelled
//! copy therefore never exposes a half-written item at the requested name.

use super::engine::{failed, rename_exclusive, Error, Result, Stamp};
use super::manifest::{self, Manifest};
use super::transfers::{
    flow::{self, Progress},
    journal::Lease,
};
use gio::prelude::*;
use std::{
    cell::Cell,
    collections::HashSet,
    fs, io,
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[cfg(test)]
use std::sync::atomic::AtomicU64;

pub(super) struct Stage {
    checkpoint: Option<Lease>,
    interrupted: bool,
    cleanup_pending: Option<Arc<AtomicBool>>,
    created: Vec<(PathBuf, (u64, u64))>,
    tracked_bytes: usize,
    base: PathBuf,
    root: fs::File,
    identity: Stamp,
    // The depth-first walk finishes the root last. Retain its exact ctime
    // until publication, since rename will change that timestamp itself.
    completed: Option<Stamp>,
    published: Cell<bool>,
    readonly: Vec<(PathBuf, Stamp)>,
    // Only a cross-device move needs a second pass over its sources.
    // Ordinary copies keep only their bounded rollback identities.
    inventory: Option<Manifest>,
}

struct Folder {
    children: fs::ReadDir,
    source: PathBuf,
    target: PathBuf,
    stamp: Stamp,
    permissions: u32,
}

/// A case-insensitive volume can collapse two distinct source names inside
/// the new tree. Renumbering the outer folder cannot resolve that collision.
/// Only a conflict at the final destination is eligible for Keep both.
fn inside_stage(error: impl Into<Error>, input: &Path) -> Error {
    match error.into() {
        Error::Conflict => Error::Failed(format!(
            "The destination cannot store both names in this folder. Check {}.",
            super::display(input)
        )),
        other => other,
    }
}

// Some removable filesystems ignore the mode requested by create_new.
// Refuse wider group/other access before the first byte or recovery lease.
fn check_initial_access(source: u32, created: u32) -> Result<()> {
    if created & 0o077 & !source != 0 {
        return Err(failed("The destination cannot preserve file permissions."));
    }
    Ok(())
}

impl Stage {
    fn reserve(parent: &Path, moving: bool) -> Result<Self> {
        for _ in 0..64 {
            let base = parent.join(format!(".lumen-{}", glib::uuid_string_random()));
            // Exclusive mkdir will never reuse a pre-existing file, symlink
            // or directory, even if another process predicts this name.
            match fs::DirBuilder::new().mode(0o700).create(&base) {
                Ok(()) => {
                    let root = fs::File::options()
                        .read(true)
                        .custom_flags(libc::O_DIRECTORY | libc::O_PATH | libc::O_NOFOLLOW)
                        .open(&base)?;
                    let identity = Stamp::new(&root.metadata()?);
                    return Ok(Self {
                        base,
                        checkpoint: None,
                        interrupted: false,
                        cleanup_pending: None,
                        created: Vec::new(),
                        tracked_bytes: 0,
                        root,
                        identity,
                        completed: None,
                        published: Cell::new(false),
                        readonly: Vec::new(),
                        inventory: moving.then(Manifest::default),
                    });
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err.into()),
            }
        }
        Err(failed("Could not reserve a private copy folder."))
    }

    // Track from creation, including a partial regular file before its
    // first pause. Never recursively remove an unknown file on rollback.
    // Bound this independently of a move's verification manifest. Larger
    // copies can still succeed. If interrupted, leave untracked files alone.
    fn created(&mut self, path: &Path, meta: &fs::Metadata) {
        let cost = path.as_os_str().len() + size_of::<(PathBuf, (u64, u64))>();
        self.tracked_bytes = self.tracked_bytes.saturating_add(cost);
        if self.tracked_bytes <= 24 * 1024 * 1024 {
            self.created.push((path.to_owned(), Stamp::new(meta).id));
        }
    }

    fn incomplete(&self) {
        if let Some(pending) = &self.cleanup_pending {
            pending.store(true, Ordering::Relaxed);
        }
    }

    // Use the open staging folder, even for children with relative links.
    // All writes keep the same root while the logical name is rechecked
    // separately before publication and removal.
    fn item(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}/item", self.root.as_raw_fd()))
    }

    #[cfg(test)]
    pub fn copy(
        source: &Path,
        parent: &Path,
        moving: bool,
        cancel: &gio::Cancellable,
        bytes: &AtomicU64,
    ) -> Result<Self> {
        Self::transfer(
            source,
            parent,
            moving,
            None,
            &Progress {
                token: cancel,
                bytes,
                flow: None,
            },
        )
    }

    pub fn transfer(
        source: &Path,
        parent: &Path,
        moving: bool,
        target: Option<&Path>,
        progress: &Progress<'_>,
    ) -> Result<Self> {
        let cancel = progress.token;
        let mut stage = Self::reserve(parent, moving)?;
        stage.cleanup_pending = progress.flow.map(|flow| flow.cleanup_pending.clone());
        let root = fs::symlink_metadata(source)?;
        let boundary = root
            .is_dir()
            .then(|| crate::lumen::mount::Boundary::new(source, &root))
            .transpose()?;
        let mut ancestors =
            HashSet::from([stage.identity.id, Stamp::new(&fs::metadata(parent)?).id]);
        let mut folders: Vec<Folder> = Vec::new();
        let mut completed = None;
        let mut next = Some((source.to_owned(), stage.item()));
        // Iterate depth-first. Never follow links or traverse mounted
        // subtrees. A bind mount can point back into our own staging area
        // while reporting the same device, so track ancestor inodes too.
        while let Some((input, output)) = next.take() {
            progress.checkpoint()?;
            let meta = fs::symlink_metadata(&input)?;
            let stamp = Stamp::new(&meta);
            if ancestors.contains(&stamp.id)
                || (input != source
                    && !boundary
                        .as_ref()
                        .is_some_and(|root| root.contains(&input, &meta).unwrap_or(false)))
            {
                return Err(failed("A mounted or recursive folder cannot be copied."));
            }
            if meta.is_dir() {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&output)
                    .map_err(|error| inside_stage(error, &input))?;
                stage.created(&output, &fs::symlink_metadata(&output)?);
                ancestors.insert(stamp.id);
                folders.push(Folder {
                    children: fs::read_dir(&input)?,
                    source: input,
                    target: output,
                    stamp,
                    permissions: meta.permissions().mode() & 0o777,
                });
            } else if meta.is_symlink() {
                // Preserve raw link text, including non-UTF-8 targets.
                std::os::unix::fs::symlink(fs::read_link(&input)?, &output)
                    .map_err(|error| inside_stage(error, &input))?;
                stage.created(&output, &fs::symlink_metadata(&output)?);
                completed = Some(manifest::finish(
                    &input,
                    &output,
                    stamp,
                    stage.inventory.as_mut(),
                    cancel,
                )?);
            } else if meta.is_file() {
                let mut from = flow::source_file(&input, stamp)?;
                let mut copy =
                    flow::create(&output).map_err(|error| inside_stage(error, &input))?;
                let initial = copy.metadata()?;
                stage.created(&output, &initial);
                check_initial_access(meta.permissions().mode(), initial.permissions().mode())?;
                // Only a whole, regular top-level file is eligible for a
                // restart. Never adopt or reconstruct an unfinished tree.
                if input == source && meta.len() >= flow::MIB {
                    if let (Some(flow), Some(target)) =
                        (progress.flow.filter(|f| f.recovery), target)
                    {
                        stage.checkpoint =
                            Lease::begin(source, target, &stage.base, &copy, stamp, meta.len())
                                .ok();
                        if stage.checkpoint.is_none() {
                            flow.unrecorded.store(true, Ordering::Relaxed);
                        }
                    }
                }
                let written = match progress.copy(&mut from, &mut copy, meta.len(), 0) {
                    Ok(written) => written,
                    Err(e) => {
                        stage.interrupted = stage.checkpoint.is_some()
                            && (!cancel.is_cancelled()
                                || progress
                                    .flow
                                    .is_some_and(|f| f.disconnected.load(Ordering::Relaxed)));
                        return Err(e);
                    }
                };
                flow::attributes(&input, &output, stamp, &copy, written, cancel)?;
                completed = Some(manifest::finish(
                    &input,
                    &output,
                    stamp,
                    stage.inventory.as_mut(),
                    cancel,
                )?);
            } else {
                // In particular, never block a worker by opening a FIFO.
                return Err(failed("A device, socket or pipe cannot be copied."));
            }

            while let Some(folder) = folders.last_mut() {
                progress.checkpoint()?;
                if let Some(entry) = folder.children.next() {
                    let entry = entry?;
                    next = Some((entry.path(), folder.target.join(entry.file_name())));
                    break;
                }
                if folder.permissions & 0o700 != 0o700 {
                    stage.readonly.push((
                        folder.target.clone(),
                        Stamp::new(&fs::symlink_metadata(&folder.target)?),
                    ));
                }
                completed = Some(manifest::finish(
                    &folder.source,
                    &folder.target,
                    folder.stamp,
                    stage.inventory.as_mut(),
                    cancel,
                )?);
                ancestors.remove(&folder.stamp.id);
                folders.pop();
            }
        }
        stage.completed = completed;
        Ok(stage)
    }

    pub fn publish(&self, target: &Path) -> Result<Option<Stamp>> {
        if !self.identity.same_directory(&self.base) {
            return Err(failed("The private copy folder changed."));
        }
        let item = self.item();
        let published = Stamp::new(&fs::symlink_metadata(&item)?);
        if self.completed != Some(published) {
            return Err(failed("The private copy changed before publication."));
        }
        rename_exclusive(&item, target)?;
        self.published.set(true);
        // A successful rename changes the top-level ctime. Capture the
        // new stamp immediately, but only for the object we just moved.
        // Failure here means "copied only", never an unpublished result.
        Ok(fs::symlink_metadata(target)
            .ok()
            .map(|m| Stamp::new(&m))
            .filter(|after| after.id == published.id))
    }

    #[cfg(test)]
    pub fn verify_move(
        &self,
        source: &Path,
        target: &Path,
        published: Option<Stamp>,
        cancel: &gio::Cancellable,
    ) -> std::result::Result<(), String> {
        self.inventory
            .as_ref()
            .ok_or("The original was kept.")?
            .verify(
                source,
                target,
                published,
                &Progress {
                    token: cancel,
                    bytes: &AtomicU64::default(),
                    flow: None,
                },
            )
    }

    /// A source-side failure after publication must keep the new copy
    /// visible and tell the user why the original remains.
    pub fn retire(
        &self,
        source: &Path,
        target: &Path,
        published: Option<Stamp>,
        progress: &Progress<'_>,
    ) -> std::result::Result<(), String> {
        let inventory = self.inventory.as_ref().ok_or("The original was kept.")?;
        let _permit =
            progress.verify_retirement(|| inventory.verify(source, target, published, progress))?;
        gio::File::for_path(source)
            .trash(Some(progress.token))
            .map_err(|_| "Could not move the original to Trash. Both copies were kept.".into())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.interrupted {
            return;
        }
        if let Some(lease) = self.checkpoint.take() {
            let _ = lease.remove();
        }
        // Only our private directory may be removed. If it was exchanged
        // for another folder or a symlink, leave it alone.
        if !self.identity.same_directory(&self.base) {
            self.incomplete();
            return;
        }
        if self.published.get() {
            if fs::remove_dir(&self.base).is_err() {
                self.incomplete();
            }
            return;
        }
        // A replacement at the top-level staged path is no longer ours to
        // remove. Leave the private folder in place for manual recovery.
        if let Some(completed) = self.completed {
            if fs::symlink_metadata(self.item()).is_ok_and(|meta| completed != Stamp::new(&meta)) {
                self.incomplete();
                return;
            }
        }
        // A completed child may already carry read-only permissions when
        // another child fails. Make our own folders writable for rollback,
        // parent first, without touching a replacement file or symlink.
        for (path, stamp) in self.readonly.iter().rev() {
            if let Ok(folder) = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(path)
            {
                if folder
                    .metadata()
                    .is_ok_and(|meta| Stamp::new(&meta).id == stamp.id)
                {
                    let _ = folder.set_permissions(fs::Permissions::from_mode(0o700));
                }
            }
        }
        for (path, id) in self.created.iter().rev() {
            let Ok(meta) = fs::symlink_metadata(path) else {
                continue;
            };
            if Stamp::new(&meta).id != *id {
                continue;
            }
            if meta.is_dir() {
                let _ = fs::remove_dir(path);
            } else {
                let _ = fs::remove_file(path);
            }
        }
        if !self.identity.same_directory(&self.base) || fs::remove_dir(&self.base).is_err() {
            self.incomplete();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mount_cannot_expose_private_payload_before_chmod() {
        assert!(check_initial_access(0o600, 0o644).is_err());
        assert!(check_initial_access(0o640, 0o660).is_err());
        assert!(check_initial_access(0o400, 0o600).is_ok());
        assert!(check_initial_access(0o644, 0o644).is_ok());
    }

    #[test]
    fn private_collisions_never_ask_to_renumber_the_outer_folder() {
        let child = Path::new("/source/docs/README");
        let mkdir = io::Error::from(io::ErrorKind::AlreadyExists);
        let copy = glib::Error::new(gio::IOErrorEnum::Exists, "File Exists");
        for error in [inside_stage(mkdir, child), inside_stage(copy, child)] {
            assert!(
                matches!(error, Error::Failed(message) if message.contains("/source/docs/README"))
            );
        }
        assert_eq!(inside_stage(Error::Cancelled, child), Error::Cancelled);
    }

    #[test]
    fn an_in_place_edit_before_publication_cannot_be_verified_as_a_move() {
        let fixture = tempfile::tempdir().unwrap();
        let source = fixture.path().join("notes");
        let target = fixture.path().join("copy");
        fs::write(&source, b"original").unwrap();
        let cancel = gio::Cancellable::new();
        let stage =
            Stage::copy(&source, fixture.path(), true, &cancel, &AtomicU64::new(0)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(stage.base.join("item"), b"modified").unwrap();
        if let Ok(stamp) = stage.publish(&target) {
            assert!(
                stage.verify_move(&source, &target, stamp, &cancel).is_err(),
                "A changed private copy would send the original to Trash"
            );
            panic!("A changed private copy was published");
        }
        assert!(!target.exists());
        assert_eq!(fs::read(&source).unwrap(), b"original");
        let private = stage.base.join("item");
        drop(stage);
        assert_eq!(
            fs::read(private).unwrap(),
            b"modified",
            "preserve an intervening edit"
        );
    }

    #[test]
    fn rollback_preserves_an_unrelated_replacement_in_the_staging_folder() {
        let fixture = tempfile::tempdir().unwrap();
        let source = fixture.path().join("notes");
        fs::write(&source, b"original").unwrap();
        let stage = Stage::copy(
            &source,
            fixture.path(),
            false,
            &gio::Cancellable::new(),
            &AtomicU64::new(0),
        )
        .unwrap();
        let private = stage.base.join("item");
        fs::rename(&private, fixture.path().join("aside")).unwrap();
        fs::write(&private, b"replacement").unwrap();
        let target = fixture.path().join("published");
        assert!(matches!(stage.publish(&target), Err(Error::Failed(_))));
        drop(stage);
        assert_eq!(fs::read(&private).unwrap(), b"replacement");
        assert!(!target.exists());
    }

    #[test]
    fn partial_cleanup_removes_only_recorded_files_with_the_same_identity() {
        let root = tempfile::tempdir().unwrap();
        let mut stage = Stage::reserve(root.path(), false).unwrap();
        let base = stage.base.clone();
        let partial = flow::create(&stage.item()).unwrap();
        stage.created(&stage.item(), &partial.metadata().unwrap());
        fs::rename(stage.item(), base.join("moved")).unwrap();
        fs::write(stage.item(), b"replacement").unwrap();
        fs::write(base.join("extra"), b"unrelated").unwrap();
        drop(stage);
        assert_eq!(fs::read(base.join("item")).unwrap(), b"replacement");
        assert_eq!(fs::read(base.join("extra")).unwrap(), b"unrelated");
        assert!(base.join("moved").exists());

        let mut stage = Stage::reserve(root.path(), false).unwrap();
        let base = stage.base.clone();
        fs::create_dir(stage.item()).unwrap();
        stage.created(&stage.item(), &fs::metadata(stage.item()).unwrap());
        let child = stage.item().join("owned");
        let file = flow::create(&child).unwrap();
        stage.created(&child, &file.metadata().unwrap());
        fs::write(stage.item().join("extra"), b"unrelated").unwrap();
        drop(stage);
        assert!(!base.join("item/owned").exists());
        assert_eq!(fs::read(base.join("item/extra")).unwrap(), b"unrelated");
    }

    #[test]
    fn a_replaced_stage_cannot_redirect_the_copy_or_be_cleaned_up() {
        let fixture = tempfile::tempdir().unwrap();
        let folder = fixture.path();
        let stage = Stage::reserve(folder, false).unwrap();
        let moved = folder.join("moved");
        let replacement = stage.base.clone();
        fs::rename(&replacement, &moved).unwrap();
        fs::create_dir(&replacement).unwrap();
        fs::write(replacement.join("item"), b"unrelated").unwrap();
        fs::write(stage.item(), b"copy").unwrap();
        assert!(stage.publish(&folder.join("published")).is_err());
        drop(stage);
        assert_eq!(fs::read(replacement.join("item")).unwrap(), b"unrelated");
        assert_eq!(fs::read(moved.join("item")).unwrap(), b"copy");
        assert!(!folder.join("published").exists());
    }
}
