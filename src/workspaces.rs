//! A project is an Aster profile linked to a folder. Selecting it switches
//! shell views, settings and terminals, and restores its assigned windows in
//! place. Assignments and focus history live only on the session connection.
mod history;
mod picker;

use crate::{assistant::ollama::ContextWindow, config};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

// The index contains persistent folder and assistant permissions. Use the
// same generous ceiling for reads and writes, including archived projects.
const INDEX_BYTES: u64 = 16 * 1024 * 1024;

/// Permissions are per project. File selection is deliberately off until
/// enabled, and enabling it still does not send anything to a model.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Access {
    pub overview: bool,
    pub files: bool,
    /// Explicitly opt in to reading multiple text files per search.
    /// Old file-preview grants cover only the file chosen by the user.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub search: bool,
    // Separate, opt-in capabilities. Each also requires file previews and
    // a one-time approval in the active project's Agent Center.
    pub edits: bool,
    pub commands: bool,
    pub local_ai: bool,
    // Keep old profiles byte-compatible with earlier versions until a user
    // chooses an explicit override. A context size grants no extra access.
    #[serde(skip_serializing_if = "ContextWindow::is_default")]
    pub(crate) local_context: ContextWindow,
    // A separate, default-deny grant. Existing Phase 2 projects may allow
    // Ollama but must never inherit permission to use a provider's CLI.
    pub external_ai: bool,
    pub keep_results: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            overview: true,
            files: false,
            search: false,
            edits: false,
            commands: false,
            local_ai: true,
            local_context: ContextWindow::default(),
            external_ai: false,
            keep_results: false,
        }
    }
}

impl Access {
    /// Compare every current and future grant. The local model's token
    /// budget is a preference and cannot authorize access to new data.
    pub(crate) fn same_permissions(self, other: Self) -> bool {
        Self {
            local_context: other.local_context,
            ..self
        } == other
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
            .map_or_else(|| "Original Desktop".into(), |p| p.display().to_string())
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

    fn check_storage(&self, profile: &Path) -> Result<(), String> {
        if self.id == 0 {
            return Ok(());
        }
        match config::ProfileDir::open(profile, self.id, false) {
            // A new project may not have saved any preferences yet.
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(format!(
                "Could not open settings for {}. Check projects/{} for links and permissions.",
                self.name, self.id
            )),
        }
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
#[serde(deny_unknown_fields)]
pub struct Registry {
    active: u64,
    // If the project drive was missing on startup we display Home, while
    // the saved selection still belongs to the project on that drive.
    #[serde(skip)]
    fallback_from: Option<u64>,
    entries: Vec<Project>,
    /// Written in the same atomic replacement as a confirmed opt-out.
    /// Older profiles have no pending cleanup and need no migration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    history_cleanup: Vec<u64>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            active: 0,
            fallback_from: None,
            entries: vec![Project::home()],
            history_cleanup: Vec::new(),
        }
    }
}

impl Registry {
    pub fn load() -> (Self, Option<String>) {
        Self::load_at(&config::directory().join("workspaces.json"))
    }

    fn load_at(file: &Path) -> (Self, Option<String>) {
        let mut registry = match config::read_private_limited::<Self>(file, INDEX_BYTES) {
            Ok(book) if book.valid() => book,
            Err(e) if e.kind()==io::ErrorKind::NotFound => return (Self::default(), None),
            _ => return (Self::default(), Some("Workspace index is unreadable. Home is still available. Check workspaces.json before editing projects.".into())),
        };
        // A disconnected drive must never prevent the desktop starting. Keep
        // the index intact so reconnecting the drive restores the project.
        let active = registry.active();
        let notice = active
            .check_folder()
            .and_then(|()| active.check_storage(file.parent().unwrap_or(Path::new("."))))
            .err();
        if notice.is_some() {
            registry.fallback_from = Some(registry.active);
            registry.active = 0;
        }
        (registry, notice)
    }

    fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        let mut paths = HashSet::new();
        let mut pending: HashSet<_> = self.history_cleanup.iter().copied().collect();
        pending.len() == self.history_cleanup.len()
            && self.entries.first().is_some_and(|p| p.id == 0)
            && self.entries.iter().all(|p| {
                ids.insert(p.id)
                    && (!pending.remove(&p.id) || !p.access.keep_results)
                    && title(&p.name).is_ok()
                    && (!p.access.files || p.access.overview)
                    && (!(p.access.search || p.access.edits || p.access.commands) || p.access.files)
                    && match (&p.root, p.id) {
                        (None, 0) => {
                            !p.archived && p.name == "Home" && !p.access.files && !p.access.overview
                        }
                        (Some(path), id) if id != 0 => valid_path(path) && paths.insert(path),
                        _ => false,
                    }
            })
            && pending.is_empty()
            && self.find(self.active).is_some_and(|p| !p.archived)
    }

    fn matches_disk(&self, disk: &Self) -> bool {
        self.fallback_from.unwrap_or(self.active) == disk.active
            && self.entries == disk.entries
            && self.history_cleanup == disk.history_cleanup
    }

    /// The shell lock excludes other Aster writers, but a user can still
    /// replace the file. Do not silently undo a revocation, lose projects
    /// or forget pending history cleanup when saving a stale draft.
    pub fn save(&mut self, previous: &Self) -> Result<(), String> {
        self.save_at(&config::directory().join("workspaces.json"), previous)
    }

    fn save_at(&mut self, path: &Path, previous: &Self) -> Result<(), String> {
        let existing = match config::read_private_limited::<Self>(path, INDEX_BYTES) {
            Ok(existing) if existing.valid() => existing,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            _ => return Err(
                "Workspace index needs recovery. Your existing workspaces.json was left untouched."
                    .into(),
            ),
        };
        if !previous.matches_disk(&existing) {
            return Err(
                "The workspace index changed on disk. Restart Aster to load the new settings."
                    .into(),
            );
        }
        if !self.valid() {
            return Err("Could not validate the new workspace settings.".into());
        }
        let mut bytes = serde_json::to_vec_pretty(self)
            .map_err(|_| "Could not validate the new workspace settings.")?;
        bytes.push(b'\n');
        if bytes.len() as u64 > INDEX_BYTES {
            return Err("The workspace index is full. Your previous settings were kept.".into());
        }
        config::write_bytes(path, &bytes).map_err(|e| format!("Could not save workspaces. {e}"))?;
        self.fallback_from = None;
        Ok(())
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
        project.check_storage(&config::directory())?;
        project.archived = false;
        self.active = id;
        Ok(())
    }

    // A reset index may leave notes, grants and history under old IDs.
    // Reserve every existing directory entry, including dangling links.
    fn next_id(&self, profile: &Path) -> Result<u64, String> {
        let projects =
            match config::ProfileDir::projects(profile) {
                Ok(dir) => Some(dir),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(_) => return Err(
                    "Check the projects folder in your Aster profile for links and permissions."
                        .into(),
                ),
            };
        let mut last = self.entries.iter().map(|p| p.id).max().unwrap_or(0);
        loop {
            last = last.checked_add(1).ok_or("Workspace index is full.")?;
            let Some(dir) = &projects else {
                return Ok(last);
            };
            match fs::symlink_metadata(dir.path().join(last.to_string())) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(last),
                Ok(_) => (),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    pub fn open(&mut self, path: &Path, name: &str) -> Result<(), String> {
        let root = folder(path)?;
        if let Some(p) = self.entries.iter().find(|p| p.root.as_ref() == Some(&root)) {
            return self.select(p.id);
        }
        let id = self.next_id(&config::directory())?;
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
        if access.keep_results && self.history_pending(id) {
            return Err("Finish clearing saved history before enabling it again.".into());
        }
        let entry = self.edit(id)?;
        let clear_history = entry.access.keep_results && !access.keep_results;
        if id != 0 {
            entry.name = title(name)?;
        }
        entry.access = Access {
            overview: id != 0 && access.overview,
            files: id != 0 && access.overview && access.files,
            search: id != 0 && access.overview && access.files && access.search,
            edits: id != 0 && access.overview && access.files && access.edits,
            commands: id != 0 && access.overview && access.files && access.commands,
            ..access
        };
        if clear_history {
            self.history_cleanup.push(id);
        }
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
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn shared_workspace_grants_remain_untouched_until_private_again() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("workspaces.json");
        let mut original = Registry::default();
        let mut access = original.active().access;
        access.external_ai = true;
        original.update(0, "Home", access).unwrap();
        original.save_at(&file, &Registry::default()).unwrap();
        let bytes = fs::read(&file).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        let (mut home, message) = Registry::load_at(&file);
        assert!(message.is_some());
        assert!(!home.active().access.external_ai);
        assert!(home.save_at(&file, &original).is_err());
        assert_eq!(fs::read(&file).unwrap(), bytes);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(Registry::load_at(&file), (original, None));
    }

    #[test]
    fn stale_drafts_cannot_restore_grants_or_drop_cleanup_requests() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("workspaces.json");
        let mut original = Registry::default();
        let mut access = original.active().access;
        access.external_ai = true;
        access.keep_results = true;
        original.update(0, "Home", access).unwrap();
        original.save_at(&file, &Registry::default()).unwrap();

        let mut revoked = original.clone();
        access.external_ai = false;
        access.keep_results = false;
        revoked.update(0, "Home", access).unwrap();
        revoked.save_at(&file, &original).unwrap();
        let mut draft = original.clone();
        draft.open(temp.path(), "Draft").unwrap();
        assert!(draft.save_at(&file, &original).is_err());
        assert_eq!(Registry::load_at(&file).0, revoked);
        assert!(revoked.history_pending(0));

        fs::remove_file(&file).unwrap();
        assert!(draft.save_at(&file, &original).is_err());
        assert!(!file.exists());
    }

    #[test]
    fn new_projects_skip_orphaned_storage_and_dangling_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let book = Registry::default();
        assert_eq!(book.next_id(root).unwrap(), 1);
        fs::create_dir_all(root.join("projects/1")).unwrap();
        symlink(root.join("missing"), root.join("projects/2")).unwrap();
        assert_eq!(book.next_id(root).unwrap(), 3);
        fs::rename(root.join("projects"), root.join("old")).unwrap();
        symlink(root.join("old"), root.join("projects")).unwrap();
        assert!(book.next_id(root).is_err());
    }

    #[test]
    fn a_linked_profile_cannot_load_another_projects_saved_data() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let index = root.join("workspaces.json");
        let mut book = Registry::default();
        book.open(root, "Example").unwrap();
        book.save_at(&index, &Registry::default()).unwrap();
        let id = book.active().id;
        let linked = root.join("projects").join(id.to_string());
        fs::create_dir(root.join("projects")).unwrap();
        symlink(root, &linked).unwrap();
        let (fallback, notice) = Registry::load_at(&index);
        assert!(notice.is_some());
        assert_eq!(fallback.active().id, 0);
        assert_eq!(fallback.list(), book.list());
        fs::remove_file(linked).unwrap();
        assert_eq!(Registry::load_at(&index), (book, None));
    }

    #[test]
    fn disconnected_drive_can_reconnect_before_the_next_save() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("workspaces.json");
        let project = temp.path().join("removable");
        fs::create_dir(&project).unwrap();
        let mut original = Registry::default();
        original.open(&project, "Project").unwrap();
        original.save_at(&file, &Registry::default()).unwrap();
        fs::remove_dir(&project).unwrap();
        let (fallback, notice) = Registry::load_at(&file);
        assert!(notice.is_some());
        assert_eq!(fallback.active().id, 0);
        assert!(fallback.matches_disk(&original));

        fs::create_dir(&project).unwrap();
        let mut reconnected = fallback.clone();
        reconnected.select(original.active().id).unwrap();
        reconnected.save_at(&file, &fallback).unwrap();
        assert_eq!(reconnected, original);
        assert_eq!(Registry::load_at(&file), (original, None));
    }

    #[test]
    fn unsupported_layouts_and_inconsistent_grants_are_preserved_for_recovery() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("workspaces.json");
        let mut book = Registry::default();
        book.open(temp.path(), "Demo").unwrap();
        let mut unknown = serde_json::to_value(&book).unwrap();
        unknown["entries"][1]["access"]["future_grant"] = true.into();
        book.entries[1].access.overview = false;
        book.entries[1].access.files = true;
        for malformed in [unknown, serde_json::to_value(&book).unwrap()] {
            let bytes = serde_json::to_vec(&malformed).unwrap();
            fs::write(&file, &bytes).unwrap();
            let (home, notice) = Registry::load_at(&file);
            assert!(notice.is_some());
            assert_eq!(home, Registry::default());
            assert!(home.clone().save_at(&file, &home).is_err());
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
    }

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
    fn model_context_is_per_project_and_does_not_grant_access() {
        let mut book = Registry::default();
        let folder = tempfile::tempdir().unwrap();
        book.open(folder.path(), "Example").unwrap();
        let id = book.active().id;
        let original = book.active().access;
        let legacy = serde_json::to_value(original).unwrap();
        assert!(legacy.get("local_context").is_none());
        assert_eq!(
            serde_json::from_value::<Access>(legacy)
                .unwrap()
                .local_context
                .tokens(),
            Some(8192)
        );
        for local_context in ContextWindow::ALL {
            let choice = Access {
                local_context,
                ..original
            };
            book.update(id, "Example", choice).unwrap();
            let restored: Registry =
                serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
            assert_eq!(restored.active().access, choice);
            assert_eq!(
                restored.find(0).unwrap().access.local_context,
                ContextWindow::default()
            );
        }
        assert!(serde_json::from_str::<Access>(r#"{"local_context":"unbounded"}"#).is_err());
    }

    #[test]
    fn project_actions_are_separate_opt_ins_and_old_profiles_get_neither() {
        let mut access: Access =
            serde_json::from_str(r#"{"overview":true,"files":true,"local_ai":true}"#).unwrap();
        assert!(!access.edits && !access.commands && !access.search);
        let root = tempfile::tempdir().unwrap();
        let mut book = Registry::default();
        book.open(root.path(), "Demo").unwrap();
        let id = book.active().id;
        access.commands = true;
        access.search = true;
        book.update(id, "Demo", access).unwrap();
        assert!(book.active().access.search);
        assert!(book.active().access.commands && !book.active().access.edits);
        access.edits = true;
        access.files = false;
        book.update(id, "Demo", access).unwrap();
        assert!(!book.active().access.commands && !book.active().access.edits);
        assert!(!book.active().access.search);
        assert!(book.valid());
    }

    #[test]
    fn home_has_no_folder_or_file_permissions() {
        let mut book = Registry::default();
        book.update(
            0,
            "Rename",
            Access {
                files: true,
                edits: true,
                commands: true,
                ..Access::default()
            },
        )
        .unwrap();
        assert!(book.valid());
        assert!(!book.active().access.files && book.active().root.is_none());
        assert!(!book.active().access.edits && !book.active().access.commands);
        assert_eq!(book.active().name, "Home");
        assert!(title(" ").is_err());
        assert!(title("Unsafe\nlabel").is_err());
    }
}
