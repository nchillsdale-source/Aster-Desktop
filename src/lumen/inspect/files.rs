//! Digest only selected regular files or duplicate candidates of equal
//! length. Keep file data on the worker. No output files or subprocesses.
use super::{
    walk::{self, Counts, Node, Root, Tree, UNAVAILABLE},
    Progress, Result,
};
use crate::lumen::{
    operations::{Stamp, TrashPaths},
    preview,
};
use glib::{Checksum, ChecksumType};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::Read,
    path::PathBuf,
};

const REGULAR: &str = "Select a regular file to calculate a checksum.";
const FORMAT: &str = "Checksums are unavailable on this system.";
const CHUNK: usize = 128 * 1024;
pub(super) const READ_LIMIT: u64 = 64 * 1024 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct Selected {
    pub path: PathBuf,
    pub stamp: Stamp,
}
pub(super) struct Sums {
    pub sha256: String,
    pub sha512: String,
    pub bytes: u64,
}
pub(super) struct FileResult {
    pub item: Selected,
    pub result: Result<Sums>,
}

#[derive(Debug)]
pub(super) struct Group {
    pub size: u64,
    pub members: Vec<Selected>,
}
impl Group {
    pub fn repeated(&self) -> u64 {
        self.size
            .saturating_mul(self.members.len().saturating_sub(1) as u64)
    }
}
pub(super) struct Matches {
    pub groups: Vec<Group>,
    pub counts: Counts,
    pub root: PathBuf,
}

/// Pin first, then check type before opening even one byte. A FIFO, device
/// or file that was replaced since the listing must never be read.
fn open(pin: File, expected: Stamp) -> Result<(File, Stamp, u64)> {
    let info = pin.metadata().map_err(|_| UNAVAILABLE)?;
    if !info.is_file() {
        return Err(REGULAR);
    }
    let stamp = Stamp::new(&info);
    if expected != stamp {
        return Err(UNAVAILABLE);
    }
    let reader = preview::reader(&pin).map_err(|_| UNAVAILABLE)?;
    Ok((reader, stamp, info.len()))
}

fn still(file: &File, stamp: Stamp) -> Result<()> {
    if file
        .metadata()
        .is_ok_and(|m| m.is_file() && stamp == Stamp::new(&m))
    {
        Ok(())
    } else {
        Err(UNAVAILABLE)
    }
}

/// Read the original length only. Writers cannot force an unending read
/// by appending data. The caller rechecks the file identity afterwards.
fn hash(
    mut file: File,
    len: u64,
    both: bool,
    buf: &mut [u8],
    progress: &Progress,
) -> Result<(String, String)> {
    let mut first = Checksum::new(ChecksumType::Sha256).ok_or(FORMAT)?;
    let mut other = if both {
        Some(Checksum::new(ChecksumType::Sha512).ok_or(FORMAT)?)
    } else {
        None
    };
    let mut remaining = len;
    while remaining > 0 {
        progress.check()?;
        let n = remaining.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n]).map_err(|_| UNAVAILABLE)?;
        first.update(&buf[..n]);
        if let Some(ref mut second) = other {
            second.update(&buf[..n]);
        }
        remaining -= n as u64;
        progress.read(n as u64);
    }
    let sha256 = first.string().ok_or(FORMAT)?;
    let sha512 = match other {
        Some(sum) => sum.string().ok_or(FORMAT)?,
        None => String::new(),
    };
    Ok((sha256, sha512))
}

pub(super) fn checksums(files: Vec<Selected>, progress: &Progress) -> Result<Vec<FileResult>> {
    if files.is_empty() || files.len() > 400 {
        return Err("Choose up to 400 files.");
    }
    let bin = TrashPaths::load();
    let mut buf = vec![0; CHUNK];
    let mut results = Vec::with_capacity(files.len());
    for (index, item) in files.into_iter().enumerate() {
        progress.check()?;
        progress.visited((index + 1) as u64);
        let result = (|| {
            let (input, stamp, bytes) = open(walk::pin(&item.path, &bin)?, item.stamp)?;
            let (sha256, sha512) = hash(input, bytes, true, &mut buf, progress)?;
            still(&walk::pin(&item.path, &bin)?, stamp)?;
            Ok(Sums {
                sha256,
                sha512,
                bytes,
            })
        })();
        results.push(FileResult { item, result });
    }
    // A file processed early in a batch may have changed while a later
    // one was still being read. Hide stale checksums before publication.
    if results.len() > 1 {
        for file in &mut results {
            progress.check()?;
            if file.result.is_ok()
                && walk::pin(&file.item.path, &bin)
                    .and_then(|pin| still(&pin, file.item.stamp))
                    .is_err()
            {
                file.result = Err(UNAVAILABLE);
            }
        }
    }
    progress.check()?;
    Ok(results)
}

fn candidate(root: &Root, node: &Node) -> Result<File> {
    let (file, _, length) = open(root.entry(&node.path)?, node.stamp)?;
    if node.logical != length {
        return Err(UNAVAILABLE);
    }
    Ok(file)
}

fn check_node(root: &Root, node: &Node) -> Result<()> {
    still(&root.entry(&node.path)?, node.stamp)
}

/// A matching digest narrows the candidates, but only a byte comparison
/// can add a file to a duplicate group. Use independent read offsets.
fn equal(
    root: &Root,
    left: &Node,
    right: &Node,
    buffers: &mut [u8],
    progress: &Progress,
) -> Result<bool> {
    if left.logical != right.logical || left.stamp.id == right.stamp.id {
        return Ok(false);
    }
    let mut a = candidate(root, left)?;
    let mut b = candidate(root, right)?;
    let (one, two) = buffers.split_at_mut(CHUNK);
    let mut remaining = left.logical;
    while remaining > 0 {
        progress.check()?;
        let n = remaining.min(CHUNK as u64) as usize;
        a.read_exact(&mut one[..n]).map_err(|_| UNAVAILABLE)?;
        b.read_exact(&mut two[..n]).map_err(|_| UNAVAILABLE)?;
        progress.read(2 * n as u64);
        if one[..n] != two[..n] {
            return Ok(false);
        }
        remaining -= n as u64;
    }
    check_node(root, left)?;
    check_node(root, right)?;
    Ok(true)
}

pub(super) fn duplicates(
    root: Root,
    tree: Tree,
    progress: &Progress,
    limit: u64,
) -> Result<Matches> {
    let Tree { nodes, mut counts } = tree;
    // Scan small candidates first so a few very large archives do not
    // consume the whole I/O budget before documents can be checked.
    let mut sizes: BTreeMap<u64, Vec<&Node>> = BTreeMap::new();
    for node in &nodes {
        if !node.directory {
            sizes.entry(node.logical).or_default().push(node)
        }
    }
    let mut pending = Vec::new();
    let mut buf = vec![0u8; CHUNK * 2];
    'size: for (size, items) in sizes {
        progress.check()?;
        if items.len() < 2 {
            continue;
        }
        let mut buckets: HashMap<String, Vec<&Node>> = HashMap::new();
        if items.len() == 2 || size == 0 {
            // Equal-size pairs need only one side-by-side pass.
            buckets.insert(String::new(), items);
        } else {
            for node in items {
                progress.check()?;
                if size > limit.saturating_sub(progress.bytes()) {
                    counts.limited = true;
                    break;
                }
                let result = (|| {
                    let file = candidate(&root, node)?;
                    let (key, _) = hash(file, size, false, &mut buf, progress)?;
                    check_node(&root, node)?;
                    Ok::<_, &'static str>(key)
                })();
                match result {
                    Ok(key) => buckets.entry(key).or_default().push(node),
                    Err(FORMAT) => return Err(FORMAT),
                    Err(_) => counts.skipped += 1,
                }
            }
        }
        for peers in buckets.into_values() {
            progress.check()?;
            if peers.len() < 2 {
                continue;
            }
            let first = peers[0];
            let mut same = Vec::new();
            for peer in peers.into_iter().skip(1) {
                progress.check()?;
                if size > limit.saturating_sub(progress.bytes()) / 2 {
                    counts.limited = true;
                    break;
                }
                match equal(&root, first, peer, &mut buf, progress) {
                    Ok(true) => same.push(peer),
                    Ok(false) => (),
                    Err(_) => counts.skipped += 1,
                }
            }
            if !same.is_empty() {
                same.push(first);
                pending.push((size, same));
            }
            if counts.limited && size > limit.saturating_sub(progress.bytes()) / 2 {
                break 'size;
            }
        }
    }
    finish_groups(root, pending, counts, progress)
}

/// A later comparison may take minutes. Discard changed names before
/// reporting a group, even if they matched at the start of the scan.
pub(super) fn finish_groups(
    root: Root,
    pending: Vec<(u64, Vec<&Node>)>,
    mut counts: Counts,
    progress: &Progress,
) -> Result<Matches> {
    let mut groups = Vec::with_capacity(pending.len());
    for (size, peers) in pending {
        let mut members = Vec::new();
        for node in peers {
            progress.check()?;
            if check_node(&root, node).is_ok() {
                members.push(Selected {
                    path: node.path.clone(),
                    stamp: node.stamp,
                });
            } else {
                counts.skipped += 1;
            }
        }
        if members.len() > 1 {
            members.sort_unstable_by(|a, b| a.path.cmp(&b.path));
            groups.push(Group { size, members });
        }
    }
    progress.check()?;
    root.check()?;
    groups.sort_unstable_by(|a, b| {
        b.repeated()
            .cmp(&a.repeated())
            .then_with(|| a.members[0].path.cmp(&b.members[0].path))
    });
    Ok(Matches {
        groups,
        counts,
        root: root.path,
    })
}
