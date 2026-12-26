//! A move between volumes has no atomic rename across both filesystems.
//! Check the staged result and keep enough information to notice later
//! changes on either side before asking GIO to trash the original.
use super::engine::{checkpoint, failed, Result, Stamp};
use gio::prelude::*;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

struct Member {
    source: PathBuf,
    original: Stamp,
    copied: Stamp,
}

#[derive(Default)]
pub(super) struct Manifest {
    members: Vec<Member>,
    bytes: usize,
    keep: Option<&'static str>,
}

impl Manifest {
    /// Once anything rules out retiring the source we can release the
    /// entire inventory. The staged copy can still be completed normally.
    fn keep_original(&mut self, reason: &'static str) {
        self.members = Vec::new();
        self.keep = Some(reason);
    }

    fn record(&mut self, source: &Path, original: Stamp, copied: Stamp) {
        self.bytes += source.as_os_str().len() + size_of::<Member>();
        if self.bytes > 24 * 1024 * 1024 {
            self.keep_original("The copy is too large to verify as a move. The original was kept.");
            return;
        }
        self.members.push(Member {
            source: source.to_owned(),
            original,
            copied,
        });
    }

    pub fn verify(
        &self,
        source: &Path,
        target: &Path,
        published: Option<Stamp>,
        cancel: &gio::Cancellable,
    ) -> std::result::Result<(), String> {
        const CHANGED: &str = "The destination changed. The original was kept.";
        if let Some(reason) = self.keep {
            return Err(reason.into());
        }
        let published = published.ok_or(CHANGED)?;
        // The walk records directories after their children. The root is
        // checked last, as close as possible to the final Trash request.
        if !self
            .members
            .last()
            .is_some_and(|entry| entry.source == source && entry.copied.id == published.id)
        {
            return Err(CHANGED.into());
        }
        for member in &self.members {
            if cancel.is_cancelled() {
                return Err("Cancelled after copying. The original was kept.".into());
            }
            if member.original.check(&member.source).is_err() {
                return Err("The source changed. The original was kept.".into());
            }
            // Only the top-level rename changes ctime. For every nested
            // item, the exact stamp recorded before publication must match.
            let check = if member.source == source {
                published.check(target)
            } else {
                let relative = member.source.strip_prefix(source).map_err(|_| CHANGED)?;
                member.copied.check(&target.join(relative))
            };
            if check.is_err() {
                return Err(CHANGED.into());
            }
        }
        Ok(())
    }
}

const ACL: &str = "xattr-sys::system.posix_acl_access";
const DEFAULT_ACL: &str = "xattr-sys::system.posix_acl_default";
const FLAGS: gio::FileQueryInfoFlags = gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS;

/// Setting time::modified through GIO can touch the link's referent, even
/// with NOFOLLOW_SYMLINKS. Set the new link's own timestamp explicitly.
/// Its target might be missing, outside the copy, or a different file at
/// the destination. It must never be opened or have its metadata changed.
fn link_time(target: &Path, meta: &fs::Metadata) -> bool {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let Ok(name) = CString::new(target.as_os_str().as_bytes()) else {
        return false;
    };
    let times = [
        libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::UTIME_OMIT,
        },
        libc::timespec {
            tv_sec: meta.mtime(),
            tv_nsec: meta.mtime_nsec(),
        },
    ];
    // SAFETY: a live, absolute C path and two initialized timespecs.
    unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            name.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        ) == 0
    }
}

/// GIO's ordinary file copy handles timestamps and user attributes but can
/// omit POSIX ACLs. For directories apply metadata *after* creating their
/// children, so child creation cannot change the final modification time.
/// Never transplant credentials, capabilities or system security labels.
pub(super) fn finish(
    source: &Path,
    target: &Path,
    original: Stamp,
    manifest: Option<&mut Manifest>,
    cancel: &gio::Cancellable,
) -> Result<Stamp> {
    checkpoint(cancel)?;
    let meta = fs::symlink_metadata(source)?;
    if Stamp::new(&meta) != original {
        return Err(failed("The source changed while copying."));
    }
    if fs::symlink_metadata(target)?.file_type() != meta.file_type() {
        return Err(failed("The private copy changed before completion."));
    }
    let manifest = manifest.filter(|v| v.keep.is_none());
    let mut complete = true;
    if meta.is_symlink() {
        complete = link_time(target, &meta);
    } else {
        let fields = if meta.is_dir() {
            "unix::mode,time::modified,time::modified-usec,time::modified-nsec,xattr::*,xattr-sys::system.posix_acl_access,xattr-sys::system.posix_acl_default"
        } else if manifest.is_some() {
            "xattr::*,xattr-sys::system.posix_acl_access"
        } else {
            ACL
        };
        let from = gio::File::for_path(source).query_info(fields, FLAGS, Some(cancel))?;
        let file = gio::File::for_path(target);
        if meta.is_dir() || from.has_attribute(ACL) {
            complete = file
                .set_attributes_from_info(&from, FLAGS, Some(cancel))
                .is_ok();
            checkpoint(cancel)?;
        }
        let to = file.query_info(fields, FLAGS, Some(cancel))?;
        // A destination directory can also supply an inherited ACL. An
        // unexpected grant must not become visible, even on a plain copy.
        if [ACL, DEFAULT_ACL]
            .iter()
            .any(|key| from.attribute_as_string(key) != to.attribute_as_string(key))
        {
            return Err(failed("The destination cannot preserve the access list."));
        }
        if manifest.is_some() {
            complete &= from
                .list_attributes(Some("xattr"))
                .iter()
                .all(|key| from.attribute_as_string(key) == to.attribute_as_string(key));
        }
        if meta.is_file() && meta.mode() & 0o6000 != 0 {
            // A copy can have a different owner or group. Never create
            // a new setuid/setgid executable on a user's behalf.
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let copy = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(target)?;
            copy.set_permissions(fs::Permissions::from_mode(meta.mode() & 0o777))?;
        }
    }
    original.check(source)?;
    let result = fs::symlink_metadata(target)?;
    if result.file_type() != meta.file_type() || (!meta.is_dir() && meta.len() != result.len()) {
        return Err(failed("The private copy changed before completion."));
    }
    if meta.is_dir() && result.mode() & 0o7777 != meta.mode() & 0o7777 {
        return Err(failed(
            "The destination cannot preserve the folder permissions.",
        ));
    }
    let completed = Stamp::new(&result);
    if let Some(inventory) = manifest {
        if !complete
            || meta.uid() != result.uid()
            || meta.gid() != result.gid()
            || meta.mode() != result.mode()
            || meta.mtime() != result.mtime()
            || meta.mtime_nsec() != result.mtime_nsec()
            || (!meta.is_dir() && meta.nlink() > 1)
        {
            inventory.keep_original("The destination could not preserve all metadata or hard links. The original was kept.");
        } else {
            inventory.record(source, original, completed);
        }
    }
    Ok(completed)
}
