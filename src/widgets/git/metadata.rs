//! Inspect a small set of local Git metadata files. Never execute Git,
//! interpret config, follow worktree pointers, invoke hooks or scan sources.
use crate::agents::context::files;
use std::{io, path::Path};

const UNAVAILABLE: &str = "Git metadata unavailable";
type Result<T> = std::result::Result<T, &'static str>;

const OPERATIONS: [(&str, bool, &str); 6] = [
    (".git/rebase-merge", true, "Rebase"),
    (".git/rebase-apply", true, "Rebase / apply"),
    (".git/MERGE_HEAD", false, "Merge"),
    (".git/CHERRY_PICK_HEAD", false, "Cherry-pick"),
    (".git/REVERT_HEAD", false, "Revert"),
    (".git/BISECT_START", false, "Bisect"),
];

/// Index writes and lockfiles do not affect any value shown on the card.
pub(in crate::widgets) fn relevant(folder: &str, name: &str) -> bool {
    match folder {
        "" => name == ".git",
        ".git" => {
            matches!(name, "HEAD" | "packed-refs" | "refs")
                || OPERATIONS
                    .iter()
                    .any(|(path, _, _)| path.strip_prefix(".git/") == Some(name))
        }
        ".git/refs" => name == "heads",
        _ => !name.ends_with(".lock"),
    }
}

fn commit(text: &str) -> Option<&str> {
    let id = text.trim_end_matches(['\r', '\n']);
    if matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(&id[..10])
    } else {
        None
    }
}

pub(in crate::widgets) fn branch(head: &str) -> Option<&str> {
    let name = head
        .strip_prefix("ref: refs/heads/")?
        .trim_end_matches(['\r', '\n']);
    // HEAD is untrusted text. Accept simple branch components only, never
    // a free path or special ref. The descriptor boundary also independently
    // blocks symlinks, hard links, nested mounts and parent traversal.
    (name.len() <= 240
        && !name.contains("..")
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.ends_with(".lock")
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
        }))
    .then_some(name)
}

pub(super) fn overview(path: &Path, allowed: impl Fn() -> bool) -> Result<String> {
    let check = || {
        if allowed() {
            Ok(())
        } else {
            Err("Permission changed")
        }
    };
    check()?;
    let root = files::project(path).map_err(|_| UNAVAILABLE)?;
    let exists = |relative: &str, folder: bool| -> Result<bool> {
        check()?;
        match files::metadata(&root, relative) {
            Ok(m) if (folder && m.is_dir()) || (!folder && m.is_file()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            _ => Err(UNAVAILABLE),
        }
    };
    let read = |relative: &str| {
        check()?;
        files::read(&root, relative).map_err(|_| UNAVAILABLE)
    };
    if !exists(".git", true)? {
        return Err("No .git folder in this project");
    }
    let head = read(".git/HEAD")?;
    let mut status = if let Some(name) = branch(&head) {
        let reference = format!("refs/heads/{name}");
        let loose = format!(".git/{reference}");
        let hash = if exists(&loose, false)? {
            commit(&read(&loose)?).ok_or(UNAVAILABLE)?.to_owned()
        } else if exists(".git/packed-refs", false)? {
            // The shared reader limits a complete UTF-8 file to 16 KiB.
            // Larger packs still leave a useful, verified branch name.
            read(".git/packed-refs")
                .ok()
                .and_then(|text| {
                    text.lines().find_map(|line| {
                        let (id, key) = line.split_once(' ')?;
                        (key == reference).then(|| commit(id).map(str::to_owned))?
                    })
                })
                .unwrap_or_else(|| "Commit unavailable".into())
        } else {
            "No commit yet".into()
        };
        format!("{name}\n{hash}")
    } else {
        format!("Detached HEAD\n{}", commit(&head).ok_or(UNAVAILABLE)?)
    };
    // Check marker types only. No merge messages, diffs or file lists.
    for (marker, folder, operation) in OPERATIONS {
        if exists(marker, folder)? {
            status.push_str(" · ");
            status.push_str(operation);
            break;
        }
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs, os::unix::fs::symlink};

    // Construct only the files the reader needs. No Git executable,
    // configuration, hooks or real repository are involved in these tests.
    #[test]
    fn branch_and_commit_with_loose_packed_and_detached_heads() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        let show = || overview(dir.path(), || true).unwrap();
        fs::create_dir_all(git.join("refs/heads/feature")).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/feature/étoile\n").unwrap();
        assert_eq!(show(), "feature/étoile\nNo commit yet");
        let packed = format!(
            "{} refs/heads/feature/étoiles\n{} refs/heads/feature/étoile\n",
            "f".repeat(40),
            "a".repeat(40)
        );
        fs::write(git.join("packed-refs"), packed).unwrap();
        assert_eq!(show(), "feature/étoile\naaaaaaaaaa");
        fs::write(git.join("packed-refs"), "f".repeat(16_385)).unwrap();
        assert_eq!(show(), "feature/étoile\nCommit unavailable");
        fs::write(git.join("refs/heads/feature/étoile"), "b".repeat(40)).unwrap();
        assert_eq!(show(), "feature/étoile\nbbbbbbbbbb");
        fs::write(git.join("HEAD"), "d".repeat(64)).unwrap();
        assert_eq!(show(), "Detached HEAD\ndddddddddd");
        fs::write(git.join("BISECT_START"), "never displayed").unwrap();
        assert_eq!(show(), "Detached HEAD\ndddddddddd · Bisect");
        fs::create_dir(git.join("rebase-merge")).unwrap();
        assert_eq!(show(), "Detached HEAD\ndddddddddd · Rebase");
    }

    #[test]
    fn never_follow_git_pointers_or_links() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        let verify = || assert_eq!(overview(dir.path(), || true), Err(UNAVAILABLE));
        let external = outside.path().join("HEAD");
        fs::write(&external, "a".repeat(40)).unwrap();
        fs::write(&git, format!("gitdir: {}\n", outside.path().display())).unwrap();
        verify();
        fs::remove_file(&git).unwrap();
        symlink(outside.path(), &git).unwrap();
        verify();
        fs::remove_file(&git).unwrap();
        fs::create_dir(&git).unwrap();
        let head = git.join("HEAD");
        symlink(&external, &head).unwrap();
        verify();
        fs::remove_file(&head).unwrap();
        fs::hard_link(&external, &head).unwrap();
        verify();
        fs::remove_file(&head).unwrap();
        fs::write(&head, "ref: refs/heads/HEAD\n").unwrap();
        fs::create_dir(git.join("refs")).unwrap();
        symlink(outside.path(), git.join("refs/heads")).unwrap();
        verify();
    }

    #[test]
    fn invalid_names_and_abbreviated_or_multiline_heads_are_rejected() {
        for name in [
            "",
            "..",
            "a../b",
            "../private",
            ".dot",
            "main.lock",
            "/absolute",
            "a//b",
            "a/",
            "a\\b",
            "a\nb",
            "a\u{202e}b",
            "a$(b)",
        ] {
            assert!(branch(&format!("ref: refs/heads/{name}")).is_none());
        }
        for invalid in [
            "f".repeat(10),
            "g".repeat(40),
            format!("{}\nwrong", "a".repeat(40)),
        ] {
            assert!(commit(&invalid).is_none());
        }
    }

    #[test]
    fn revocation_stops_a_pending_read() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        assert_eq!(
            overview(dir.path(), || true),
            Err("No .git folder in this project")
        );
        fs::create_dir(&git).unwrap();
        fs::write(git.join("HEAD"), "b".repeat(40)).unwrap();
        let remaining = Cell::new(2_u32);
        let status = overview(dir.path(), || {
            let n = remaining.get();
            remaining.set(n.saturating_sub(1));
            n > 0
        });
        assert_eq!(status, Err("Permission changed"));
    }
}
