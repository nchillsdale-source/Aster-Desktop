//! The decoder cannot see the destination. Populate one private, new
//! directory via pinned parents and publish the complete tree with
//! RENAME_NOREPLACE. Never restore archive ownership, links or mode bits.
use super::{
    catalog::{self, Archive, CANCELLED, CHANGED, INVALID},
    operations::{self, Stamp},
    preview::Cancel,
    Result,
};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, BufRead, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const DEST: &str = "Choose an absolute path to a new folder in an existing local folder.";
const EXISTS: &str = "That destination already exists. Choose a new folder name.";
const WRITE: &str = "Could not extract the archive. Check free space and folder permissions.";
const UNSAFE: &str = "The extraction folder changed. No files were published.";

pub(super) fn target(input: &str) -> Result<PathBuf> {
    let path = match input.strip_prefix("~/") {
        Some(rest) if !rest.starts_with('/') => glib::home_dir().join(rest),
        _ => PathBuf::from(input),
    };
    if !path.is_absolute()
        || path.parent().is_none()
        || input.ends_with('/')
        || input.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err(DEST);
    }
    let name = path.file_name().and_then(|x| x.to_str()).ok_or(DEST)?;
    if let Some(error) = operations::name_error(name) {
        return Err(error);
    }
    Ok(path)
}

fn fd_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// A filesystem can ignore the requested Unix mode. Confirm the owner
/// and effective permissions before entrusting a new inode with any data.
fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and cannot fail.
    meta.mode() & 0o077 == 0 && meta.uid() == unsafe { libc::geteuid() }
}

pub(super) struct Stage {
    // The linked path below /proc/self/fd includes this descriptor.
    parent: File,
    identity: Stamp,
    temporary: PathBuf,
    output: PathBuf,
    root: File,
    folders: HashMap<PathBuf, Stamp>,
    published: bool,
}

impl Stage {
    pub(super) fn new(output: &Path) -> Result<Self> {
        if catalog::trash(output) {
            return Err(DEST);
        }
        let (parent, _) = catalog::pin(output.parent().ok_or(DEST)?, true)?;
        let destination = fd_path(&parent).join(output.file_name().ok_or(DEST)?);
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err(EXISTS),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(WRITE),
        }
        let temporary =
            fd_path(&parent).join(format!(".lumen-extract-{}", glib::uuid_string_random()));
        DirBuilder::new()
            .mode(0o700)
            .create(&temporary)
            .map_err(|_| WRITE)?;
        let root = open_folder(&temporary)?;
        let meta = root.metadata().map_err(|_| WRITE)?;
        if !private(&meta) {
            // Do not take ownership of an unexpected directory's contents.
            if Stamp::new(&meta).same_directory(&temporary) {
                let _ = fs::remove_dir(&temporary);
            }
            return Err("Choose a destination that supports private folders.");
        }
        let stage = Self {
            parent,
            identity: Stamp::new(&meta),
            temporary,
            output: output.to_owned(),
            root,
            folders: HashMap::new(),
            published: false,
        };
        Ok(stage)
    }

    /// Each path segment is a checked single component. Reopen just that
    /// component without following links, then use its descriptor for the
    /// next step. Reject an unexpected existing or replaced directory.
    fn folder(&mut self, path: &Path) -> Result<File> {
        let mut parent = self.root.try_clone().map_err(|_| WRITE)?;
        let mut relative = PathBuf::new();
        for part in path.iter() {
            relative.push(part);
            let at = fd_path(&parent).join(part);
            let prior = self.folders.get(&relative);
            if prior.is_none() {
                DirBuilder::new()
                    .mode(0o700)
                    .create(&at)
                    .map_err(|_| WRITE)?;
            }
            let child = open_folder(&at)?;
            let meta = child.metadata().map_err(|_| UNSAFE)?;
            if !private(&meta) {
                return Err(UNSAFE);
            }
            let now = Stamp::new(&meta);
            match prior {
                None => {
                    self.folders.insert(relative.clone(), now);
                }
                Some(stamp) if stamp.id != now.id => return Err(UNSAFE),
                _ => (),
            }
            parent = child;
        }
        Ok(parent)
    }

    pub(super) fn receive(
        &mut self,
        archive: &Archive,
        choices: &str,
        input: &mut dyn BufRead,
        cancel: &Cancel,
    ) -> Result<()> {
        if !private(&self.root.metadata().map_err(|_| UNSAFE)?) {
            return Err(UNSAFE);
        }
        let mut buf = vec![0; 65536];
        let count = catalog::frames(input, cancel, |i, item, stream| {
            if archive.entries.get(i) != Some(&item) {
                return Err(CHANGED);
            }
            if choices.as_bytes().get(i) != Some(&b'1') {
                return Ok(());
            }
            let Some(mut left) = item.size else {
                self.folder(&item.path)?;
                return Ok(());
            };
            let directory = self.folder(item.path.parent().ok_or(INVALID)?)?;
            let out = fd_path(&directory).join(item.path.file_name().ok_or(INVALID)?);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(libc::O_NOFOLLOW)
                .mode(0o600)
                .open(out)
                .map_err(|_| WRITE)?;
            let meta = file.metadata().map_err(|_| WRITE)?;
            if !private(&meta) || meta.nlink() != 1 {
                return Err(UNSAFE);
            }
            while left > 0 {
                if cancel.stopped() {
                    return Err(CANCELLED);
                }
                let n = left.min(buf.len() as u64) as usize;
                stream.read_exact(&mut buf[..n]).map_err(|_| INVALID)?;
                file.write_all(&buf[..n]).map_err(|_| WRITE)?;
                left -= n as u64;
            }
            Ok(())
        })?;
        if count != archive.entries.len() {
            return Err(CHANGED);
        }
        Ok(())
    }

    pub(super) fn publish(mut self, cancel: &Cancel) -> Result<()> {
        let (_, expected) = catalog::pin(self.output.parent().ok_or(DEST)?, true)?;
        if expected.id != Stamp::new(&self.parent.metadata().map_err(|_| UNSAFE)?).id
            || !self.identity.same_directory(&self.temporary)
            || !private(&self.root.metadata().map_err(|_| UNSAFE)?)
        {
            return Err(UNSAFE);
        }
        let destination = fd_path(&self.parent).join(self.output.file_name().ok_or(DEST)?);
        if cancel.stopped() {
            return Err(CANCELLED);
        }
        operations::rename_exclusive(&self.temporary, &destination).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                EXISTS
            } else {
                WRITE
            }
        })?;
        self.published = true;
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.published && self.identity.same_directory(&self.temporary) {
            let _ = fs::remove_dir_all(&self.temporary);
        }
    }
}

fn open_folder(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| UNSAFE)
}

pub(super) fn extract(
    archive: &Archive,
    selected: Option<HashSet<PathBuf>>,
    output: &Path,
    cancel: &Cancel,
) -> Result<()> {
    let fd = archive.reopen()?;
    let picks = archive.choices(selected.as_ref());
    if cancel.stopped() {
        return Err(CANCELLED);
    }
    if !picks.contains('1') {
        return Err("Choose at least one item to extract.");
    }
    let mut stage = Stage::new(output)?;
    super::preview::process::archive(
        &fd,
        &catalog::args(&archive.source, &picks),
        cancel,
        |stream| stage.receive(archive, &picks, stream, cancel),
    )?;
    archive.reopen()?;
    stage.publish(cancel)
}
