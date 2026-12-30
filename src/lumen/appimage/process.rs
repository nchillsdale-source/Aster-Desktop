//! AppImages are native programs. Start the approved file by descriptor,
//! without a shell, an extracted copy, elevated rights or sandbox switches.
use super::file::Image;
use std::{
    ffi::CString,
    io,
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, process::CommandExt},
    },
    process::{Command, Stdio},
    ptr,
};

// Keep the desktop session, locale and user directories. Never forward
// the whole Lumen environment, including provider keys, loader overrides,
// agent sockets or AppImage runtime flags such as forced extraction.
const DESKTOP: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_MESSAGES",
    "LC_TIME",
    "LC_CTYPE",
    "LC_NUMERIC",
    "LC_MONETARY",
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_DESKTOP",
    "XDG_CONFIG_HOME",
    "XDG_CONFIG_DIRS",
    "XDG_DATA_HOME",
    "XDG_DATA_DIRS",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    "XCURSOR_THEME",
    "XCURSOR_SIZE",
    "GDK_SCALE",
    "GDK_DPI_SCALE",
    "QT_SCALE_FACTOR",
];

fn environment(read: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<CString> {
    let mut env = vec![c"PATH=/usr/local/bin:/usr/bin:/bin".to_owned()];
    for &name in DESKTOP {
        if let Some(value) = read(name) {
            let mut pair = format!("{name}=").into_bytes();
            pair.extend_from_slice(value.as_bytes());
            if let Ok(pair) = CString::new(pair) {
                env.push(pair);
            }
        }
    }
    env
}

const FAILED: &str = "Could not start the AppImage. Check the download and file permissions.";

pub(super) fn start(image: Image, allow_permission: bool) -> Result<u32, &'static str> {
    let name = CString::new(image.path.as_os_str().as_bytes()).map_err(|_| FAILED)?;
    let env = environment(|key| std::env::var_os(key));
    let mut command = Command::new(&image.path);
    command
        .env_clear()
        .current_dir(glib::home_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // Revalidate on the worker immediately before spawning. The file stays
    // pinned until spawn resolves. In particular, execveat never retries an
    // invalid ELF file as a /bin/sh script, unlike execvp.
    let approved = image.authorize(allow_permission)?;
    let fd = approved.file.as_raw_fd();
    // SAFETY: all strings are prepared before fork and live through exec.
    // Only stack storage and system calls are used in the child. The null
    // terminators fit even with every allowed variable and PATH present.
    // close_range sets CLOEXEC without closing the image or spawn error
    // pipe early. Success replaces the process, failure never falls through.
    unsafe {
        command.pre_exec(move || {
            let args = [name.as_ptr().cast_mut(), ptr::null_mut()];
            let mut values = [ptr::null_mut(); DESKTOP.len() + 2];
            for (slot, pair) in values.iter_mut().zip(env.iter()) {
                *slot = pair.as_ptr().cast_mut();
            }
            if libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32) != 0 {
                return Err(io::Error::last_os_error());
            }
            libc::execveat(
                fd,
                c"".as_ptr(),
                args.as_ptr(),
                values.as_ptr(),
                libc::AT_EMPTY_PATH,
            );
            Err(io::Error::last_os_error())
        });
    }
    // GLib installs a child watch on the returned PID and reaps the
    // process, including when the original tab is gone.
    command.spawn().map(|child| child.id()).map_err(|err| match err.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => "The system blocked this AppImage. Check file permissions and whether this drive allows programs to run.",
        Some(libc::ENOEXEC | libc::ENOENT | libc::ELIBBAD) => "Check that this AppImage matches your processor and has the required runtime libraries.",
        Some(libc::ETXTBSY) => "This AppImage is being written. Wait for the download to finish and try again.",
        _ => FAILED,
    })
}

#[test]
fn desktop_environment_excludes_keys_and_runtime_overrides() {
    let entries = environment(|key| match key {
        "WAYLAND_DISPLAY" => Some("wayland-test".into()),
        "HOME" => Some("/test home".into()),
        "PATH"
        | "LD_PRELOAD"
        | "CODEX_API_KEY"
        | "ANTHROPIC_API_KEY"
        | "GEMINI_API_KEY"
        | "APPIMAGE_EXTRACT_AND_RUN"
        | "SSH_AUTH_SOCK"
        | "OTHER_TOKEN" => Some("ignored".into()),
        _ => None,
    });
    assert_eq!(
        entries,
        [
            c"PATH=/usr/local/bin:/usr/bin:/bin".to_owned(),
            c"HOME=/test home".to_owned(),
            c"WAYLAND_DISPLAY=wayland-test".to_owned(),
        ]
    );
}
