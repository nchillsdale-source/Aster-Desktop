//! A review names one immutable snapshot. Keep enough identity to catch
//! both in-place changes and a checkout replaced at the same pathname.
//! Every lookup starts at an open project directory. For publication we
//! use a single validated basename relative to its pinned parent.
use super::super::context::{self, files};
use std::{
    ffi::{CString, OsStr},
    fs::{self, File, Metadata, OpenOptions, Permissions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{fchown, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

const STALE: &str = "The project or file changed. Review the current version again.";
const ACCESS: &str =
    "Choose a supported project text file without hidden names, links or credentials.";
const METADATA: &str =
    "Cannot preserve this file’s sharing rules or extended attributes. Use a file editor instead.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Id(u64, u64);

impl Id {
    fn of(meta: &Metadata) -> Self {
        Self(meta.dev(), meta.ino())
    }

    fn directory(file: &File) -> Result<Self, String> {
        let meta = file.metadata().map_err(|_| STALE)?;
        if !meta.is_dir() {
            return Err("The destination directory must already exist.".into());
        }
        Ok(Self::of(&meta))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Stamp {
    id: Id,
    changed: (i64, i64),
    mode: u32,
    owner: u32,
    group: u32,
}

impl Stamp {
    fn new(meta: &Metadata) -> Self {
        Self {
            id: Id::of(meta),
            changed: (meta.ctime(), meta.ctime_nsec()),
            mode: meta.mode(),
            owner: meta.uid(),
            group: meta.gid(),
        }
    }
}

/// A replacement inode does not inherit the target's ACLs or extended
/// attributes. Refuse them instead of silently changing access. SELinux
/// labels are common on Fedora. Allow the kernel's automatic label only
/// when the new file and the target have the same one.
fn security_label(file: &File) -> Result<Option<Vec<u8>>, String> {
    // Linux O_PATH descriptors cannot use flistxattr. Follow only the
    // kernel's reference to the still-pinned inode, never the user path.
    let path = CString::new(files::descriptor(file)).map_err(|_| METADATA)?;
    let allowed = c"security.selinux";
    let mut names = [0u8; c"security.selinux".to_bytes_with_nul().len()];
    // SAFETY: The path is NUL-terminated. Both calls have live, bounded
    // writable buffers. A longer name list returns ERANGE and is rejected.
    let n = unsafe { libc::listxattr(path.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
    if n == 0 || (n < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ENOTSUP)) {
        return Ok(None);
    }
    if n != names.len() as isize || names != allowed.to_bytes_with_nul() {
        return Err(METADATA.into());
    }
    let mut label = vec![0; 4096];
    // SAFETY: Both C strings and the entire output slice live across the call.
    let n = unsafe {
        libc::getxattr(
            path.as_ptr(),
            allowed.as_ptr(),
            label.as_mut_ptr().cast(),
            label.len(),
        )
    };
    if n <= 0 {
        return Err(METADATA.into());
    }
    label.truncate(n as usize);
    Ok(Some(label))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::agents) struct Snapshot {
    pub path: String,
    pub text: Option<String>,
    root: Id,
    directory: Id,
    stamp: Option<Stamp>,
}

/// Reject directional controls and invisible separators that can make a
/// plain-text review say something different from the bytes being written.
pub(in crate::agents) fn check_text(text: &str) -> Result<(), String> {
    if text.len() as u64 > context::MAX_FILE {
        return Err("Use at most 16 KiB of UTF-8 text per file.".into());
    }
    if text.chars().any(|c| {
        c.is_control() && !matches!(c, '\n' | '\r' | '\t')
            || matches!(c, '\u{00ad}' | '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    }) || text.match_indices('\r').any(|(i, _)| text.as_bytes().get(i + 1) != Some(&b'\n')) {
        return Err("Remove invisible controls or standalone carriage returns before review.".into());
    }
    if context::suspicious(text) {
        return Err("This text may contain credentials. Choose another file.".into());
    }
    Ok(())
}

impl Snapshot {
    pub fn read(root: &Path, relative: &str, edit: bool) -> Result<Self, String> {
        if !context::allowed_path(relative) {
            return Err(ACCESS.into());
        }
        let root = files::project(root)?;
        let (folder, name) = split(relative);
        let parent = files::pin(Some(&root), OsStr::new(folder))
            .map_err(|_| "Choose an existing folder inside the project without links.")?;
        let directory = Id::directory(&parent)?;
        let (stamp, text) = match files::pin(Some(&parent), OsStr::new(name)) {
            Err(e) if edit && e.kind() == io::ErrorKind::NotFound => (None, None),
            Err(_) => return Err(ACCESS.into()),
            Ok(pinned) => {
                let meta = pinned.metadata().map_err(|_| STALE)?;
                let stamp = Stamp::new(&meta);
                // Never replace someone else's file or use directory write
                // permission to bypass an explicitly read-only file.
                // SAFETY: geteuid has no arguments or failure return.
                if edit
                    && (meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o7200 != 0o200)
                {
                    return Err("Choose an ordinary writable file that you own.".into());
                }
                if edit {
                    security_label(&pinned)?;
                }
                let (text, _) = files::read_pinned(&pinned, &meta)?;
                check_text(&text)?;
                // This final path lookup is intentional. The name must
                // still refer to the exact file whose bytes we reviewed.
                let after = files::metadata(&parent, name).map_err(|_| STALE)?;
                if stamp != Stamp::new(&after) {
                    return Err(STALE.into());
                }
                (Some(stamp), Some(text))
            }
        };
        Ok(Self {
            root: Id::directory(&root)?,
            directory,
            path: relative.to_owned(),
            stamp,
            text,
        })
    }

    pub fn verify(&self, root: &Path, edit: bool) -> Result<(), String> {
        if Self::read(root, &self.path, edit).as_ref() != Ok(self) {
            return Err(STALE.into());
        }
        Ok(())
    }

    fn parent(&self, path: &Path) -> Result<File, String> {
        let root = files::project(path)?;
        let parent = files::pin(Some(&root), OsStr::new(split(&self.path).0)).map_err(|_| STALE)?;
        if Id::directory(&root)? != self.root || Id::directory(&parent)? != self.directory {
            return Err(STALE.into());
        }
        Ok(parent)
    }
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or((".", path))
}

fn rename(parent: &File, from: &str, to: &str, flags: u32) -> io::Result<()> {
    let from = CString::new(from)?;
    let to = CString::new(to)?;
    let fd = parent.as_raw_fd();
    // SAFETY: both names are validated single components, and the pinned
    // descriptor stays open across this single Linux rename operation.
    let rc = unsafe { libc::renameat2(fd, from.as_ptr(), fd, to.as_ptr(), flags) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn is_same(path: &Path, expected: Id) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| Id::of(&meta) == expected)
}

struct Stage {
    path: PathBuf,
    id: Id,
    cleanup: bool,
}

impl Drop for Stage {
    fn drop(&mut self) {
        // A failed or rolled-back publication can leave our own temporary
        // inode here. Never clean up a different file that took its place.
        if self.cleanup && is_same(&self.path, self.id) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Cleanup happens after the new file is committed. A failure here must
/// report a possible recovery file without discarding the successful edit
/// or its undo snapshot. Never unlink a different inode under this name.
fn cleanup_previous(path: &Path, expected: Id) -> Option<String> {
    if is_same(path, expected) && fs::remove_file(path).is_ok() {
        return None;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Some(format!("Could not confirm cleanup of the previous version. Check for {name} beside the edited file."))
}

/// Return the new snapshot so an explicit undo can refuse stale content.
/// No backup path or file content is included in project task history.
pub(super) fn publish(
    root: &Path,
    before: &Snapshot,
    text: &str,
) -> Result<(Snapshot, Option<String>), String> {
    check_text(text)?;
    let parent = before.parent(root)?;
    let folder = PathBuf::from(files::descriptor(&parent));
    let name = split(&before.path).1;
    let target = folder.join(name);
    let temporary = format!(".aster-edit-{}", glib::uuid_string_random());
    let path = folder.join(&temporary);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
        .map_err(|_| "Cannot create a temporary file beside this project file.")?;
    let mut stage = Stage {
        id: Id::of(&file.metadata().map_err(|_| STALE)?),
        path,
        cleanup: true,
    };
    // Inspect even a new file for an inherited directory ACL before
    // writing any content or widening the temporary file's private mode.
    let label = security_label(&file)?;
    let mode = if let Some(old) = &before.stamp {
        let original = files::pin(Some(&parent), OsStr::new(name)).map_err(|_| STALE)?;
        if Stamp::new(&original.metadata().map_err(|_| STALE)?) != *old {
            return Err(STALE.into());
        }
        if security_label(&original)? != label {
            return Err(METADATA.into());
        }
        if file.metadata().map_err(|_| METADATA)?.gid() != old.group {
            fchown(&file, None, Some(old.group)).map_err(|_| METADATA)?;
        }
        old.mode & 0o777
    } else {
        0o600
    };
    file.write_all(text.as_bytes())
        .and_then(|()| file.set_permissions(Permissions::from_mode(mode)))
        .and_then(|()| file.sync_all())
        .map_err(|_| "Cannot finish the temporary file. The original is unchanged.")?;
    let staged = file.metadata().map_err(|_| METADATA)?;
    if staged.mode() & 0o7777 != mode
        || before
            .stamp
            .as_ref()
            .is_some_and(|old| old.owner != staged.uid() || old.group != staged.gid())
        || security_label(&file)? != label
    {
        return Err(METADATA.into());
    }

    // Recheck immediately before committing. NOREPLACE prevents clobbering
    // a file created since review. EXCHANGE retains any displaced inode
    // until its identity and bytes have also been checked after the swap.
    before.verify(root, true)?;
    if !is_same(&stage.path, stage.id) || files::read(&parent, &temporary).as_deref() != Ok(text) {
        return Err(STALE.into());
    }
    let flags = if before.stamp.is_some() {
        libc::RENAME_EXCHANGE
    } else {
        libc::RENAME_NOREPLACE
    };
    rename(&parent, &temporary, name, flags)
        .map_err(|_| "Cannot publish this edit atomically. Check the file and review again.")?;
    // From this point another editor could have changed the new file.
    // An inode match alone no longer permits removing or rolling it back.
    stage.cleanup = false;

    let after = Snapshot::read(root, &before.path, true);
    let installed = after.as_ref().is_ok_and(|s| {
        s.stamp.as_ref().is_some_and(|stamp| stamp.id == stage.id)
            && s.text.as_deref() == Some(text)
            && s.root == before.root
            && s.directory == before.directory
    });
    let original = before.stamp.as_ref().is_none_or(|old| {
        is_same(&stage.path, old.id)
            && files::read(&parent, &temporary).ok().as_deref() == before.text.as_deref()
    });
    if !installed || !original {
        if is_same(&target, stage.id)
            && files::read(&parent, name).as_deref() == Ok(text)
            && rename(&parent, name, &temporary, flags).is_ok()
        {
            stage.cleanup = files::read(&parent, &temporary).as_deref() == Ok(text);
            if stage.cleanup {
                return Err(STALE.into());
            }
        }
        return Err(format!("The file changed during publication. Check the target and any recovery file named {temporary} beside it."));
    }
    let warning = before
        .stamp
        .as_ref()
        .and_then(|old| cleanup_previous(&stage.path, old.id));
    Ok((after?, warning))
}

#[test]
fn cleanup_warns_without_removing_an_unexpected_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(".aster-edit-sample");
    fs::write(&path, "original").unwrap();
    let previous = Id::of(&fs::metadata(&path).unwrap());
    fs::rename(&path, tmp.path().join("moved.txt")).unwrap();
    fs::write(&path, "unrelated").unwrap();
    assert!(cleanup_previous(&path, previous)
        .unwrap()
        .contains(".aster-edit-sample"));
    assert_eq!(fs::read_to_string(path).unwrap(), "unrelated");
}

/// Undo only a file that this session created. Move the exact reviewed file
/// aside before removing it, and never overwrite a competing new name.
pub(super) fn remove_created(root: &Path, file: &Snapshot) -> Result<(), String> {
    let parent = file.parent(root)?;
    let expected = file.stamp.as_ref().ok_or(STALE)?.id;
    let name = split(&file.path).1;
    let temporary = format!(".aster-undo-{}", glib::uuid_string_random());
    let path = PathBuf::from(files::descriptor(&parent)).join(&temporary);
    file.verify(root, true)?;
    rename(&parent, name, &temporary, libc::RENAME_NOREPLACE).map_err(|_| STALE)?;
    if is_same(&path, expected)
        && files::read(&parent, &temporary).ok().as_deref() == file.text.as_deref()
        && fs::remove_file(&path).is_ok()
    {
        return Ok(());
    }
    rename(&parent, &temporary, name, libc::RENAME_NOREPLACE).map_err(|_| {
        format!("Could not restore the original name. Inspect {temporary} beside the file.")
    })?;
    Err(STALE.into())
}
