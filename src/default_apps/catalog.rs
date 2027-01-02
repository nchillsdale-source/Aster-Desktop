//! All GIO queries and writes run on a worker. Only ordinary Rust values
//! cross back to GTK. A caller can select indices from a reviewed role,
//! never provide its own MIME types, shell commands or executable paths.

#[cfg(test)]
mod tests;

use gio::prelude::*;
use std::{
    collections::BTreeMap,
    fs::{self, Metadata, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) type Result<T> = std::result::Result<T, &'static str>;
const STALE: &str = "The app or its defaults changed. Choose again to review the latest settings.";
const UNSAFE: &str = "Cannot safely update mimeapps.list. Check the file and its permissions.";
const LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Role {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub group: &'static str,
    pub types: &'static [(&'static str, &'static str)],
}

// Keep this allowlist short and explicit. Choosing a browser should never
// also claim saved HTML files, nor should a photo viewer claim SVG source.
pub(super) const ROLES: &[Role] = &[
    Role {
        id: "browser",
        name: "Web Browser",
        icon: "aster-network",
        group: "Links",
        types: &[
            ("HTTP", "x-scheme-handler/http"),
            ("HTTPS", "x-scheme-handler/https"),
        ],
    },
    Role {
        id: "email",
        name: "Email",
        icon: "mail-send-symbolic",
        group: "Links",
        types: &[("Email Links", "x-scheme-handler/mailto")],
    },
    Role {
        id: "files",
        name: "File Manager",
        icon: "aster-files",
        group: "Files and Folders",
        types: &[("Folders", "inode/directory")],
    },
    Role {
        id: "text",
        name: "Text Editor",
        icon: "accessories-text-editor-symbolic",
        group: "Files and Folders",
        types: &[("Plain Text", "text/plain")],
    },
    Role {
        id: "pdf",
        name: "PDF Viewer",
        icon: "x-office-document-symbolic",
        group: "Files and Folders",
        types: &[("PDF Documents", "application/pdf")],
    },
    Role {
        id: "images",
        name: "Image Viewer",
        icon: "image-x-generic-symbolic",
        group: "Media",
        types: &[
            ("JPEG", "image/jpeg"),
            ("PNG", "image/png"),
            ("WebP", "image/webp"),
        ],
    },
    Role {
        id: "audio",
        name: "Audio Player",
        icon: "aster-headphones",
        group: "Media",
        types: &[
            ("MP3", "audio/mpeg"),
            ("FLAC", "audio/flac"),
            ("WAV", "audio/x-wav"),
        ],
    },
    Role {
        id: "video",
        name: "Video Player",
        icon: "video-x-generic-symbolic",
        group: "Media",
        types: &[
            ("MP4", "video/mp4"),
            ("WebM", "video/webm"),
            ("Matroska", "video/x-matroska"),
        ],
    },
];

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Handler {
    pub name: String,
    pub id: String,
}

impl Handler {
    fn read(app: &gio::AppInfo) -> Self {
        Self {
            name: clean(&app.display_name()),
            id: app.id().unwrap_or_default().to_string(),
        }
    }
}

fn clean(text: &str) -> String {
    crate::text::external_label(text, 128)
}

fn valid_id(id: &str) -> bool {
    id.len() <= 255
        && id.ends_with(".desktop")
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
}

/// An external editor or newly installed override can replace a desktop
/// entry without changing its ID. Compare the file identity too.
#[derive(Clone, PartialEq, Eq)]
struct Stamp(u64, u64, u64, i64, i64);

fn stamp(meta: &Metadata) -> Stamp {
    Stamp(
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Candidate {
    pub app: Handler,
    pub supported: Vec<usize>,
    stamp: Stamp,
}

fn candidate(info: &gio::AppInfo, role: Role) -> Option<Candidate> {
    let desktop = info.downcast_ref::<gio::DesktopAppInfo>()?;
    let app = Handler::read(info);
    if !info.should_show() || desktop.is_hidden() || !valid_id(&app.id) || app.name.is_empty() {
        return None;
    }
    let mimes = info.supported_types();
    let supported: Vec<_> = role
        .types
        .iter()
        .enumerate()
        .filter_map(|(i, (_, mime))| {
            let uri = mime.starts_with("x-scheme-handler/");
            let accepts = info.supports_uris() || (!uri && info.supports_files());
            (accepts && mimes.iter().any(|m| m.as_str() == *mime)).then_some(i)
        })
        .collect();
    if supported.is_empty() {
        return None;
    }
    let meta = fs::metadata(desktop.filename()?).ok()?;
    meta.is_file().then(|| Candidate {
        app,
        supported,
        stamp: stamp(&meta),
    })
}

fn current(mime: &str) -> Option<Handler> {
    let info = match mime.strip_prefix("x-scheme-handler/") {
        Some(scheme) => gio::AppInfo::default_for_uri_scheme(scheme),
        None => gio::AppInfo::default_for_type(mime, false),
    };
    info.as_ref().map(Handler::read)
}

#[derive(Clone)]
pub(super) struct Defaults {
    pub role: Role,
    pub current: Vec<Option<Handler>>,
}

impl Defaults {
    fn read(role: Role) -> Self {
        Self {
            role,
            current: role.types.iter().map(|(_, mime)| current(mime)).collect(),
        }
    }

    pub fn label(&self, index: usize) -> &str {
        self.current[index]
            .as_ref()
            .map_or_else(|| crate::locale::tr("No default"), |app| app.name.as_str())
    }

    pub fn summary(&self) -> &str {
        if self.current.windows(2).all(|pair| pair[0] == pair[1]) {
            self.label(0)
        } else {
            crate::locale::tr("Varies by format")
        }
    }

    pub fn changes(&self, app: &Candidate, index: usize) -> bool {
        app.supported.contains(&index)
            && self.current[index]
                .as_ref()
                .is_none_or(|old| old.id != app.app.id)
    }
}

pub(super) fn overview() -> Vec<Defaults> {
    ROLES.iter().copied().map(Defaults::read).collect()
}

/// GIO can recreate an unreadable or malformed configuration while writing.
/// Refuse such files rather than replacing unrelated associations. GIO owns
/// the actual update, so the final check is a stale-edit guard, not a lock.
fn profile(path: &Path) -> Result<Option<Stamp>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNSAFE),
    };
    let meta = file.metadata().map_err(|_| UNSAFE)?;
    // This file controls launches for the whole profile. Do not write
    // through another name, take over another owner's file, or accept a
    // file that any local user can edit. Keep private user groups working.
    // SAFETY: geteuid takes no arguments and cannot fail.
    let uid = unsafe { libc::geteuid() };
    if !meta.is_file()
        || meta.len() > LIMIT
        || meta.uid() != uid
        || meta.nlink() != 1
        || meta.mode() & 0o202 != 0o200
    {
        return Err(UNSAFE);
    }
    let mut text = String::new();
    (&file)
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| UNSAFE)?;
    if text.len() as u64 != meta.len()
        || text.contains('\0')
        || stamp(&file.metadata().map_err(|_| UNSAFE)?) != stamp(&meta)
    {
        return Err(UNSAFE);
    }
    if !text.trim().is_empty() {
        let key = glib::KeyFile::new();
        key.load_from_data(&text, glib::KeyFileFlags::NONE)
            .map_err(|_| UNSAFE)?;
        if ![
            "Default Applications",
            "Added Associations",
            "Removed Associations",
        ]
        .iter()
        .any(|name| key.has_group(name))
        {
            return Err(UNSAFE);
        }
    }
    Ok(Some(stamp(&meta)))
}

/// Both Settings and Lumen write the same XDG file. GIO follows a symlink
/// and can start a fresh file if it cannot parse the current one. Check the
/// file before a review and immediately before the write, on a worker.
fn reviewed_profile(previous: &Option<Stamp>) -> Result<()> {
    let path = glib::user_config_dir().join("mimeapps.list");
    // Ordinary unit tests and release smoke tests must not write user defaults.
    if cfg!(test) && !path.starts_with("/case/fixture")
        || !cfg!(test) && std::env::var_os("ASTER_TEST_MODE").is_some()
    {
        return Err("Saving defaults is disabled outside a disposable test profile in this mode.");
    }
    if profile(&path)? != *previous {
        return Err(STALE);
    }
    Ok(())
}

/// A one-file Open With may choose an app outside the Settings role list.
/// The chooser supplies the reviewed MIME type and the installed app ID.
/// An unsafe profile only disables remembering the choice, never Open once.
pub(crate) struct Association {
    mime: String,
    before: Option<Handler>,
    profile: Option<Stamp>,
}

impl Association {
    pub(crate) fn read(mime: String) -> Result<Self> {
        let profile = profile(&glib::user_config_dir().join("mimeapps.list"))?;
        let before = current(&mime);
        Ok(Self {
            mime,
            before,
            profile,
        })
    }

    pub(crate) fn label(&self) -> &str {
        self.before.as_ref().map_or("None", |handler| &handler.name)
    }

    pub(crate) fn save(self, id: &str) -> Result<()> {
        if !valid_id(id) || current(&self.mime) != self.before {
            return Err(STALE);
        }
        let app = gio::DesktopAppInfo::new(id).ok_or(STALE)?;
        if app.is_hidden() || !app.should_show() {
            return Err(STALE);
        }
        reviewed_profile(&self.profile)?;
        app.set_as_default_for_type(&self.mime)
            .map_err(|_| "Could not save the default application.")?;
        if current(&self.mime).is_none_or(|actual| actual.id != id) {
            return Err("Another desktop setting takes precedence over this choice.");
        }
        Ok(())
    }
}

pub(super) struct Choices {
    pub defaults: Defaults,
    pub apps: Vec<Candidate>,
    profile: Option<Stamp>,
}

impl Choices {
    pub fn read(role: Role) -> Result<Self> {
        let profile = profile(&glib::user_config_dir().join("mimeapps.list"))?;
        let mut apps = BTreeMap::new();
        let mut add = |info: gio::AppInfo| {
            if let Some(choice) = candidate(&info, role) {
                apps.insert(choice.app.id.clone(), choice);
            }
        };
        // Look up recommendations only on demand. The MIME database may
        // lag installation of the session's own file manager. Include it
        // by registered desktop ID if it actually declares folder support.
        for (_, mime) in role.types {
            for info in gio::AppInfo::recommended_for_type(mime) {
                add(info);
            }
        }
        if role.id == "files" {
            if let Some(lumen) = gio::DesktopAppInfo::new("io.asterdesktop.Lumen.desktop") {
                add(lumen.upcast());
            }
        }
        let mut apps: Vec<_> = apps.into_values().collect();
        apps.sort_by_cached_key(|entry| entry.app.name.to_lowercase());
        Ok(Self {
            defaults: Defaults::read(role),
            apps,
            profile,
        })
    }

    pub fn plan(&self, candidate: &Candidate, checked: Vec<usize>) -> Plan {
        Plan {
            before: self.defaults.clone(),
            profile: self.profile.clone(),
            target: candidate.clone(),
            checked,
        }
    }
}

pub(super) struct Plan {
    before: Defaults,
    profile: Option<Stamp>,
    target: Candidate,
    checked: Vec<usize>,
}

pub(super) struct Outcome {
    pub message: String,
    pub warning: bool,
}

impl Plan {
    fn reviewed(&self) -> bool {
        !self.checked.is_empty()
            && self.checked.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .checked
                .iter()
                .all(|&i| i < self.before.role.types.len() && self.before.changes(&self.target, i))
    }

    pub fn apply(self, cancelled: &AtomicBool) -> Result<Outcome> {
        if !self.reviewed() || !valid_id(&self.target.app.id) {
            return Err(STALE);
        }
        let role = self.before.role;
        let info = gio::DesktopAppInfo::new(&self.target.app.id)
            .ok_or(STALE)?
            .upcast::<gio::AppInfo>();
        if candidate(&info, role).as_ref() != Some(&self.target)
            || self
                .checked
                .iter()
                .any(|&i| current(role.types[i].1) != self.before.current[i])
        {
            return Err(STALE);
        }
        reviewed_profile(&self.profile)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(STALE);
        }

        // GIO commits each MIME type separately. Stop at the first
        // failure and report confirmed writes. Never reset an entire type
        // or attempt to undo another application's concurrent changes.
        let mut saved = Vec::new();
        for i in self.checked {
            let (label, mime) = role.types[i];
            // Each successful GIO write can replace the profile. Recheck
            // its safety before issuing a second write to the new file.
            let failure = if !saved.is_empty()
                && (cancelled.load(Ordering::Acquire)
                    || !matches!(
                        profile(&glib::user_config_dir().join("mimeapps.list")),
                        Ok(Some(_))
                    )) {
                Some("stopped before updating the default")
            } else if info.set_as_default_for_type(mime).is_err() {
                Some("could not save the default")
            } else if current(mime)
                .as_ref()
                .is_none_or(|actual| actual.id != self.target.app.id)
            {
                Some("a different desktop setting still takes precedence")
            } else {
                None
            };
            if let Some(error) = failure {
                let previous = if saved.is_empty() {
                    String::new()
                } else {
                    format!("Updated {}. ", saved.join(", "))
                };
                return Ok(Outcome {
                    warning: true,
                    message: format!(
                        "{previous}For {label}, {error}. Check the current defaults below."
                    ),
                });
            }
            saved.push(label);
        }
        Ok(Outcome {
            message: format!("{} now opens {}.", self.target.app.name, saved.join(", ")),
            warning: false,
        })
    }
}
