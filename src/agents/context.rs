//! Offline project context. Discovery looks only at directory entries and
//! metadata. Reading a particular file is a separate, user-requested action.

pub(crate) mod files;
mod report;
pub(super) mod search;

use std::{
    collections::VecDeque,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) const MAX_FILE: u64 = 16 * 1024;
const MAX_PATH: usize = 240;
const MAX_DEPTH: usize = 5;
const MAX_ENTRIES: usize = 4096;
const MAX_DIRECTORY: usize = 512;
const MAX_FOLDERS: usize = 64;
const MAX_CHOICES: usize = 128;

pub(super) struct Overview {
    pub report: String,
    pub files: Vec<String>,
    // Search is scoped to this scan, even if the same path now names a
    // different project. Neither field forms part of an attachment.
    root: search::Identity,
    partial: bool,
}

/// Use the same path policy for discovery and the later preview request.
/// Reject invisible controls, hidden files and path separators outright.
/// Never sanitize a name into a different, potentially valid file name.
fn allowed_name(name: &str) -> bool {
    if name.is_empty()
        || name.starts_with('.')
        || name != name.trim()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-+@()[]".contains(c))
    {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if lower.split(['.', '-', '_', ' ']).any(|part| {
        matches!(
            part,
            "env" | "auth" | "oauth" | "private" | "keys" | "key" | "passwd"
        ) || matches!(
            part,
            "netrc" | "keystore" | "pem" | "p12" | "pfx" | "kdbx" | "jks"
        ) || matches!(part, "ssh" | "certs" | "backup" | "local" | "vault")
    }) {
        return false;
    }
    // Normalize separators so API_KEY, api-key and ApiKey agree. This is
    // deliberately conservative. A false positive just leaves a file out.
    let compact: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
    ![
        "secret",
        "credential",
        "password",
        "token",
        "apikey",
        "privatekey",
        "serviceaccount",
        "firebaseadminsdk",
        "googleservices",
        "idrsa",
        "ided25519",
        "idecdsa",
        "iddsa",
        "kubeconfig",
        "keyring",
    ]
    .iter()
    .any(|s| compact.contains(s))
}

fn ignored_folder(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.as_str();
    matches!(
        name,
        "node_modules" | "vendor" | "vendors" | "third_party" | "third-party"
    ) || matches!(name, "bower_components" | "dependencies" | "deps" | "pods")
        || matches!(
            name,
            "target" | "build" | "builds" | "dist" | "out" | "output"
        )
        || matches!(
            name,
            "release" | "debug" | "obj" | "generated" | "artifacts"
        )
        || matches!(name, "coverage" | "logs" | "tmp" | "temp" | "cmakefiles")
        || matches!(name, "cache" | "caches" | "packages-cache" | "__pycache__")
        || matches!(name, "venv" | "site-packages" | "virtualenv" | "wheels")
        || name.starts_with("cmake-build-")
        || name.ends_with(".egg-info")
}

pub(crate) fn allowed_path(relative: &str) -> bool {
    if relative.len() > MAX_PATH {
        return false;
    }
    let mut parts = relative.split('/').peekable();
    let mut depth = 0;
    while let Some(name) = parts.next() {
        depth += 1;
        if depth > MAX_DEPTH || !allowed_name(name) {
            return false;
        }
        if parts.peek().is_none() {
            return report::classify(name).is_some();
        }
        if ignored_folder(name) {
            return false;
        }
    }
    false
}

/// Fail closed on obvious credential material inside otherwise ordinary
/// source files. The preview and the user's decision are still essential.
pub(super) fn suspicious(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if [
        "private key-----",
        "github_pat_",
        "ghp_",
        "glpat-",
        "sk-proj-",
        "sk_live_",
        "xoxb-",
        "xoxp-",
        "authorization: bearer ",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return true;
    }
    lower.split(['\n', '\r', ',', ';', '{', '}']).any(|line| {
        let Some((key, value)) = line.split_once(['=', ':']) else {
            return false;
        };
        let key: String = key.chars().filter(char::is_ascii_alphanumeric).collect();
        !value.trim().is_empty()
            && [
                "password",
                "passwd",
                "secret",
                "apikey",
                "token",
                "privatekey",
                "awsaccesskeyid",
                "accesskey",
                "secretkey",
                "connectionstring",
                "databaseurl",
                "clientsecret",
            ]
            .iter()
            .any(|s| key.ends_with(s))
    })
}

pub(super) fn attachment(root: &Path, relative: &str) -> Result<String, String> {
    // Never rely on the previous scan. An entry may have been replaced
    // between displaying the picker and the user requesting a preview.
    if !allowed_path(relative) {
        return Err("Choose a supported, non-sensitive file inside the project.".into());
    }
    let text = files::read(&files::project(root)?, relative)?;
    if suspicious(&text) {
        return Err("This file may contain credentials. Choose another file.".into());
    }
    Ok(text)
}

pub(super) fn check(cancelled: &AtomicBool) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        Err("Project read cancelled.".into())
    } else {
        Ok(())
    }
}

/// Breadth-first traversal gives top-level manifests and source folders
/// priority. Charge every directory entry against both budgets *before*
/// filtering, including ignored names, unreadable paths and binary files.
pub(super) fn inspect(root: &Path, cancelled: &AtomicBool) -> Result<Overview, String> {
    check(cancelled)?;
    let root = files::project(root)?;
    let mut pending = VecDeque::from([(String::new(), 0)]);
    let mut scan = report::Scan::default();
    let mut remaining = MAX_ENTRIES;
    while let Some((folder, depth)) = pending.pop_front() {
        check(cancelled)?;
        let entries = match files::entries(&root, &folder) {
            Ok(entries) => entries,
            Err(_) if folder.is_empty() => return Err("Cannot read this project folder.".into()),
            Err(_) => {
                scan.limited = true;
                continue;
            }
        };
        scan.folders += 1;
        let mut names = Vec::new();
        // Sorting the bounded sample keeps the report stable without ever
        // collecting an entire untrusted directory. Hitting a budget is
        // reported even when the folder has exactly that many entries.
        let budget = remaining.min(MAX_DIRECTORY);
        for (index, entry) in entries.take(budget).enumerate() {
            if index + 1 == budget {
                scan.limited = true;
            }
            check(cancelled)?;
            remaining -= 1;
            let Ok(entry) = entry else {
                scan.limited = true;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if allowed_name(&name) {
                names.push(name);
            }
        }
        names.sort_unstable();
        for name in names {
            check(cancelled)?;
            let path = if folder.is_empty() {
                name.clone()
            } else {
                format!("{folder}/{name}")
            };
            if path.len() > MAX_PATH {
                continue;
            }
            let Ok(info) = files::metadata(&root, &path) else {
                continue;
            };
            if info.is_dir() && !ignored_folder(&name) {
                if depth + 1 >= MAX_DEPTH || scan.folders + pending.len() >= MAX_FOLDERS {
                    scan.limited = true;
                } else {
                    pending.push_back((path, depth + 1));
                }
            } else if files::regular(&info) {
                if let Some(kind) = report::classify(&name) {
                    scan.add(path, kind, info.len() <= MAX_FILE);
                }
            }
        }
        if remaining == 0 {
            scan.limited = true;
            break;
        }
    }
    check(cancelled)?;
    Ok(scan.finish(search::Identity::directory(&root)?))
}

#[cfg(test)]
mod tests;
