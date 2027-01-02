//! A location is a restriction on an existing search. Keep the exact mount
//! and project selected in the editor. Never switch to the enclosing drive
//! if a volume disappears or fall back to All if a project is archived.
use super::{
    walk::{readable, Plan},
    Preferences,
};
use crate::{lumen::mount, workspaces::Registry};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub(crate) const UNAVAILABLE: &str =
    "This folder, project or drive is unavailable or has changed. Check the location.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Location {
    pub path: PathBuf,
    pub project: Option<u64>,
    pub volume: PathBuf,
    instance: Option<u64>,
}

pub(crate) fn display_path(path: &Path) -> String {
    let shown = path
        .strip_prefix(glib::home_dir())
        .map_or_else(|_| path.to_owned(), |tail| Path::new("~").join(tail));
    crate::text::clean(&shown.to_string_lossy())
}

impl Location {
    pub fn title(&self, project_name: Option<&str>) -> String {
        use crate::locale::tr;
        let path = display_path(&self.path);
        if let Some(name) = project_name {
            format!("{} · {} · {path}", tr("Project"), crate::text::clean(name))
        } else if self.project.is_some() {
            format!("{} · {path}", tr("Project"))
        } else if self.path == glib::home_dir() {
            tr("Home").into()
        } else if self.path == self.volume {
            format!("{} · {path}", tr("Drive"))
        } else {
            path
        }
    }
}

pub(super) struct Choice {
    pub location: Location,
    pub project_name: Option<String>,
}

impl Choice {
    // Querying the mount table and workspace book is deliberately separate
    // from starting the index. The chooser never walks any project or disk.
    pub fn load(prefs: Preferences, selected: Option<&Location>) -> (Vec<Self>, bool) {
        let plan = Plan::load(prefs);
        let unavailable = selected.is_some_and(|loc| plan.verify(loc).is_none());
        let mut choices = Vec::new();
        if let Some(location) = plan.location(&plan.home, None) {
            choices.push(Self {
                location,
                project_name: None,
            });
        }
        for (_, root) in plan.volumes() {
            if root != plan.home {
                if let Some(location) = plan.location(&root, None) {
                    choices.push(Self {
                        location,
                        project_name: None,
                    });
                }
            }
        }
        for project in Registry::load().0.list().iter().filter(|p| !p.archived) {
            if let Some(location) = project
                .root
                .as_deref()
                .and_then(|path| plan.location(path, Some(project.id)))
            {
                choices.push(Self {
                    location,
                    project_name: Some(project.name.clone()),
                });
            }
        }
        (choices, unavailable)
    }
}

impl Plan {
    pub(super) fn location(&self, path: &Path, project: Option<u64>) -> Option<Location> {
        if !self.allowed(path) {
            return None;
        }
        let (volume, instance) = self.volume(path)?;
        if !self.home.starts_with(volume) && instance.is_none() {
            // Never use a reusable external mount path as its own ID.
            return None;
        }
        Some(Location {
            path: path.into(),
            project,
            volume: volume.into(),
            instance,
        })
    }

    pub(super) fn verify(&self, location: &Location) -> Option<fs::File> {
        if &self.location(&location.path, location.project)? != location {
            return None;
        }
        if let Some(id) = location.project {
            let registry = Registry::load().0;
            let project = registry.find(id)?;
            if project.archived || project.root.as_ref() != Some(&location.path) {
                return None;
            }
        }
        let file = self.folder(&location.path)?;
        if !file.metadata().ok()?.is_dir() || !readable(&file, true) {
            return None;
        }
        if !cfg!(test)
            && location.instance.is_some()
            && mount::instance(&location.path) != location.instance
        {
            return None;
        }
        Some(file)
    }
}

impl Preferences {
    // Lumen uses its own Hidden Files toggle during enumeration. An explicit
    // local directory in Lumen can be outside the palette's chosen index.
    pub fn browser() -> Self {
        Self {
            hidden: true,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Volume {
    Uuid(String),
    System(u64),
    Session { boot: String, instance: u64 },
}

fn filesystem_uuid(device: &Path) -> Option<String> {
    if cfg!(test) || !device.starts_with("/dev") {
        return None;
    }
    // Only consult udev's symlinks. Never open a disk or read a superblock.
    let target = device.canonicalize().ok()?;
    fs::read_dir("/dev/disk/by-uuid")
        .ok()?
        .flatten()
        .find_map(|entry| {
            (entry.path().canonicalize().ok()? == target)
                .then(|| entry.file_name().into_string().ok())?
        })
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedRoot {
    pub path: PathBuf,
    pub project: Option<u64>,
    volume: PathBuf,
    id: Volume,
    inode: u64,
}

impl SavedRoot {
    // Validate untrusted JSON without touching the user's folders.
    pub fn valid(&self) -> bool {
        [&self.path, &self.volume].into_iter().all(|p| {
            p.is_absolute()
                && p.to_str()
                    .is_some_and(|s| s.len() <= 4096 && !s.contains('\0'))
                && !p.components().any(|part| part == Component::ParentDir)
        }) && self.path.starts_with(&self.volume)
            && self.project != Some(0)
    }

    pub(super) fn capture(plan: &Plan, location: &Location) -> Option<Self> {
        let file = plan.verify(location)?;
        let meta = file.metadata().ok()?;
        let device = plan.device(&location.volume)?;
        let id = if let Some(uuid) = filesystem_uuid(device) {
            Volume::Uuid(uuid)
        } else if let Some(instance) = location.instance {
            // Without a UUID an external drive is only trusted for this
            // mount's lifetime. A /dev/sdX name and label can both be reused.
            let boot = if cfg!(test) {
                "fixture".to_owned()
            } else {
                fs::read_to_string("/proc/sys/kernel/random/boot_id")
                    .ok()?
                    .trim()
                    .to_owned()
            };
            if boot.is_empty() {
                return None;
            }
            Volume::Session { boot, instance }
        } else {
            Volume::System(meta.dev())
        };
        Some(Self {
            path: location.path.clone(),
            project: location.project,
            volume: location.volume.clone(),
            id,
            inode: meta.ino(),
        })
    }

    pub fn new(folder: &Path, selected: Option<&Location>) -> Option<(Self, Location)> {
        let plan = Plan::load(Preferences::browser());
        let loc = match selected {
            Some(scope) => scope.clone(),
            None => plan.location(folder, None)?,
        };
        let anchor = Self::capture(&plan, &loc)?;
        Some((anchor, loc))
    }

    pub(super) fn resolve(&self, plan: &Plan) -> Option<Location> {
        if !self.valid() {
            return None;
        }
        let location = plan.location(&self.path, self.project)?;
        if location.volume != self.volume || &Self::capture(plan, &location)? != self {
            return None;
        }
        Some(location)
    }

    pub fn current(&self) -> Option<Location> {
        self.resolve(&Plan::load(Preferences::browser()))
    }

    pub fn check(&self, folder: &Path, location: &Location) -> io::Result<()> {
        if self.path != folder || self.current().as_ref() != Some(location) {
            return Err(io::Error::new(io::ErrorKind::NotConnected, UNAVAILABLE));
        }
        Ok(())
    }
}
