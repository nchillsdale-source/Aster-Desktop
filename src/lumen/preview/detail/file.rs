//! Pixel decoding, encoding and publishing all run off the GTK thread.
//! The original is never opened for truncation. A new copy cannot clobber
//! a namesake, including one created while its dialog was on screen.
use super::{
    super::{decode, inspect, Cancel, Result},
    plan::{Image, Plan, FAILED},
};
use crate::lumen::operations::{self, Stamp};
use std::{
    ffi::{CStr, CString},
    fs::{self, File, OpenOptions, Permissions},
    io::{ErrorKind, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Path, PathBuf},
};

const CHANGED: &str = "The original changed. Reopen it or use Save As to keep your edits.";
const WRITE: &str = "Could not save the image. Check the folder permissions and free space.";
const REDIRECTED: &str =
    "Choose a real folder in Save As. Aster cannot save images through shortcuts.";
const COPY: &str = "This file cannot be replaced safely. Use Save As to create a copy.";
const FORMAT: &str = "Use a .png, .jpg or .jpeg filename.";
const EXISTS: &str = "That name is already in use. Choose another name.";
const ALPHA: &str = "Use PNG to keep transparency.";

pub(super) struct Loaded {
    pub source: Image,
    pub display: Image,
    pub replace: Option<Stamp>,
}

pub(super) fn load(file: &File, stamp: Stamp, token: &Cancel) -> Result<Loaded> {
    let unchanged = || file.metadata().is_ok_and(|m| Stamp::new(&m) == stamp);
    if !unchanged() {
        return Err(CHANGED);
    }
    let decoded = decode::original(file, token).map_err(|_| FAILED)?;
    if !unchanged() {
        return Err(CHANGED);
    }
    let source = Image::new(decoded.pixels);
    let display = source.display()?;
    Ok(Loaded {
        source,
        display,
        // Never pass the authority to replace a compound photo to the UI.
        replace: (!decoded.copy_only).then_some(stamp),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Png,
    Jpeg,
}

fn format(path: &Path) -> Result<Format> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => Ok(Format::Png),
        Some("jpg" | "jpeg" | "jfif" | "jpe") => Ok(Format::Jpeg),
        _ => Err(FORMAT),
    }
}

pub(super) fn copy_name(folder: &Path, name: &str) -> Result<PathBuf> {
    if let Some(error) = operations::name_error(name) {
        return Err(error);
    }
    let path = folder.join(name);
    format(&path)?;
    Ok(path)
}

fn encode(image: &Image, kind: Format) -> Result<Vec<u8>> {
    if kind == Format::Jpeg && image.transparent() {
        return Err(ALPHA);
    }
    let pixbuf = image.pixbuf();
    match kind {
        Format::Png => pixbuf.save_to_bufferv("png", &[]),
        Format::Jpeg => pixbuf.save_to_bufferv("jpeg", &[("quality", "95")]),
    }
    .map_err(|_| "The image encoder is unavailable. Try a different format.")
}

// With an extended POSIX ACL, the group mode bits describe a mask. Applying
// them to a different inode could grant access to the entire owning group.
// Only replace when both files demonstrably use simple mode permissions.
const ACCESS_ACL: &CStr = c"system.posix_acl_access";

fn require_simple_mode(size: libc::ssize_t) -> Result<()> {
    if size < 0
        && matches!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ENODATA | libc::EOPNOTSUPP)
        )
    {
        Ok(())
    } else {
        Err(COPY)
    }
}

fn original_mode(target: &Path, expected: Stamp) -> Result<(u32, u32)> {
    let meta = fs::symlink_metadata(target).map_err(|_| CHANGED)?;
    if !meta.is_file() || Stamp::new(&meta) != expected {
        return Err(CHANGED);
    }
    // Do not change ownership or silently break hard links. Do not remove
    // an explicitly read-only file just because its folder is writable.
    if meta.nlink() != 1 || meta.mode() & 0o7200 != 0o200 || meta.uid() != rust_uid() {
        return Err(COPY);
    }
    let path = CString::new(target.as_os_str().as_bytes()).map_err(|_| COPY)?;
    // SAFETY: Both strings live through the call. A zero-length query
    // reads no value bytes, and lgetxattr never follows a final symlink.
    require_simple_mode(unsafe {
        libc::lgetxattr(path.as_ptr(), ACCESS_ACL.as_ptr(), std::ptr::null_mut(), 0)
    })?;
    Ok((meta.mode() & 0o777, meta.gid()))
}

fn rust_uid() -> u32 {
    // SAFETY: geteuid has no pointer arguments or preconditions.
    unsafe { libc::geteuid() }
}

struct Staged {
    path: PathBuf,
    file: File,
}

impl Staged {
    // The creation mode is only a request on some filesystems. Verify
    // before writing pixels and before publishing a newly saved copy.
    fn private(&self) -> bool {
        self.file.metadata().is_ok_and(|meta| {
            meta.is_file()
                && meta.uid() == rust_uid()
                && meta.mode() & 0o077 == 0
                && meta.nlink() == 1
        })
    }

    // A file manager or sync client may move the temporary entry too.
    // Never publish or clean up a namesake that replaced our open file.
    fn matches(&self) -> bool {
        let (Ok(file), Ok(entry)) = (self.file.metadata(), fs::symlink_metadata(&self.path)) else {
            return false;
        };
        file.nlink() == 1 && (file.dev(), file.ino()) == (entry.dev(), entry.ino())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if self.matches() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(super) fn save(
    source: &Image,
    plan: &Plan,
    path: &Path,
    replace: Option<Stamp>,
    token: &Cancel,
) -> Result<()> {
    publish(path, replace, token, |kind| {
        let bytes = encode(&plan.render(source)?, kind)?;
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("Image and PDF previews are limited to 64 MiB.");
        }
        Ok(bytes)
    })
}

pub(super) fn capture_png(source: &Image, plan: &Plan) -> Result<Vec<u8>> {
    encode(&plan.render(source)?, Format::Png)
}

/// Create only a requested default destination, never an existing file's
/// missing parent or a vanished user-selected drive. Pin each parent while
/// making a new folder, so a symbolic link cannot redirect a capture.
fn ensure_capture_folder(folder: &Path) -> Result<()> {
    use std::path::Component;
    if !folder.is_absolute()
        || folder
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(WRITE);
    }
    let mut path = PathBuf::from("/");
    let mut parent = inspect::pin(&path).map_err(|_| WRITE)?;
    for part in folder.components() {
        let Component::Normal(name) = part else {
            continue;
        };
        path.push(name);
        parent = inspect::pin(&path).or_else(|_| {
            let pinned = PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd()));
            if let Err(e) = fs::DirBuilder::new().mode(0o700).create(pinned.join(name)) {
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(WRITE);
                }
            }
            inspect::pin(&path).map_err(|_| WRITE)
        })?;
        // O_PATH with O_NOFOLLOW can return a descriptor for the link
        // itself. Confirm the next component really is a directory.
        let meta = parent.metadata().map_err(|_| WRITE)?;
        if meta.is_symlink() {
            return Err(REDIRECTED);
        }
        if !meta.is_dir() {
            return Err(WRITE);
        }
    }
    Ok(())
}

pub(super) fn save_capture(
    source: &Image,
    plan: &Plan,
    path: &Path,
    default_folder: bool,
    token: &Cancel,
) -> Result<()> {
    if token.stopped() || operations::TrashPaths::load().contains(path) {
        return Err(WRITE);
    }
    if default_folder {
        ensure_capture_folder(path.parent().ok_or(WRITE)?)?;
    }
    // The frame itself was bounded before display. An 8K capture can
    // legitimately produce a larger PNG than the file decoder's input cap.
    publish(path, None, token, |kind| {
        encode(&plan.render(source)?, kind)
    })
}

fn publish(
    path: &Path,
    replace: Option<Stamp>,
    token: &Cancel,
    render: impl FnOnce(Format) -> Result<Vec<u8>>,
) -> Result<()> {
    let kind = format(path)?;
    let parent = path.parent().ok_or(WRITE)?;
    let name = path.file_name().ok_or(WRITE)?;
    if operations::TrashPaths::load().contains(path) {
        return Err(WRITE);
    }
    // Pin every parent component without following symbolic links. Use the
    // pinned folder for all writes, even if the user moves it during encoding.
    let dir = inspect::pin(parent).map_err(|_| WRITE)?;
    let folder = dir.metadata().map_err(|_| WRITE)?;
    if folder.is_symlink() {
        return Err(REDIRECTED);
    }
    if !folder.is_dir() {
        return Err(WRITE);
    }
    let base = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    let target = base.join(name);
    let mode = replace
        .map(|stamp| original_mode(&target, stamp))
        .transpose()?;
    let bytes = render(kind)?;
    if token.stopped() {
        return Err(WRITE);
    }
    let tmp = base.join(format!(".lumen-{}.tmp", glib::uuid_string_random()));
    let output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|_| WRITE)?;
    let mut staging = Staged {
        path: tmp,
        file: output,
    };
    if !staging.private() {
        return Err(WRITE);
    }
    let output = &mut staging.file;
    output.write_all(&bytes).map_err(|_| WRITE)?;
    if let Some((mode, group)) = mode {
        if output.metadata().map_err(|_| WRITE)?.gid() != group {
            return Err(COPY);
        }
        // A directory's default ACL may have been inherited at creation.
        // SAFETY: Query the open file we are about to chmod, with a
        // static attribute name and a zero-length output buffer.
        require_simple_mode(unsafe {
            libc::fgetxattr(
                output.as_raw_fd(),
                ACCESS_ACL.as_ptr(),
                std::ptr::null_mut(),
                0,
            )
        })?;
        output
            .set_permissions(Permissions::from_mode(mode))
            .map_err(|_| WRITE)?;
    }
    output.sync_all().map_err(|_| WRITE)?;
    let current = inspect::pin(parent)?.metadata().map_err(|_| WRITE)?;
    if (folder.dev(), folder.ino()) != (current.dev(), current.ino())
        || token.stopped()
        || !staging.matches()
        || replace.is_none() && !staging.private()
    {
        return Err(WRITE);
    }
    if let Some(stamp) = replace {
        original_mode(&target, stamp)?;
        fs::rename(&staging.path, &target).map_err(|_| WRITE)
    } else {
        operations::rename_exclusive(&staging.path, &target).map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => EXISTS,
            _ => WRITE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn image(alpha: u8) -> Image {
        Image::new(decode::Pixels {
            width: 6,
            height: 4,
            channels: 4,
            data: [112, 54, 89, alpha].repeat(24),
        })
    }

    #[test]
    fn both_screenshot_formats_discard_the_covered_pixels_before_encoding() {
        use super::super::plan::{Mark, Rect};
        let dir = tempfile::tempdir().unwrap();
        let source = image(255);
        let mut data = [112, 54, 89, 255].repeat(24);
        data[28..36].copy_from_slice(&[251, 201, 198, 255, 26, 29, 16, 255]);
        let other = Image::new(decode::Pixels {
            width: 6,
            height: 4,
            channels: 4,
            data,
        });
        let mut plan = Plan::new(&source);
        plan.mark(
            Mark::Redact,
            Rect {
                x: 1,
                y: 1,
                width: 2,
                height: 1,
            },
        );
        for (suffix, kind) in [("png", Format::Png), ("jpg", Format::Jpeg)] {
            let save = |image, name| {
                let path = dir.path().join(format!("{name}.{suffix}"));
                save_capture(image, &plan, &path, false, &Cancel::default()).unwrap();
                fs::read(path).unwrap()
            };
            assert_ne!(
                encode(&source, kind).unwrap(),
                encode(&other, kind).unwrap()
            );
            assert_eq!(save(&source, "a"), save(&other, "b"));
        }
    }

    #[test]
    fn captures_only_create_new_private_files_and_refuse_redirected_destinations() {
        let dir = tempfile::tempdir().unwrap();
        let input = image(255);
        let plan = Plan::new(&input);
        let path = dir.path().join("Pictures/Screenshots/Photo.png");
        let stopped = Cancel::default();
        stopped.stop();
        let save = |p: &Path, default, token| save_capture(&input, &plan, p, default, token);
        let ok = Cancel::default();
        assert!(save(&path, true, &stopped).is_err());
        assert!(save(&path, false, &ok).is_err());
        assert!(!dir.path().join("Pictures").exists());
        let png = capture_png(&input, &plan).unwrap();
        assert!(!dir.path().join("Pictures").exists());
        save(&path, true, &ok).unwrap();
        assert_eq!(fs::read(&path).unwrap(), png);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(path.parent().unwrap()).unwrap().mode() & 0o777,
            0o700
        );
        fs::write(&path, b"keep this one").unwrap();
        assert_eq!(save(&path, true, &ok), Err(EXISTS));
        assert_eq!(fs::read(&path).unwrap(), b"keep this one");
        let alias = dir.path().join("alias");
        symlink(dir.path(), &alias).unwrap();
        assert_eq!(
            save(&alias.join("elsewhere/shot.png"), true, &ok),
            Err(REDIRECTED)
        );
        assert_eq!(save(&alias.join("shot.png"), false, &ok), Err(REDIRECTED));
        assert!(!dir.path().join("elsewhere").exists());
        assert!(save(&dir.path().join("unsafe/../shot.png"), true, &ok).is_err());
        assert!(!dir.path().join("unsafe").exists());
    }

    #[test]
    fn new_image_staging_requires_an_exclusive_private_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("image");
        let file = File::create_new(&path).unwrap();
        let staging = Staged {
            path: path.clone(),
            file,
        };
        staging
            .file
            .set_permissions(Permissions::from_mode(0o600))
            .unwrap();
        assert!(staging.private());
        staging
            .file
            .set_permissions(Permissions::from_mode(0o640))
            .unwrap();
        assert!(!staging.private());
        staging
            .file
            .set_permissions(Permissions::from_mode(0o600))
            .unwrap();
        let alias = dir.path().join("other");
        fs::hard_link(&path, &alias).unwrap();
        assert!(!staging.private());
        fs::remove_file(&alias).unwrap();
        drop(staging);
        assert!(!path.exists());
    }

    #[test]
    fn staging_never_removes_a_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("staging");
        let guard = Staged {
            file: File::create_new(&path).unwrap(),
            path: path.clone(),
        };
        assert!(guard.matches());
        fs::rename(&path, dir.path().join("moved")).unwrap();
        fs::write(&path, b"unrelated").unwrap();
        assert!(!guard.matches());
        drop(guard);
        assert_eq!(fs::read(&path).unwrap(), b"unrelated");
    }

    #[test]
    fn safe_copies_keep_transparency_and_never_replace_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let item = image(99);
        let plan = Plan::new(&item);
        let copy = |name: &str| {
            save(
                &item,
                &plan,
                &dir.path().join(name),
                None,
                &Cancel::default(),
            )
        };
        assert_eq!(copy("new.jpg"), Err(ALPHA));
        assert_eq!(copy("file.svg"), Err(FORMAT));
        assert!(copy_name(dir.path(), "../escape.png").is_err());
        assert!(copy_name(dir.path(), "bad/file.png").is_err());
        copy("new.png").unwrap();
        let output = dir.path().join("new.png");
        let first = fs::read(&output).unwrap();
        assert!(first.starts_with(b"\x89PNG"));
        assert_eq!(copy("new.png"), Err(EXISTS));
        symlink(&output, dir.path().join("link.png")).unwrap();
        assert_eq!(copy("link.png"), Err(EXISTS));
        symlink(dir.path(), dir.path().join("alias")).unwrap();
        assert!(copy("alias/escape.png").is_err());
        assert!(!dir.path().join("escape.png").exists());
        assert_eq!(fs::read(output).unwrap(), first);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn replacement_preserves_original_when_either_inode_has_an_access_acl() {
        // Linux POSIX ACL v2. The owning group has no access, but the
        // named reader's mask makes the file's mode bits look like 0640.
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, perm, id) in [
            (1_u16, 6_u16, u32::MAX),
            (2, 4, 12345),
            (4, 0, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(perm.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let set_acl = |path: &Path, name: &CStr| {
            let path = CString::new(path.as_os_str().as_bytes()).unwrap();
            // SAFETY: Both strings and the ACL bytes outlive the syscall.
            let result = unsafe {
                libc::setxattr(
                    path.as_ptr(),
                    name.as_ptr(),
                    acl.as_ptr().cast(),
                    acl.len(),
                    0,
                )
            };
            let error = std::io::Error::last_os_error();
            if result < 0 && error.raw_os_error() == Some(libc::EOPNOTSUPP) {
                return false;
            }
            assert_eq!(result, 0, "{error}");
            true
        };
        for inherited in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("photo.png");
            fs::write(&path, b"keep me").unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
            let supported = if inherited {
                set_acl(dir.path(), c"system.posix_acl_default")
            } else {
                set_acl(&path, ACCESS_ACL)
            };
            if !supported {
                return;
            }
            let meta = fs::metadata(&path).unwrap();
            assert_eq!(meta.mode() & 0o777, 0o640);
            let stamp = Stamp::new(&meta);
            let result = publish(&path, Some(stamp), &Cancel::default(), |_| Ok(vec![1]));
            assert_eq!(result, Err(COPY));
            assert_eq!(Stamp::new(&fs::metadata(&path).unwrap()), stamp);
            assert_eq!(fs::read(&path).unwrap(), b"keep me");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn save_checks_identity_link_count_mode_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        let item = image(255);
        let plan = Plan::new(&item);
        let stamp = || Stamp::new(&fs::symlink_metadata(&path).unwrap());
        let replace = |version| save(&item, &plan, &path, Some(version), &Cancel::default());
        fs::write(&path, b"original").unwrap();
        let before = stamp();
        let moved = dir.path().join("other.jpg");
        fs::rename(&path, &moved).unwrap();
        fs::write(&path, b"newer").unwrap();
        assert_eq!(replace(before), Err(CHANGED));
        fs::set_permissions(&path, Permissions::from_mode(0o444)).unwrap();
        assert_eq!(replace(stamp()), Err(COPY));
        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
        let hard_link = dir.path().join("linked.jpg");
        fs::hard_link(&path, &hard_link).unwrap();
        assert_eq!(replace(stamp()), Err(COPY));
        fs::remove_file(hard_link).unwrap();
        let token = Cancel::default();
        token.stop();
        assert!(save(&item, &plan, &path, Some(stamp()), &token).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        replace(stamp()).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
        assert!(fs::read(&path).unwrap().starts_with(&[0xff, 0xd8]));
        assert_eq!(fs::read(moved).unwrap(), b"original");
    }
}
