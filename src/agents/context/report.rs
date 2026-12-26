//! Filename heuristics only. No manifest parsing, code execution, probing for
//! installed tools, or guesses about which commands are safe to run.

use super::{Overview, MAX_CHOICES};
use std::{collections::BTreeMap, fmt::Write};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Manifest,
    Entry,
    Introduction,
    Source,
    Text,
}

pub(super) struct Kind {
    role: Role,
    language: Option<&'static str>,
}

/// An allowlist keeps unknown formats, databases, archives, executables and
/// key material out of the picker. The preview still checks the actual bytes.
pub(super) fn classify(name: &str) -> Option<Kind> {
    use Role::*;
    let lower = name.to_ascii_lowercase();
    let name = lower.as_str();
    if matches!(
        name,
        "package-lock.json" | "npm-shrinkwrap.json" | "pnpm-lock.yaml" | "yarn.lock"
    ) || name.ends_with(".min.js")
        || name.ends_with(".min.css")
    {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let language = match ext {
        "rs" => "Rust",
        "py" | "pyi" | "pyw" => "Python",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "go" => "Go",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hh" | "hpp" => "C++",
        "cs" => "C#",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "scala" => "Scala",
        "swift" => "Swift",
        "dart" => "Dart",
        "rb" => "Ruby",
        "php" => "PHP",
        "lua" => "Lua",
        "zig" => "Zig",
        "ex" | "exs" => "Elixir",
        "sh" | "bash" | "zsh" | "fish" => "Shell",
        "sql" => "SQL",
        "html" | "htm" => "HTML",
        "css" | "scss" | "sass" => "CSS",
        "vue" => "Vue",
        "svelte" => "Svelte",
        // A manifest alone can suggest a toolchain, but is not evidence
        // that the scan reached any source files for that language.
        _ => match name {
            "cargo.toml" => "Rust",
            "pyproject.toml" | "requirements.txt" | "pipfile" => "Python",
            "go.mod" => "Go",
            "gemfile" => "Ruby",
            "pubspec.yaml" => "Dart",
            "composer.json" => "PHP",
            _ => "",
        },
    };
    let role = if matches!(name, "cargo.toml" | "package.json" | "deno.json" | "go.mod")
        || matches!(
            name,
            "pyproject.toml" | "setup.py" | "requirements.txt" | "pipfile"
        )
        || matches!(name, "pom.xml" | "build.gradle" | "build.gradle.kts")
        || matches!(
            name,
            "cmakelists.txt" | "meson.build" | "makefile" | "justfile"
        )
        || matches!(name, "dockerfile" | "composer.json" | "gemfile" | "mix.exs")
        || matches!(name, "package.swift" | "build.zig" | "pubspec.yaml")
        || matches!(ext, "csproj" | "fsproj" | "sln")
    {
        Manifest
    } else if matches!(stem, "readme" | "contributing" | "license" | "changelog")
        && matches!(ext, "" | "md" | "rst" | "txt" | "adoc")
    {
        Introduction
    } else if !language.is_empty() {
        if matches!(
            stem,
            "main" | "__main__" | "app" | "index" | "server" | "program"
        ) || matches!(stem, "mainactivity" | "manage" | "wsgi" | "asgi")
            || name == "lib.rs"
        {
            Entry
        } else {
            Source
        }
    } else if matches!(ext, "md" | "mdx" | "txt" | "rst" | "adoc")
        || matches!(ext, "json" | "yaml" | "yml" | "toml" | "xml")
        || matches!(ext, "graphql" | "proto" | "cmake" | "gradle")
    {
        Text
    } else {
        return None;
    };
    Some(Kind {
        role,
        language: (!language.is_empty()).then_some(language),
    })
}

#[derive(Default)]
pub(super) struct Scan {
    pub folders: usize,
    pub limited: bool,
    files: Vec<(Role, String, bool)>,
    languages: BTreeMap<&'static str, usize>,
}

impl Scan {
    pub fn add(&mut self, path: String, mut kind: Kind, preview: bool) {
        if let Some(language) = kind.language {
            let count = self.languages.entry(language).or_default();
            if kind.role != Role::Manifest {
                *count += 1;
            }
        }
        if path.starts_with("src/bin/") && path.ends_with(".rs") {
            kind.role = Role::Entry;
        }
        self.files.push((kind.role, path, preview));
    }

    pub fn finish(mut self, root: super::search::Identity) -> Overview {
        // Put entry points before miscellaneous files when a large project
        // fills the picker. Sort within a role for reproducible output.
        self.files.sort_unstable();
        let mut languages: Vec<_> = self.languages.into_iter().collect();
        languages.sort_unstable_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
        let languages = languages
            .iter()
            .take(8)
            .map(|(name, n)| match n {
                0 => format!("{name} (build file)"),
                _ => format!("{name} ({n})"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut report = format!(
            "Project overview\nFiles recognized · {}    Folders scanned · {}\nBased on names only.\n",
            self.files.len(),
            self.folders
        );
        if self.limited {
            report
                .push_str("Partial scan. A folder was unavailable or a scan limit was reached.\n");
        }
        write!(
            report,
            "\nLikely languages\n{}\n",
            if languages.is_empty() {
                "No recognized source extensions."
            } else {
                &languages
            }
        )
        .unwrap();
        for (heading, role) in [
            ("Build and package files", Role::Manifest),
            ("Likely entry points", Role::Entry),
        ] {
            write!(report, "\n{heading}\n").unwrap();
            let start = report.len();
            let mut count = 0;
            for (_, path, _) in self.files.iter().filter(|item| item.0 == role) {
                if count >= 6 || report.len() + path.len() > start + 640 {
                    report.push_str("  …\n");
                    break;
                }
                writeln!(report, "  {path}").unwrap();
                count += 1;
            }
            if count == 0 {
                report.push_str("  None identified.\n");
            }
        }

        // Group recognized files by their relative parent. Show the most
        // useful names first and avoid flooding a small conversation pane.
        let mut layout: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (_, path, _) in &self.files {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            layout.entry(folder).or_default().push(name);
        }
        if !layout.is_empty() {
            report.push_str("\nProject layout\n");
            for (index, (folder, names)) in layout.into_iter().enumerate() {
                let folder = if folder.is_empty() { "." } else { folder };
                let mut row = format!("  {folder}/  ");
                for (i, name) in names.into_iter().enumerate() {
                    if i >= 5 || row.len() + name.len() > 160 {
                        row.push_str(" …");
                        break;
                    }
                    if i > 0 {
                        row.push_str(", ");
                    }
                    row.push_str(name);
                }
                if index >= 18 || report.len() + row.len() > 4000 {
                    report.push_str("  …\n");
                    break;
                }
                writeln!(report, "{row}").unwrap();
            }
        }
        let mut eligible = self
            .files
            .into_iter()
            .filter(|(_, _, preview)| *preview)
            .map(|(_, path, _)| path);
        let mut files: Vec<_> = eligible.by_ref().take(MAX_CHOICES).collect();
        files.sort_unstable();
        Overview {
            report,
            files,
            root,
            partial: self.limited || eligible.next().is_some(),
        }
    }
}
