//! A block stores names grouped by parent. Only the block offsets and a
//! small filter per block are resident during a search. Each bit in a word
//! refers to one of 64 blocks. Intersecting words for the query's trigrams
//! skips most of the file without reading any names. Verify every candidate
//! against the full text, since two trigrams can share a filter slot.
use super::query::{fold, Query};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    os::unix::{ffi::OsStrExt, fs::FileExt},
    path::Path,
    sync::{Arc, RwLock},
};

const MAGIC: &[u8; 8] = b"ASTERN01";
const HEADER: u64 = 40;
const SLOTS: usize = 4096;
const BLOCKS: usize = 64;
const ENTRIES: usize = 128;
const MAX_BLOCK: usize = 64 * 1024;
const MAX_GROUPS: usize = 4096;
const TABLE_BYTES: usize = (1 + BLOCKS + SLOTS) * 8;
const MAX_BYTES: u64 = 1024 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid file search index")
}

fn slots(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.as_bytes().windows(3).map(|s| {
        let value = u32::from_le_bytes([s[0], s[1], s[2], 0]);
        (value.wrapping_mul(0x9e3779b1) >> 20) as usize
    })
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Kind {
    File = 1,
    Folder = 2,
}

struct Group {
    start: u64,
    ends: [u64; BLOCKS],
    filters: Box<[u64]>,
}

impl Group {
    fn new(start: u64) -> Self {
        Self {
            start,
            ends: [0; BLOCKS],
            filters: vec![0; SLOTS].into_boxed_slice(),
        }
    }
}

pub(super) struct Index {
    file: File,
    groups: RwLock<Vec<Arc<Group>>>,
    pub started: u64,
}

impl Index {
    pub fn load(mut file: File, key: u64) -> io::Result<(Arc<Self>, u64)> {
        let len = file.metadata()?.len();
        let mut header = [0; HEADER as usize];
        file.read_exact(&mut header)?;
        let number = |at| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
        let (started, count, end) = (number(16), number(24), number(32));
        if &header[..8] != MAGIC
            || number(8) != key
            || !(HEADER..=MAX_BYTES).contains(&end)
            || len < end
            || (len - end) % TABLE_BYTES as u64 != 0
            || len - end > (TABLE_BYTES * MAX_GROUPS) as u64
        {
            return Err(invalid());
        }
        let size = (len - end) as usize / TABLE_BYTES;
        if count > (size * ENTRIES * BLOCKS) as u64 {
            return Err(invalid());
        }
        file.seek(SeekFrom::Start(end))?;
        let mut reader = BufReader::with_capacity(128 * 1024, &file);
        let mut groups = Vec::with_capacity(size);
        let mut row = vec![0; TABLE_BYTES];
        let mut at = HEADER;
        for _ in 0..size {
            reader.read_exact(&mut row)?;
            let mut group = Group::new(at);
            let mut words = row
                .as_chunks::<8>()
                .0
                .iter()
                .map(|v| u64::from_le_bytes(*v));
            if words.next() != Some(at) {
                return Err(invalid());
            }
            for offset in &mut group.ends {
                let next = words.next().unwrap();
                if next < at || next > end || next - at > MAX_BLOCK as u64 {
                    return Err(invalid());
                }
                *offset = next;
                at = next;
            }
            for (slot, word) in group.filters.iter_mut().zip(words) {
                *slot = word;
            }
            groups.push(Arc::new(group));
        }
        if at != end {
            return Err(invalid());
        }
        Ok((
            Arc::new(Self {
                file,
                groups: RwLock::new(groups),
                started,
            }),
            count,
        ))
    }

    pub fn search(&self, query: &mut Query<'_>, cancelled: impl Fn() -> bool) -> io::Result<usize> {
        let groups = self.groups.read().unwrap().clone();
        let mut buf = Vec::new();
        let mut reads = 0;
        // A separator can fall between a parent record and a name.
        let root = query.root().map(|p| fold(&p.to_string_lossy()));
        let needed: Vec<_> = query
            .words
            .iter()
            .flat_map(|w| w.split('/').flat_map(slots))
            .chain(
                query
                    .folder()
                    .and_then(Path::to_str)
                    .into_iter()
                    .flat_map(slots),
            )
            .chain(root.as_deref().into_iter().flat_map(slots))
            .collect();
        for group in groups {
            if cancelled() {
                break;
            }
            let mut mask = u64::MAX;
            for &slot in &needed {
                mask &= group.filters[slot];
                if mask == 0 {
                    break;
                }
            }
            while mask != 0 {
                if cancelled() {
                    return Ok(reads);
                }
                let n = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let start = if n == 0 {
                    group.start
                } else {
                    group.ends[n - 1]
                };
                let len = (group.ends[n] - start) as usize;
                if len == 0 {
                    break;
                }
                buf.resize(len, 0);
                self.file.read_exact_at(&mut buf, start)?;
                decode(&buf, query)?;
                reads += 1;
            }
        }
        Ok(reads)
    }
}

fn take<'a>(bytes: &mut &'a [u8]) -> io::Result<&'a [u8]> {
    let n = bytes.iter().position(|b| *b == 0).ok_or_else(invalid)?;
    let (value, rest) = bytes.split_at(n);
    *bytes = &rest[1..];
    Ok(value)
}

fn decode(mut bytes: &[u8], query: &mut Query<'_>) -> io::Result<()> {
    let mut parent = None;
    while let Some((&tag, rest)) = bytes.split_first() {
        bytes = rest;
        let raw = take(&mut bytes)?;
        let key = if tag & 4 == 0 { raw } else { take(&mut bytes)? };
        let key = std::str::from_utf8(key).map_err(|_| invalid())?;
        let name = OsStr::from_bytes(raw);
        match tag & !4 {
            0 if Path::new(name).is_absolute() => parent = Some((Path::new(name), key)),
            kind @ (1 | 2)
                if !raw.is_empty() && !raw.contains(&b'/') && !matches!(raw, b"." | b"..") =>
            {
                let (folder, label) = parent.ok_or_else(invalid)?;
                query.consider(
                    folder,
                    label,
                    name,
                    key,
                    if kind == 1 { Kind::File } else { Kind::Folder },
                );
            }
            _ => return Err(invalid()),
        }
    }
    Ok(())
}

pub(super) struct Writer {
    pub index: Arc<Index>,
    group: Group,
    n: usize,
    entries: usize,
    bytes: Vec<u8>,
    at: u64,
    parent: std::path::PathBuf,
    pub count: u64,
}

impl Writer {
    pub fn new(file: File, started: u64) -> Self {
        let index = Arc::new(Index {
            file,
            groups: RwLock::default(),
            started,
        });
        Self {
            index,
            group: Group::new(HEADER),
            n: 0,
            entries: 0,
            bytes: Vec::new(),
            at: HEADER,
            parent: Default::default(),
            count: 0,
        }
    }

    fn record(&mut self, tag: u8, raw: &OsStr) {
        let key = fold(&raw.to_string_lossy());
        let separate = key.as_bytes() != raw.as_bytes();
        self.bytes.push(tag | if separate { 4 } else { 0 });
        self.bytes.extend_from_slice(raw.as_bytes());
        self.bytes.push(0);
        if separate {
            self.bytes.extend_from_slice(key.as_bytes());
            self.bytes.push(0);
        }
        let bit = 1u64 << self.n;
        for hash in slots(&key) {
            self.group.filters[hash] |= bit;
        }
    }

    pub fn push(&mut self, dir: &Path, name: &OsStr, kind: Kind) -> io::Result<()> {
        if self.entries == ENTRIES || self.bytes.len() >= MAX_BLOCK / 2 {
            self.flush_block()?;
        }
        if self.parent != dir {
            self.record(0, dir.as_os_str());
            self.parent.clear();
            self.parent.push(dir);
        }
        self.record(kind as u8, name);
        if self.bytes.len() > MAX_BLOCK {
            return Err(invalid());
        }
        self.entries += 1;
        self.count += 1;
        Ok(())
    }

    fn flush_block(&mut self) -> io::Result<()> {
        if self.entries != 0 {
            if self.at + self.bytes.len() as u64 > MAX_BYTES {
                return Err(io::Error::other("File index size limit"));
            }
            self.index.file.write_all_at(&self.bytes, self.at)?;
            self.at += self.bytes.len() as u64;
            self.bytes.clear();
            self.parent.clear();
            self.entries = 0;
            self.group.ends[self.n] = self.at;
            self.n += 1;
        }
        if self.n == BLOCKS {
            self.publish_group()?;
        }
        Ok(())
    }

    // Publish only complete groups, including short groups during the first
    // scan. Readers hold immutable snapshots and never block on disk writes.
    fn publish_group(&mut self) -> io::Result<()> {
        if self.n == 0 {
            return Ok(());
        }
        self.group.ends[self.n..].fill(self.at);
        let group = std::mem::replace(&mut self.group, Group::new(self.at));
        let mut groups = self.index.groups.write().unwrap();
        if groups.len() >= MAX_GROUPS {
            return Err(io::Error::other("File index size limit"));
        }
        groups.push(Arc::new(group));
        self.n = 0;
        Ok(())
    }

    pub fn publish(&mut self) -> io::Result<()> {
        self.flush_block()?;
        self.publish_group()
    }

    pub fn finish(mut self, key: u64) -> io::Result<Arc<Index>> {
        self.publish()?;
        let mut file = &self.index.file;
        file.seek(SeekFrom::Start(self.at))?;
        let mut bytes = Vec::with_capacity(TABLE_BYTES);
        for group in self.index.groups.read().unwrap().iter() {
            bytes.clear();
            for word in std::iter::once(&group.start)
                .chain(&group.ends)
                .chain(group.filters.iter())
            {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            file.write_all(&bytes)?;
        }
        file.seek(SeekFrom::Start(0))?;
        file.write_all(MAGIC)?;
        for value in [key, self.index.started, self.count, self.at] {
            file.write_all(&value.to_le_bytes())?;
        }
        Ok(self.index)
    }
}
