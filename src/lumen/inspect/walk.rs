//! One pass over metadata for both Disk Usage and Find Duplicates.
//! Keep one root descriptor and open descendants relative to it. A directory
//! replaced with a symlink or a bind mount never redirects the scan.
use super::{Progress, Result};
use crate::lumen::{
    operations::{Stamp, TrashPaths},
    preview,
};
use std::{
    collections::HashSet,
    ffi::CString,
    fs::{self, File},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Path, PathBuf},
};

pub(super) const UNAVAILABLE: &str =
    "This item changed or could not be read. Refresh the folder and try again.";
const LOCAL: &str =
    "Choose an item on a supported local disk, outside the Recycle Bin and without symbolic links.";
const MAX_LOCATIONS: usize = 16 * 1024 * 1024;
const MAX_ENTRIES: u64 = 100_000;

/// Check the real open descriptor before opening for reading. This also
/// excludes pseudo files such as /proc entries masquerading as ordinary files.
pub(super) fn pin(path: &Path, bin: &TrashPaths) -> Result<File> {
    if bin.reserved(path) {
        return Err(LOCAL);
    }
    let file = preview::pin(path).map_err(|_| LOCAL)?;
    if !preview::filesystem(&file).is_some_and(preview::local) {
        return Err(LOCAL);
    }
    Ok(file)
}

/// A report can remain open while other applications edit the tree. Check a
/// clicked name again on a worker before navigating away from the report.
pub(super) fn current(path: &Path, expected: Stamp, directory: bool) -> bool {
    let Ok(pin) = pin(path, &TrashPaths::load()) else {
        return false;
    };
    pin.metadata().is_ok_and(|info| {
        let now = Stamp::new(&info);
        if directory {
            info.is_dir() && now.id == expected.id
        } else {
            info.is_file() && now == expected
        }
    })
}

pub(in crate::lumen) struct Root {
    pub path: PathBuf,
    dir: File,
    stamp: Stamp,
}

impl Root {
    pub(in crate::lumen) fn new(
        path: PathBuf,
        expected: Option<Stamp>,
        bin: &TrashPaths,
    ) -> Result<Self> {
        let dir = pin(&path, bin)?;
        let info = dir.metadata().map_err(|_| UNAVAILABLE)?;
        if !info.is_dir() {
            return Err("Select a local folder to scan.");
        }
        let stamp = Stamp::new(&info);
        if expected.is_some_and(|listed| listed.id != stamp.id) {
            return Err(UNAVAILABLE);
        }
        Ok(Self { path, dir, stamp })
    }

    pub fn check(&self) -> Result<()> {
        let file = preview::pin(&self.path).map_err(|_| UNAVAILABLE)?;
        let info = file.metadata().map_err(|_| UNAVAILABLE)?;
        if self.stamp.id != Stamp::new(&info).id {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }

    pub fn entry(&self, path: &Path) -> Result<File> {
        let tail = path.strip_prefix(&self.path).map_err(|_| UNAVAILABLE)?;
        let name = CString::new(tail.as_os_str().as_bytes()).map_err(|_| UNAVAILABLE)?;
        // SAFETY: The all-zero open_how is a valid default Linux request.
        let mut how: libc::open_how = unsafe { std::mem::zeroed() };
        how.flags = (libc::O_PATH | libc::O_CLOEXEC) as _;
        how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV | libc::RESOLVE_NO_SYMLINKS;
        // SAFETY: Both pointers and the root descriptor outlive this syscall.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_openat2,
                self.dir.as_raw_fd(),
                name.as_ptr(),
                &how,
                size_of::<libc::open_how>(),
            )
        };
        if fd < 0 {
            return Err(UNAVAILABLE);
        }
        // SAFETY: A successful openat2 returned a new, owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd as _) })
    }
}

#[derive(Debug)]
pub(super) struct Node {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub parent: usize,
    pub directory: bool,
    pub children: Vec<usize>,
    pub logical: u64,
    pub allocated: u64,
}

impl Node {
    fn directory(path: PathBuf, stamp: Stamp, parent: usize) -> Self {
        Self {
            path,
            stamp,
            parent,
            directory: true,
            children: Vec::new(),
            logical: 0,
            allocated: 0,
        }
    }
}

#[derive(Default, Debug)]
pub(super) struct Counts {
    pub hidden: bool,
    pub files: usize,
    pub skipped: usize,
    pub aliases: usize,
    pub limited: bool,
}

pub(super) struct Tree {
    pub nodes: Vec<Node>,
    pub counts: Counts,
}

/// Directory metadata is deliberately omitted. Every parent bar is the
/// sum of its children. Hard-linked names occupy space just once.
impl Tree {
    pub fn measure(mut self, progress: &Progress) -> Result<Self> {
        for i in (0..self.nodes.len()).rev() {
            progress.check()?;
            if !self.nodes[i].directory {
                continue;
            }
            let mut children = std::mem::take(&mut self.nodes[i].children);
            children.sort_unstable_by(|&a, &b| {
                let (a, b) = (&self.nodes[a], &self.nodes[b]);
                b.allocated
                    .cmp(&a.allocated)
                    .then_with(|| b.logical.cmp(&a.logical))
                    .then_with(|| a.path.cmp(&b.path))
            });
            let (mut allocated, mut logical) = (0u64, 0u64);
            for &child in &children {
                allocated = allocated.saturating_add(self.nodes[child].allocated);
                logical = logical.saturating_add(self.nodes[child].logical);
            }
            self.nodes[i].allocated = allocated;
            self.nodes[i].logical = logical;
            self.nodes[i].children = children;
        }
        Ok(self)
    }
}

pub(super) fn collect(
    path: PathBuf,
    expected: Option<Stamp>,
    hidden: bool,
    progress: &Progress,
) -> Result<(Root, Tree)> {
    let bin = TrashPaths::load();
    let root = Root::new(path, expected, &bin)?;
    let tree = walk(&root, &bin, hidden, progress, MAX_ENTRIES, MAX_LOCATIONS)?;
    root.check()?;
    Ok((root, tree))
}

pub(super) fn walk(
    root: &Root,
    bin: &TrashPaths,
    hidden: bool,
    progress: &Progress,
    max_entries: u64,
    mut budget: usize,
) -> Result<Tree> {
    let mut nodes = vec![Node::directory(root.path.clone(), root.stamp, 0)];
    let mut counts = Counts {
        hidden,
        ..Default::default()
    };
    let mut seen = HashSet::from([root.stamp.id]);
    let mut cursor = 0usize;
    let mut total = 0u64;
    'folders: while cursor < nodes.len() {
        progress.check()?;
        let parent = cursor;
        cursor += 1;
        let node = &nodes[parent];
        if !node.directory {
            continue;
        }
        // Revalidate queued directories as we go. This bounds the number
        // of open descriptors independently of the size of the tree.
        let owned;
        let pin = if parent == 0 {
            &root.dir
        } else {
            let Ok(child) = root.entry(&node.path) else {
                counts.skipped += 1;
                continue;
            };
            if !child
                .metadata()
                .is_ok_and(|m| m.is_dir() && Stamp::new(&m).id == node.stamp.id)
            {
                counts.skipped += 1;
                continue;
            }
            owned = child;
            &owned
        };
        let entries = match fs::read_dir(format!("/proc/self/fd/{}", pin.as_raw_fd())) {
            Ok(entries) => entries,
            Err(_) if parent > 0 => {
                counts.skipped += 1;
                continue;
            }
            Err(_) => return Err("This folder cannot be read."),
        };
        for item in entries {
            progress.check()?;
            if total >= max_entries {
                counts.limited = true;
                break 'folders;
            }
            total += 1;
            progress.visited(total);
            let Ok(item) = item else {
                counts.skipped += 1;
                continue;
            };
            let name = item.file_name();
            if !hidden && name.as_bytes().starts_with(b".") {
                continue;
            }
            let path = nodes[parent].path.join(name);
            if bin.reserved(&path) {
                counts.skipped += 1;
                continue;
            }
            let Ok(meta) = root
                .entry(&path)
                .and_then(|f| f.metadata().map_err(|_| UNAVAILABLE))
            else {
                counts.skipped += 1;
                continue;
            };
            if !meta.is_dir() && !meta.is_file() {
                counts.skipped += 1;
                continue;
            }
            let stamp = Stamp::new(&meta);
            if !seen.insert(stamp.id) {
                counts.aliases += 1;
                continue;
            }
            let Some(left) = budget.checked_sub(path.as_os_str().len()) else {
                counts.limited = true;
                break 'folders;
            };
            budget = left;
            let mut node = Node::directory(path, stamp, parent);
            if meta.is_file() {
                counts.files += 1;
                node.directory = false;
                node.logical = meta.len();
                // st_blocks counts 512-byte units even on 4K filesystems.
                node.allocated = meta.blocks().saturating_mul(512);
            }
            let index = nodes.len();
            nodes.push(node);
            nodes[parent].children.push(index);
        }
    }
    Ok(Tree { nodes, counts })
}
