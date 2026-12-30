//! Treat the format reader's output as untrusted. A first pass builds a
//! bounded, unique inventory. Only those approved paths and byte counts
//! can be used on the second pass. The decoder never receives a path.
use super::{operations, preview, Result};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{BufRead, Read},
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 20_000;
pub(super) const MAX_TOTAL: u64 = 2 << 30;
const MAX_NAMES: usize = 8 << 20;
const HEADER: usize = 32768;
pub(super) const LARGE: &str =
    "Archive limit reached. Use up to 20,000 items and 2 GiB of unpacked data.";
pub(super) const INVALID: &str = "Could not read this archive. It may be damaged or unsupported.";
pub(super) const CHANGED: &str = "The archive changed. Open it again before extracting.";
pub(super) const CANCELLED: &str = "Extraction cancelled.";
const INVALID_PATH: &str = "The archive contains unsafe or conflicting paths.";
const READER: &str = include_str!("reader.py");

/// Compound extensions come before their short forms. Preserve case in
/// the default output name, including capitalized or mixed-case suffixes.
pub(super) fn suffix(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.as_encoded_bytes();
    [
        ".zip", ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tar", ".tgz", ".tbz", ".tbz2",
        ".txz", ".tzst",
    ]
    .into_iter()
    .find(|suffix| {
        name.len() > suffix.len()
            && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
    })
}

pub(super) fn default_folder(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|s| s.to_str()).and_then(|name| {
        let stem = &name[..name.len().checked_sub(suffix(path)?.len())?];
        (operations::name_error(stem).is_none() && !stem.starts_with('.')).then_some(stem)
    });
    path.with_file_name(name.unwrap_or("Extracted"))
}

fn check_name(name: &str, folder: bool) -> Result<PathBuf> {
    // Leading "./" is common in TAR files. Reject all other dot components,
    // both kinds of separators at the root, drive letters and hidden controls.
    if name.is_empty() || name.len() > 4096 || name.starts_with('/') || name.contains(['\\', ':']) {
        return Err(INVALID_PATH);
    }
    let mut name = name.trim_start_matches("./");
    if folder {
        if name.is_empty() || name == "." {
            return Ok(PathBuf::new());
        }
        name = name.strip_suffix('/').unwrap_or(name);
    }
    for (depth, part) in name.split('/').enumerate() {
        if depth >= 32 || operations::name_error(part).is_some() {
            return Err(INVALID_PATH);
        }
    }
    Ok(name.into())
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Member {
    pub path: PathBuf,
    pub size: Option<u64>,
}

pub(super) struct Node {
    pub path: PathBuf,
    pub size: Option<u64>,
    pub folded: String,
}

pub(super) struct Archive {
    pub source: PathBuf,
    pub stamp: operations::Stamp,
    pub nodes: Vec<Node>,
    pub entries: Vec<Member>,
    pub bytes: u64,
}

impl Archive {
    pub fn reopen(&self) -> Result<File> {
        let (file, current) = pin(&self.source, false)?;
        if current != self.stamp {
            return Err(CHANGED);
        }
        Ok(file)
    }

    /// Include the descendants of each selected folder. A component
    /// comparison avoids including "src-other" when "src" is selected.
    pub fn choices(&self, selected: Option<&HashSet<PathBuf>>) -> String {
        self.entries
            .iter()
            .map(|entry| {
                if selected.is_none_or(|set| entry.path.ancestors().any(|path| set.contains(path)))
                {
                    '1'
                } else {
                    '0'
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Implicit,
    Folder,
    File(u64),
}

#[derive(Default)]
struct Inventory {
    nodes: BTreeMap<PathBuf, Kind>,
    entries: Vec<Member>,
    bytes: u64,
    names: usize,
}

impl Inventory {
    fn record(&mut self, item: Member) -> Result<()> {
        if self.entries.len() >= MAX_ENTRIES || item.size.unwrap_or(0) > MAX_TOTAL - self.bytes {
            return Err(LARGE);
        }
        self.bytes += item.size.unwrap_or(0);
        if !item.path.as_os_str().is_empty() {
            let kind = item.size.map_or(Kind::Folder, Kind::File);
            if let Some(old) = self.nodes.get_mut(&item.path) {
                if !matches!((*old, kind), (Kind::Implicit, Kind::Folder)) {
                    return Err(INVALID_PATH);
                }
                *old = kind;
            } else {
                self.insert(&item.path, kind)?;
            }
            for dir in item.path.ancestors().skip(1) {
                if dir.as_os_str().is_empty() {
                    break;
                }
                match self.nodes.get(dir) {
                    Some(Kind::File(_)) => return Err(INVALID_PATH),
                    Some(_) => break,
                    None => self.insert(dir, Kind::Implicit)?,
                }
            }
        }
        self.entries.push(item);
        Ok(())
    }

    fn insert(&mut self, path: &Path, kind: Kind) -> Result<()> {
        self.names += path.as_os_str().len();
        if self.names > MAX_NAMES || self.nodes.len() >= MAX_ENTRIES {
            return Err(LARGE);
        }
        self.nodes.insert(path.to_owned(), kind);
        Ok(())
    }

    fn finish(self, source: PathBuf, stamp: operations::Stamp) -> Archive {
        let mut nodes: Vec<_> = self
            .nodes
            .into_iter()
            .map(|(path, kind)| Node {
                size: if let Kind::File(value) = kind {
                    Some(value)
                } else {
                    None
                },
                folded: path.to_string_lossy().to_lowercase(),
                path,
            })
            .collect();
        nodes.sort_by(|a, b| {
            a.size
                .is_some()
                .cmp(&b.size.is_some())
                .then_with(|| a.folded.cmp(&b.folded))
        });
        Archive {
            source,
            stamp,
            nodes,
            entries: self.entries,
            bytes: self.bytes,
        }
    }
}

/// A hostile decoder cannot force an unbounded read or declare a new
/// output after the inventory has been shown. File bytes follow the
/// header only for the explicitly chosen members on pass two.
pub(super) fn frames(
    input: &mut dyn BufRead,
    cancel: &preview::Cancel,
    mut visit: impl FnMut(usize, Member, &mut dyn BufRead) -> Result<()>,
) -> Result<usize> {
    let mut line = Vec::new();
    for i in 0..=MAX_ENTRIES {
        if cancel.stopped() {
            return Err(CANCELLED);
        }
        line.clear();
        input
            .take(HEADER as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| INVALID)?;
        if line.last() != Some(&b'\n') {
            return Err(INVALID);
        }
        match line.as_slice() {
            b"end\n" if input.fill_buf().map_err(|_| INVALID)?.is_empty() => return Ok(i),
            b"large\n" => return Err(LARGE),
            b"encrypted\n" => return Err("Password-protected archives are not supported."),
            b"special\n" => return Err("This archive contains links, devices or sparse files. Only regular files and folders are supported."),
            _ => (),
        }
        if i == MAX_ENTRIES {
            return Err(LARGE);
        }
        let (name, folder, size): (String, bool, u64) =
            serde_json::from_slice(&line).map_err(|_| INVALID)?;
        if folder && size != 0 {
            return Err(INVALID);
        }
        let member = Member {
            path: check_name(&name, folder)?,
            size: (!folder).then_some(size),
        };
        visit(i, member, input)?;
    }
    Err(LARGE)
}

pub(super) fn args<'a>(source: &Path, choices: &'a str) -> [&'a str; 7] {
    let format = if suffix(source) == Some(".zip") {
        "zip"
    } else {
        "tar"
    };
    ["-I", "-B", "-S", "-c", READER, format, choices]
}

pub(super) fn trash(path: &Path) -> bool {
    operations::TrashPaths::load().reserved(path)
}

pub(super) fn pin(path: &Path, directory: bool) -> Result<(File, operations::Stamp)> {
    let unavailable = "Choose a local file or folder outside the Recycle Bin, without links.";
    if trash(path) {
        return Err(unavailable);
    }
    let fd = preview::pin(path).map_err(|_| unavailable)?;
    let meta = fd.metadata().map_err(|_| unavailable)?;
    let correct_kind = if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    };
    if !correct_kind || !preview::filesystem(&fd).is_some_and(preview::local) {
        return Err(unavailable);
    }
    if !directory && meta.len() > MAX_TOTAL {
        return Err("Choose an archive no larger than 2 GiB.");
    }
    Ok((fd, operations::Stamp::new(&meta)))
}

pub(super) fn decode(
    source: &Path,
    stamp: operations::Stamp,
    input: &mut dyn BufRead,
    cancel: &preview::Cancel,
) -> Result<Archive> {
    let mut inventory = Inventory::default();
    frames(input, cancel, |_, entry, _| inventory.record(entry))?;
    Ok(inventory.finish(source.to_owned(), stamp))
}

pub(super) fn inspect(
    source: PathBuf,
    expected: operations::Stamp,
    cancel: &preview::Cancel,
) -> Result<Archive> {
    let (fd, stamp) = pin(&source, false)?;
    if expected != stamp {
        return Err(CHANGED);
    }
    let archive = preview::process::archive(&fd, &args(&source, "-"), cancel, |input| {
        decode(&source, stamp, input, cancel)
    })?;
    archive.reopen()?;
    Ok(archive)
}
