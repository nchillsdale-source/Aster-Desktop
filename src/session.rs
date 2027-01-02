//! The login session is opt-in. A window running on Plasma and a private
//! winit compositor must never register services on the user's other desktop
//! or assume they own the seat. The display manager starts a separate
//! supervisor which verifies logind before it starts aster-comp.
//!
//! This is *mode selection*, not a privilege boundary. Device, account and
//! power decisions still belong to logind, polkit and their system services.

pub(crate) mod lock_screen;
pub(crate) mod peers;
pub(crate) mod power;
use gio::prelude::*;
use std::{
    env, fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
    sync::OnceLock,
};

/// A display manager may start another login while logind keeps this
/// user's runtime directory alive. An unclean exit can leave a socket
/// pathname without a listener. Only a conclusive refusal or disappearance
/// is safe to ignore. Never delete sockets or wait behind a full backlog.
pub(crate) fn stale_display(path: &Path) -> bool {
    connect_local(path).is_err_and(|error| {
        error.matches(gio::IOErrorEnum::ConnectionRefused)
            || error.matches(gio::IOErrorEnum::NotFound)
    })
}

fn connect_local(path: &Path) -> Result<(), glib::Error> {
    let socket = gio::Socket::new(
        gio::SocketFamily::Unix,
        gio::SocketType::Stream,
        gio::SocketProtocol::Default,
    )?;
    socket.set_blocking(false);
    let addr = gio::UnixSocketAddress::new(path);
    gio::prelude::SocketExt::connect(&socket, &addr, gio::Cancellable::NONE)
}

/// DISPLAY can outlive XWayland. Only the supervisor's local display
/// syntax is accepted. Never block the Settings thread on a full backlog.
fn local_x11_live(display: &str, directory: &Path) -> bool {
    let Some(number) = display.strip_prefix(':').filter(|value| {
        !value.is_empty() && value.len() <= 10 && value.bytes().all(|c| c.is_ascii_digit())
    }) else {
        return false;
    };
    let path = directory.join(format!("X{number}"));
    fs::symlink_metadata(&path)
        .is_ok_and(|meta| meta.file_type().is_socket() && meta.uid() == unsafe { libc::geteuid() })
        && connect_local(&path).is_ok()
}

pub(crate) fn xwayland_live() -> bool {
    env::var("DISPLAY").is_ok_and(|display| local_x11_live(&display, Path::new("/tmp/.X11-unix")))
}

fn display_name(name: &str) -> bool {
    name.strip_prefix("wayland-").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.len() <= 10 && suffix.bytes().all(|c| c.is_ascii_digit())
    })
}

/// Validate once per shell, before offering session services. Never fall
/// back to the first Wayland socket or the default D-Bus address. An
/// inherited WAYLAND_SOCKET would override the checked WAYLAND_DISPLAY.
fn verified_bus() -> Option<String> {
    let equals = |key, value| env::var(key).as_deref() == Ok(value);
    if !equals("ASTER_LOGIN_SESSION", "1")
        || !equals("ASTER_NESTED", "1")
        || !equals("COSMIC_BACKEND", "kms")
        || !equals("XDG_SESSION_TYPE", "wayland")
        || !equals("XDG_CURRENT_DESKTOP", "Aster")
        || [
            "ASTER_HOST_RUNTIME_DIR",
            "ASTER_PRIVATE_BUS",
            "ASTER_TEST_MODE",
            "WAYLAND_SOCKET",
        ]
        .iter()
        .any(|k| env::var_os(k).is_some())
    {
        return None;
    }
    // SAFETY: geteuid takes no arguments and returns this process's UID.
    let uid = unsafe { libc::geteuid() };
    let runtime = format!("/run/user/{uid}");
    let bus = format!("unix:path={runtime}/bus");
    let directory = fs::symlink_metadata(&runtime).ok()?;
    let display = env::var("WAYLAND_DISPLAY").ok()?;
    let compositor = env::var("ASTER_COMPOSITOR_PID").ok()?.parse::<i32>().ok()?;
    if uid == 0
        || !equals("XDG_RUNTIME_DIR", &runtime)
        || !equals("DBUS_SESSION_BUS_ADDRESS", &bus)
        || !directory.is_dir()
        || directory.uid() != uid
        || directory.mode() & 0o777 != 0o700
        || compositor < 2
        || !display_name(&display)
    {
        return None;
    }
    for name in ["bus", &display] {
        let socket = fs::symlink_metadata(Path::new(&runtime).join(name)).ok()?;
        if !socket.file_type().is_socket() || socket.uid() != uid {
            return None;
        }
    }
    // Nonblocking so a stalled compositor cannot hang login. A socket with
    // a plausible name is insufficient. Check the kernel's credentials and
    // match the exact process the supervisor just started.
    let client = gio::Socket::new(
        gio::SocketFamily::Unix,
        gio::SocketType::Stream,
        gio::SocketProtocol::Default,
    )
    .ok()?;
    client.set_blocking(false);
    let address = gio::UnixSocketAddress::new(&Path::new(&runtime).join(display));
    SocketExt::connect(&client, &address, gio::Cancellable::NONE).ok()?;
    let peer = client.credentials().ok()?;
    if peer.unix_user().ok()? != uid || peer.unix_pid().ok()? != compositor {
        return None;
    }
    let executable = fs::read_link(format!("/proc/{compositor}/exe")).ok()?;
    (executable == Path::new("/usr/bin/aster-comp")).then_some(bus)
}

pub(crate) fn bus() -> Option<&'static str> {
    static BUS: OnceLock<Option<String>> = OnceLock::new();
    BUS.get_or_init(verified_bus).as_deref()
}

pub(crate) fn standalone() -> bool {
    bus().is_some()
}

/// The GTK layer-shell path is common to both compositor modes. Only winit
/// needs the extra MCP endpoint outside the inner private runtime directory.
pub(crate) fn preview_bus(layered: bool) -> bool {
    layered && !standalone()
}

/// Store minutes for the preferences UI, return seconds to swayidle. A
/// malformed or out-of-range value must never silently disable auto-lock.
pub(crate) const IDLE_MINUTES: [u32; 8] = [0, 1, 2, 5, 10, 15, 30, 60];

pub(crate) fn idle_minutes() -> u32 {
    profile_idle(&crate::config::directory())
}

fn profile_idle(root: &Path) -> u32 {
    crate::config::ProfileDir::open(root, 0, false)
        .ok()
        .and_then(|profile| read_idle(&profile.path().join("idle.json")))
        .unwrap_or(10)
}

/// The watcher must still start if a damaged profile contains a pipe or
/// an oversized file in place of the one integer written by Settings.
fn read_idle(path: &Path) -> Option<u32> {
    crate::config::read_limited::<u32>(path, 64)
        .ok()
        .filter(|v| IDLE_MINUTES.contains(v))
}

/// Read only two independent flags at boot. Do not parse workspaces,
/// launchers, wallpaper or widget data on a recovery path. A missing or
/// malformed opt-in can never start an X server.
pub(crate) fn startup_mode() -> &'static str {
    startup_mode_at(&crate::config::directory())
}

fn startup_mode_at(root: &Path) -> &'static str {
    use std::os::fd::AsRawFd;
    // GTK forwards a second invocation to the active shell. Opening e.g.
    // Settings there is not a restart and must leave "safe once" armed.
    // Keep the profile lock until the read/clear pair has completed.
    let profile = match crate::lock_profile(root) {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return "wayland",
        Err(_) => {
            eprintln!("Aster could not lock the settings folder. Starting in Safe Mode.");
            return "safe";
        }
    };
    // Bind both reads and the one-shot update to the locked directory,
    // even if the user's XDG path changes during login.
    let root = std::path::PathBuf::from(format!("/proc/self/fd/{}", profile.as_raw_fd()));
    let enabled =
        |name: &str| crate::config::read_limited::<bool>(&root.join(name), 64).unwrap_or(false);
    if enabled("safe-start.json") {
        if crate::config::write(&root.join("safe-start.json"), &false).is_err() {
            eprintln!("Aster could not clear the safe mode flag. Check profile permissions.");
        }
        "safe"
    } else if enabled("xwayland.json") {
        "xwayland"
    } else {
        "wayland"
    }
}

pub(crate) fn safe_mode() -> bool {
    env::var("ASTER_SAFE_MODE").as_deref() == Ok("1")
}

pub(crate) fn recovery() -> bool {
    safe_mode() || (standalone() && env::var("ASTER_RECOVERY").as_deref() == Ok("1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_flags_require_a_trusted_exclusive_profile() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let x11 = root.join("xwayland.json");
        let safe = root.join("safe-start.json");
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        crate::config::write(&x11, &true).unwrap();
        // Older settings may be readable by others, but must be owner-writable only.
        fs::set_permissions(&x11, fs::Permissions::from_mode(0o644)).unwrap();
        crate::config::write(&safe, &true).unwrap();
        crate::config::write(&root.join("idle.json"), &0).unwrap();
        let busy = crate::lock_profile(root).unwrap();
        assert_eq!(startup_mode_at(root), "wayland");
        assert_eq!(fs::read(&safe).unwrap(), b"true\n");
        drop(busy);
        fs::set_permissions(root, fs::Permissions::from_mode(0o770)).unwrap();
        assert_eq!(startup_mode_at(root), "safe");
        assert_eq!(fs::read(&safe).unwrap(), b"true\n");
        assert_eq!(profile_idle(root), 10);
        fs::remove_file(&safe).unwrap();
        assert_eq!(startup_mode_at(root), "safe");
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(profile_idle(root), 0);
        assert_eq!(startup_mode_at(root), "xwayland");
        crate::config::write(&safe, &true).unwrap();
        assert_eq!(startup_mode_at(root), "safe");
        assert_eq!(fs::read(&safe).unwrap(), b"false\n");
        assert_eq!(startup_mode_at(root), "xwayland");
        fs::set_permissions(&x11, fs::Permissions::from_mode(0o664)).unwrap();
        assert_eq!(startup_mode_at(root), "wayland");
    }

    // A sibling test can fork while a listener is open. Until that child
    // execs, even a close-on-exec descriptor keeps the socket listening.
    // Wait for the kernel to report the refusal in this test process only.
    fn close_test_listener(path: &Path, listener: std::os::unix::net::UnixListener) {
        drop(listener);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while !stale_display(path) {
            assert!(
                std::time::Instant::now() < deadline,
                "listener still active"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(path.exists());
    }

    #[test]
    fn xwayland_needs_a_live_owned_local_listener() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("X17");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let live = |value| local_x11_live(value, tmp.path());
        assert!(live(":17"));
        for invalid in [
            "",
            ":",
            "17",
            ":17.0",
            ":17/../X17",
            "localhost:17",
            ":99999999999",
        ] {
            assert!(!live(invalid));
        }
        std::os::unix::fs::symlink(&path, tmp.path().join("X2")).unwrap();
        assert!(!live(":2"));
        close_test_listener(&path, listener);
        assert!(!live(":17"));
        assert!(path.exists());
    }

    #[test]
    fn a_stale_wayland_socket_is_not_an_active_login() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("wayland-1");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert!(!stale_display(&path));
        close_test_listener(&path, listener);
        assert!(stale_display(&path));
        assert!(path.exists());
        fs::remove_file(&path).unwrap();
        assert!(stale_display(&path));
    }

    #[test]
    fn idle_timer_reads_one_supported_number_and_never_waits_for_a_pipe() {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("idle.json");
        assert_eq!(read_idle(&path), None);
        for minutes in IDLE_MINUTES {
            fs::write(&path, format!("{minutes}\n")).unwrap();
            assert_eq!(read_idle(&path), Some(minutes));
        }
        for invalid in ["", "-1", "0 1", "31", "false", "null"] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(read_idle(&path), None);
        }
        fs::write(&path, format!("{:65}", 0)).unwrap();
        assert_eq!(read_idle(&path), None);
        fs::remove_file(&path).unwrap();
        let other = dir.path().join("other.json");
        fs::write(&other, "0").unwrap();
        std::os::unix::fs::symlink(&other, &path).unwrap();
        assert_eq!(
            read_idle(&path),
            None,
            "a redirected value must not disable locking"
        );
        fs::remove_file(&path).unwrap();
        let fifo = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: the NUL-terminated path lives in this test's temporary directory.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert_eq!(read_idle(&path), None);
    }

    #[test]
    fn wayland_names_are_local_and_numeric() {
        for name in ["wayland-1", "wayland-0", "wayland-10"] {
            assert!(display_name(name));
        }
        for name in [
            "",
            "wayland-",
            "/run/wayland-0",
            "wayland-0/../other",
            "wayland-₁",
            "wayland-1\n",
        ] {
            assert!(!display_name(name));
        }
    }
}
