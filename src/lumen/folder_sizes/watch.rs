//! One nonblocking inotify queue for the entire Lumen process. A directory
//! event covers its immediate children, not deeper descendants. Install each
//! watch before reading that directory, on the *pinned* object used by Walk.
//! Keep only numeric watch IDs. Never parse, log or persist event names.
use std::{
    collections::HashSet,
    ffi::CString,
    fs::File,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

const MASK: u32 = libc::IN_MODIFY
    | libc::IN_ATTRIB
    | libc::IN_CLOSE_WRITE
    | libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF;

pub(super) fn open() -> Option<OwnedFd> {
    // SAFETY: No pointers. A successful syscall returns a new owned FD.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
}

pub(super) fn add(queue: &OwnedFd, pin: &File, directory: bool) -> Option<i32> {
    let path = CString::new(format!("/proc/self/fd/{}", pin.as_raw_fd())).ok()?;
    let mask = MASK | if directory { libc::IN_ONLYDIR } else { 0 };
    // SAFETY: Both descriptors and the terminated path remain live. The
    // proc link points to our O_PATH descriptor, not a user-supplied link.
    let id = unsafe { libc::inotify_add_watch(queue.as_raw_fd(), path.as_ptr(), mask) };
    (id >= 0).then_some(id)
}

pub(super) fn remove(queue: &OwnedFd, id: i32) {
    // SAFETY: IDs belong to this queue. Already removed on unmount is OK.
    unsafe { libc::inotify_rm_watch(queue.as_raw_fd(), id) };
}

fn decode(mut bytes: &[u8], changed: &mut HashSet<i32>) -> Option<()> {
    const HEADER: usize = size_of::<libc::inotify_event>();
    while !bytes.is_empty() {
        let header = bytes.get(..HEADER)?;
        // SAFETY: inotify_event has a fixed integer header followed by
        // len bytes of padding/name. The buffer need not be aligned.
        let event = unsafe {
            header
                .as_ptr()
                .cast::<libc::inotify_event>()
                .read_unaligned()
        };
        if event.wd < 0 || event.mask & libc::IN_Q_OVERFLOW != 0 {
            return None;
        }
        // Includes automatic IN_IGNORED and IN_UNMOUNT. An explicit
        // removal has no remaining owners and is therefore a no-op.
        changed.insert(event.wd);
        bytes = bytes.get(HEADER + event.len as usize..)?;
    }
    Some(())
}

/// A missing event would make every total suspect. Bound GTK work even
/// under a flood and fall back to a fresh queue instead of trusting it.
pub(super) fn drain(queue: &OwnedFd) -> Option<HashSet<i32>> {
    let mut changed = HashSet::new();
    let mut bytes = [0u8; 16 * 1024];
    for _ in 0..64 {
        // SAFETY: bytes is writable for the exact size provided.
        let n = unsafe { libc::read(queue.as_raw_fd(), bytes.as_mut_ptr().cast(), bytes.len()) };
        if n < 0 {
            match io::Error::last_os_error().kind() {
                io::ErrorKind::WouldBlock => return Some(changed),
                io::ErrorKind::Interrupted => continue,
                _ => return None,
            }
        }
        if n == 0 {
            return None;
        }
        decode(&bytes[..n as usize], &mut changed)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_overflow_and_truncated_event_streams() {
        let record = |id: i32, mask: u32, length: u32| {
            [
                id.to_ne_bytes(),
                mask.to_ne_bytes(),
                0u32.to_ne_bytes(),
                length.to_ne_bytes(),
            ]
            .concat()
        };
        let mut ids = HashSet::new();
        let event = record(9, libc::IN_MOVE_SELF, 0);
        assert_eq!(decode(&event, &mut ids), Some(()));
        assert_eq!(ids, HashSet::from([9]));
        assert!(decode(&event[..event.len() - 1], &mut ids).is_none());
        assert!(decode(&record(7, libc::IN_CREATE, 16), &mut ids).is_none());
        assert!(decode(&record(-1, libc::IN_Q_OVERFLOW, 0), &mut ids).is_none());
        assert!(decode(&record(2, libc::IN_Q_OVERFLOW, 0), &mut ids).is_none());
    }
}
