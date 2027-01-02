//! Atomic publication for portable backups and theme files. Inputs
//! must be a single file name beneath an existing directory.
use std::{
    ffi::{CString, OsStr},
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

fn publish(temp: &Path, destination: &Path) -> io::Result<()> {
    // RENAME_NOREPLACE checks the final name atomically, including when
    // the destination is a symlink. It also works on many removable media
    // which cannot hard-link an existing file into place.
    let source = CString::new(temp.as_os_str().as_bytes())?;
    let target = CString::new(destination.as_os_str().as_bytes())?;
    // SAFETY: both NUL-terminated path buffers stay live and immutable
    // through this one Linux filesystem call. No descriptors are owned.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Return the pinned folder so the caller can distinguish a subsequent
/// directory sync failure from a failed publication.
pub(crate) fn new_file(folder: &Path, name: &OsStr, bytes: &[u8]) -> io::Result<File> {
    if Path::new(name).file_name() != Some(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Use the same opened folder for creation, publication and cleanup.
    // A chooser alias can change while the write is in flight.
    let directory = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(folder)?;
    new_in(&directory, name, bytes)?;
    Ok(directory)
}

/// Publish relative to an already checked and pinned profile directory.
pub(super) fn new_in(directory: &File, name: &OsStr, bytes: &[u8]) -> io::Result<()> {
    if Path::new(name).file_name() != Some(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let pinned = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    let destination = pinned.join(name);
    let temp = pinned.join(format!(
        ".aster-export-{}-{}.tmp",
        std::process::id(),
        glib::monotonic_time()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| {
        super::check_stage(&file, &temp, false)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        super::check_stage(&file, &temp, false)?;
        publish(&temp, &destination)
    })();
    // The temporary name is the only path owned by this operation. Never
    // remove or truncate a destination somebody else may have created.
    if result.is_err() && super::check_stage(&file, &temp, false).is_ok() {
        let _ = fs::remove_file(&temp);
    }
    result
}
