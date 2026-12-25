//! A project is an Aster profile linked to a folder, not a Wayland virtual
//! desktop. Apps keep their real compositor lifetime. Only Aster-owned views,
//! settings and terminals follow the selected profile.
mod picker;

use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// Permissions are per project. File selection is deliberately off until
/// enabled, and enabling it still does not send anything to a model.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Access {
    pub overview: bool,
    pub files: bool,
    pub local_ai: bool,
    pub keep_results: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            overview: true,
            files: false,
            local_ai: true,
            keep_results: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub access: Access,
    #[serde(default)]
    pub archived: bool,
}

impl Project {
    fn home() -> Self {
        Self {
            id: 0,
            name: "Home".into(),
            // Home is the Phase 1 desktop. It is never an implicit grant
            // to enumerate the user's home directory.
            root: None,
            access: Access {
                overview: false,
                ..Access::default()
            },
            archived: false,
        }
    }

    pub fn location(&self) -> String {
        self.root
            .as_ref()
            .map_or_else(|| "Original desktop".into(), |p| p.display().to_string())
    }

    /// A formerly valid folder can be moved or replaced by a symlink while
    /// Aster is closed. Do not silently redirect work into another checkout.
    pub fn check_folder(&self) -> Result<(), String> {
        if let Some(path) = &self.root {
            if folder(path).as_ref() != Ok(path) {
                return Err(format!(
                    "{} is unavailable. Check its folder or reopen it at the new location.",
                    self.name
                ));
            }
        }
        Ok(())
    }
}

/// Canonical paths make a symlink, a relative path and an absolute path to
/// the same project select the same workspace. A directory name must be safe
/// to put in JSON, labels and the exact file picker without lossy conversion.
pub fn folder(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Choose an existing project folder.".into());
    }
    let path = fs::canonicalize(path).map_err(|e| format!("Could not open that folder. {e}"))?;
    if !path.is_dir() {
        return Err("Choose a folder, not an individual file.".into());
    }
    if !valid_path(&path) {
        return Err("Choose a folder with a readable UTF-8 path and no control characters.".into());
    }
    Ok(path)
}

fn valid_path(path: &Path) -> bool {
    path.is_absolute() && path.to_str().is_some_and(|s| !s.contains(char::is_control))
}

fn title(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 48 || text.contains(char::is_control) {
        return Err("Use a name of 1 to 48 characters on a single line.".into());
    }
    Ok(text.into())
}

/// Archived rows retain their identity, so reopening a folder can restore
/// the existing notes without reusing someone else's profile. There is no
/// operation in this module that writes to or deletes a project folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Registry {
    active: u64,
    entries: Vec<Project>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            active: 0,
            entries: vec![Project::home()],
        }
    }
}

impl Registry {
    pub fn load() -> (Self, Option<String>) {
        let file = config::directory().join("workspaces.json");
        let mut registry = match config::read::<Self>(&file) {
            Ok(book) if book.valid() => book,
            Err(e) if e.kind()==io::ErrorKind::NotFound => return (Self::default(), None),
            _ => return (Self::default(), Some("Workspace index is unreadable. Home is still available. Check workspaces.json before editing projects.".into())),
        };
        // A disconnected drive must never prevent the desktop starting. Keep
        // the index intact so reconnecting the drive restores the project.
        let notice = registry.active().check_folder().err();
        if notice.is_some() {
            registry.active = 0;
        }
        (registry, notice)
    }

    fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        let mut paths = HashSet::new();
        self.entries.first().is_some_and(|p| p.id == 0)
            && self.entries.iter().all(|p| {
                ids.insert(p.id)
                    && title(&p.name).is_ok()
                    && match (&p.root, p.id) {
                        (None, 0) => {
                            !p.archived && p.name == "Home" && !p.access.files && !p.access.overview
                        }
                        (Some(path), id) if id != 0 => valid_path(path) && paths.insert(path),
                        _ => false,
                    }
            })
            && self.find(self.active).is_some_and(|p| !p.archived)
    }

    /// A changed clone is written before any visible component is switched.
    /// Never replace a broken registry with a new empty list, even when the
    /// original JSON was valid but had duplicate keys or an unknown layout.
    pub fn save(&self) -> Result<(), String> {
        let path = config::directory().join("workspaces.json");
        match config::read::<Self>(&path) {
            Ok(existing) if existing.valid() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(
                "Workspace index needs recovery. Your existing workspaces.json was left untouched."
                    .into(),
            ),
        }
        if !self.valid() {
            return Err("Could not validate the new workspace settings.".into());
        }
        config::save("workspaces", self).map_err(|e| format!("Could not save workspaces. {e}"))
    }

    pub fn active(&self) -> &Project {
        self.find(self.active).expect("validated active workspace")
    }

    pub fn find(&self, id: u64) -> Option<&Project> {
        self.entries.iter().find(|p| p.id == id)
    }

    pub fn list(&self) -> &[Project] {
        &self.entries
    }

    fn edit(&mut self, id: u64) -> Result<&mut Project, String> {
        self.entries
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| "Workspace no longer exists.".into())
    }

    pub fn select(&mut self, id: u64) -> Result<(), String> {
        let project = self.edit(id)?;
        project.check_folder()?;
        project.archived = false;
        self.active = id;
        Ok(())
    }

    pub fn open(&mut self, path: &Path, name: &str) -> Result<(), String> {
        let root = folder(path)?;
        if let Some(p) = self.entries.iter().find(|p| p.root.as_ref() == Some(&root)) {
            return self.select(p.id);
        }
        // Never attach a preexisting directory (e.g. one left behind by a
        // manually reset index) to a fresh project. Home is always zero.
        let mut last = self.entries.iter().map(|p| p.id).max().unwrap_or(0);
        let id = loop {
            last = last.checked_add(1).ok_or("Workspace index is full.")?;
            if !config::directory_for(last)
                .try_exists()
                .map_err(|e| e.to_string())?
            {
                break last;
            }
        };
        let name = if name.trim().is_empty() {
            root.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Project")
                .chars()
                .take(48)
                .collect()
        } else {
            name.to_string()
        };
        self.entries.push(Project {
            id,
            name: title(&name)?,
            root: Some(root),
            access: Access::default(),
            archived: false,
        });
        self.active = id;
        Ok(())
    }

    pub fn update(&mut self, id: u64, name: &str, access: Access) -> Result<(), String> {
        let entry = self.edit(id)?;
        if id != 0 {
            entry.name = title(name)?;
        }
        entry.access = Access {
            overview: id != 0 && access.overview,
            files: id != 0 && access.overview && access.files,
            ..access
        };
        Ok(())
    }

    pub fn archive(&mut self, id: u64) -> Result<(), String> {
        if id == 0 {
            return Err("Home is always available.".into());
        }
        self.edit(id)?.archived = true;
        if self.active == id {
            self.active = 0;
        }
        Ok(())
    }

    pub fn neighbor(&self, forward: bool) -> u64 {
        let open: Vec<_> = self
            .entries
            .iter()
            .filter(|p| !p.archived)
            .map(|p| p.id)
            .collect();
        let index = open.iter().position(|&id| id == self.active).unwrap_or(0);
        open[(if forward {
            index + 1
        } else {
            index + open.len() - 1
        }) % open.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn aliases_and_reopening_keep_the_same_project() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("First project");
        fs::create_dir(&folder).unwrap();
        let alias = temp.path().join("alias");
        symlink(&folder, &alias).unwrap();
        let mut book = Registry::default();
        book.open(&folder, "").unwrap();
        let id = book.active().id;
        assert_eq!(book.active().name, "First project");
        book.update(
            id,
            "Renamed",
            Access {
                files: true,
                ..Access::default()
            },
        )
        .unwrap();
        book.archive(id).unwrap();
        assert_eq!(book.neighbor(true), 0);
        book.open(&alias, "unused").unwrap();
        assert_eq!(book.active().id, id);
        assert!(book.active().access.files);
        assert_eq!(book.active().name, "Renamed");
        assert_eq!(book.list().len(), 2);
        assert_eq!(book.neighbor(false), 0);
        let parsed: Registry =
            serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
        assert_eq!(book, parsed);
        assert!(parsed.valid());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }

    #[test]
    fn invalid_registry_or_retargeted_paths_never_select_another_folder() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("moved");
        fs::create_dir(&root).unwrap();
        let mut book = Registry::default();
        book.open(&root, "Example").unwrap();
        let id = book.active().id;
        book.select(0).unwrap();
        fs::rename(&root, temp.path().join("before")).unwrap();
        symlink(temp.path(), &root).unwrap();
        assert!(book.select(id).is_err());
        assert_eq!(book.active().id, 0);
        book.entries.push(book.entries[1].clone());
        assert!(!book.valid());
        assert!(book.archive(0).is_err());
    }

    #[test]
    fn home_has_no_folder_or_file_permissions() {
        let mut book = Registry::default();
        book.update(
            0,
            "Rename",
            Access {
                files: true,
                ..Access::default()
            },
        )
        .unwrap();
        assert!(book.valid());
        assert!(!book.active().access.files && book.active().root.is_none());
        assert_eq!(book.active().name, "Home");
        assert!(title(" ").is_err());
        assert!(title("Unsafe\nlabel").is_err());
    }
}
