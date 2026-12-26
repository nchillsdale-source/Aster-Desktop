//! GIO copies single files with progress and cancellation. A folder needs
//! an explicit walk. Build every top-level result privately beside its
//! destination and publish it in one no-replacement rename. A cancelled
//! copy therefore never exposes a half-written item at the requested name.

use super::engine::{checkpoint, failed, rename_exclusive, Error, Result, Stamp};
use super::manifest::{self, Manifest};
use gio::prelude::*;
use std::{
    cell::Cell,
    collections::HashSet,
    fs, io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) struct Stage {
    base: PathBuf,
    identity: Stamp,
    // The depth-first walk finishes the root last. Retain its exact ctime
    // until publication, since rename will change that timestamp itself.
    completed: Option<Stamp>,
    published: Cell<bool>,
    readonly: Vec<(PathBuf, Stamp)>,
    // Only a cross-device move needs a second pass over its sources.
    // Ordinary copies retain one cursor per directory depth.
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

impl Stage {
    fn reserve(parent: &Path, moving: bool) -> Result<Self> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let id = SERIAL.fetch_add(1, Ordering::Relaxed);
            let base = parent.join(format!(".lumen-{}-{id}", std::process::id()));
            // Exclusive mkdir will never reuse a pre-existing file, symlink
            // or directory, even if another process predicts this name.
            match fs::DirBuilder::new().mode(0o700).create(&base) {
                Ok(()) => {
                    let identity = Stamp::new(&fs::symlink_metadata(&base)?);
                    return Ok(Self {
                        base,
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

    pub fn copy(
        source: &Path,
        parent: &Path,
        moving: bool,
        cancel: &gio::Cancellable,
        bytes: &AtomicU64,
    ) -> Result<Self> {
        let mut stage = Self::reserve(parent, moving)?;
        let root = fs::symlink_metadata(source)?;
        let boundary = root
            .is_dir()
            .then(|| crate::lumen::mount::Boundary::new(source, &root))
            .transpose()?;
        let mut ancestors =
            HashSet::from([stage.identity.id, Stamp::new(&fs::metadata(parent)?).id]);
        let mut folders: Vec<Folder> = Vec::new();
        let mut completed = None;
        let mut next = Some((source.to_owned(), stage.base.join("item")));
        // Iterate depth-first. Never follow links or traverse mounted
        // subtrees. A bind mount can point back into our own staging area
        // while reporting the same device, so track ancestor inodes too.
        while let Some((input, output)) = next.take() {
            checkpoint(cancel)?;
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
                completed = Some(manifest::finish(
                    &input,
                    &output,
                    stamp,
                    stage.inventory.as_mut(),
                    cancel,
                )?);
            } else if meta.is_file() {
                let offset = bytes.load(Ordering::Relaxed);
                gio::File::for_path(&input)
                    .copy(
                        &gio::File::for_path(&output),
                        gio::FileCopyFlags::NOFOLLOW_SYMLINKS,
                        Some(cancel),
                        Some(&mut |done, _| {
                            bytes.store(
                                offset.saturating_add(done.max(0) as u64),
                                Ordering::Relaxed,
                            );
                        }),
                    )
                    .map_err(|error| inside_stage(error, &input))?;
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
                checkpoint(cancel)?;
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
        let item = self.base.join("item");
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
            .verify(source, target, published, cancel)
    }

    /// A source-side failure after publication must keep the new copy
    /// visible and tell the user why the original remains.
    pub fn retire(
        &self,
        source: &Path,
        target: &Path,
        published: Option<Stamp>,
        cancel: &gio::Cancellable,
    ) -> std::result::Result<(), String> {
        self.verify_move(source, target, published, cancel)?;
        gio::File::for_path(source)
            .trash(Some(cancel))
            .map_err(|_| "Could not move the original to Trash. Both copies were kept.".into())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Only our private directory may be removed. If it was exchanged
        // for another folder or a symlink, leave it alone.
        if !self.identity.same_directory(&self.base) {
            return;
        }
        if self.published.get() {
            let _ = fs::remove_dir(&self.base);
            return;
        }
        // A replacement at the top-level staged path is no longer ours to
        // remove. Leave the private folder in place for manual recovery.
        if let Some(completed) = self.completed {
            if fs::symlink_metadata(self.base.join("item"))
                .is_ok_and(|meta| completed.id != Stamp::new(&meta).id)
            {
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
        let _ = fs::remove_dir_all(&self.base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_collisions_never_ask_to_renumber_the_outer_folder() {
        let child = Path::new("/source/docs/README");
        let mkdir = io::Error::from(io::ErrorKind::AlreadyExists);
        let copy = glib::Error::new(gio::IOErrorEnum::Exists, "File exists");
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
}
