//! Each feature owns a small, independently versionable JSON file. The terminal,
//! menu and widget editor never rewrite each other's settings or clipboard data.
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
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

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    load_for(0, name)
}

pub fn load_for<T: DeserializeOwned + Default>(id: u64, name: &str) -> T {
    let path = directory_for(id).join(format!("{name}.json"));
    match read(&path) {
        Ok(value) => value,
        Err(err) if err.kind() == io::ErrorKind::NotFound => T::default(),
        Err(err) => {
            // A corrupt file can contain irreplaceable notes. Keep its bytes
            // for recovery before a later successful save replaces the file.
            let backup = path.with_extension(format!("invalid-{}", std::process::id()));
            if fs::hard_link(&path, &backup).is_ok() {
                eprintln!("Aster: saved a recovery copy at {}", backup.display());
            }
            eprintln!("Aster: could not read {name} settings ({err})");
            T::default()
        }
    }
}

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let file = fs::File::open(path)?;
    serde_json::from_reader(io::BufReader::new(file)).map_err(io::Error::other)
}

pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) -> io::Result<()> {
    save_for(0, name, value)
}

pub fn save_for<T: Serialize + ?Sized>(id: u64, name: &str, value: &T) -> io::Result<()> {
    write(&directory_for(id).join(format!("{name}.json")), value)
}

/// Serialize first, then replace by rename in the same directory. Readers
/// always see either the old complete document or the new one. The settings
/// directory and each created file are private, even on systems with umask 022.
fn write<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    write_bytes(path, &bytes)
}

/// The SVG importer uses the same private, atomic replacement for the
/// original unmodified artwork. Only a fixed profile-local path is supplied.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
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
    use std::os::unix::fs::PermissionsExt;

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
