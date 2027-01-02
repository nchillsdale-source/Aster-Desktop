//! One stdio client, at most one outstanding desktop operation. Waiting for
//! the human decision must leave cancellation, pings and discovery responsive.
//! This loop is the only owner of stdout. No reader or writer thread survives
//! a cancelled call, and no GTK/Wayland process is needed on this side.

use super::*;
use crate::mcp::{
    instructions,
    protocol::{Invocation, Protocol},
    tools,
};
use std::{collections::VecDeque, os::fd::RawFd};

// Leave room for a maximum-size request ID plus a batch of guide replies.
// A client that stops reading must never stall a withdrawal or grow the queue
// indefinitely. A healthy, idle connection has no timer.
const MAX_OUTPUT: usize = 2 * MAX_LINE;
const OUTPUT_STALL: Duration = Duration::from_secs(5);

struct Pending {
    job: Invocation,
    stream: UnixStream,
    frame: Frame,
    deadline: Instant,
}

impl Pending {
    /// Only these two operations can finish after a one-shot caller closes
    /// stdin. Any future operation defaults to requiring a live caller.
    fn needs_approval(&self) -> bool {
        !matches!(self.job.name.as_str(), "aster_status" | "aster_workspaces")
    }

    fn open(nested: bool, job: &mut Invocation) -> Result<UnixStream, String> {
        let path = client_endpoint(nested).map_err(|_| DISABLED.to_string())?;
        private_dir(path.parent().unwrap()).map_err(|_| DISABLED.to_string())?;
        metadata(&path).map_err(|_| DISABLED.to_string())?;
        let mut stream = connect(&path).map_err(|_| DISABLED.to_string())?;
        peer(&stream).map_err(|_| "Could not verify the local desktop user.".to_string())?;
        // One short, bounded frame on a fresh nonblocking local socket.
        // Drop the connection on a partial write rather than blocking stdin.
        let call = Call {
            name: job.name.clone(),
            args: job.args.take(),
        };
        send(&mut stream, &call)
            .map_err(|_| "Could not send a bounded local request.".to_string())?;
        Ok(stream)
    }
}

struct Session {
    protocol: Protocol,
    pending: Option<Pending>,
    output: VecDeque<u8>,
    nested: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Also revoke on broken pipes, poll errors and other early exits.
        self.disconnect();
    }
}

impl Session {
    fn disconnect(&mut self) -> Option<Invocation> {
        let pending = self.pending.take()?;
        // Revoke before writing to stdout. If a duplicate descriptor
        // briefly exists, dropping this handle alone can delay the EOF
        // that tells the desktop to remove its approval button.
        let _ = pending.stream.shutdown(std::net::Shutdown::Both);
        Some(pending.job)
    }

    fn consume(&mut self, bytes: &[u8], line: &mut Vec<u8>) -> io::Result<()> {
        for piece in bytes.split_inclusive(|b| *b == b'\n') {
            if let Some(end) = piece.strip_suffix(b"\n") {
                append(line, end);
                self.message(line)?;
                line.clear();
            } else {
                append(line, piece);
            }
        }
        Ok(())
    }

    fn emit(&mut self, reply: Option<Value>) -> io::Result<()> {
        if let Some(reply) = reply {
            let bytes = serde_json::to_vec(&reply).map_err(io::Error::other)?;
            if self.output.len() + bytes.len() + 1 > MAX_OUTPUT {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            // Ordinary request/response pairs have no backlog. Reuse the
            // encoded response instead of copying a guide or tool catalog.
            if self.output.is_empty() {
                self.output = bytes.into();
            } else {
                self.output.extend(bytes);
            }
            self.output.push_back(b'\n');
        }
        Ok(())
    }

    fn flush_ready(&mut self, output: &impl AsRawFd) -> io::Result<bool> {
        let bytes = self.output.as_slices().0;
        let fd = output.as_raw_fd();
        // POLLOUT promises some space, not enough for a whole guide. Write
        // once without stdio buffering, then restore shared descriptor flags
        // before waiting for more input (stdout may also be a terminal).
        // SAFETY: output holds fd live, fcntl takes integer flags, and bytes
        // remains readable until the single write has returned.
        let written = unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
                return Err(io::Error::last_os_error());
            }
            let n = libc::write(fd, bytes.as_ptr().cast(), bytes.len());
            let error = (n < 0).then(io::Error::last_os_error);
            if libc::fcntl(fd, libc::F_SETFL, flags) < 0 {
                return Err(io::Error::last_os_error());
            }
            if let Some(err) = error {
                return match err.kind() {
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock => Ok(false),
                    _ => Err(err),
                };
            }
            n as usize
        };
        if written == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.output.drain(..written);
        Ok(true)
    }

    fn finish(&mut self, answer: Option<Result<String, String>>) -> io::Result<()> {
        if let Some(job) = self.disconnect() {
            self.emit(job.finish(answer))?;
        }
        Ok(())
    }

    fn message(&mut self, line: &[u8]) -> io::Result<()> {
        if line.len() > MAX_LINE {
            return self.emit(Some(serde_json::json!({
                "jsonrpc":"2.0","id":null,
                "error":{"code":-32600,"message":"Request exceeds 1 MiB"}
            })));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        let incoming = self.protocol.decode(line);
        if self
            .pending
            .as_ref()
            .is_some_and(|p| incoming.cancelled.contains(&p.job.id))
        {
            self.finish(None)?;
        }
        let Some(mut job) = incoming.tool else {
            return self.emit(incoming.reply);
        };
        // A March 2025 batch can already contain its own cancellation.
        // Do not create a desktop prompt for a withdrawn action.
        if incoming.cancelled.contains(&job.id) {
            return self.emit(job.finish(None));
        }
        if self.pending.is_some() {
            return self.emit(job.finish(Some(Err("Another desktop request is pending.".into()))));
        }
        match Pending::open(self.nested, &mut job) {
            Err(err) => self.emit(job.finish(Some(Err(err)))),
            Ok(stream) => {
                self.pending = Some(Pending {
                    stream,
                    job,
                    frame: Frame::new(),
                    deadline: Instant::now() + Duration::from_secs(45),
                });
                Ok(())
            }
        }
    }

    fn desktop_reply(&mut self) -> io::Result<()> {
        let Some(pending) = &mut self.pending else {
            return Ok(());
        };
        match pending.frame.read(&mut pending.stream) {
            Ok(Some(reply)) => self.finish(Some(reply)),
            Ok(None) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(_) => self.finish(Some(Err("Aster closed the local connection.".into()))),
        }
    }
}

/// Accumulate one bounded line. Discard excess bytes through the newline so
/// the tail of an oversized request cannot become a second request.
fn append(line: &mut Vec<u8>, bytes: &[u8]) {
    let keep = bytes.len().min(MAX_LINE + 1 - line.len());
    line.extend_from_slice(&bytes[..keep]);
}

fn fd(raw: RawFd, events: libc::c_short) -> libc::pollfd {
    libc::pollfd {
        fd: raw,
        events,
        revents: 0,
    }
}

pub(in crate::mcp) fn serve(
    mut input: impl BufRead + AsRawFd,
    output: impl AsRawFd,
    nested: bool,
) -> io::Result<()> {
    let mut session = Session {
        protocol: Protocol::new(instructions(), tools::catalog()),
        pending: None,
        output: VecDeque::new(),
        nested,
    };
    let mut line = Vec::new();
    let mut eof = false;
    let mut write_deadline = None;
    loop {
        let now = Instant::now();
        let write = if session.output.is_empty() {
            0
        } else {
            if *write_deadline.get_or_insert(now + OUTPUT_STALL) <= now {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            libc::POLLOUT
        };
        let mut desktop = -1;
        if let Some(pending) = &session.pending {
            if eof && pending.needs_approval() {
                session.finish(None)?; // Withdraw now, before draining stdout.
                continue;
            }
            if pending.deadline <= now {
                session.finish(Some(Err("The local request timed out.".into())))?;
                continue;
            }
            desktop = pending.stream.as_raw_fd();
        } else if eof && session.output.is_empty() {
            return Ok(());
        }
        let timeout = session
            .pending
            .iter()
            .map(|p| p.deadline)
            .chain(write_deadline)
            .min()
            .map_or(-1, |until| (until - now).as_millis().max(1) as i32);
        // poll reports pipe errors even with events=0. A dead stdout reader
        // means the client has left. A negative fd disables an unused slot.
        let mut fds = [
            fd(if eof { -1 } else { input.as_raw_fd() }, libc::POLLIN),
            fd(output.as_raw_fd(), write),
            fd(desktop, libc::POLLIN),
        ];
        // SAFETY: every fd belongs to a live owner above or is the ignored
        // value -1. poll writes only to these three initialized entries.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, timeout) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if fds[1].revents & (libc::POLLERR | libc::POLLNVAL | libc::POLLHUP) != 0
            || fds[0].revents & (libc::POLLERR | libc::POLLNVAL) != 0
        {
            return Ok(());
        }
        if fds[0].revents != 0 {
            // Consume *all* bytes returned by fill_buf. A partial line must
            // never block the next poll, and a prefetched cancellation must
            // not wait in the buffer until further bytes arrive.
            let bytes = input.fill_buf()?;
            let n = bytes.len();
            if n == 0 {
                eof = true;
                if !line.is_empty() {
                    session.message(&line)?;
                }
                continue;
            }
            session.consume(bytes, &mut line)?;
            input.consume(n);
        }
        if fds[2].revents != 0 {
            session.desktop_reply()?;
        }
        if fds[1].revents & libc::POLLOUT != 0 && session.flush_ready(&output)? {
            write_deadline = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Session {
        Session {
            protocol: Protocol::new(String::new(), tools::catalog()),
            pending: None,
            output: VecDeque::new(),
            nested: false,
        }
    }

    fn approval() -> (Session, UnixStream) {
        let mut session = fixture();
        let job = session
            .protocol
            .decode(
                br#"{
            "jsonrpc":"2.0","id":7,"method":"tools/call",
            "params":{"name":"aster_set_panel","arguments":{"setting":"dock"},"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":{}
            }}
        }"#,
            )
            .tool
            .unwrap();
        let (stream, desktop) = UnixStream::pair().unwrap();
        desktop.set_nonblocking(true).unwrap();
        session.pending = Some(Pending {
            stream,
            job,
            frame: Frame::new(),
            deadline: Instant::now() + Duration::from_secs(45),
        });
        (session, desktop)
    }

    #[test]
    fn closing_a_session_revokes_the_pending_prompt_even_with_another_descriptor() {
        let (session, mut desktop) = approval();
        // A process starting concurrently can briefly hold a duplicate
        // before exec. Cancellation should never depend on its lifetime.
        let _duplicate = session
            .pending
            .as_ref()
            .unwrap()
            .stream
            .try_clone()
            .unwrap();
        drop(session);
        assert_eq!(desktop.read(&mut [0; 1]).unwrap(), 0);
    }

    #[test]
    fn a_full_output_pipe_does_not_hold_an_approval_open() {
        let (mut session, mut desktop) = approval();
        let _duplicate = session
            .pending
            .as_ref()
            .unwrap()
            .stream
            .try_clone()
            .unwrap();
        let (mut reader, writer) = io::pipe().unwrap();
        let payload = Value::String("a".repeat(MAX_LINE));
        session.emit(Some(payload.clone())).unwrap();
        let length = session.output.len();
        assert_eq!(
            session.emit(Some(payload.clone())).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert_eq!(session.output.len(), length);
        // A partial write, then a full pipe. The very next incoming
        // cancellation still closes the socket, before the client reads.
        assert!(session.flush_ready(&writer).unwrap());
        assert!(session.output.len() < length && !session.output.is_empty());
        assert!(!session.flush_ready(&writer).unwrap());
        session
            .message(
                br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#,
            )
            .unwrap();
        assert!(session.pending.is_none());
        assert_eq!(desktop.read(&mut [0; 1]).unwrap(), 0);
        let mut reply = Vec::new();
        while !session.output.is_empty() {
            let mut buf = [0; 8192];
            let n = reader.read(&mut buf).unwrap();
            reply.extend_from_slice(&buf[..n]);
            session.flush_ready(&writer).unwrap();
        }
        drop(writer);
        reader.read_to_end(&mut reply).unwrap();
        assert_eq!(reply.len(), length);
        assert_eq!(serde_json::from_slice::<Value>(&reply).unwrap(), payload);
    }

    #[test]
    fn oversize_input_does_not_inject_a_second_line() {
        let mut session = fixture();
        let ping = b"{\"jsonrpc\":\"2.0\",\"method\":\"ping\",\"id\":1}\n";
        let mut line = vec![b' '; MAX_LINE];
        for piece in ping.chunks(7) {
            session.consume(piece, &mut line).unwrap();
            assert!(line.len() <= MAX_LINE + 1);
        }
        assert!(line.is_empty());
        session.consume(ping, &mut line).unwrap();
        let replies = serde_json::Deserializer::from_slice(session.output.make_contiguous())
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["error"]["code"], -32600);
        assert_eq!(replies[1]["id"], 1);
        assert!(replies[1]["result"].is_object());
    }
}
