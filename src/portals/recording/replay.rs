//! An encoded, rolling replay buffer. FFmpeg writes an unseekable Matroska
//! stream in memory. Keep only recent compressed packets, then remux from a
//! real keyframe on explicit Save. No frames or audio ever go to a scratch
//! file and no destination is created while buffering or reviewing a replay.
use super::{
    check,
    encoder::{self, Process},
    output::Output,
    Backend, FAILED, FFMPEG,
};
use std::{
    collections::VecDeque,
    io::{Cursor, Read},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::{Path, PathBuf},
    process::{ChildStdout, Command, Stdio},
    sync::atomic::AtomicBool,
    thread,
    time::Duration,
};

const LIMIT: usize = 64 * 1024 * 1024;
const MAX_CLUSTER: usize = 16 * 1024 * 1024;
const MAX_HEADER: usize = 128 * 1024;
const SEGMENT: u32 = 0x18538067;
const CLUSTER: u32 = 0x1f43b675;
const SIMPLE: u32 = 0xa3;
const GROUP: u32 = 0xa0;
const UNAVAILABLE: &str =
    "Replay unavailable. Try a smaller area, lower quality or a regular recording.";

type Result<T> = std::result::Result<T, &'static str>;
pub(super) type Collector = thread::JoinHandle<Result<Clip>>;

pub(super) fn collect(pipe: ChildStdout, limit: u32, backend: Backend) -> Result<Collector> {
    thread::Builder::new()
        .name("aster-studio-replay".into())
        .spawn(move || read(std::io::BufReader::new(pipe), limit, backend))
        .map_err(|_| UNAVAILABLE)
}

#[derive(Debug)]
struct Packet {
    id: u32,
    at: u64,
    video: bool,
    key: bool,
    bytes: Vec<u8>,
}

impl Packet {
    fn footprint(&self) -> usize {
        self.bytes.capacity() + std::mem::size_of::<Self>()
    }
}

#[derive(Debug)]
pub(in crate::portals) struct Clip {
    header: Vec<u8>,
    packets: VecDeque<Packet>,
    duration_ms: u64,
    latest_ms: u64,
    bytes: usize,
    backend: Backend,
}

impl Clip {
    fn push(&mut self, packet: Packet, limit: usize) {
        // Interleaving between tracks can produce slightly out-of-order
        // timestamps. Never move the rolling window backwards.
        self.latest_ms = self.latest_ms.max(packet.at);
        let cutoff = self.latest_ms.saturating_sub(self.duration_ms);
        if packet.at < cutoff {
            return;
        }
        self.bytes += packet.footprint();
        self.packets.push_back(packet);
        while self.bytes > limit || self.packets.front().is_some_and(|p| p.at < cutoff) {
            self.pop();
        }
    }

    fn pop(&mut self) {
        if let Some(packet) = self.packets.pop_front() {
            self.bytes -= packet.footprint();
        }
    }

    fn ready(mut self) -> Result<Self> {
        let cutoff = self.latest_ms.saturating_sub(self.duration_ms);
        self.packets.retain(|packet| packet.at >= cutoff);
        self.bytes = self.packets.iter().map(Packet::footprint).sum();
        // Remove any undecodable leading frames without throwing away
        // the beginning of the original audio on short, unwrapped clips.
        let first_key = self
            .packets
            .iter()
            .position(|p| p.video && p.key)
            .ok_or(UNAVAILABLE)?;
        if self.packets.iter().take(first_key).any(|p| p.video) {
            for _ in 0..first_key {
                self.pop();
            }
        }
        Ok(self)
    }

    pub(in crate::portals) fn length(&self) -> Duration {
        Duration::from_millis(
            self.packets
                .front()
                .map_or(0, |start| self.latest_ms.saturating_sub(start.at)),
        )
    }

    // Remux directly from the review's packets. A failed write must leave
    // them intact for another attempt, without copying the entire buffer.
    pub(in crate::portals) fn save(&self, folder: &Path, discard: &AtomicBool) -> Result<PathBuf> {
        check(discard)?;
        let output = Output::new(folder)?;
        let (mut input, reader) = UnixStream::pair().map_err(|_| FAILED)?;
        input
            .set_write_timeout(Some(Duration::from_millis(40)))
            .map_err(|_| FAILED)?;
        let mut command = Command::new(FFMPEG);
        command
            .env_clear()
            .current_dir("/")
            .stdin(OwnedFd::from(reader))
            .stdout(output.writer()?)
            .stderr(Stdio::null())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
            ])
            .args([
                "-protocol_whitelist",
                "pipe",
                "-f",
                "matroska",
                "-i",
                "pipe:0",
            ])
            .args([
                "-map",
                "0",
                "-map_metadata",
                "-1",
                "-c",
                "copy",
                "-f",
                self.backend.container(),
                "-fd",
                "1",
                "fd:",
            ]);
        let mut mux = Process(command.spawn().map_err(|_| FAILED)?);
        encoder::send(&mut input, &self.header, discard)?;
        let start = self.packets.front().ok_or(UNAVAILABLE)?.at;
        // Each block now uses timecode 0 relative to its own cluster. The
        // original ordering and AV offsets are preserved without reencoding.
        let mut record = Vec::with_capacity(64);
        let mut prefix = Vec::with_capacity(64);
        for packet in &self.packets {
            record.clear();
            prefix.clear();
            encoder::field(
                &mut record,
                0xe7,
                &packet.at.saturating_sub(start).to_be_bytes(),
            );
            encoder::prefix(&mut record, packet.id, packet.bytes.len());
            encoder::prefix(&mut prefix, CLUSTER, record.len() + packet.bytes.len());
            prefix.extend_from_slice(&record);
            encoder::send(&mut input, &prefix, discard)?;
            encoder::send(&mut input, &packet.bytes, discard)?;
        }
        drop(input);
        mux.finish(discard)?;
        output.publish_as_clip(discard, "Replay", self.backend.extension())
    }
}

// Parse exactly the subset produced by the fixed FFmpeg muxer above. Do not
// scan for signatures in compressed bytes. Length-prefix framing bounds each
// allocation independently, and this reader never opens user media.
fn number(reader: &mut impl Read, id: bool) -> Result<Option<u64>> {
    let mut byte = [0u8; 1];
    if reader.read(&mut byte).map_err(|_| UNAVAILABLE)? == 0 {
        return Ok(None);
    }
    let extra = byte[0].leading_zeros();
    if extra >= 8 || (id && extra >= 4) {
        return Err(UNAVAILABLE);
    }
    let mut value = u64::from(if id {
        byte[0]
    } else {
        byte[0] & (0x7f >> extra)
    });
    for _ in 0..extra {
        reader.read_exact(&mut byte).map_err(|_| UNAVAILABLE)?;
        value = (value << 8) | u64::from(byte[0]);
    }
    Ok(Some(value))
}

fn element(reader: &mut impl Read) -> Result<Option<(u32, usize)>> {
    let Some(id) = number(reader, true)? else {
        return Ok(None);
    };
    let size = number(reader, false)?.ok_or(UNAVAILABLE)?;
    Ok(Some((
        id as u32,
        usize::try_from(size).map_err(|_| UNAVAILABLE)?,
    )))
}

fn children(data: &[u8], mut visit: impl FnMut(u32, &[u8], usize) -> Result<()>) -> Result<()> {
    let mut cursor = Cursor::new(data);
    while let Some((id, len)) = element(&mut cursor)? {
        let start = cursor.position() as usize;
        let end = start.checked_add(len).ok_or(UNAVAILABLE)?;
        visit(id, data.get(start..end).ok_or(UNAVAILABLE)?, start)?;
        cursor.set_position(end as u64);
    }
    Ok(())
}

fn packet(id: u32, data: &[u8], time: u64) -> Result<Packet> {
    let mut key = true;
    let mut offset = None;
    if id == GROUP {
        children(data, |kind, child, index| {
            match kind {
                0xfb => key = false, // ReferenceBlock
                0xa1 if child.len() >= 4 => offset = Some(index),
                _ => (),
            }
            Ok(())
        })?;
    } else {
        offset = Some(0);
        key = data.get(3).ok_or(UNAVAILABLE)? & 0x80 != 0;
    }
    let offset = offset.ok_or(UNAVAILABLE)?;
    let field = data.get(offset..offset + 4).ok_or(UNAVAILABLE)?;
    let video = match field[0] {
        0x81 => true, // always map video first
        0x82 => false,
        _ => return Err(UNAVAILABLE),
    };
    let relative = i16::from_be_bytes([field[1], field[2]]);
    let at = time
        .checked_add_signed(i64::from(relative))
        .ok_or(UNAVAILABLE)?;
    let mut bytes = data.to_vec();
    bytes[offset + 1..offset + 3].fill(0);
    Ok(Packet {
        id,
        at,
        video,
        key,
        bytes,
    })
}

fn read(mut reader: impl Read, limit: u32, backend: Backend) -> Result<Clip> {
    let mut clip = Clip {
        header: Vec::new(),
        packets: VecDeque::new(),
        bytes: 0,
        latest_ms: 0,
        duration_ms: u64::from(limit) * 1000,
        backend,
    };
    let mut segment = false;
    while let Some((id, len)) = element(&mut reader)? {
        if id == SEGMENT && !segment {
            clip.header
                .extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]);
            segment = true;
            continue;
        }
        if len > MAX_CLUSTER || (id != CLUSTER && len > MAX_HEADER) {
            return Err(UNAVAILABLE);
        }
        let mut buf = vec![0; len];
        reader.read_exact(&mut buf).map_err(|_| UNAVAILABLE)?;
        match id {
            // Preserve EBML, Info and Tracks. Stale seek tables and padding
            // refer to bytes that no longer exist in the rolling window.
            0x1a45dfa3 | 0x1549a966 | 0x1654ae6b => {
                if clip.header.len() + len > MAX_HEADER {
                    return Err(UNAVAILABLE);
                }
                encoder::field(&mut clip.header, id, &buf);
            }
            CLUSTER if segment => {
                let mut time = None;
                children(&buf, |kind, child, _| {
                    match kind {
                        0xe7 if (1..=8).contains(&child.len()) => {
                            time = Some(child.iter().fold(0u64, |n, b| n << 8 | u64::from(*b)));
                        }
                        SIMPLE | GROUP => clip.push(
                            packet(kind, child, time.ok_or(UNAVAILABLE)?)?,
                            LIMIT - MAX_HEADER,
                        ),
                        _ => (),
                    }
                    Ok(())
                })?;
            }
            _ => (),
        }
    }
    clip.ready()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_malformed_lengths_tracks_and_partial_streams() {
        for malformed in [
            &[][..],
            &[0u8],
            &[0x81, 0xff],
            &[0x81, 0x02, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        ] {
            assert!(read(malformed, 10, Backend::Software).is_err());
        }
        for body in [&[][..], &[0x83, 0, 0, 0], &[0x81, 0xff, 0xf0, 0]] {
            assert!(packet(SIMPLE, body, 0).is_err());
        }
        let item = packet(SIMPLE, &[0x81, 0xff, 0xf0, 0x80, 33], 60).unwrap();
        assert_eq!(item.at, 44);
        assert_eq!(item.bytes, [0x81, 0, 0, 0x80, 33]);
    }

    #[test]
    fn rolling_window_discards_old_packets_and_waits_for_a_keyframe() {
        let mut clip = Clip {
            header: vec![],
            packets: VecDeque::new(),
            duration_ms: 10_000,
            latest_ms: 0,
            bytes: 0,
            backend: Backend::Software,
        };
        for at in (0..=15_500).step_by(100) {
            clip.push(
                Packet {
                    id: SIMPLE,
                    at,
                    video: true,
                    key: at % 1000 == 0,
                    bytes: vec![0; 42],
                },
                LIMIT,
            );
        }
        let clip = clip.ready().unwrap();
        assert_eq!(clip.packets.front().unwrap().at, 6000);
        assert_eq!(clip.length().as_millis(), 9500);
        assert_eq!(
            clip.bytes,
            clip.packets.len() * (42 + std::mem::size_of::<Packet>())
        );
    }

    #[test]
    fn memory_limit_and_late_packets_cannot_restore_stale_audio() {
        let mut clip = Clip {
            header: vec![],
            packets: VecDeque::new(),
            duration_ms: 10_000,
            latest_ms: 0,
            bytes: 0,
            backend: Backend::Software,
        };
        let limit = 3 * (64 + std::mem::size_of::<Packet>());
        for at in [0, 500, 1000, 2000, 1500, 12000, 300, 11990] {
            clip.push(
                Packet {
                    id: SIMPLE,
                    at,
                    video: at % 1000 == 0,
                    key: true,
                    bytes: vec![0; 64],
                },
                limit,
            );
            assert!(clip.bytes <= limit);
        }
        let clip = clip.ready().unwrap();
        assert_eq!(clip.latest_ms, 12000);
        assert!(clip.packets.iter().all(|p| p.at >= 2000));
        assert!(clip.length().as_millis() <= 10_000);
        assert!(clip.bytes <= limit);
    }
}
