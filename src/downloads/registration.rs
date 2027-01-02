//! Browser setup is a per-user action, never an RPM hook. A browser
//! permission is deliberately separate from portable desktop settings.
use crate::config::{self, ProfileDir};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

const HOST_NAME: &str = "io.asterdesktop.lumen";
const FILE: &str = "io.asterdesktop.lumen.json";
const FIREFOX_ID: &str = "lumen-downloads@asterdesktop.org";
pub(super) const PERMISSION: &str = "browser-downloads";
const SCRIPT: &[u8] = include_bytes!("../../assets/downloads/connector.js");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PREVIOUS_VERSION: &str = "1.0.0-alpha.8";

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Consent {
    enabled: bool,
}

pub(super) fn enabled() -> bool {
    !crate::session::recovery()
        && config::private_profile::<Consent>(0, PERMISSION, 1024).is_ok_and(|c| c.enabled)
}
pub(super) fn allow(enabled: bool) -> io::Result<()> {
    // Don't replace a settings file that needs repair.
    let _ = config::private_profile::<Consent>(0, PERMISSION, 1024)?;
    config::save(PERMISSION, &Consent { enabled })
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Browser {
    Firefox,
    Chromium,
    Chrome,
    Brave,
    BraveOrigin,
}

impl Browser {
    pub(super) const ALL: [Self; 5] = [
        Self::Firefox,
        Self::Brave,
        Self::BraveOrigin,
        Self::Chromium,
        Self::Chrome,
    ];
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Firefox => "Firefox",
            Self::Chromium => "Chromium",
            Self::Chrome => "Google Chrome",
            Self::Brave => "Brave",
            Self::BraveOrigin => "Brave Origin",
        }
    }

    fn host_directory(self, home: &Path, config: &Path, create: bool) -> io::Result<ProfileDir> {
        let (base, folder, child) = match self {
            Self::Firefox => (home, ".mozilla", "native-messaging-hosts"),
            Self::Chromium => (config, "chromium", "NativeMessagingHosts"),
            Self::Chrome => (config, "google-chrome", "NativeMessagingHosts"),
            Self::Brave | Self::BraveOrigin => {
                let channel = if self == Self::Brave {
                    "Brave-Browser"
                } else {
                    "Brave-Origin"
                };
                return ProfileDir::open(config, 0, create)?
                    .child("BraveSoftware", create)?
                    .child(channel, create)?
                    .child("NativeMessagingHosts", create);
            }
        };
        ProfileDir::open(base, 0, create)?
            .child(folder, create)?
            .child(child, create)
    }

    fn native_manifest(self, host: &Path) -> io::Result<Vec<u8>> {
        if !host.is_absolute() || host.to_str().is_none() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut data = serde_json::json!({
            "name":HOST_NAME, "description":"Lumen Transfer Manager", "type":"stdio", "path":host
        });
        if self == Self::Firefox {
            data["allowed_extensions"] = serde_json::json!([FIREFOX_ID]);
        } else {
            data["allowed_origins"] =
                serde_json::json!([self.origin().ok_or(io::ErrorKind::InvalidInput)?]);
        }
        serde_json::to_vec_pretty(&data).map_err(io::Error::other)
    }

    // Separate stable extension IDs let a user disconnect exactly one
    // channel even when several Chromium-based browsers are open. Only
    // the public key material for these unpacked extensions is bundled.
    fn chromium(self) -> Option<(&'static str, &'static str)> {
        let (name, key) = match self {
            Self::Firefox => return None,
            Self::Brave => ("brave", include_str!("../../assets/downloads/brave.pub")),
            Self::BraveOrigin => (
                "brave-origin",
                include_str!("../../assets/downloads/brave-origin.pub"),
            ),
            Self::Chromium => (
                "chromium",
                include_str!("../../assets/downloads/chromium.pub"),
            ),
            Self::Chrome => ("chrome", include_str!("../../assets/downloads/chrome.pub")),
        };
        Some((name, key.trim()))
    }

    fn origin(self) -> Option<String> {
        let (_, key) = self.chromium()?;
        let mut hash = glib::Checksum::new(glib::ChecksumType::Sha256)?;
        hash.update(&glib::base64_decode(key));
        let id: String = hash
            .digest()
            .into_iter()
            .take(16)
            .flat_map(|byte| [byte >> 4, byte & 15])
            .map(|digit| char::from(b'a' + digit))
            .collect();
        Some(format!("chrome-extension://{id}/"))
    }

    fn extension(self) -> io::Result<(&'static str, Vec<u8>)> {
        if let Some((family, key)) = self.chromium() {
            let mut manifest: serde_json::Value =
                serde_json::from_slice(include_bytes!("../../assets/downloads/chromium.json"))
                    .map_err(io::Error::other)?;
            manifest["key"] = key.into();
            Ok((
                family,
                serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?,
            ))
        } else {
            Ok((
                "firefox",
                include_bytes!("../../assets/downloads/firefox.json").to_vec(),
            ))
        }
    }

    fn source(self, config: &Path, version: &str, create: bool) -> io::Result<PathBuf> {
        let (family, manifest) = self.extension()?;
        // Version the unpacked source instead of replacing changed files.
        // The native host remains the installed, tested executable.
        let folder = format!("lumen-{family}-{version}");
        let ext = ProfileDir::open(config, 0, create)?
            .child("aster-desktop", create)?
            .child(&folder, create)?;
        for (file, expected) in [
            ("manifest.json", manifest.as_slice()),
            ("connector.js", SCRIPT),
        ] {
            if create {
                publish(&ext, file, expected)?;
            } else {
                let contents =
                    config::read_private_bytes(&ext.path().join(file), expected.len() as u64)
                        .map_err(|_| io::ErrorKind::InvalidData)?;
                if contents != expected {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
        }
        if create {
            ext.sync()?;
        }
        Ok(config.join("aster-desktop").join(folder))
    }

    // Unpacked extensions are loaded by path. Preserve the previous path only
    // when its source still matches this build and the new folder is absent.
    fn available_source(self, config: &Path) -> io::Result<PathBuf> {
        match self.source(config, VERSION, false) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.source(config, PREVIOUS_VERSION, false)
            }
            result => result,
        }
    }

    pub(super) fn prepared(self) -> Option<PathBuf> {
        self.granted()
            .then(|| self.available_source(&glib::user_config_dir()).ok())
            .flatten()
    }

    fn create(self, home: &Path, config: &Path, host: &Path) -> io::Result<PathBuf> {
        let source = self.source(config, VERSION, true)?;
        let directory = self.host_directory(home, config, true)?;
        publish(&directory, FILE, &self.native_manifest(host)?)?;
        directory.sync()?;
        Ok(source)
    }

    pub(super) fn prepare(self) -> io::Result<PathBuf> {
        if !enabled() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.create(&glib::home_dir(), &glib::user_config_dir(), &helper()?)
    }

    fn registration(self, home: &Path, config: &Path, host: &Path) -> io::Result<ProfileDir> {
        let directory = self.host_directory(home, config, false)?;
        if config::read_private_bytes(&directory.path().join(FILE), 4096)?
            != self.native_manifest(host)?
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(directory)
    }

    fn registered(self, host: &Path) -> io::Result<ProfileDir> {
        self.registration(&glib::home_dir(), &glib::user_config_dir(), host)
    }

    pub(super) fn installed(self) -> bool {
        helper().is_ok_and(|h| self.registered(&h).is_ok())
    }

    pub(super) fn granted(self) -> bool {
        enabled() && self.installed()
    }

    pub(super) fn disconnect(self) -> io::Result<()> {
        self.remove(&glib::home_dir(), &glib::user_config_dir(), &helper()?)
    }

    fn remove(self, home: &Path, config: &Path, host: &Path) -> io::Result<()> {
        let dir = self.registration(home, config, host)?;
        fs::remove_file(dir.path().join(FILE))?;
        dir.sync()
    }

    pub(super) fn invocation(args: &[std::ffi::OsString]) -> Option<Self> {
        if !enabled() {
            return None;
        }
        match args {
            [path, id]
                if id == FIREFOX_ID && Path::new(path).file_name() == Some(OsStr::new(FILE)) =>
            {
                let origin = Self::Firefox;
                let expected = origin.registered(&helper().ok()?).ok()?;
                let a = fs::symlink_metadata(expected.path().join(FILE)).ok()?;
                let b = fs::symlink_metadata(path).ok()?;
                ((a.dev(), a.ino()) == (b.dev(), b.ino())).then_some(origin)
            }
            [origin] => Self::ALL.into_iter().find(|browser| {
                browser.origin().is_some_and(|id| origin == OsStr::new(&id)) && browser.installed()
            }),
            _ => None,
        }
    }
}

fn helper() -> io::Result<PathBuf> {
    trusted_helper(&std::env::current_exe()?)
}

// The browser will launch the registered path by name later. Check the
// installation root and both sides of the script → executable lookup.
fn trusted_helper(exe: &Path) -> io::Result<PathBuf> {
    let root = exe
        .parent()
        .and_then(Path::parent)
        .ok_or(io::ErrorKind::NotFound)?;
    let scripts = root.join("scripts");
    let path = scripts.join("lumen-browser-host");
    let deny = || io::Error::from(io::ErrorKind::PermissionDenied);
    // SAFETY: geteuid reads the effective UID and has no preconditions.
    let uid = unsafe { libc::geteuid() };
    if !exe.is_absolute() || root.join("dist/aster-desktop") != exe {
        return Err(deny());
    }
    for entry in [root, &scripts, &root.join("dist"), &path, exe] {
        let meta = fs::symlink_metadata(entry)?;
        let executable = entry == path || entry == exe;
        if (meta.uid() != 0 && meta.uid() != uid)
            || meta.permissions().mode() & 0o022 != 0
            || (executable && (!meta.is_file() || meta.permissions().mode() & 0o111 == 0))
            || (!executable && !meta.is_dir())
        {
            return Err(deny());
        }
    }
    Ok(path)
}

// Repeated setup is idempotent. Never overwrite a different registration
// or follow links to an unrelated extension or browser configuration.
fn publish(folder: &ProfileDir, name: &str, bytes: &[u8]) -> io::Result<()> {
    let parent = folder.path();
    match folder.publish_new(name, bytes) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if config::read_private_bytes(&parent.join(name), 256 * 1024)? == bytes {
                Ok(())
            } else {
                Err(e)
            }
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    #[test]
    fn helper_requires_trusted_installation_directories_and_executables() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let scripts = root.join("scripts");
        let dist = root.join("dist");
        let host = scripts.join("lumen-browser-host");
        let exe = dist.join("aster-desktop");
        for dir in [&scripts, &dist] {
            fs::create_dir(dir).unwrap();
        }
        for file in [&exe, &host] {
            fs::write(file, b"fixture").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        for entry in [&scripts, &dist, &exe, &host] {
            assert_eq!(trusted_helper(&exe).unwrap(), host);
            fs::set_permissions(entry, fs::Permissions::from_mode(0o775)).unwrap();
            assert!(trusted_helper(&exe).is_err());
            fs::set_permissions(entry, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::rename(&scripts, root.join("moved")).unwrap();
        symlink(root.join("moved"), &scripts).unwrap();
        assert!(trusted_helper(&exe).is_err());
    }

    #[test]
    fn setup_is_private_repeatable_and_never_replaces_another_registration() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let conf = home.join(".config");
        let host = home.join("Aster Desktop/host");
        let mut origins = std::collections::HashSet::new();
        for family in Browser::ALL {
            if let Some(origin) = family.origin() {
                assert!(origin.starts_with("chrome-extension://"));
                assert!(origins.insert(origin));
            }
            let ext = family.create(home, &conf, &host).unwrap();
            assert_eq!(ext, family.create(home, &conf, &host).unwrap());
            let m: serde_json::Value =
                config::read_private_limited(&ext.join("manifest.json"), 4096).unwrap();
            assert_eq!(
                m["permissions"],
                serde_json::json!(["downloads", "nativeMessaging"])
            );
            assert_eq!(m["incognito"], "not_allowed");
            assert!(!m.as_object().unwrap().contains_key("host_permissions"));
            assert_eq!(fs::read(ext.join("connector.js")).unwrap(), SCRIPT);
            let d = family.host_directory(home, &conf, false).unwrap();
            let f = d.path().join(FILE);
            assert_eq!(
                fs::read(&f).unwrap(),
                family.native_manifest(&host).unwrap()
            );
            fs::write(&f, b"keep").unwrap();
            assert!(family.create(home, &conf, &host).is_err());
            assert_eq!(fs::read(&f).unwrap(), b"keep");
            fs::remove_file(&f).unwrap();
            symlink(ext.join("manifest.json"), &f).unwrap();
            assert!(family.create(home, &conf, &host).is_err());
        }
    }
    #[test]
    fn upgrade_recognizes_only_unchanged_sources_and_removes_only_our_host() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let conf = home.join(".config");
        let host = home.join("Aster Desktop/host");
        for browser in Browser::ALL {
            assert!(browser.available_source(&conf).is_err());
            let old = browser.source(&conf, PREVIOUS_VERSION, true).unwrap();
            let directory = browser.host_directory(home, &conf, true).unwrap();
            publish(&directory, FILE, &browser.native_manifest(&host).unwrap()).unwrap();
            assert!(browser.registration(home, &conf, &host).is_ok());
            assert_eq!(browser.available_source(&conf).unwrap(), old);
            let current = browser.create(home, &conf, &host).unwrap();
            assert_ne!(current, old);
            assert_eq!(browser.available_source(&conf).unwrap(), current);
            fs::write(current.join("connector.js"), b"changed").unwrap();
            assert!(browser.available_source(&conf).is_err());
            fs::remove_file(current.join("connector.js")).unwrap();
            assert!(browser.available_source(&conf).is_err());
            symlink(old.join("connector.js"), current.join("connector.js")).unwrap();
            assert!(browser.available_source(&conf).is_err());
            fs::remove_dir_all(current).unwrap();
            fs::write(old.join("manifest.json"), b"changed").unwrap();
            assert!(browser.available_source(&conf).is_err());
            assert!(browser
                .remove(home, &conf, &home.join("different"))
                .is_err());
            browser.remove(home, &conf, &host).unwrap();
            assert!(!directory.path().join(FILE).exists());
            assert_eq!(fs::read(old.join("manifest.json")).unwrap(), b"changed");
        }
    }

    #[test]
    fn prepare_rejects_redirected_browser_configuration_and_relative_helpers() {
        let temp = tempfile::tempdir().unwrap();
        let d = temp.path();
        let elsewhere = d.join("redirect");
        fs::create_dir(&elsewhere).unwrap();
        symlink(&elsewhere, d.join(".mozilla")).unwrap();
        assert!(Browser::Firefox
            .create(d, &d.join(".config"), &d.join("host"))
            .is_err());
        assert_eq!(fs::read_dir(elsewhere).unwrap().count(), 0);
        assert!(Browser::Chrome
            .native_manifest(Path::new("relative"))
            .is_err());
    }
}
