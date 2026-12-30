//! A startup choice is a visible desktop entry that the user added.
//! Store no command lines, arguments, file paths or environment overrides.
use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub(super) const FILE: &str = "startup-apps.json";
pub(super) const LIMIT: usize = 128;
const MAX_BYTES: u64 = 128 * 1024;

#[derive(Debug, Clone, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choices {
    pub apps: Vec<Choice>,
}

#[derive(Debug, Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice {
    pub desktop_id: String,
    pub enabled: bool,
}

pub(super) fn valid_id(id: &str) -> bool {
    id.len() <= 255
        && id != "io.asterdesktop.Shell.desktop"
        && id
            .strip_suffix(".desktop")
            .is_some_and(|name| !name.is_empty())
        && !id.contains('/')
        && !id.contains(char::is_control)
}

impl Choices {
    fn validate(&self) -> io::Result<()> {
        let mut seen = HashSet::new();
        if self.apps.len() > LIMIT
            || self
                .apps
                .iter()
                .any(|item| !valid_id(&item.desktop_id) || !seen.insert(item.desktop_id.as_str()))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    // This file grants ongoing launch permission. A malformed list must
    // fail closed and opening Settings must never replace it with defaults.
    pub fn read(path: &Path) -> io::Result<Self> {
        let file = match File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(path)
        {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            other => other?,
        };
        let meta = file.metadata()?;
        // SAFETY: geteuid takes no parameters and returns the process's effective UID.
        if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o022 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let current: Self = serde_json::from_slice(&bytes)?;
        current.validate()?;
        Ok(current)
    }

    pub fn selected(&self, id: &str) -> bool {
        self.apps.iter().any(|choice| choice.desktop_id == id)
    }

    /// Do not overwrite an externally edited file with choices from a
    /// stale form. The caller only updates the UI after an atomic save.
    pub fn save(&self, path: &Path, next: &Self) -> io::Result<()> {
        next.validate()?;
        if Self::read(path)? != *self {
            return Err(io::ErrorKind::InvalidData.into());
        }
        config::write(path, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };

    fn example() -> Choices {
        Choices {
            apps: vec![Choice {
                desktop_id: "brave-origin.desktop".into(),
                enabled: true,
            }],
        }
    }

    #[test]
    fn only_explicit_unique_installed_ids_are_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(Choices::read(&path).unwrap(), Choices::default());
        assert!(!path.exists());
        assert!(valid_id("org.example.Something.desktop"));
        for invalid in [
            "",
            ".desktop",
            "echo",
            "/tmp/app.desktop",
            "apps/name.desktop",
            "a\0b.desktop",
            "a\nb.desktop",
            "io.asterdesktop.Shell.desktop",
        ] {
            assert!(!valid_id(invalid), "{invalid:?}");
        }
        for malformed in [
            br#"{}"#.as_slice(),
            br#"{"apps":[{"desktop_id":"app.desktop"}]}"#,
            br#"{"apps":[{"desktop_id":"app.desktop","enabled":true,"exec":"other"}]}"#,
            br#"{"apps":[{"desktop_id":"app.desktop","enabled":true},{"desktop_id":"app.desktop","enabled":false}]}"#,
            br#"{"apps":[{"desktop_id":"../app.desktop","enabled":true}]}"#,
        ] {
            fs::write(&path, malformed).unwrap();
            assert!(Choices::read(&path).is_err());
            assert!(Choices::default().save(&path, &example()).is_err());
            assert_eq!(fs::read(&path).unwrap(), malformed);
        }
        let too_many = Choices {
            apps: (0..=LIMIT)
                .map(|i| Choice {
                    desktop_id: format!("app-{i}.desktop"),
                    enabled: true,
                })
                .collect(),
        };
        assert!(too_many.validate().is_err());
    }

    #[test]
    fn changes_are_private_atomic_and_never_replace_unreadable_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let first = example();
        let mut disabled = first.clone();
        disabled.apps[0].enabled = false;
        Choices::default().save(&path, &first).unwrap();
        assert_eq!(Choices::read(&path).unwrap(), first);
        assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
        first.save(&path, &disabled).unwrap();
        assert!(first.save(&path, &Choices::default()).is_err());
        assert_eq!(Choices::read(&path).unwrap(), disabled);
        disabled.save(&path, &Choices::default()).unwrap();
        assert_eq!(Choices::read(&path).unwrap(), Choices::default());
        let linked = dir.path().join("redirect");
        symlink(&path, &linked).unwrap();
        assert!(Choices::read(&linked).is_err());
        assert!(Choices::default().save(&linked, &first).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(Choices::read(&path).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(Choices::read(&path).is_err());
    }
}
