//! Stdio contains JSON-RPC only. The GTK session uses a separate, private
//! AF_UNIX channel with one length-prefixed request per connection. Neither
//! side accepts a hostname, URI, executable path or remote transport.
mod stdio;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, BufRead, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub(super) use stdio::serve;

const LIMIT: usize = 32 * 1024;
const MAX_LINE: usize = 1024 * 1024;
const DISABLED: &str =
    "No local Aster connection. Open Agent Center → Local MCP and enable it for this session.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Call {
    pub name: String,
    pub args: Value,
}

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "A private, user-owned runtime directory is required.",
    )
}

fn uid() -> u32 {
    // SAFETY: geteuid takes no pointers or arguments.
    unsafe { libc::geteuid() }
}

fn private_dir(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !path.is_absolute() || !meta.is_dir() || meta.uid() != uid() || meta.mode() & 0o077 != 0 {
        return Err(denied());
    }
    Ok(())
}

/// The nested launcher has a fresh XDG runtime inside the host's private
/// directory. Only its MCP socket is reachable from a host-side client,
/// and only when the nested user explicitly enables it.
pub(super) fn session_dir(nested: bool) -> io::Result<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(denied)?;
    let host = env::var_os("ASTER_HOST_RUNTIME_DIR").map(PathBuf::from);
    checked_session(runtime, host, nested)
}

fn checked_session(runtime: PathBuf, host: Option<PathBuf>, nested: bool) -> io::Result<PathBuf> {
    // Clients launched through the nested D-Bus may not inherit the
    // shell-only ASTER_NESTED flag. Honor --nested from either environment,
    // provided the outer runtime is the verified direct parent.
    let root = if nested {
        match host {
            Some(host) if runtime.parent() == Some(host.as_path()) => {
                private_dir(&runtime)?;
                host
            }
            _ => runtime,
        }
    } else {
        runtime
    };
    private_dir(&root)?;
    Ok(root)
}

pub(super) fn standard_runtime() -> PathBuf {
    PathBuf::from(format!("/run/user/{}", uid()))
}

pub(super) fn endpoint(nested: bool) -> io::Result<PathBuf> {
    Ok(socket_path(&session_dir(nested)?, nested))
}

/// Some stdio hosts, including Codex, omit XDG_RUNTIME_DIR when launching
/// a helper. Only the client may try the usual per-user Linux directory,
/// and only when the variable is absent. An explicitly set but invalid
/// runtime fails closed. Never search other sessions or create a directory.
fn client_endpoint(nested: bool) -> io::Result<PathBuf> {
    if env::var_os("XDG_RUNTIME_DIR").is_some() {
        return endpoint(nested);
    }
    let root = checked_session(standard_runtime(), None, nested)?;
    Ok(socket_path(&root, nested))
}

fn socket_path(root: &Path, nested: bool) -> PathBuf {
    root.join("aster-desktop").join(if nested {
        "nested.sock"
    } else {
        "desktop.sock"
    })
}

fn metadata(path: &Path) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_socket() || meta.uid() != uid() || meta.mode() & 0o077 != 0 {
        return Err(denied());
    }
    Ok(meta)
}

/// Filesystem modes protect discovery. SO_PEERCRED independently verifies
/// the kernel's credentials on both ends of each connected local socket.
pub(super) fn peer(stream: &UnixStream) -> io::Result<()> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the fd is borrowed for this call and both output pointers
    // address live variables of the exact types expected by SO_PEERCRED.
    let status = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if status != 0 || length as usize != std::mem::size_of::<libc::ucred>() || cred.uid != uid() {
        return Err(denied());
    }
    Ok(())
}

/// A blocking connect to a full AF_UNIX accept queue can hang the GTK
/// enable button and prevent cancellation in the stdio client. Linux local
/// connects finish immediately or return an error on a nonblocking socket.
fn connect(path: &Path) -> io::Result<UnixStream> {
    let bytes = path.as_os_str().as_bytes();
    let mut addr = libc::sockaddr_un {
        sun_family: libc::AF_UNIX as _,
        sun_path: [0; 108],
    };
    if !path.is_absolute() || bytes.len() >= addr.sun_path.len() || bytes.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for (dest, byte) in addr.sun_path.iter_mut().zip(bytes) {
        *dest = *byte as _;
    }
    // SAFETY: socket takes integer arguments. A successful call gives this
    // function sole ownership of a fresh AF_UNIX stream descriptor.
    let fd = unsafe {
        libc::socket(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            0,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd is owned, open and not wrapped by another owner.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    // SAFETY: addr is a fully initialized, NUL-terminated sockaddr_un, kept
    // live for this call. The kernel receives the exact struct size.
    if unsafe {
        libc::connect(
            fd,
            std::ptr::from_ref(&addr).cast(),
            std::mem::size_of_val(&addr) as _,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(stream)
}

pub(super) struct Endpoint {
    path: PathBuf,
    identity: (u64, u64),
}

impl Endpoint {
    pub fn bind(path: PathBuf) -> io::Result<(Self, UnixListener)> {
        let dir = path.parent().ok_or_else(denied)?;
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
        private_dir(dir)?;
        // A single non-following lookup handles both the usual missing
        // endpoint and a stale socket. Never follow an existing symlink.
        let existing = match metadata(&path) {
            Ok(info) => Some(info),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if let Some(old) = existing {
            match connect(&path) {
                Err(err) if err.kind() == io::ErrorKind::ConnectionRefused => {
                    // Recover from an unclean shutdown, but never unlink an
                    // active endpoint, regular file or a newer replacement.
                    let current = metadata(&path)?;
                    if old.dev() != current.dev() || old.ino() != current.ino() {
                        return Err(denied());
                    }
                    fs::remove_file(&path)?;
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "Another Aster session already owns this connection.",
                    ))
                }
            }
        }
        let listener = UnixListener::bind(&path)?;
        let info = fs::symlink_metadata(&path)?;
        let guard = Self {
            path,
            identity: (info.dev(), info.ino()),
        };
        fs::set_permissions(&guard.path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok((guard, listener))
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if metadata(&self.path).is_ok_and(|m| (m.dev(), m.ino()) == self.identity) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn send<T: Serialize>(stream: &mut UnixStream, data: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(data).map_err(io::Error::other)?;
    if bytes.len() > LIMIT {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(&bytes)
}

/// Decode the four-byte size before allocating a payload. One read step
/// consumes at most the remaining header or body. Partial writers therefore
/// cannot block the stdio loop from noticing cancellation or pipe closure.
struct Frame {
    bytes: Vec<u8>,
    used: usize,
}

impl Frame {
    fn new() -> Self {
        Self {
            bytes: vec![0; 4],
            used: 0,
        }
    }

    fn read<T: serde::de::DeserializeOwned>(
        &mut self,
        stream: &mut UnixStream,
    ) -> io::Result<Option<T>> {
        match stream.read(&mut self.bytes[self.used..]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => self.used += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => return Ok(None),
            Err(err) => return Err(err),
        }
        if self.used < self.bytes.len() {
            return Ok(None);
        }
        if self.used == 4 {
            let size = u32::from_be_bytes(self.bytes[..4].try_into().unwrap()) as usize;
            if !(1..=LIMIT).contains(&size) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            self.bytes.resize(size + 4, 0);
            return Ok(None);
        }
        serde_json::from_slice(&self.bytes[4..])
            .map(Some)
            .map_err(io::Error::other)
    }
}

fn receive<T: serde::de::DeserializeOwned>(stream: &mut UnixStream, timeout: u64) -> io::Result<T> {
    // A single overall deadline bounds worker lifetime even if the sender
    // delivers a few bytes just before each read would have timed out.
    let until = Instant::now() + Duration::from_secs(timeout);
    let mut frame = Frame::new();
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        if let Some(value) = frame.read(stream)? {
            return Ok(value);
        }
    }
}

pub(super) fn incoming(mut stream: UnixStream) -> io::Result<(UnixStream, Call)> {
    peer(&stream)?;
    let call = receive(&mut stream, 2)?;
    Ok((stream, call))
}

pub(super) fn respond(mut stream: UnixStream, reply: Result<String, String>) {
    // Never block GTK on a client that has stopped reading its response.
    gio::spawn_blocking(move || {
        let _ = send(&mut stream, &reply);
    });
}

pub(super) fn connected(stream: &UnixStream) -> bool {
    // Requests are single-shot. EOF, a socket error or unexpected extra
    // input invalidates an outstanding approval.
    let mut byte = 0u8;
    // SAFETY: a one-byte buffer is live for the call. MSG_PEEK avoids
    // consuming data and MSG_DONTWAIT keeps this check off the GTK wait path.
    let rc = unsafe {
        libc::recv(
            stream.as_raw_fd(),
            (&mut byte as *mut u8).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    rc < 0 && io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn session_routes_stay_private_and_distinct() {
        let tmp = tempfile::tempdir().unwrap();
        let outer = tmp.path().join("runtime");
        let inner = outer.join("aster.example");
        for path in [&outer, &inner] {
            fs::DirBuilder::new().mode(0o700).create(path).unwrap();
        }
        let resolve = |nested| checked_session(inner.clone(), Some(outer.clone()), nested);
        assert_eq!(resolve(true).unwrap(), outer);
        assert_eq!(resolve(false).unwrap(), inner);
        assert_eq!(
            standard_runtime(),
            PathBuf::from(format!("/run/user/{}", uid()))
        );
        assert_ne!(socket_path(&outer, true), socket_path(&outer, false));
        // A different environment cannot redirect a nested client to an
        // arbitrary ancestor, or override a runtime with open permissions.
        assert_eq!(
            checked_session(inner.clone(), Some(tmp.path().into()), true).unwrap(),
            inner
        );
        fs::set_permissions(&inner, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(resolve(true).is_err() && resolve(false).is_err());
    }

    #[test]
    fn endpoint_owner_permissions_and_teardown() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("private/desktop.sock");
        let (guard, listener) = Endpoint::bind(path.clone()).unwrap();
        assert_eq!(metadata(&path).unwrap().mode() & 0o777, 0o600);
        let client = UnixStream::connect(&path).unwrap();
        let (server, _) = listener.accept().unwrap();
        peer(&client).unwrap();
        peer(&server).unwrap();
        assert!(connected(&server));
        drop(client);
        assert!(!connected(&server));
        assert!(Endpoint::bind(path.clone()).is_err());
        drop(guard);
        assert!(!path.exists());
        fs::write(&path, "unrelated").unwrap();
        assert!(Endpoint::bind(path.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "unrelated");
    }

    #[test]
    fn reclaim_only_a_stale_private_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("private");
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let path = dir.join("desktop.sock");
        // Simulate a process that exited before its endpoint guard ran.
        drop(UnixListener::bind(&path).unwrap());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let (guard, listener) = Endpoint::bind(path.clone()).unwrap();
        let _stream = connect(&path).unwrap();
        assert!(listener.accept().is_ok());
        // A replaced endpoint must survive teardown of its predecessor.
        fs::remove_file(&path).unwrap();
        let _replacement = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        drop(guard);
        assert!(path.exists());
    }

    #[test]
    fn private_socket_refuses_symlinks_or_an_open_directory() {
        let tmp = tempfile::tempdir().unwrap();
        symlink(tmp.path(), tmp.path().join("link")).unwrap();
        assert!(Endpoint::bind(tmp.path().join("link/peer")).is_err());
        let private = tmp.path().join("private");
        fs::DirBuilder::new().mode(0o700).create(&private).unwrap();
        let socket = private.join("peer");
        symlink("missing", &socket).unwrap();
        assert!(
            matches!(Endpoint::bind(socket.clone()), Err(e) if e.kind() == io::ErrorKind::PermissionDenied)
        );
        assert!(socket.is_symlink());
        fs::create_dir(tmp.path().join("public")).unwrap();
        fs::set_permissions(tmp.path().join("public"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(Endpoint::bind(tmp.path().join("public/peer")).is_err());
    }

    #[test]
    fn ipc_frames_are_size_limited_and_roundtrip_utf8() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        send(&mut a, &"✓").unwrap();
        assert_eq!(receive::<String>(&mut b, 1).unwrap(), "✓");
        assert!(send(&mut a, &"x".repeat(LIMIT + 1)).is_err());
        a.write_all(&u32::MAX.to_be_bytes()).unwrap();
        assert!(receive::<String>(&mut b, 1).is_err());
    }
}
