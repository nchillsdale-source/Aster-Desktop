//! The browser never reconstructs a filesystem name from text on screen.
//! Every operation gets the original PathBuf, including names that aren't UTF-8.
//! Folder enumeration, MIME guesses and collation all run on a worker.
use super::{icons::Icon, operations};
use crate::file_search::{
    filters::{Category, Filters},
    Location, SavedRoot,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashSet, VecDeque},
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Copy, Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Name,
    Size,
    Kind,
    Modified,
}

impl Order {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Name, "Name"),
        (Self::Size, "Size"),
        (Self::Kind, "Type"),
        (Self::Modified, "Modified"),
    ];
}

/// Logical pixels, excluding the splitter handle. A smaller window only
/// limits the visible pane, never the user's saved target.
pub(super) const PREVIEW_MIN: i32 = 236;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub grid: bool,
    pub hidden: bool,
    pub preview: bool,
    pub sidebar: bool,
    pub order: Order,
    pub descending: bool,
    pub favorites: Vec<PathBuf>,
    pub preview_width: i32,
    pub width: i32,
    pub height: i32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            grid: false,
            hidden: false,
            preview: true,
            sidebar: true,
            order: Order::Name,
            descending: false,
            favorites: vec![],
            preview_width: 314,
            width: crate::ui::window::DEFAULT_WIDTH,
            height: crate::ui::window::DEFAULT_HEIGHT,
        }
    }
}

impl Preferences {
    pub fn load() -> Self {
        let mut prefs: Self = crate::config::load("lumen");
        prefs.width = prefs.width.clamp(530, 8192);
        prefs.height = prefs.height.clamp(380, 4320);
        prefs.preview_width = prefs.preview_width.clamp(PREVIEW_MIN, 8192);
        prefs
            .favorites
            .retain(|path| path.is_absolute() && !path.as_os_str().as_bytes().contains(&0));
        prefs.favorites.truncate(128);
        prefs
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Place {
    pub folder: PathBuf,
    // Keep the address the user opened for breadcrumbs and bookmarks, but
    // also remember symlink targets while the device is still connected.
    pub resolved: Option<PathBuf>,
    pub selected: Vec<PathBuf>,
    // Explicitly revealed dotfiles are local to this location. Keep the
    // global Hidden Files choice and unrelated hidden entries untouched.
    pub revealed: Vec<PathBuf>,
    // Only an incoming multi-item reveal may create page tabs.
    pub pending_reveal: bool,
    pub page: usize,
    pub scroll: f64,
    pub query: String,
    pub recursive: bool,
    pub filters: Filters,
    pub scope: Option<(SavedRoot, Location)>,
}

impl Place {
    pub fn at(folder: PathBuf) -> Self {
        Self {
            folder,
            ..Self::default()
        }
    }

    pub fn searching(&self) -> bool {
        !self.query.is_empty() || self.filters.active() || self.scope.is_some()
    }

    pub fn within(&self, root: &Path) -> bool {
        self.folder.starts_with(root)
            || self
                .resolved
                .as_ref()
                .is_some_and(|path| path.starts_with(root))
    }

    /// Only the opened folder is resolved. A selected symlink at the end of
    /// a path stays a symlink, even when its destination is on another disk.
    pub fn physical(&self, path: &Path) -> PathBuf {
        match (&self.resolved, path.strip_prefix(&self.folder)) {
            (Some(real), Ok(tail)) if tail.as_os_str().is_empty() => real.clone(),
            (Some(real), Ok(tail)) => real.join(tail),
            _ => path.to_owned(),
        }
    }
}

/// Background tabs retain only their navigation state. A single view, one
/// directory monitor and a single preview serve the whole window.
pub(super) struct Tab {
    pub place: Place,
    pub back: VecDeque<Place>,
    pub forward: VecDeque<Place>,
}

impl Tab {
    pub fn new(folder: PathBuf) -> Self {
        Self::from_place(Place::at(folder))
    }

    pub fn from_place(place: Place) -> Self {
        Self {
            place,
            back: VecDeque::new(),
            forward: VecDeque::new(),
        }
    }

    pub fn go(&mut self, next: Place) {
        if self.place.folder == next.folder && !self.place.searching() && !next.searching() {
            self.place = next;
            return;
        }
        self.back
            .push_back(std::mem::replace(&mut self.place, next));
        if self.back.len() > 80 {
            self.back.pop_front();
        }
        self.forward.clear();
    }

    pub fn step(&mut self, forward: bool) -> bool {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        let Some(next) = from.pop_back() else {
            return false;
        };
        to.push_back(std::mem::replace(&mut self.place, next));
        true
    }
}

/// Normalize user-entered paths lexically. Opening the selected directory
/// remains a worker operation, even for a slow removable drive.
pub(super) fn location(text: &str, base: &Path) -> PathBuf {
    let source = if text == "~" {
        glib::home_dir()
    } else if let Some(tail) = text.strip_prefix("~/") {
        glib::home_dir().join(tail.trim_start_matches('/'))
    } else {
        base.join(text)
    };
    let mut path = PathBuf::new();
    for part in source.components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir => {
                path.pop();
            }
            _ => path.push(part),
        }
    }
    path
}

/// GFile::for_uri().path() drops a file URI's host on Linux. Reject it
/// before conversion so a remote path never names a local file by accident.
/// All URI entry points share this rule, including a mixed drag selection.
pub(super) fn local_uri(uri: &str) -> Option<PathBuf> {
    if !uri.starts_with("file://") || uri.contains(['?', '#', '\0']) {
        return None;
    }
    let (path, host) = glib::filename_from_uri(uri).ok()?;
    if host.is_some_and(|name| !name.eq_ignore_ascii_case("localhost"))
        || !path.is_absolute()
        || path.components().any(|part| part == Component::ParentDir)
    {
        return None;
    }
    Some(path)
}

pub(super) use crate::text::{clean, invisible};

pub(super) fn display(path: &Path) -> String {
    clean(&path.to_string_lossy())
}

pub(super) fn basename(path: &Path) -> String {
    path.file_name()
        .map(|s| display(Path::new(s)))
        .unwrap_or_else(|| "File System".into())
}

#[derive(Debug)]
pub(super) struct Entry {
    pub path: PathBuf,
    pub stamp: operations::Stamp,
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub size: u64,
    pub folder_size: Option<super::folder_sizes::Total>,
    pub modified: i64,
    pub kind: String,
    pub icon: Icon,
    pub original: Option<PathBuf>,
    sort_key: glib::FilenameCollationKey,
}

impl Entry {
    fn read(path: PathBuf, meta: &fs::Metadata, trash: bool) -> Self {
        let folder = meta.is_dir();
        let link = meta.is_symlink();
        let (name, original) = if trash {
            operations::trash_name(&path)
        } else {
            None
        }
        .map(|(title, original)| (display(Path::new(&title)), original))
        .unwrap_or_else(|| (basename(&path), None));
        let folded = name.to_lowercase();
        let mut mime = String::new();
        let kind = if folder {
            "Folder".into()
        } else if link {
            "Link".into()
        } else if !meta.is_file() {
            "Special".into()
        } else if meta.len() == 0 {
            "Empty file".into()
        } else {
            // Keep enumeration metadata-only. After GTK lays out the page,
            // the thumbnail worker may replace icons for visible files.
            mime = file_type(&path);
            gio::content_type_get_description(&mime).to_string()
        };
        let icon = Icon::entry(&folded, meta, &mime);
        let sort_key = glib::FilenameCollationKey::from(folded);
        Self {
            path,
            stamp: operations::Stamp::new(meta),
            name,
            folder,
            link,
            size: meta.len(),
            folder_size: None,
            modified: meta.mtime(),
            kind,
            icon,
            original,
            sort_key,
        }
    }

    pub fn date(&self) -> String {
        glib::DateTime::from_unix_local(self.modified)
            .and_then(|v| v.format("%b %e, %Y  %H:%M"))
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "—".into())
    }
}

#[derive(Debug, Default)]
pub(super) struct Listing {
    // Captured on the scan worker so a replacement folder at the same
    // address cannot silently become a shelf or split-pane destination.
    pub folder_stamp: Option<operations::Stamp>,
    pub resolved: Option<PathBuf>,
    pub entries: Vec<Entry>,
    /// A search may hide every result while the home bin still has files.
    /// The confirmation worker always takes its own fresh, complete snapshot.
    pub bin_has_items: bool,
    pub skipped: usize,
    pub limited: bool,
}

pub(super) struct Scan {
    pub folder: PathBuf,
    pub hidden: bool,
    pub revealed: Vec<PathBuf>,
    pub order: Order,
    pub descending: bool,
    pub recursive: bool,
    pub query: String,
    pub filters: Filters,
    pub scope: Option<(SavedRoot, Location)>,
    pub week_start: i32,
}

impl Scan {
    pub fn run(&self, cancelled: &AtomicBool) -> io::Result<Listing> {
        let mut result = Listing::default();
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if let Some((root, scope)) = &self.scope {
            root.check(&self.folder, scope)?;
        }
        let matcher = self.filters.compile(self.week_start)?;
        let bins = operations::TrashPaths::load();
        let bin = bins.configured.as_path();
        let resolved = match self.folder.canonicalize() {
            Ok(path) => path,
            Err(e) if self.folder == bin && e.kind() == io::ErrorKind::NotFound => {
                return Ok(result)
            }
            Err(e) => return Err(e),
        };
        let trash = self.folder == bin || resolved == bin || resolved == bins.physical;
        // Walk the physical folder even when the XDG directory is a link.
        // Keep the configured address for the browser's read-only checks
        // and KIO restore IDs, including visits from a second alias.
        let root = resolved.as_path();
        let root_meta = fs::symlink_metadata(root)?;
        if !root_meta.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        result.folder_stamp = Some(operations::Stamp::new(&root_meta));
        let address = if trash {
            bin.to_owned()
        } else if let Ok(relative) = root.strip_prefix(&bins.physical) {
            bin.join(relative)
        } else {
            root.to_owned()
        };
        result.resolved = (address != self.folder).then_some(address);
        let descend = self.recursive
            && (!self.query.trim().is_empty() || self.filters.active() || self.scope.is_some())
            && !bins.contains(root)
            && !bins.contains(&self.folder);
        let terms = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        let mut dirs = VecDeque::from([root.to_owned()]);
        let mut seen = HashSet::new();
        let mut visited = 0usize;
        let mut boundary = None;
        'scan: while let Some(folder) = dirs.pop_front() {
            if cancelled.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if descend {
                let meta = if folder == root {
                    root_meta.clone()
                } else if let Ok(meta) = fs::symlink_metadata(&folder) {
                    meta
                } else {
                    result.skipped += 1;
                    continue;
                };
                if !meta.is_dir() {
                    continue;
                }
                if folder == root {
                    boundary = Some(super::mount::Boundary::new(&folder, &meta)?);
                } else if !boundary
                    .as_ref()
                    .is_some_and(|root| root.contains(&folder, &meta).unwrap_or(false))
                {
                    // An unreadable mount identity is no reason to open an
                    // unrelated tree. Continue searching its siblings.
                    result.skipped += 1;
                    continue;
                }
                if !seen.insert((meta.dev(), meta.ino())) {
                    continue;
                }
            }
            let items = match fs::read_dir(&folder) {
                Ok(reader) => reader,
                Err(e) if folder == root => {
                    if trash && e.kind() == io::ErrorKind::NotFound {
                        return Ok(result);
                    }
                    return Err(e);
                }
                Err(_) => {
                    result.skipped += 1;
                    continue;
                }
            };
            for child in items {
                if cancelled.load(Ordering::Relaxed) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                // Search is intentionally bounded and never traverses a link
                // or crosses into a mounted filesystem below the search root.
                visited += 1;
                if (descend && visited > 100_000) || result.entries.len() >= 50_000 {
                    result.limited = true;
                    break 'scan;
                }
                let Ok(child) = child else {
                    result.skipped += 1;
                    continue;
                };
                if trash {
                    result.bin_has_items = true;
                }
                let name = child.file_name();
                if !self.hidden
                    && !trash
                    && name.as_bytes().starts_with(b".")
                    // ShowItems names the logical address, even when the
                    // opened folder is a symlink. Never reveal a namesake
                    // in a subfolder during a later recursive search.
                    && (self.revealed.is_empty()
                        || folder != root
                        || !self.revealed.contains(&self.folder.join(&name)))
                {
                    continue;
                }
                // Deleted files are matched against their original names below.
                let is_match = trash
                    || (terms.is_empty() || {
                        let folded = name.to_string_lossy().to_lowercase();
                        terms.iter().all(|word| folded.contains(word))
                    }) && (matches!(matcher.category, Category::Any | Category::Folders)
                        || matcher.category.matches(Path::new(&name), false));
                if !is_match {
                    if !descend {
                        continue;
                    }
                    // A miss only needs a directory hint. Most filesystems
                    // supply it in readdir, saving a stat per rejected file.
                    // Recheck queued directories and mount IDs before use.
                    let Ok(kind) = child.file_type() else {
                        result.skipped += 1;
                        continue;
                    };
                    if !kind.is_dir() {
                        continue;
                    }
                }
                let path = if trash { bin.join(&name) } else { child.path() };
                // Searching a parent must not make deleted files available
                // as ordinary files for Open, drag, Copy, or Cut.
                if descend && (path == bin || path == bins.physical) {
                    continue;
                }
                if !is_match {
                    dirs.push_back(path);
                    continue;
                }
                let Ok(meta) = child.metadata() else {
                    result.skipped += 1;
                    continue;
                };
                if descend && meta.is_dir() {
                    dirs.push_back(path.clone());
                }
                // Queue directories before filtering. A folder can fail
                // every predicate while containing the only matching file.
                if !matcher.metadata(&meta)
                    || (matcher.category != Category::Any
                        && ((!meta.is_file() && !meta.is_dir())
                            || (!trash && !matcher.category.matches(&path, meta.is_dir()))))
                {
                    continue;
                }
                let mut entry = Entry::read(path, &meta, trash);
                if trash
                    && !matcher
                        .category
                        .matches(Path::new(&entry.name), entry.folder)
                {
                    continue;
                }
                if result.resolved.is_some() {
                    let relative = entry
                        .path
                        .strip_prefix(if trash { bin } else { root })
                        .map_err(|_| io::ErrorKind::InvalidData)?;
                    entry.path = self.folder.join(relative);
                }
                if trash && !terms.is_empty() {
                    let folded = entry.name.to_lowercase();
                    if !terms.iter().all(|word| folded.contains(word)) {
                        continue;
                    }
                }
                result.entries.push(entry);
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        result.entries.sort_unstable_by(|a, b| {
            let order = match self.order {
                Order::Name => a.sort_key.cmp(&b.sort_key),
                // st_size for a directory describes its directory table.
                // Keep the initial folder order stable until totals arrive.
                Order::Size if a.folder && b.folder => std::cmp::Ordering::Equal,
                Order::Size => a.size.cmp(&b.size),
                Order::Modified => a.modified.cmp(&b.modified),
                Order::Kind => a.kind.cmp(&b.kind),
            };
            b.folder
                .cmp(&a.folder)
                .then(if self.descending {
                    order.reverse()
                } else {
                    order
                })
                .then_with(|| a.sort_key.cmp(&b.sort_key))
                .then_with(|| a.path.cmp(&b.path))
        });
        // The file list is complete. Capacity can require another round trip
        // to a slow filesystem, so the status bar requests it after rendering.
        Ok(result)
    }
}

/// Request GIO's filename-only guess without a second stat per directory
/// entry. The safe gtk-rs 0.18 binding always passes a slice, and even an
/// empty slice tells GIO that ambiguous extensions are *zero-byte files*.
/// Passing NULL means no file contents were provided. Raw path bytes stay
/// intact, including filenames that cannot be represented as UTF-8.
pub(super) fn file_type(path: &Path) -> String {
    use glib::translate::{from_glib_full, ToGlibPtr};
    let mut uncertain = glib::ffi::GFALSE;
    // SAFETY: Path is borrowed for this call. A null data pointer and a
    // length of zero are the documented filename-only form. The returned
    // string belongs to the caller and is freed by the GString wrapper.
    let guess: Option<glib::GString> = unsafe {
        from_glib_full(gio::ffi::g_content_type_guess(
            path.to_glib_none().0,
            std::ptr::null(),
            0,
            &mut uncertain,
        ))
    };
    guess.map_or_else(|| "application/octet-stream".into(), |name| name.into())
}
