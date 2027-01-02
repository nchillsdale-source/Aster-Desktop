//! Session services run on a short-lived worker. There is no password
//! input or privileged helper in the shell. logind and the configured
//! authentication agent retain the final decision on each operation.
pub(crate) mod lock_hint;
use super::{idle_minutes, standalone, IDLE_MINUTES};
use gio::{DBusCallFlags, DBusConnection, DBusConnectionFlags};
use glib::{variant::ObjectPath, ToVariant, Variant, VariantDict};
use std::fs;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SERVICE: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const PATH: &str = "/org/freedesktop/login1";
const NO_LOGIN: &str = "This control needs an active local Aster login.";
const UNAVAILABLE: &str = "The login service did not respond. Try again.";
const NOT_LOCKED: &str = "Could not verify the screen lock. The computer will stay awake.";
const BUSY: &str = "Another session change is in progress.";
static CHANGE: Mutex<()> = Mutex::new(());
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Lock,
    Suspend,
    SignOut,
    Restart,
    ShutDown,
}

impl Action {
    fn methods(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Suspend => Some(("CanSuspend", "Suspend")),
            Self::Restart => Some(("CanReboot", "Reboot")),
            Self::ShutDown => Some(("CanPowerOff", "PowerOff")),
            Self::Lock | Self::SignOut => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Access {
    Ready,
    Authenticate,
    Unavailable(&'static str),
}

fn decision(action: Action, result: &str) -> Access {
    match result {
        "yes" => Access::Ready,
        // A polkit prompt hidden behind an already locked screen could
        // appear after resume or unlock. Never queue that surprise.
        "challenge" if action == Action::Suspend => {
            Access::Unavailable("Sleep needs authentication before locking.")
        }
        "challenge" => Access::Authenticate,
        "inhibited" | "inhibitor-blocked" | "challenge-inhibitor-blocked" => {
            Access::Unavailable("Another app is preventing this action.")
        }
        "na" => Access::Unavailable("Unavailable on this computer."),
        "no" => Access::Unavailable("Your account cannot do this."),
        _ => Access::Unavailable(UNAVAILABLE),
    }
}

fn connect() -> Result<DBusConnection> {
    // Rust unit tests never get a path to a host power action, even if
    // started from a running Aster session. Use the disposable login VM
    // with a regular binary for end-to-end tests.
    if cfg!(test) || !standalone() {
        return Err(NO_LOGIN);
    }
    DBusConnection::for_address_sync(
        "unix:path=/run/dbus/system_bus_socket",
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        gio::Cancellable::NONE,
    )
    .map_err(|_| UNAVAILABLE)
}

fn call(
    bus: &DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Variant,
    ask: bool,
) -> Result<Variant> {
    let mut flags = DBusCallFlags::NO_AUTO_START;
    if ask {
        flags |= DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION;
    }
    bus.call_sync(
        Some(SERVICE),
        path,
        interface,
        method,
        Some(&args),
        None,
        flags,
        if ask { 60_000 } else { 2_500 },
        gio::Cancellable::NONE,
    )
    .map_err(|_| UNAVAILABLE)
}

fn active_session(data: &VariantDict, expected: &str, uid: u32) -> bool {
    let text = |name| data.lookup::<String>(name).ok().flatten();
    let user = data.lookup::<(u32, ObjectPath)>("User").ok().flatten();
    let seat = data.lookup::<(String, ObjectPath)>("Seat").ok().flatten();
    !expected.is_empty()
        && text("Id").as_deref() == Some(expected)
        && user.is_some_and(|(id, _)| id == uid)
        && seat.is_some_and(|(name, _)| !name.is_empty())
        && text("Class").as_deref() == Some("user")
        && text("Type").as_deref() == Some("wayland")
        && data.lookup::<bool>("Active").ok().flatten() == Some(true)
        && data.lookup::<bool>("Remote").ok().flatten() == Some(false)
}

/// The shell remains a child of the display manager's session scope.
/// Recheck the caller's actual logind session at action time: a previously
/// enabled menu may have outlived a switch to a different seat or login.
fn verify(bus: &DBusConnection) -> Result<bool> {
    let expected = std::env::var("XDG_SESSION_ID").map_err(|_| NO_LOGIN)?;
    let path = call(
        bus,
        PATH,
        MANAGER,
        "GetSessionByPID",
        (std::process::id(),).to_variant(),
        false,
    )?
    .get::<(ObjectPath,)>()
    .ok_or(NO_LOGIN)?
    .0;
    let props = call(
        bus,
        &path,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        (SESSION,).to_variant(),
        false,
    )?;
    if props.type_().as_str() != "(a{sv})" {
        return Err(NO_LOGIN);
    }
    let data = VariantDict::new(Some(&props.child_value(0)));
    // SAFETY: geteuid has no preconditions and does not modify state.
    if !active_session(&data, &expected, unsafe { libc::geteuid() }) {
        return Err(NO_LOGIN);
    }
    data.lookup::<bool>("LockedHint")
        .ok()
        .flatten()
        .ok_or(NO_LOGIN)
}

fn access(bus: &DBusConnection, action: Action) -> Access {
    let Some((method, _)) = action.methods() else {
        return Access::Ready;
    };
    let value = call(bus, PATH, MANAGER, method, ().to_variant(), false)
        .ok()
        .and_then(|v| v.get::<(String,)>());
    decision(action, value.as_ref().map_or("", |(s,)| s))
}

pub(crate) const ACTIONS: [Action; 5] = [
    Action::Lock,
    Action::Suspend,
    Action::SignOut,
    Action::Restart,
    Action::ShutDown,
];

pub(crate) fn availability() -> [Access; 5] {
    let Ok(bus) = connect() else {
        // Ending our own verified session is a local window close. Keep
        // that route back to the greeter if the system bus disappears.
        return ACTIONS.map(|action| {
            if action == Action::SignOut && !cfg!(test) && standalone() {
                Access::Ready
            } else {
                Access::Unavailable(NO_LOGIN)
            }
        });
    };
    if verify(&bus) != Ok(false) {
        return [Access::Unavailable(NO_LOGIN); 5];
    }
    ACTIONS.map(|action| access(&bus, action))
}

/// Only these fixed program arguments reach systemd. Use the checked
/// user bus. No interactive shell or password prompt is involved.
fn systemctl() -> Option<Command> {
    if cfg!(test) || !standalone() {
        return None;
    }
    let mut command = Command::new("/usr/bin/timeout");
    command
        .args([
            "--kill-after=1s",
            "7s",
            "/usr/bin/systemctl",
            "--user",
            "--no-ask-password",
        ])
        .stdin(Stdio::null());
    Some(command)
}

fn service(verb: &str, unit: &str) -> bool {
    systemctl().is_some_and(|mut command| {
        command
            .args(["--quiet", verb, unit])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

fn idle_pid() -> Option<u32> {
    let output = systemctl()?
        .args([
            "show",
            "--property=MainPID",
            "--value",
            "aster-idle.service",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 1)
}

// Match whole arguments from scripts/session-idle. A zero-minute timer
// still requires both logind actions and must have no timeout or idlehint.
fn idle_arguments(bytes: &[u8], minutes: u32) -> bool {
    const LOCK: &str = "/usr/bin/systemctl --user start aster-lock.service";
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut args = text.split_terminator('\0');
    let common = [
        "/usr/bin/swayidle",
        "-C",
        "/dev/null",
        "-w",
        "lock",
        LOCK,
        "before-sleep",
        LOCK,
    ];
    if !IDLE_MINUTES.contains(&minutes) || args.by_ref().take(common.len()).ne(common) {
        return false;
    }
    if minutes == 0 {
        return args.next().is_none();
    }
    let seconds = (minutes * 60).to_string();
    args.eq(["timeout", &seconds, LOCK, "idlehint", &seconds])
}

fn holds_sleep_delay(reply: &Variant, uid: u32, pid: u32) -> bool {
    // org.freedesktop.login1.Manager.ListInhibitors returns a(ssssuu).
    type Inhibitor = (String, String, String, String, u32, u32);
    reply.get::<(Vec<Inhibitor>,)>().is_some_and(|(rows,)| {
        rows.iter().any(|(what, who, _, mode, user, owner)| {
            what == "sleep" && who == "swayidle" && mode == "delay" && *user == uid && *owner == pid
        })
    })
}

/// An active unit may still be running the startup script. swayidle only
/// obtains its sleep inhibitor after connecting to Wayland and finding
/// the idle protocol and seat. Check that exact process, including its
/// effective timer. Wait only during a one-shot check at login or from
/// the settings panel. No periodic timer runs in the shell.
fn idle_ready(bus: &DBusConnection, minutes: u32) -> bool {
    let Some(pid) = idle_pid() else { return false };
    let exe = format!("/proc/{pid}/exe");
    let cmdline = format!("/proc/{pid}/cmdline");
    // SAFETY: geteuid takes no arguments and has no side effects.
    let uid = unsafe { libc::geteuid() };
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let Ok(path) = fs::read_link(&exe) else {
            return false;
        };
        if path == std::path::Path::new("/usr/bin/swayidle") {
            if !fs::read(&cmdline).is_ok_and(|args| idle_arguments(&args, minutes)) {
                return false;
            }
            let Ok(reply) = call(bus, PATH, MANAGER, "ListInhibitors", ().to_variant(), false)
            else {
                return false;
            };
            if holds_sleep_delay(&reply, uid, pid) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn idle_active(minutes: u32) -> bool {
    connect().is_ok_and(|bus| idle_ready(&bus, minutes))
}

/// Revalidate the original value before applying a draft. A failure to
/// restart the watcher must not silently disable tomorrow's automatic lock.
pub(crate) fn set_idle(previous: u32, minutes: u32) -> Result<()> {
    let _guard = CHANGE.try_lock().map_err(|_| BUSY)?;
    let bus = connect()?;
    if verify(&bus)? {
        return Err(NO_LOGIN);
    }
    if !IDLE_MINUTES.contains(&minutes) || previous != idle_minutes() {
        return Err("Lock settings changed. Reopen this page.");
    }
    save_idle(
        previous,
        minutes,
        |n| crate::config::save("idle", &n).is_ok(),
        |expected| service("restart", "aster-idle.service") && idle_ready(&bus, expected),
    )
}

fn save_idle(
    previous: u32,
    minutes: u32,
    mut save: impl FnMut(u32) -> bool,
    mut reload: impl FnMut(u32) -> bool,
) -> Result<()> {
    if !save(minutes) {
        return Err("Could not save the lock time.");
    }
    if reload(minutes) {
        return Ok(());
    }
    if save(previous) && reload(previous) {
        Err("Could not apply the new timer. The previous timer was restored.")
    } else {
        Err("Automatic locking could not be verified. Use Lock now or sign out.")
    }
}

pub(crate) fn perform(action: Action) -> Result<()> {
    let _guard = CHANGE.try_lock().map_err(|_| BUSY)?;
    let bus = connect()?;
    if verify(&bus)? {
        return Err(NO_LOGIN);
    }
    if let Access::Unavailable(why) = access(&bus, action) {
        return Err(why);
    }
    if matches!(action, Action::Lock | Action::Suspend) {
        // Type=notify acknowledges startup only after swaylock reports
        // Wayland's locked frame. A lock timeout always cancels suspend.
        if !service("start", "aster-lock.service")
            || !service("is-active", "aster-lock.service")
            || verify(&bus) != Ok(true)
        {
            return Err(NOT_LOCKED);
        }
    }
    if let Some((_, method)) = action.methods() {
        let ask = action != Action::Suspend;
        call(&bus, PATH, MANAGER, method, (ask,).to_variant(), ask)
            .map_err(|_| "The system declined the request or did not respond.")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_unavailable_and_inhibited_actions_never_become_ready() {
        for reply in [
            "no",
            "na",
            "inhibited",
            "inhibitor-blocked",
            "challenge-inhibitor-blocked",
            "",
            "YES",
        ] {
            assert!(matches!(
                decision(Action::ShutDown, reply),
                Access::Unavailable(_)
            ));
        }
        assert_eq!(decision(Action::Restart, "challenge"), Access::Authenticate);
        assert!(matches!(
            decision(Action::Suspend, "challenge"),
            Access::Unavailable(_)
        ));
        assert_eq!(decision(Action::Suspend, "yes"), Access::Ready);
    }

    #[test]
    fn session_must_match_user_seat_and_active_wayland_login() {
        let data = VariantDict::new(None);
        let path = ObjectPath::try_from("/org/freedesktop/login1/seat/seat0").unwrap();
        data.insert("Id", "7");
        data.insert("User", (145_u32, path.clone()));
        data.insert("Seat", ("seat0", path.clone()));
        data.insert("Class", "user");
        data.insert("Type", "wayland");
        data.insert("Active", true);
        assert!(!active_session(&data, "7", 145));
        data.insert("Remote", false);
        assert!(active_session(&data, "7", 145));
        assert!(!active_session(&data, "7", 146));
        assert!(!active_session(&data, "8", 145));
        data.insert("Active", false);
        assert!(!active_session(&data, "7", 145));
        data.insert("Active", true);
        data.insert("Remote", true);
        assert!(!active_session(&data, "7", 145));
        data.insert("Remote", false);
        data.insert("Seat", ("", path));
        assert!(!active_session(&data, "7", 145));
    }

    #[test]
    fn only_the_requested_watcher_and_its_sleep_inhibitor_count() {
        let common = [
            "/usr/bin/swayidle",
            "-C",
            "/dev/null",
            "-w",
            "lock",
            "/usr/bin/systemctl --user start aster-lock.service",
            "before-sleep",
            "/usr/bin/systemctl --user start aster-lock.service",
        ];
        let off = format!("{}\0", common.join("\0"));
        let timed = format!("{off}timeout\0{}\0{}\0idlehint\0{}\0", 60, common[5], 60);
        assert!(idle_arguments(off.as_bytes(), 0));
        assert!(idle_arguments(timed.as_bytes(), 1));
        assert!(!idle_arguments(off.as_bytes(), 1));
        assert!(!idle_arguments(timed.as_bytes(), 0));
        assert!(!idle_arguments(timed.as_bytes(), 10));
        assert!(!idle_arguments(
            timed.replacen("60", "600", 1).as_bytes(),
            1
        ));
        assert!(!idle_arguments(
            timed.replace("before-sleep", "unlock").as_bytes(),
            1
        ));
        assert!(!idle_arguments(b"/usr/bin/bash\0session-idle\0", 1));

        let rows = (vec![
            ("sleep", "swayidle", "", "block", 1000_u32, 72_u32),
            ("idle", "swayidle", "", "delay", 1000, 72),
            ("sleep", "swayidle", "", "delay", 1000, 74),
        ],)
            .to_variant();
        assert!(holds_sleep_delay(&rows, 1000, 74));
        assert!(!holds_sleep_delay(&rows, 1001, 74));
        assert!(!holds_sleep_delay(&rows, 1000, 72));
        assert!(!holds_sleep_delay(&().to_variant(), 1000, 74));
    }

    #[test]
    fn timer_failure_restores_the_old_value_and_restarts_once() {
        let mut writes = Vec::new();
        let mut checks = Vec::new();
        let result = save_idle(
            10,
            0,
            |value| {
                writes.push(value);
                true
            },
            |expected| {
                checks.push(expected);
                expected == 10
            },
        );
        assert!(result.unwrap_err().contains("restored"));
        assert_eq!(writes, [0, 10]);
        assert_eq!(checks, [0, 10]);
        assert!(save_idle(
            10,
            1,
            |_| false,
            |_| panic!("no reload after a write error")
        )
        .is_err());
        assert!(save_idle(10, 1, |_| true, |_| false)
            .unwrap_err()
            .contains("not be verified"));
    }

    #[test]
    fn test_binary_cannot_create_a_real_power_connection() {
        assert!(connect().is_err());
        assert!(idle_pid().is_none());
        assert!(!idle_active(5));
        assert!(availability()
            .iter()
            .all(|entry| matches!(entry, Access::Unavailable(_))));
    }
}
