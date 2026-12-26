//! Only regular, bounded local files enter the parser. A chooser can also
//! name a FIFO, directory or symlink. O_NONBLOCK and O_NOFOLLOW apply to
//! the opened object, avoiding a separate unchecked metadata lookup.
use super::{schema::Snapshot, Result};
use serde::{
    de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer,
};
use serde_json::{Map, Value};
use std::{
    ffi::CString,
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const PORTABLE: u64 = 64 * 1024;
const MAX_PROFILE: u64 = 2 * 1024 * 1024;
const BAD: &str = "Choose a valid JSON document with unique field names.";

/// serde_json::Value normally keeps the last duplicate. On import that
/// could hide an option from a human reader. On the profile side it could
/// silently erase a field when merging a perfectly unrelated preference.
struct Unique(Value);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Decode;
        impl<'de> Visitor<'de> for Decode {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_bool<E>(self, x: bool) -> std::result::Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_u64<E>(self, x: u64) -> std::result::Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_i64<E>(self, x: i64) -> std::result::Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_f64<E>(self, x: f64) -> std::result::Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_str<E>(self, x: &str) -> std::result::Result<Unique, E> {
                Ok(Unique(x.into()))
            }
            fn visit_unit<E>(self) -> std::result::Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Unique, A::Error> {
                let mut out = Vec::new();
                while let Some(Unique(v)) = seq.next_element()? {
                    out.push(v);
                }
                Ok(Unique(Value::Array(out)))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Unique, A::Error> {
                let mut out = Map::new();
                while let Some((k, Unique(v))) = map.next_entry::<String, Unique>()? {
                    if out.insert(k, v).is_some() {
                        return Err(de::Error::custom(BAD));
                    }
                }
                Ok(Unique(Value::Object(out)))
            }
        }
        deserializer.deserialize_any(Decode)
    }
}

fn load(path: &Path, limit: u64) -> Result<Option<Value>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {
            return Err(
                "Could not open a regular local file. Check its permissions and avoid links."
                    .into(),
            )
        }
    };
    let too_big = || {
        format!(
            "Select a regular JSON file of at most {} KiB.",
            limit / 1024
        )
    };
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= limit)
    {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the selected file.")?;
    if bytes.len() as u64 > limit {
        return Err(too_big());
    }
    let Unique(doc) = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    Ok(Some(doc))
}

pub(super) fn preferences(root: &Path, key: &str) -> Result<Value> {
    load(&root.join(format!("{key}.json")), MAX_PROFILE)
        .map(|value| value.unwrap_or_else(|| Value::Object(Map::new())))
        .map_err(|_| format!("Check {key}.json in this profile. It could not be read safely."))
}

pub(super) fn journal<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match load(path, PORTABLE * 3 + 1024)? {
        None => Ok(T::default()),
        Some(v) => {
            serde_json::from_value(v).map_err(|_| "The saved restore plan is invalid.".into())
        }
    }
}

pub(super) fn import(path: &Path) -> Result<Snapshot> {
    if !path.is_absolute() {
        return Err("Choose an absolute path to a local backup.".into());
    }
    let value = load(path, PORTABLE)?.ok_or("No backup was found at this location.")?;
    let snapshot: Snapshot =
        serde_json::from_value(value).map_err(|_| "Choose an Aster settings backup.")?;
    snapshot.validate()?;
    Ok(snapshot)
}

fn publish(temp: &Path, destination: &Path) -> io::Result<()> {
    // RENAME_NOREPLACE checks the final name atomically, including when
    // the destination is a symlink. It also works on many removable media
    // which cannot hard-link an existing file into place.
    let source = CString::new(temp.as_os_str().as_bytes())?;
    let target = CString::new(destination.as_os_str().as_bytes())?;
    // SAFETY: both NUL-terminated path buffers stay live and immutable
    // through this one Linux filesystem call. No descriptors are owned.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// A portable export never replaces an existing file. A private temporary
/// name becomes visible at the destination only after all bytes are on disk.
pub(super) fn export(root: &Path, path: &Path, snapshot: &Snapshot) -> Result<()> {
    snapshot.validate()?;
    if !path.is_absolute()
        || path.extension().is_none_or(|e| e != "json")
        || !path.as_os_str().as_bytes().ends_with(b".json")
    {
        return Err("Enter an absolute filename ending in .json.".into());
    }
    let folder = path
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .ok_or("Choose an existing folder.")?;
    let profile = root
        .canonicalize()
        .map_err(|_| "The Aster profile is unavailable.")?;
    if folder.starts_with(profile) {
        return Err("Save your portable backup outside the Aster profile.".into());
    }
    let bytes = serde_json::to_vec_pretty(snapshot).map_err(|_| "Could not encode the backup.")?;
    if bytes.len() as u64 > PORTABLE {
        return Err("This backup exceeds the 64 KiB limit.".into());
    }
    // Use the same opened folder for creation, publication and cleanup.
    // A chooser alias can change while the write is in flight.
    let directory = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&folder)
        .map_err(|_| "Choose an accessible destination folder.")?;
    let pinned = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    let destination = pinned.join(path.file_name().ok_or("Choose a backup filename.")?);
    let temp = pinned.join(format!(
        ".aster-export-{}-{}.tmp",
        std::process::id(),
        glib::monotonic_time()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .map_err(|_| "Could not create the backup. Check the destination folder.")?;
    let result = file
        .write_all(&bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| publish(&temp, &destination));
    // The temporary name is the only path owned by this operation. Never
    // remove or truncate a destination somebody else may have created.
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    match result {
        Ok(()) => directory
            .sync_all()
            .map_err(|_| "Backup created. The folder could not be synced.".into()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Err("This file already exists. Choose a new filename.".into())
        }
        Err(e) => Err(format!("Could not publish the backup in this folder. {e}")),
    }
}

/// All profile writes use the existing 0600 same-directory atomic replace.
/// Sync the directory too so an interrupted restore can rely on its journal
/// reaching stable storage before the first profile document is changed.
pub(super) fn replace(root: &Path, name: &str, v: &impl serde::Serialize) -> Result<()> {
    let mut bytes =
        serde_json::to_vec_pretty(v).map_err(|_| "Could not encode the new settings.")?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_PROFILE {
        return Err("The updated preference file would be too large.".into());
    }
    crate::config::write_bytes(&root.join(name), &bytes)
        .and_then(|()| File::open(root)?.sync_all())
        .map_err(|_| {
            "Could not save Aster settings. Check profile permissions and free space.".into()
        })
}
