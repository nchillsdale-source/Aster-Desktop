//! The windowed Plasma preview never sends commands to the host.
//! In a supervised Aster session the compositor owns one private datagram
//! endpoint. There is no background service, polling loop or global bus name.
use super::protocol::*;
use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::{FileTypeExt, MetadataExt},
            net::{SocketAddr, UnixDatagram},
        },
    },
    path::PathBuf,
    time::Duration,
};

pub(super) const LIMIT: usize = 8;
const FILE: &str = "window-management";
const PROJECT_LAYOUTS: &str = "window-layouts";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    pub name: String,
    pub slots: Vec<Slot>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    pub options: Options,
    pub layouts: Vec<Layout>,
}

impl Preferences {
    pub(super) fn load() -> Self {
        Self::load_for(0)
    }

    pub(super) fn load_for(project: u64) -> Self {
        let mut prefs: Self = config::load(FILE);
        if project != 0 {
            prefs.layouts = config::load_for(project, PROJECT_LAYOUTS);
        }
        prefs.validated()
    }

    fn validated(mut self) -> Self {
        if !self.options.valid() {
            self.options = Options::default();
        }
        self.layouts.retain(|s| {
            valid_id(&s.name) && s.name.chars().count() <= 40 && valid_layout(&s.slots)
        });
        self.layouts.truncate(LIMIT);
        self
    }

    /// Home keeps the pre-project file. An edit changes either the shared
    /// window policy or the current project's slots, never both files.
    pub(super) fn save_changes(&self, project: u64, previous: &Self) -> io::Result<()> {
        if project == 0 {
            return config::save(FILE, self);
        }
        if self.layouts != previous.layouts {
            if self.options != previous.options {
                return Err(io::Error::other(
                    "Cannot mix shared and project window edits",
                ));
            }
            return config::save_for(project, PROJECT_LAYOUTS, &self.layouts);
        }
        if self.options != previous.options {
            let mut home = Self::load();
            home.options.clone_from(&self.options);
            return config::save(FILE, &home);
        }
        Ok(())
    }

    pub(super) fn set_rule(&mut self, app: &str, zone: Zone) -> Result<(), &'static str> {
        if !valid_id(app) {
            return Err("Enter a valid application ID.");
        }
        if let Some(rule) = self.options.rules.iter_mut().find(|r| r.app == app) {
            rule.zone = zone;
        } else if self.options.rules.len() >= MAX_RULES {
            return Err("Remove an app rule before adding another.");
        } else {
            self.options.rules.push(Rule {
                app: app.to_owned(),
                zone,
            });
        }
        Ok(())
    }

    pub(super) fn add_layout(&mut self, name: &str, slots: Vec<Slot>) -> Result<(), &'static str> {
        let name = name.trim();
        if !valid_id(name) || name.chars().count() > 40 {
            return Err("Enter a short name for this layout.");
        }
        if self
            .layouts
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name))
        {
            return Err("That layout name is already in use.");
        }
        if self.layouts.len() >= LIMIT {
            return Err("Remove a layout before saving another.");
        }
        if !valid_layout(&slots) {
            return Err("Open a floating app window to save a layout.");
        }
        self.layouts.push(Layout {
            name: name.to_owned(),
            slots,
        });
        Ok(())
    }
}

/// Bind an anonymous Linux reply address and connect to a specific peer
/// before sending. The client never creates files in a project or home.
/// The compositor checks kernel credentials and the shell executable.
#[derive(Clone)]
pub(super) struct Endpoint(PathBuf);

impl Endpoint {
    pub(super) fn current() -> Option<Self> {
        if env::var("ASTER_NESTED").as_deref() != Ok("1") {
            return None;
        }
        let dir = PathBuf::from(env::var_os("ASTER_SESSION_DIR")?);
        let path = dir.join("windows");
        let parent = fs::symlink_metadata(&dir).ok()?;
        let meta = fs::symlink_metadata(&path).ok()?;
        // SAFETY: geteuid takes no parameters and returns the calling UID.
        let uid = unsafe { libc::geteuid() };
        (dir.is_absolute()
            && parent.is_dir()
            && parent.uid() == uid
            && parent.mode() & 0o777 == 0o700
            && meta.file_type().is_socket()
            && meta.uid() == uid)
            .then_some(Self(path))
    }

    fn send(&self, request: Request) -> io::Result<UnixDatagram> {
        let data = serde_json::to_vec(&request)?;
        if data.len() > PACKET_BYTES {
            return Err(io::Error::other("Oversized window request"));
        }
        let name = format!(
            "aster-{}-{}",
            std::process::id(),
            glib::uuid_string_random()
        );
        let address = SocketAddr::from_abstract_name(name)?;
        let socket = UnixDatagram::bind_addr(&address)?;
        socket.set_nonblocking(true)?;
        socket.connect(&self.0)?;
        socket.send(&data)?;
        Ok(socket)
    }

    /// Queue the latest options in order, even if the user closes Settings
    /// immediately. No wait on the GTK thread, including at startup.
    pub(super) fn configure(&self, options: &Options) -> bool {
        self.send(Request::Configure(options.clone())).is_ok()
    }

    pub(super) fn configure_mouse(&self, value: super::Mouse) -> bool {
        self.send(Request::Mouse(value)).is_ok()
    }

    pub(super) fn effects(&self, value: crate::effects::Effects) -> bool {
        self.send(Request::Effects(value)).is_ok()
    }

    pub(super) fn appearance(&self, value: Appearance) -> bool {
        value.valid() && self.send(Request::Appearance(value)).is_ok()
    }

    fn receive(socket: UnixDatagram, timeout: Duration) -> Option<Reply> {
        socket.set_nonblocking(false).ok()?;
        socket.set_read_timeout(Some(timeout)).ok()?;
        let mut buf = vec![0; PACKET_BYTES + 1];
        let n = socket.recv(&mut buf).ok()?;
        if n > PACKET_BYTES {
            return None;
        }
        serde_json::from_slice(&buf[..n]).ok()
    }

    /// Only on the short-lived diagnostics worker. Missing frame data
    /// must not stall a task sample, or be mistaken for a fast frame.
    pub(super) fn frame_probe(&self, id: u64, finish: bool) -> Option<FrameStats> {
        let socket = self.send(Request::FrameProbe { id, finish }).ok()?;
        match Self::receive(socket, Duration::from_millis(120))? {
            Reply::Frames(data)
                if data.over_budget <= data.frames && data.adaptive <= data.frames =>
            {
                Some(data)
            }
            _ => None,
        }
    }

    /// Read off the GTK thread with a deadline. The opt-in performance
    /// overlay also uses this path, with at most one pending sample.
    pub(super) fn request(&self, request: Request, done: impl FnOnce(Reply) + 'static) {
        let socket = self.send(request);
        glib::MainContext::default().spawn_local(async move {
            let reply = gio::spawn_blocking(move || {
                Self::receive(socket.ok()?, Duration::from_millis(950))
            })
            .await
            .ok()
            .flatten()
            .unwrap_or(Reply::Unavailable);
            done(reply);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_rules_upgrade_without_losing_snap_or_placement() {
        let prefs: Preferences = serde_json::from_str(
            r#"{"options":{"snap":false,"rules":[{"app":"org.editor","zone":"left"}]}}"#,
        )
        .unwrap();
        assert!(prefs.options.remember);
        assert!(!prefs.options.snap);
        assert_eq!(prefs.options.rules[0].zone, Zone::Left);
    }

    fn slot() -> Slot {
        Slot {
            key: Key {
                app: "editor".into(),
                output: "DP-1".into(),
                ordinal: 0,
            },
            rect: [0, 0, 5000, 10000],
        }
    }

    #[test]
    fn loading_project_layouts_filters_invalid_slots_and_limits_saved_entries() {
        let mut prefs = Preferences::default();
        prefs.options.snap = false;
        prefs.layouts.push(Layout {
            name: "Invalid".into(),
            slots: vec![slot(), slot()],
        });
        prefs.layouts.extend((0..=LIMIT).map(|i| Layout {
            name: format!("Layout {i}"),
            slots: vec![slot()],
        }));
        let prefs = prefs.validated();
        assert!(!prefs.options.snap);
        assert_eq!(prefs.layouts.len(), LIMIT);
        assert_eq!(prefs.layouts[0].name, "Layout 0");
    }

    #[test]
    fn invalid_geometry_and_duplicate_windows_are_refused() {
        assert!(!valid_layout(&[]));
        assert!(!valid_layout(&[slot(), slot()]));
        for rect in [
            [0, 0, 0, 50],
            [5001, 0, 5000, 3000],
            [0, 0, i32::MAX, i32::MAX],
            [0, i32::MIN, 1, 1],
            [0, 0, 1, -1],
        ] {
            assert!(!Slot { rect, ..slot() }.valid());
        }
        let mut second = slot();
        second.key.ordinal = 1;
        assert!(valid_layout(&[slot(), second]));
    }

    #[test]
    fn rules_replace_exact_ids_and_are_bounded() {
        let mut prefs = Preferences::default();
        assert!(prefs.options.snap);
        assert!(prefs.set_rule("x\ny", Zone::Left).is_err());
        for i in 0..MAX_RULES {
            prefs.set_rule(&format!("app{i}"), Zone::Left).unwrap();
        }
        assert!(prefs.set_rule("extra", Zone::Right).is_err());
        prefs.set_rule("app1", Zone::Center).unwrap();
        assert_eq!(prefs.options.rules[1].zone, Zone::Center);
        assert_eq!(prefs.options.rules.len(), MAX_RULES);
        assert!(prefs.options.valid());
    }

    #[test]
    fn layout_names_are_unique_and_dont_displace_existing_layouts() {
        let mut prefs = Preferences::default();
        assert!(prefs.add_layout(" ", vec![slot()]).is_err());
        assert!(prefs.add_layout("Empty", vec![]).is_err());
        prefs.add_layout(" Code ", vec![slot()]).unwrap();
        assert!(prefs.add_layout("code", vec![slot()]).is_err());
        for i in 1..LIMIT {
            prefs.add_layout(&i.to_string(), vec![slot()]).unwrap();
        }
        assert!(prefs.add_layout("Too many", vec![slot()]).is_err());
        assert_eq!(prefs.layouts[0].name, "Code");
        let wire = serde_json::to_string(&Request::Restore(vec![slot()])).unwrap();
        assert!(!wire.contains("title"));
        assert!(serde_json::from_str::<Request>(
            r#"{"configure":{"snap":true,"rules":[],"shell":"ignored"}}"#
        )
        .is_err());
    }
}
