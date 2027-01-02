//! Only the worker reads directory entries. Walk each local mount separately.
//! Pin directory handles without following links or traversing a nested mount.
//! Even a bind mount on the same device has to qualify in its own right.
use super::{
    filters::Matcher,
    index::{Kind, Writer},
    query::{fold, Hit, Query},
    Location, Preferences,
};
use crate::lumen::{mount, TrashPaths};
use std::{
    collections::{hash_map::DefaultHasher, HashSet},
    ffi::{CString, OsStr},
    fs::{self, File},
    hash::{Hash, Hasher},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) struct Plan {
    pub home: PathBuf,
    pub cache: PathBuf,
    roots: Vec<(PathBuf, PathBuf, Option<u64>)>,
    trash: TrashPaths,
    prefs: Preferences,
}

fn runtime(path: &Path) -> bool {
    ["/dev", "/proc", "/sys"]
        .iter()
        .any(|dir| path.starts_with(dir))
        || (path.starts_with("/run") && !path.starts_with("/run/media"))
}

// A root came from the mount table. Each child is relative to the pinned
// root and cannot switch filesystems, even if a link was just swapped in.
fn pin(base: Option<&File>, path: &Path) -> io::Result<File> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: Zero initializes all unused fields of the Linux open_how ABI.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC) as u64;
    how.resolve = libc::RESOLVE_NO_SYMLINKS | libc::RESOLVE_NO_MAGICLINKS;
    if base.is_some() {
        how.resolve |= libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV;
    }
    // SAFETY: Both pointers stay valid during the syscall. Only O_PATH is
    // requested; devices, pipes and executable contents are never opened.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            base.map_or(libc::AT_FDCWD, AsRawFd::as_raw_fd),
            name.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: A successful openat2 returns a fresh descriptor.
    Ok(unsafe { File::from_raw_fd(fd as _) })
}

pub(super) fn readable(file: &File, directory: bool) -> bool {
    let mode = libc::R_OK | if directory { libc::X_OK } else { 0 };
    // SAFETY: AT_EMPTY_PATH checks this open descriptor with the user's
    // effective permissions, including ACLs. No path is resolved again.
    unsafe {
        libc::syscall(
            libc::SYS_faccessat2,
            file.as_raw_fd(),
            c"".as_ptr(),
            mode,
            libc::AT_EMPTY_PATH | libc::AT_EACCESS,
        ) == 0
    }
}

impl Plan {
    pub fn load(prefs: Preferences) -> Self {
        let home = glib::home_dir();
        let cache = glib::user_cache_dir().join("aster-desktop/file-search");
        let mut roots = Vec::new();
        if cfg!(test) {
            // Never probe host volumes in the UI test harness.
            if home.starts_with("/case/fixture") {
                roots.push((home.clone(), PathBuf::new(), None));
            }
        } else {
            let (entries, _) = gio::UnixMountEntry::mounts();
            for entry in entries {
                let path = entry.unix_mount_get_mount_path();
                let device = entry.device_path();
                if path.is_absolute()
                    && !runtime(&path)
                    && mount::local(&entry.fs_type(), &device, &path)
                    && (!prefs.home_only || home.starts_with(&path))
                {
                    // Swapping removable media can reuse both /dev/sdX and
                    // its old label. A newly mounted drive gets its own key.
                    let instance = if home.starts_with(&path) {
                        None
                    } else {
                        mount::instance(&path)
                    };
                    roots.push((path, device, instance));
                }
            }
        }
        roots.sort_by(|a, b| {
            b.0.as_os_str()
                .len()
                .cmp(&a.0.as_os_str().len())
                .then(a.cmp(b))
        });
        if prefs.home_only {
            // Only the deepest ancestor actually contains Home. For example
            // on a separate /home partition, don't build an empty / index.
            roots.truncate(1);
        }
        Self {
            home,
            cache,
            roots,
            trash: TrashPaths::load(),
            prefs,
        }
    }

    #[cfg(test)]
    pub fn add_volume(&mut self, root: PathBuf, device: PathBuf) {
        self.roots.insert(0, (root, device, Some(25)));
    }

    #[cfg(test)]
    pub fn fixture(root: &Path, home: PathBuf, cache: PathBuf, prefs: Preferences) -> Self {
        Self {
            home,
            cache,
            roots: vec![(root.to_owned(), PathBuf::new(), None)],
            trash: TrashPaths::load(),
            prefs,
        }
    }

    // One index per local filesystem. Connecting a removable drive doesn't
    // invalidate or rebuild the system and Home indexes.
    pub fn volumes(&self) -> Vec<(u64, PathBuf)> {
        let mut volumes = Vec::new();
        for (path, device, instance) in &self.roots {
            if !self.allowed(path) && !(self.prefs.home_only && self.home.starts_with(path)) {
                continue;
            }
            let mut state = DefaultHasher::new();
            (
                &self.home,
                path,
                device,
                instance,
                self.prefs.home_only,
                self.prefs.hidden,
                &self.trash.configured,
                &self.trash.physical,
            )
                .hash(&mut state);
            volumes.push((state.finish(), path.clone()));
        }
        // Give Home priority even on systems with a separate /home. Visit
        // other local disks before a separate, often enormous, system tree.
        let home = self.anchor(&self.home);
        volumes.sort_by_key(|(_, r)| (Some(r.as_path()) != home, r == Path::new("/")));
        volumes
    }

    pub(super) fn allowed(&self, path: &Path) -> bool {
        path.is_absolute()
            && (!self.prefs.home_only || path.starts_with(&self.home))
            && !runtime(path)
            && !path.starts_with(&self.cache)
            && !self.trash.reserved(path)
            && !path.components().any(|v| v == Component::ParentDir)
            && (self.prefs.hidden || !path.iter().any(|s| s.as_bytes().starts_with(b".")))
    }

    pub(super) fn volume(&self, path: &Path) -> Option<(&Path, Option<u64>)> {
        self.roots
            .iter()
            .find(|(r, _, _)| path.starts_with(r))
            .map(|(r, _, id)| (r.as_path(), *id))
    }

    pub(super) fn device(&self, root: &Path) -> Option<&Path> {
        self.roots
            .iter()
            .find(|v| v.0 == root)
            .map(|v| v.1.as_path())
    }

    fn anchor(&self, path: &Path) -> Option<&Path> {
        self.volume(path).map(|(root, _)| root)
    }

    pub(super) fn folder(&self, path: &Path) -> Option<File> {
        let root = self.anchor(path)?;
        let dir = pin(None, root).ok()?;
        if path == root {
            Some(dir)
        } else {
            pin(Some(&dir), path.strip_prefix(root).ok()?).ok()
        }
    }

    pub(super) fn contains(&self, location: &Location, path: &Path) -> bool {
        path.starts_with(&location.path) && self.anchor(path) == Some(location.volume.as_path())
    }

    // A metadata query may reject many names before filling the bounded
    // rank heap. Keep at most one pinned directory while reading each run
    // of names. No stat is needed for name- or extension-only queries.
    pub(super) fn matches(
        &self,
        dir: &Path,
        name: &OsStr,
        kind: Kind,
        matcher: Matcher,
        last: &mut Option<(PathBuf, File)>,
    ) -> bool {
        if last.as_ref().is_none_or(|(path, _)| path != dir) {
            if !self.allowed(dir) {
                return false;
            }
            let Some(file) = self.folder(dir).filter(|f| readable(f, true)) else {
                return false;
            };
            *last = Some((dir.into(), file));
        }
        let Ok(file) = pin(Some(&last.as_ref().unwrap().1), Path::new(name)) else {
            return false;
        };
        let Ok(meta) = file.metadata() else {
            return false;
        };
        (if kind == Kind::Folder {
            meta.is_dir()
        } else {
            meta.is_file()
        }) && matcher.metadata(&meta)
            && readable(&file, kind == Kind::Folder)
    }

    // Never trust a cached path to still be readable or point to the same
    // kind of object. Recheck the final selection again before dispatch.
    #[cfg(test)]
    pub fn inspect(&self, path: &Path, kind: Kind) -> Option<Hit> {
        self.inspect_matching(path, kind, Matcher::default())
    }

    pub fn inspect_matching(&self, path: &Path, kind: Kind, matcher: Matcher) -> Option<Hit> {
        if !self.allowed(path) || !matcher.category.matches(path, kind == Kind::Folder) {
            return None;
        }
        let (root, instance) = self.volume(path)?;
        let drive = path == root && !self.home.starts_with(root);
        let file = if drive {
            pin(None, path).ok()?
        } else {
            let dir = self.folder(path.parent()?)?;
            if !readable(&dir, true) {
                return None;
            }
            pin(Some(&dir), Path::new(path.file_name()?)).ok()?
        };
        let info = file.metadata().ok()?;
        let folder = kind == Kind::Folder;
        if (if folder {
            !info.is_dir()
        } else {
            !info.is_file()
        }) || !readable(&file, folder)
            || !matcher.metadata(&info)
        {
            return None;
        }
        let reveal_only = !folder
            && (info.mode() & 0o111 != 0
                || path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("desktop") || ext.eq_ignore_ascii_case("appimage")
                }));
        Some(Hit {
            path: path.to_owned(),
            folder,
            drive,
            identity: (info.dev(), info.ino(), instance),
            reveal_only,
        })
    }

    fn child(&self, dir: &Path, entry: &fs::DirEntry) -> Option<Kind> {
        let name = entry.file_name();
        if !self.prefs.hidden && name.as_bytes().starts_with(b".") {
            return None;
        }
        let kind = entry.file_type().ok()?;
        if kind.is_file() {
            Some(Kind::File)
        } else if kind.is_dir() && self.allowed(&dir.join(name)) {
            Some(Kind::Folder)
        } else {
            None
        }
    }

    fn priority(&self) -> Vec<PathBuf> {
        use glib::UserDirectory::*;
        let mut dirs = Vec::new();
        for name in [Desktop, Downloads, Documents, Pictures, Music, Videos] {
            if let Some(p) =
                glib::user_special_dir(name).filter(|p| self.allowed(p) && !dirs.contains(p))
            {
                dirs.push(p);
            }
        }
        // Walk common user folders before less relevant subtrees of Home.
        if !dirs.contains(&self.home) {
            dirs.push(self.home.clone());
        }
        dirs
    }

    // A changed Downloads folder should not have to wait for a full refresh.
    // Check depths of one only, and only since the last index started.
    pub fn recent(
        &self,
        query: &mut Query<'_>,
        started: u64,
        project: Option<&Path>,
        stop: &impl Fn() -> bool,
    ) {
        let mut dirs = self.priority();
        if let Some(path) = project.filter(|p| !dirs.iter().any(|d| d == *p)) {
            dirs.push(path.into());
        }
        // Drive roots should also reflect a freshly copied file without
        // waiting for the next automatic refresh.
        for (root, _, _) in &self.roots {
            // A drive can also be opened directly by its mount name.
            if !self.home.starts_with(root) && self.allowed(root) {
                if let (Some(parent), Some(name)) = (root.parent(), root.file_name()) {
                    query.consider(
                        parent,
                        &fold(&parent.to_string_lossy()),
                        name,
                        &fold(&name.to_string_lossy()),
                        Kind::Folder,
                    );
                }
            }
            if !dirs.contains(root) {
                dirs.push(root.clone());
            }
        }
        for dir in dirs {
            if stop() || !self.allowed(&dir) || !query.includes(&dir) {
                continue;
            }
            let Some(file) = self.folder(&dir) else {
                continue;
            };
            let Ok(meta) = file.metadata() else {
                continue;
            };
            if meta.mtime() < started as i64 || !readable(&file, true) {
                continue;
            }
            let Ok(entries) = entries(&file) else {
                continue;
            };
            let parent = fold(&dir.to_string_lossy());
            let mut complete = true;
            for (n, entry) in entries.enumerate() {
                if n >= 8192 || stop() {
                    complete = false;
                    break;
                }
                let Ok(entry) = entry else {
                    complete = false;
                    continue;
                };
                if let Some(kind) = self.child(&dir, &entry) {
                    let name = entry.file_name();
                    if kind == Kind::Folder && self.anchor(&dir.join(&name)) != self.anchor(&dir) {
                        continue;
                    }
                    query.consider(&dir, &parent, &name, &fold(&name.to_string_lossy()), kind);
                }
            }
            if complete {
                query.fresh.insert(dir);
            }
        }
    }

    pub fn walk(
        &self,
        volume: &Path,
        writer: &mut Writer,
        stop: &impl Fn() -> bool,
        mut progress: impl FnMut(u64),
    ) -> io::Result<()> {
        let mut starts = self.priority();
        starts.retain(|path| self.anchor(path) == Some(volume));
        for (dir, _, _) in self.roots.iter().rev() {
            if dir == volume && self.allowed(dir) && !starts.contains(dir) {
                starts.push(dir.clone());
            }
        }
        let mut seen = HashSet::new();
        let mut published = Instant::now();
        let mut first = true;
        for start in starts {
            if !self.allowed(&start) {
                continue;
            }
            let Some(base) = self.anchor(&start) else {
                continue;
            };
            let Ok(anchor) = pin(None, base) else {
                continue;
            };
            let mut stack = vec![start];
            while let Some(dir) = stack.pop() {
                if stop() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let rel = dir.strip_prefix(base).unwrap();
                let folder = if rel.as_os_str().is_empty() {
                    anchor.try_clone()
                } else {
                    pin(Some(&anchor), rel)
                };
                let Ok(folder) = folder else {
                    continue;
                };
                let Ok(meta) = folder.metadata() else {
                    continue;
                };
                if !meta.is_dir()
                    || !seen.insert((meta.dev(), meta.ino()))
                    || !readable(&folder, true)
                {
                    continue;
                }
                let Ok(entries) = entries(&folder) else {
                    continue;
                };
                for entry in entries.flatten() {
                    if stop() {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    let Some(kind) = self.child(&dir, &entry) else {
                        continue;
                    };
                    let name = entry.file_name();
                    if kind == Kind::Folder {
                        let path = dir.join(&name);
                        if self.anchor(&path) != Some(volume) {
                            continue;
                        }
                        stack.push(path);
                    }
                    writer.push(&dir, &name, kind)?;
                    if writer.count.is_multiple_of(128)
                        && (first || published.elapsed() >= Duration::from_millis(300))
                    {
                        writer.publish()?;
                        progress(writer.count);
                        first = false;
                        published = Instant::now();
                    }
                }
            }
        }
        Ok(())
    }
}

fn entries(folder: &File) -> io::Result<fs::ReadDir> {
    fs::read_dir(format!("/proc/self/fd/{}", folder.as_raw_fd()))
}
