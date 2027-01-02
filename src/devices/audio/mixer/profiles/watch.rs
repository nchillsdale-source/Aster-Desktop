//! A single event subscription instead of polling every app at idle. A
//! device event is only a reason to re-read, never authority to write.
use crate::devices::audio::{command, Running, Tool};
use glib::{ControlFlow, IOCondition, SourceId};
use std::{
    io::{ErrorKind, Read},
    os::fd::AsRawFd,
};

#[derive(Default)]
struct Lines {
    bytes: Vec<u8>,
}

impl Lines {
    fn push(&mut self, chunk: &[u8]) -> bool {
        let mut refresh = false;
        for b in chunk {
            if *b != b'\n' {
                if self.bytes.len() < 128 {
                    self.bytes.push(*b);
                }
                continue;
            }
            if let Ok(line) = std::str::from_utf8(&self.bytes) {
                // pactl runs with LC_ALL=C.UTF-8. Ignore client events from
                // our own short-lived reads, sources, cards and media data.
                refresh |= line.starts_with("Event '")
                    && (line.contains("' on sink-input #") || line.contains("' on sink #"));
            }
            self.bytes.clear();
        }
        refresh
    }
}

pub(super) struct Watch(pub SourceId);

/// The GLib source owns the child and its pipe. Removing it closes both.
/// On disconnect the source removes itself and reports that to its owner.
pub(super) fn start(notify: impl Fn(bool) + 'static) -> Option<Watch> {
    let mut command = command(Tool::Pulse).ok()?;
    let mut child = Running(command.arg("subscribe").spawn().ok()?);
    let mut pipe = child.0.stdout.take()?;
    let fd = pipe.as_raw_fd();
    // SAFETY: This callback exclusively owns the pipe through its lifetime.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return None;
        }
    }
    let mut lines = Lines::default();
    let watch = glib::source::unix_fd_add_local(
        fd,
        IOCondition::IN | IOCondition::ERR | IOCondition::HUP,
        move |_, _| {
            let _keep_alive = &child;
            let mut bytes = [0; 8192];
            match pipe.read(&mut bytes) {
                Ok(0) => (),
                Ok(n) => {
                    if lines.push(&bytes[..n]) {
                        notify(true);
                    }
                    return ControlFlow::Continue;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    return ControlFlow::Continue;
                }
                Err(_) => (),
            }
            notify(false);
            ControlFlow::Break
        },
    );
    Some(Watch(watch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_events_cross_chunks_without_client_feedback_loops() {
        let mut buffer = Lines::default();
        assert!(!buffer.push(b"Event 'new' on client #3\nEvent 'new' on sink-in"));
        assert!(buffer.push(b"put #2\nEvent 'remove' on client #3\n"));
        assert!(!buffer.push(b"Event 'change' on source #5\nEvent 'new' on server #0\n"));
        assert!(buffer.push(b"Event 'change' on sink #9\n"));
        assert!(!buffer.push(&[0xFF; 10000]));
        assert!(buffer.bytes.len() <= 128);
        assert!(buffer.push(b"\nEvent 'remove' on sink #9\n"));
    }
}
