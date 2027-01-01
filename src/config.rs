//! Each feature owns a small, independently versionable JSON file. The terminal,
//! menu and widget editor never rewrite each other's settings or clipboard data.
pub(crate) mod export;
pub(crate) mod setup;

use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

pub fn directory() -> PathBuf {
    glib::user_config_dir().join("aster-desktop")
}

/// The original desktop is always Home (id 0). Only an opaque numeric key
/// reaches the profile path, never a user-visible name or a checkout path.
/// Passing this key explicitly also keeps a late callback from writing to a
/// different workspace merely because the user switched desktops.
pub fn directory_for(id: u64) -> PathBuf {
    if id == 0 {
        directory()
    } else {
        directory().join("projects").join(id.to_string())
    }
}

/// Keep one directory descriptor alive through the operation. The user's
/// configuration root may be a link, but neither projects/ nor a numeric
/// project directory may redirect reads or writes into a different profile.
pub(crate) struct ProfileDir(File);

impl ProfileDir {
    pub(crate) fn open(root: &Path, id: u64, create: bool) -> io::Result<Self> {
        if create {
            ensure_directory(root)?;
        }
        let root = Self(
            File::options()
                .read(true)
                .custom_flags(libc::O_DIRECTORY)
                .open(root)?,
        );
        if id == 0 {
            return Ok(root);
        }
        root.child("projects", create)?
            .child(&id.to_string(), create)
    }

    fn child(&self, name: &str, create: bool) -> io::Result<Self> {
        let path = self.path().join(name);
        let open = || {
            File::options()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(&path)
                .map(Self)
        };
        match open() {
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                // Create only this component beneath the pinned parent.
                match fs::DirBuilder::new().mode(0o700).create(&path) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
                    _ => open(),
                }
            }
            result => result,
        }
    }

    pub(crate) fn projects(root: &Path) -> io::Result<Self> {
        Self::open(root, 0, false)?.child("projects", false)
    }

    pub(crate) fn sync(&self) -> io::Result<()> {
        self.0.sync_all()
    }

    pub(crate) fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }
}

fn with_file<T>(
    id: u64,
    name: &str,
    create: bool,
    operation: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let root = directory();
    if id == 0 {
        // No project components to traverse for shared settings or Home.
        return operation(&root.join(name));
    }
    let dir = ProfileDir::open(&root, id, create)?;
    operation(&dir.path().join(name))
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    load_for(0, name)
}

pub fn load_for<T: DeserializeOwned + Default>(id: u64, name: &str) -> T {
    let result = with_file(id, &format!("{name}.json"), false, |path| {
        let result = read(path);
        if result
            .as_ref()
            .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
            && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        {
            // Preserve corrupt notes, but never make recovery links to
            // unsupported file types or a redirected project directory.
            let backup = path.with_extension(format!("invalid-{}", std::process::id()));
            if fs::hard_link(path, &backup).is_ok() {
                let saved =
                    directory_for(id).join(format!("{name}.invalid-{}", std::process::id()));
                eprintln!("Aster: saved a recovery copy at {}", saved.display());
            }
        }
        result
    });
    match result {
        Ok(value) => value,
        Err(err) if err.kind() == io::ErrorKind::NotFound => T::default(),
        Err(err) => {
            eprintln!("Aster: could not read {name} settings ({err})");
            T::default()
        }
    }
}

fn regular(path: &Path) -> io::Result<File> {
    regular_with_len(path).map(|(file, _)| file)
}

fn regular_with_len(path: &Path) -> io::Result<(File, u64)> {
    // Opening a FIFO on the GTK thread could block startup indefinitely.
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular settings file."));
    }
    Ok((file, metadata.len()))
}

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    read_limited(path, u64::MAX)
}

/// Parse normal preferences directly from a contiguous slice. Keep the
/// original streaming path for large histories without a size cap.
pub(crate) fn read_limited<T: DeserializeOwned>(path: &Path, limit: u64) -> io::Result<T> {
    const SLICE_LIMIT: u64 = 2 * 1024 * 1024;
    let (file, len) = regular_with_len(path)?;
    if len > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if len > SLICE_LIMIT && limit == u64::MAX {
        return serde_json::from_reader(io::BufReader::new(file)).map_err(io::Error::other);
    }
    // Profiles are replaced atomically. Check one extra byte on bounded
    // reads to reject files that grow after the size check.
    let mut input = file.take(len + 1);
    let value = if len <= SLICE_LIMIT {
        let mut bytes = Vec::with_capacity(len as usize + 1);
        input.read_to_end(&mut bytes)?;
        serde_json::from_slice(&bytes)
    } else {
        serde_json::from_reader(io::BufReader::new(&mut input))
    }
    .map_err(io::Error::other)?;
    if input.limit() != 1 {
        return Err(io::Error::other("Settings changed while reading."));
    }
    Ok(value)
}

/// A display name from the compositor or a saved profile is never a
/// filename component. Keep the original shared import in wallpaper.svg.
fn wallpaper_file(connector: Option<&str>) -> String {
    let Some(connector) = connector else {
        return "wallpaper.svg".into();
    };
    let key = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, connector.as_bytes())
        .expect("GLib supports SHA-256");
    format!("wallpaper-{key}.svg")
}

pub(crate) fn open_wallpaper(id: u64, connector: Option<&str>) -> io::Result<File> {
    with_file(id, &wallpaper_file(connector), false, regular)
}

pub(crate) fn save_wallpaper(id: u64, connector: Option<&str>, bytes: &[u8]) -> io::Result<()> {
    with_file(id, &wallpaper_file(connector), true, |path| {
        write_bytes(path, bytes)
    })
}

pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) -> io::Result<()> {
    save_for(0, name, value)
}

pub fn save_for<T: Serialize + ?Sized>(id: u64, name: &str, value: &T) -> io::Result<()> {
    with_file(id, &format!("{name}.json"), true, |path| write(path, value))
}

/// Serialize first, then replace by rename in the same directory. Readers
/// always see either the old complete document or the new one. The settings
/// directory and each created file are private, even on systems with umask 022.
pub(crate) fn write<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    write_bytes(path, &bytes)
}

/// Prepare the same private parent for a writer or an inotify reader.
/// GIO can only watch an existing directory immediately on first launch.
pub(crate) fn ensure_directory(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// The SVG importer uses the same private, atomic replacement for the
/// original unmodified artwork. Only a fixed profile-local path is supplied.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    ensure_directory(dir)?;
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other("Expected a regular settings file."))
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    // Keep the complete filename. A wallpaper worker and its Settings
    // page can write lock-screen.png and lock-screen.json concurrently.
    let temp = path.with_added_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_data()?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn settings_parse_exact_payloads_and_reject_trailing_or_redirected_data() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("test.json");
        let link = dir.path().join("linked.json");
        symlink(&source, &link).unwrap();
        for size in [0, 1024, 2 * 1024 * 1024 - 2, 2 * 1024 * 1024 + 1] {
            let value = "a".repeat(size);
            let mut json = serde_json::to_vec(&value).unwrap();
            let len = json.len() as u64;
            fs::write(&source, &json).unwrap();
            assert_eq!(read_limited::<String>(&source, len).unwrap(), value);
            assert!(read_limited::<String>(&source, len - 1).is_err());
            assert!(read::<String>(&link).is_err());
            json.extend_from_slice(b"\nfalse");
            fs::write(&source, json).unwrap();
            assert!(read::<String>(&source).is_err());
        }
    }

    #[test]
    fn wallpaper_copy_is_scoped_to_the_exact_connector() {
        assert_eq!(wallpaper_file(None), "wallpaper.svg");
        assert_ne!(wallpaper_file(Some("DP-1")), wallpaper_file(Some("DP-2")));
        for name in ["../../outside", "/tmp/file", "🌄"] {
            let file = wallpaper_file(Some(name));
            assert_eq!(Path::new(&file).components().count(), 1);
            assert!(file.starts_with("wallpaper-") && file.ends_with(".svg"));
        }
    }

    #[test]
    fn project_storage_pins_real_directories_below_the_config_root() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("actual");
        let alias = dir.path().join("xdg");
        let external = dir.path().join("other");
        fs::create_dir(&real).unwrap();
        fs::create_dir(&external).unwrap();
        symlink(&real, &alias).unwrap();
        let root = alias.join("aster-desktop");
        assert!(ProfileDir::open(&root, 5, false).is_err());
        assert!(!root.exists());
        let project = ProfileDir::open(&root, 5, true).unwrap();
        let folder = root.join("projects/5");
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let retained = root.join("projects/old");
        fs::rename(&folder, &retained).unwrap();
        symlink(&external, &folder).unwrap();
        write(&project.path().join("desktop.json"), &"notes").unwrap();
        assert_eq!(
            read::<String>(&retained.join("desktop.json")).unwrap(),
            "notes"
        );
        for create in [false, true] {
            assert!(ProfileDir::open(&root, 5, create).is_err());
        }
        fs::rename(root.join("projects"), root.join("old")).unwrap();
        symlink(&external, root.join("projects")).unwrap();
        assert!(ProfileDir::open(&root, 9, true).is_err());
        assert_eq!(fs::read_dir(external).unwrap().count(), 0);
    }

    #[test]
    fn same_stem_images_and_settings_have_independent_staging_files() {
        let temp = tempfile::tempdir().unwrap();
        let json = temp.path().join("lock-screen.json");
        let image = temp.path().join("lock-screen.png");
        let pending = image.with_added_extension(format!("{}.tmp", std::process::id()));
        fs::write(&pending, b"in progress").unwrap();
        write(&json, &true).unwrap();
        assert!(read::<bool>(&json).unwrap());
        assert!(write_bytes(&image, b"may not overwrite active writer").is_err());
        assert_eq!(fs::read(&pending).unwrap(), b"in progress");
        fs::remove_file(pending).unwrap();
        write_bytes(&image, b"image").unwrap();
        assert_eq!(fs::read(image).unwrap(), b"image");
        assert!(read::<bool>(&json).unwrap());
    }

    #[test]
    fn special_files_cannot_supply_or_receive_settings() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspaces.json");
        let source = temp.path().join("other.json");
        write(&source, &"private").unwrap();
        symlink(&source, &path).unwrap();
        assert!(read::<String>(&path).is_err());
        assert!(write(&path, &"replacement").is_err());
        assert!(path.is_symlink());
        assert_eq!(read::<String>(&source).unwrap(), "private");
        fs::remove_file(&path).unwrap();
        let fifo = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: the path remains NUL-terminated through this one call.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(read::<String>(&path).is_err());
        assert!(write(&path, &"replacement").is_err());
    }

    #[test]
    fn settings_are_private_and_replace_complete_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs/menu.json");
        write(&path, &["first", "second"]).unwrap();
        write(&path, &["updated"]).unwrap();
        assert_eq!(read::<Vec<String>>(&path).unwrap(), ["updated"]);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
