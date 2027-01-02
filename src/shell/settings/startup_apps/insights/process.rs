//! A single, time-limited pass over this account's readable processes.
//! Aster never reads command lines, executable paths or environments here.
//! Process names are for the manual view only and never establish origins.
use super::{
    history::{Group, Sample, MAX_KIB, MAX_PROCESSES},
    session,
};
use crate::tray::system::{process_info, process_label_safe, ProcessInfo};
use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const SCAN_LIMIT: usize = 4096;
const BUDGET: Duration = Duration::from_millis(1500);

#[derive(Clone)]
struct Launch {
    started: u64,
    inode: u64,
    source: Group,
    label: Option<Arc<str>>,
}

thread_local! {
    // Startup Manager already keeps dispatch results for this shell.
    // Keep a direct launch's identity and display label. Never poll a child
    // or treat a request sent to a D-Bus owner as proof of a new task.
    static LAUNCHES: RefCell<BTreeMap<i32, Launch>> = const { RefCell::new(BTreeMap::new()) };
}

fn live_user() -> Option<u32> {
    if cfg!(test) || !session::standalone() || session::recovery() {
        return None;
    }
    // SAFETY: simple UID queries without pointers or side effects.
    let (uid, real) = unsafe { (libc::geteuid(), libc::getuid()) };
    (uid != 0 && uid == real).then_some(uid)
}

pub(super) fn remember(pid: i32, name: &str, source: Group) {
    let Some(uid) = live_user().filter(|_| pid > 1) else {
        return;
    };
    let Some(info) = process_info(&Path::new("/proc").join(pid.to_string()), pid, uid) else {
        return;
    };
    LAUNCHES.with_borrow_mut(|items| {
        if items.len() < MAX_PROCESSES {
            items.insert(
                pid,
                Launch {
                    started: info.started,
                    inode: info.inode,
                    source,
                    label: (name.len() <= 256 && process_label_safe(name)).then(|| Arc::from(name)),
                },
            );
        }
    });
}

pub(super) struct Context {
    uid: u32,
    shell: i32,
    compositor: i32,
    supervisor: i32,
    launches: BTreeMap<i32, Launch>,
}

impl Context {
    pub fn current() -> Option<Self> {
        let uid = live_user()?;
        Some(Self {
            uid,
            shell: std::process::id() as i32,
            compositor: std::env::var("ASTER_COMPOSITOR_PID").ok()?.parse().ok()?,
            // SAFETY: getppid returns this shell's immediate parent.
            supervisor: unsafe { libc::getppid() },
            launches: LAUNCHES.with_borrow(Clone::clone),
        })
    }

    fn launched(&self, pid: i32, task: &ProcessInfo) -> Option<&Launch> {
        self.launches
            .get(&pid)
            .filter(|e| e.started == task.started && e.inode == task.inode)
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Evidence {
    Desktop(&'static str),
    Helper(&'static str),
    Direct(Option<Arc<str>>),
    Child(i32),
    Service(&'static str),
    Parent(i32, String),
    Unknown,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(super) enum Missing {
    Restricted,
    Unavailable,
}

#[derive(Debug)]
pub(super) struct Row {
    pub pid: i32,
    pub name: String,
    pub group: Group,
    pub evidence: Evidence,
    pub kib: Result<u64, Missing>,
}

impl Row {
    pub fn app(&self) -> Option<&str> {
        match &self.evidence {
            Evidence::Direct(label) => label.as_deref(),
            _ => None,
        }
    }
}

#[derive(Default, Debug)]
pub(super) struct Snapshot {
    pub totals: Sample,
    pub rows: Vec<Row>,
}

#[derive(Debug, PartialEq, Eq)]
enum Unit {
    Helper(&'static str),
    Service(&'static str),
}

fn unit(cgroup: &str, uid: u32) -> Option<Unit> {
    // Only trust direct membership beneath this account's user manager.
    // Discard variable unit names and paths. A user service can predate
    // login or be activated by another app. Its trigger remains unknown.
    let prefix = format!("0::/user.slice/user-{uid}.slice/user@{uid}.service/");
    let path = cgroup.lines().find_map(|line| line.strip_prefix(&prefix))?;
    let unit = match path.rsplit_once('/') {
        Some((slices, name)) if slices.split('/').all(|part| part.ends_with(".slice")) => name,
        Some(_) => return None,
        None => path,
    };
    if !unit.ends_with(".service") {
        return None;
    }
    if let Some(title) = super::super::helpers::title_for_unit(unit) {
        return Some(Unit::Helper(title));
    }
    let name = match unit {
        "pipewire.service" | "pipewire-pulse.service" | "wireplumber.service" => {
            "Audio and video service"
        }
        "xdg-desktop-portal.service"
        | "xdg-document-portal.service"
        | "xdg-permission-store.service"
        | "xdg-desktop-portal-gtk.service"
        | "xdg-desktop-portal-cosmic.service" => "Desktop portal",
        "at-spi-dbus-bus.service" => "Accessibility service",
        "dbus-broker.service" | "dbus.service" => "Session message bus",
        _ => "User service",
    };
    Some(Unit::Service(name))
}

struct Observed {
    info: ProcessInfo,
    membership: Option<Unit>,
    kib: Result<u64, Missing>,
}

impl Context {
    fn origin(&self, pid: i32, tasks: &BTreeMap<i32, Observed>) -> (Group, Evidence) {
        let task = &tasks[&pid];
        if pid == self.shell {
            return (Group::Desktop, Evidence::Desktop("Aster shell"));
        }
        if pid == self.compositor {
            return (Group::Desktop, Evidence::Desktop("Aster compositor"));
        }
        if pid == self.supervisor {
            return (Group::Desktop, Evidence::Desktop("Session supervisor"));
        }
        if let Some(Unit::Helper(name)) = task.membership {
            return (Group::Helpers, Evidence::Helper(name));
        }
        if let Some(launch) = self.launched(pid, &task.info) {
            return (launch.source, Evidence::Direct(launch.label.clone()));
        }
        if let Some(Unit::Service(name)) = task.membership {
            return (Group::Services, Evidence::Service(name));
        }
        let parent = task.info.parent;
        if let Some(parent_info) = tasks
            .get(&parent)
            .filter(|p| parent != pid && p.info.started <= task.info.started)
        {
            if let Some(launch) = self.launched(parent, &parent_info.info) {
                return (launch.source, Evidence::Child(parent));
            }
            return (
                Group::Other,
                Evidence::Parent(parent, parent_info.info.name.clone()),
            );
        }
        (Group::Other, Evidence::Unknown)
    }
}

fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    fs::File::open(path)?.take(8192).read_to_string(&mut text)?;
    Ok(text)
}

fn reading(data: io::Result<String>) -> Result<u64, Missing> {
    match data {
        Ok(text) => pss(&text).ok_or(Missing::Unavailable),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Err(Missing::Restricted),
        Err(_) => Err(Missing::Unavailable),
    }
}

fn pss(rollup: &str) -> Option<u64> {
    let mut fields = rollup
        .lines()
        .find_map(|line| line.strip_prefix("Pss:"))?
        .split_ascii_whitespace();
    let kib: u64 = fields.next()?.parse().ok()?;
    (fields.next()? == "kB" && fields.next().is_none() && kib <= MAX_KIB).then_some(kib)
}

impl Snapshot {
    /// Call only on a worker. This method has no path override in production.
    pub fn read(context: Context) -> io::Result<Self> {
        Self::scan(&context, Path::new("/proc"), BUDGET, true)
    }

    pub fn measure(context: Context) -> io::Result<Sample> {
        Self::scan(&context, Path::new("/proc"), BUDGET, false).map(|snapshot| snapshot.totals)
    }

    fn scan(context: &Context, root: &Path, budget: Duration, details: bool) -> io::Result<Self> {
        let start = Instant::now();
        let mut tasks = BTreeMap::new();
        let mut totals = Sample::default();
        let entries = fs::read_dir(root)?;
        let mut considered = 0;
        for entry in entries {
            let Ok(dir) = entry else {
                totals.limited = true;
                continue;
            };
            let Some(pid) = dir
                .file_name()
                .to_str()
                .and_then(|v| v.parse::<i32>().ok())
                .filter(|&id| id > 1)
            else {
                continue;
            };
            if considered >= SCAN_LIMIT || start.elapsed() >= budget || tasks.len() >= MAX_PROCESSES
            {
                totals.limited = true;
                break;
            }
            considered += 1;
            let path = dir.path();
            let Some(info) = process_info(&path, pid, context.uid) else {
                continue;
            };
            let membership = read(&path.join("cgroup"))
                .ok()
                .and_then(|v| unit(&v, context.uid));
            let kib = reading(read(&path.join("smaps_rollup")));
            // A PID can disappear or be reused during either kernel read.
            if process_info(&path, pid, context.uid).as_ref() == Some(&info) {
                tasks.insert(
                    pid,
                    Observed {
                        info,
                        membership,
                        kib,
                    },
                );
            }
        }
        if tasks.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut rows = Vec::with_capacity(if details { tasks.len() } else { 0 });
        for (&pid, task) in &tasks {
            let (group, evidence) = context.origin(pid, &tasks);
            totals.groups[group as usize].add(task.kib.ok());
            if !details {
                continue;
            }
            rows.push(Row {
                pid,
                name: task.info.name.clone(),
                group,
                evidence,
                kib: task.kib,
            });
        }
        rows.sort_by_key(|r| (Reverse(r.kib.ok()), r.pid));
        Ok(Self { totals, rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_needs_the_exact_user_manager_and_helper_service() {
        let good = "0::/user.slice/user-500.slice/user@500.service/app.slice/";
        let applet = format!(r"{good}app-nm\x2dapplet@autostart.service");
        assert_eq!(
            unit(&applet, 500),
            Some(Unit::Helper("Wi-Fi and wired networks"))
        );
        assert_eq!(unit(&applet, 501), None);
        assert_eq!(
            unit(
                "0::/user.slice/user-500.slice/user@500.service/aster-idle.service",
                500
            ),
            Some(Unit::Helper("Automatic Lock"))
        );
        assert_eq!(
            unit(&format!("{good}aster-idle.service"), 500),
            Some(Unit::Helper("Automatic Lock"))
        );
        assert_eq!(
            unit(&format!("{good}random.scope/aster-idle.service"), 500),
            None
        );
        assert_eq!(unit(&format!("{good}aster-idle.service.slice"), 500), None);
        assert_eq!(
            unit(&format!("{good}pipewire.service"), 500),
            Some(Unit::Service("Audio and video service"))
        );
        assert_eq!(
            unit(&format!("{good}private-name-123.service"), 500),
            Some(Unit::Service("User service"))
        );
        assert!(Context::current().is_none());
    }

    #[test]
    fn pss_does_not_substitute_rss_swap_or_component_fields() {
        assert_eq!(
            reading(Err(io::ErrorKind::PermissionDenied.into())),
            Err(Missing::Restricted)
        );
        assert_eq!(
            reading(Err(io::ErrorKind::NotFound.into())),
            Err(Missing::Unavailable)
        );
        assert_eq!(reading(Ok("Rss: 940 kB".into())), Err(Missing::Unavailable));
        assert_eq!(
            pss("Rss: 940 kB\nPss:  781 kB\nPss_Dirty: 10 kB"),
            Some(781)
        );
        for input in [
            "Pss_Dirty: 100 kB",
            "SwapPss: 500 kB",
            "Pss: -1 kB",
            "Pss: 21 B",
            "Pss: 3",
            "Pss: 7 kB extra",
            "Pss: 18446744073709551615 kB",
        ] {
            assert!(pss(input).is_none(), "{input}");
        }
    }

    #[test]
    fn fixture_checks_names_ids_children_coverage_and_pid_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // SAFETY: the test uses only its own fixture's owner.
        let uid = unsafe { libc::geteuid() };
        let add = |pid: i32, name: &str, parent: i32, started: u64, kib: Option<u64>| {
            let path = root.join(pid.to_string());
            fs::create_dir_all(&path).unwrap();
            let stat = format!("{pid} ({name}) S {parent} {}{started} 1 1", "0 ".repeat(17));
            fs::write(path.join("stat"), stat).unwrap();
            fs::write(
                path.join("status"),
                format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\n"),
            )
            .unwrap();
            if let Some(pss) = kib {
                fs::write(
                    path.join("smaps_rollup"),
                    format!("Rss: 90 kB\nPss: {pss} kB\n"),
                )
                .unwrap();
            }
            path
        };
        let mut context = Context {
            uid,
            shell: 111,
            compositor: 112,
            supervisor: 110,
            launches: BTreeMap::new(),
        };
        add(111, "shell", 110, 9, Some(30));
        let good = add(123, "editor (1)", 111, 10, Some(32));
        let other = add(124, "editor (1)", 111, 11, Some(22));
        add(125, "child", 123, 14, Some(12));
        add(126, "aster-comp", 1, 12, None);
        add(127, "bad\u{202e}name", 1, 15, Some(77));
        let unsafe_user = add(128, "foreign", 1, 15, Some(50));
        fs::write(
            unsafe_user.join("status"),
            format!("Uid:\t{uid} 18 {uid} {uid}"),
        )
        .unwrap();
        let helper = add(129, "test", 1, 15, Some(211));
        fs::write(helper.join("cgroup"), format!("0::/user.slice/user-{uid}.slice/user@{uid}.service/session.slice/aster-idle.service")).unwrap();
        let started = process_info(&good, 123, uid).unwrap();
        let identity = Launch {
            started: started.started,
            inode: started.inode,
            source: Group::Personal,
            label: Some("Study Notes".into()),
        };
        context.launches.insert(123, identity.clone());
        context.launches.insert(
            124,
            Launch {
                started: 11,
                ..identity
            },
        );
        assert_ne!(
            identity.inode,
            process_info(&other, 124, uid).unwrap().inode
        );
        let data = Snapshot::scan(&context, root, BUDGET, true).unwrap();
        let summary = Snapshot::scan(&context, root, BUDGET, false).unwrap();
        assert_eq!(summary.totals, data.totals);
        assert!(summary.rows.is_empty());
        let find = |pid| data.rows.iter().find(|r| r.pid == pid).unwrap();
        assert_eq!(data.totals.total().count, 6);
        assert_eq!(data.totals.total().kib, 307);
        assert_eq!(data.rows[0].evidence, Evidence::Helper("Automatic Lock"));
        assert_eq!(find(111).group, Group::Desktop);
        assert_eq!(find(123).name, "editor (1)");
        assert_eq!(find(123).app(), Some("Study Notes"));
        assert_eq!(find(124).app(), None);
        assert_eq!(find(125).app(), None);
        assert_eq!(find(124).group, Group::Other);
        assert_eq!(find(125).evidence, Evidence::Child(123));
        assert_eq!(find(126).group, Group::Other);
        assert_eq!(find(126).evidence, Evidence::Unknown);
        assert_eq!(data.totals.total().missing, 1);
        assert!(data.totals.partial());
        add(123, "editor (1)", 111, 11, Some(32));
        let reused = Snapshot::scan(&context, root, BUDGET, true).unwrap();
        assert!(reused.rows.iter().all(|r| r.group != Group::Personal));
        assert!(Snapshot::scan(&context, root, Duration::ZERO, true).is_err());
    }
}
