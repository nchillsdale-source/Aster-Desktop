//! Small, event-driven Linux watches shared by File changes and live Git.
//! The GLib source wakes only when the descriptor is readable. A one-shot
//! delay folds bursts from an editor or checkout into a single worker call.
//! No directory tree walk, contents cache or periodic polling is involved.
use super::git;
use crate::agents::context::{allowed_path, files};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Weak},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scope {
    Files,
    Git,
}

/// Only these exact folders immediately below the project are watched.
/// Add a source folder here only after updating the scope shown on the card.
const FOLDERS: &[&str] = &["src", "app", "lib", "tests"];
const UNAVAILABLE: &str = "Watch unavailable";
const MOVED: &str = "Project folder changed";
const CHANGE_LIMIT: usize = 12;
type Result<T> = std::result::Result<T, &'static str>;

pub(super) struct Change {
    pub action: &'static str,
    pub path: String,
}

#[derive(Default)]
pub(super) struct Batch {
    pub edits: Vec<Change>,
    pub folders: usize,
    pub refresh_git: bool,
    pub overflow: bool,
}

/// The card holds the only lasting strong reference. Destruction removes
/// either the GLib descriptor source or the pending debounce callback.
/// Work already in flight also loses permission to read further metadata.
pub(super) struct Feed {
    source: Cell<Option<glib::SourceId>>,
    grant: Arc<()>,
    update: Box<dyn Fn(Result<Batch>)>,
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

impl Feed {
    pub fn start(
        path: PathBuf,
        scope: Scope,
        update: impl Fn(Result<Batch>) + 'static,
    ) -> Rc<Self> {
        let feed = Rc::new(Self {
            source: Cell::default(),
            grant: Arc::new(()),
            update: Box::new(update),
        });
        let grant = Arc::downgrade(&feed.grant);
        feed.worker(move || {
            let reader = Reader::open(path, scope, grant)?;
            let batch = Batch {
                folders: reader.dirs.len(),
                refresh_git: scope == Scope::Git,
                ..Batch::default()
            };
            Ok((reader, batch))
        });
        feed
    }

    fn worker(self: &Rc<Self>, read: impl FnOnce() -> Result<(Reader, Batch)> + Send + 'static) {
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(read).await.unwrap_or(Err(UNAVAILABLE));
            let Some(feed) = weak.upgrade() else { return };
            match result {
                Ok((reader, batch)) => {
                    feed.listen(reader);
                    if batch.folders != 0 {
                        (feed.update)(Ok(batch));
                    }
                }
                Err(error) => (feed.update)(Err(error)),
            }
        });
    }

    fn listen(self: &Rc<Self>, reader: Reader) {
        let weak = Rc::downgrade(self);
        let fd = reader.notify.as_raw_fd();
        let mut next = Some(reader);
        let id = glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
            if let (Some(feed), Some(reader)) = (weak.upgrade(), next.take()) {
                let weak = weak.clone();
                let delay = glib::timeout_add_local_once(Duration::from_millis(175), move || {
                    if let Some(feed) = weak.upgrade() {
                        feed.source.take();
                        feed.worker(move || reader.read());
                    }
                });
                // The descriptor source is removed by Break. Only the
                // timeout needs explicit removal if access is revoked.
                feed.source.set(Some(delay));
            }
            glib::ControlFlow::Break
        });
        self.source.set(Some(id));
    }
}

struct Reader {
    path: PathBuf,
    scope: Scope,
    grant: Weak<()>,
    root: File,
    notify: File,
    dirs: HashMap<i32, String>,
}

impl Reader {
    fn open(path: PathBuf, scope: Scope, grant: Weak<()>) -> Result<Self> {
        if grant.strong_count() == 0 {
            return Err(UNAVAILABLE);
        }
        let root = files::project(&path).map_err(|_| UNAVAILABLE)?;
        // SAFETY: inotify_init1 takes flags only and returns a fresh fd.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(UNAVAILABLE);
        }
        // SAFETY: This File takes sole ownership of the successful result.
        let notify = unsafe { File::from_raw_fd(fd) };
        let mut reader = Self {
            path,
            scope,
            grant,
            root,
            notify,
            dirs: HashMap::new(),
        };
        reader.add("")?;
        match scope {
            Scope::Files => {
                for folder in FOLDERS {
                    reader.add(folder)?;
                }
            }
            Scope::Git => {
                for folder in [".git", ".git/refs", ".git/refs/heads"] {
                    reader.add(folder)?;
                }
                // A branch can be named feature/topic. Watch its immediate
                // ancestors too, up to eight levels. No refs are enumerated.
                if reader.alive() {
                    if let Some(branch) = files::read(&reader.root, ".git/HEAD")
                        .ok()
                        .as_deref()
                        .and_then(git::metadata::branch)
                    {
                        let mut parent = ".git/refs/heads".to_owned();
                        let mut parts = branch.split('/').peekable();
                        for _ in 0..8 {
                            let Some(part) = parts.next() else { break };
                            if parts.peek().is_none() {
                                break;
                            }
                            parent.push('/');
                            parent.push_str(part);
                            reader.add(&parent)?;
                        }
                    }
                }
            }
        }
        Ok(reader)
    }

    fn alive(&self) -> bool {
        self.grant.strong_count() != 0
    }

    fn add(&mut self, name: &str) -> Result<()> {
        if !self.alive() {
            return Err(UNAVAILABLE);
        }
        // Pin without links or nested mounts, then pass only a descriptor
        // reference to the kernel. A pathname swap cannot redirect a watch.
        let pinned = if name.is_empty() {
            None
        } else {
            match files::pin(Some(&self.root), OsStr::new(name)) {
                Ok(dir) => Some(dir),
                Err(e)
                    if matches!(
                        e.raw_os_error(),
                        Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP | libc::EXDEV)
                    ) =>
                {
                    return Ok(())
                }
                Err(_) => return Err(UNAVAILABLE),
            }
        };
        let directory = pinned.as_ref().unwrap_or(&self.root);
        if !directory.metadata().is_ok_and(|md| md.is_dir()) {
            return Ok(());
        }
        let path =
            std::ffi::CString::new(format!("/proc/self/fd/{}", directory.as_raw_fd())).unwrap();
        let mask = libc::IN_ONLYDIR
            | libc::IN_EXCL_UNLINK
            | libc::IN_CREATE
            | libc::IN_CLOSE_WRITE
            | libc::IN_DELETE
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_MOVE_SELF
            | libc::IN_DELETE_SELF;
        // SAFETY: The path is terminated, and both descriptors stay open.
        let wd = unsafe { libc::inotify_add_watch(self.notify.as_raw_fd(), path.as_ptr(), mask) };
        if wd < 0 {
            return Err(UNAVAILABLE);
        }
        self.dirs.insert(wd, name.to_owned());
        Ok(())
    }

    fn read(mut self) -> Result<(Self, Batch)> {
        if !self.alive() {
            return Err(UNAVAILABLE);
        }
        // Bound a busy checkout to one 32 KiB read per debounce interval.
        // Unread events stay in the kernel queue and wake the next source.
        let mut data = [0u8; 32768];
        let used = match self.notify.read(&mut data) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
            Err(_) => return Err(UNAVAILABLE),
        };
        let mut batch = Batch::default();
        let mut rebuild = false;
        let mut moves = HashSet::new();
        let mut bytes = &data[..used];
        while !bytes.is_empty() {
            let (event, name) = event(&mut bytes)?;
            if event.mask & libc::IN_Q_OVERFLOW != 0 {
                batch.overflow = true;
                rebuild = true;
                continue;
            }
            let Some(folder) = self.dirs.get(&event.wd) else {
                continue;
            };
            if event.mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                if folder.is_empty() {
                    return Err(MOVED);
                }
                rebuild = true;
                continue;
            }
            if self.scope == Scope::Git {
                if !git::metadata::relevant(folder, name) {
                    continue;
                }
                batch.refresh_git = true;
                rebuild |= event.mask & libc::IN_ISDIR != 0 || (folder == ".git" && name == "HEAD");
                continue;
            }
            if event.mask & libc::IN_ISDIR != 0 {
                rebuild |= folder.is_empty() && FOLDERS.contains(&name);
                continue;
            }
            let relative = if folder.is_empty() {
                name.to_owned()
            } else {
                format!("{folder}/{name}")
            };
            if !allowed_path(&relative) {
                continue;
            }
            if event.mask & libc::IN_MOVED_FROM != 0 {
                moves.insert(event.cookie);
                continue;
            }
            let action = if event.mask & libc::IN_MOVED_TO != 0 && moves.remove(&event.cookie) {
                "Renamed"
            } else if event.mask & libc::IN_CREATE != 0 {
                "Created"
            } else if event.mask & (libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO) != 0 {
                "Saved"
            } else {
                continue;
            };
            batch.record(action, relative);
        }
        if !self.alive() {
            return Err(UNAVAILABLE);
        }
        // Ignore irrelevant bursts without reopening the project, touching
        // the UI or reading Git. A live scope always has at least one folder.
        if !rebuild && !batch.refresh_git && batch.edits.is_empty() {
            return Ok((self, batch));
        }
        // A directory can move while an inotify watch continues following
        // the old inode. Check project identity before reporting any names.
        let current = files::project(&self.path).map_err(|_| MOVED)?;
        let identity = |file: &File| {
            file.metadata()
                .map(|md| (md.dev(), md.ino()))
                .map_err(|_| MOVED)
        };
        if identity(&current)? != identity(&self.root)? {
            return Err(MOVED);
        }
        batch.edits.retain(|change| {
            self.alive()
                && files::metadata(&self.root, &change.path)
                    .is_ok_and(|md| md.is_file() && md.nlink() == 1)
        });
        if rebuild {
            self = Self::open(self.path, self.scope, self.grant)?;
            batch.refresh_git = self.scope == Scope::Git;
        }
        batch.folders = self.dirs.len();
        Ok((self, batch))
    }
}

impl Batch {
    fn record(&mut self, action: &'static str, path: String) {
        // Most editors create then close in quick succession. Keep the
        // original Created or Renamed label through the closing write.
        let mut action = action;
        if let Some(index) = self.edits.iter().position(|item| item.path == path) {
            let old = self.edits.remove(index);
            if action == "Saved" {
                action = old.action;
            }
        }
        self.edits.insert(0, Change { action, path });
        self.edits.truncate(CHANGE_LIMIT);
    }
}

/// A single read returns whole variable-length events. Do not assume that
/// our byte array has native alignment or that a filename is UTF-8.
fn event<'a>(bytes: &mut &'a [u8]) -> Result<(libc::inotify_event, &'a str)> {
    let (head, body) = bytes
        .split_at_checked(size_of::<libc::inotify_event>())
        .ok_or(UNAVAILABLE)?;
    // SAFETY: The size check above covers the complete integer-only header.
    let event = unsafe { head.as_ptr().cast::<libc::inotify_event>().read_unaligned() };
    let (name, tail) = body
        .split_at_checked(event.len as usize)
        .ok_or(UNAVAILABLE)?;
    *bytes = tail;
    let name =
        std::str::from_utf8(name.split(|&b| b == 0).next().unwrap_or_default()).unwrap_or_default();
    Ok((event, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn file_events_use_pinned_sources_and_fold_bursts() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src/nested")).unwrap();
        symlink(outside.path(), root.join("lib")).unwrap();
        let grant = Arc::new(());
        let reader = Reader::open(root.to_owned(), Scope::Files, Arc::downgrade(&grant)).unwrap();
        assert_eq!(reader.dirs.len(), 2);
        for name in [
            "src/main.rs",
            "src/nested/other.rs",
            ".hidden.rs",
            "src/api-key.txt",
            "lib/escaped.rs",
            "src/\u{202e}bad.rs",
        ] {
            fs::write(root.join(name), b"").unwrap();
        }
        symlink(root.join("src/main.rs"), root.join("link.rs")).unwrap();
        fs::write(root.join("src/main.rs"), "private").unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert_eq!(batch.edits.len(), 1);
        assert_eq!(batch.edits[0].action, "Created");
        assert_eq!(batch.edits[0].path, "src/main.rs");

        fs::rename(root.join("src/main.rs"), root.join("lib.rs")).unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert_eq!(batch.edits[0].action, "Renamed");
        assert_eq!(batch.edits[0].path, "lib.rs");
        fs::write(root.join("lib.rs"), b"edit").unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert_eq!(batch.edits[0].action, "Saved");
        fs::hard_link(root.join("lib.rs"), root.join("copy.rs")).unwrap();
        fs::write(root.join("lib.rs"), b"edit").unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert!(batch.edits.is_empty());

        fs::create_dir(root.join("tests")).unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert_eq!(batch.folders, 3);
        for i in 0..100 {
            fs::write(root.join(format!("tests/{i}.py")), b"").unwrap();
        }
        let (reader, batch) = reader.read().unwrap();
        assert_eq!(batch.edits.len(), CHANGE_LIMIT);
        assert_eq!(batch.edits[0].path, "tests/99.py");
        drop(grant);
        assert!(reader.read().is_err());
    }

    #[test]
    fn git_tracks_nested_branch_and_ignores_source_edits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = root.join(".git");
        fs::create_dir_all(git.join("refs/heads/topic")).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/topic/fix\n").unwrap();
        let grant = Arc::new(());
        let reader = Reader::open(root.to_owned(), Scope::Git, Arc::downgrade(&grant)).unwrap();
        fs::write(root.join("example.rs"), b"").unwrap();
        fs::write(git.join("index"), b"").unwrap();
        fs::write(git.join("HEAD.lock"), b"").unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert!(!batch.refresh_git);
        fs::write(git.join("refs/heads/topic/fix"), "b".repeat(40)).unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert!(batch.refresh_git);
        fs::write(git.join("HEAD"), "ref: refs/heads/other/branch\n").unwrap();
        fs::create_dir(git.join("refs/heads/other")).unwrap();
        let (reader, batch) = reader.read().unwrap();
        assert!(batch.refresh_git);
        assert!(reader.dirs.values().any(|d| d.ends_with("/other")));
        assert!(!reader.dirs.values().any(|d| d.ends_with("/topic")));
    }
}
