//! The app catalog changes far less often than windows and their titles.
//! Resolve client-supplied names against one immutable snapshot. Only
//! installed desktop IDs and classes enter the index, never client data.
use std::collections::HashMap;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Rank {
    Short,
    Class,
    Desktop,
}

#[derive(Default)]
pub(super) struct Index {
    exact: HashMap<String, usize>,
    // A tie at the highest priority is ambiguous, even if the first
    // two apps have the same icon or localized display name.
    aliases: HashMap<String, (Rank, Option<usize>)>,
}

fn stem(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

impl Index {
    pub fn new<'a>(apps: impl Iterator<Item = (&'a str, Option<&'a str>)>) -> Self {
        let mut index = Self::default();
        for (slot, (id, class)) in apps.enumerate() {
            let name = stem(id);
            index.exact.entry(name.to_owned()).or_insert(slot);
            for (rank, alias) in [
                (Rank::Desktop, Some(name)),
                (Rank::Class, class),
                (Rank::Short, name.rsplit_once('.').map(|(_, last)| last)),
            ] {
                let Some(alias) = alias.filter(|a| !a.is_empty()) else {
                    continue;
                };
                index
                    .aliases
                    .entry(alias.to_ascii_lowercase())
                    .and_modify(|best| {
                        if rank > best.0 {
                            *best = (rank, Some(slot));
                        } else if rank == best.0 {
                            best.1 = None;
                        }
                    })
                    .or_insert((rank, Some(slot)));
            }
        }
        index
    }

    pub fn desktop(&self, id: &str) -> Option<usize> {
        self.exact.get(stem(id)).copied()
    }

    pub fn window(&self, app_id: &str) -> Option<usize> {
        let name = stem(app_id);
        if name.is_empty() {
            return None;
        }
        self.desktop(app_id)
            .or_else(|| self.aliases.get(&name.to_ascii_lowercase())?.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ids_outrank_ambiguous_classes_and_short_names() {
        let apps = [
            ("org.test.Editor.desktop", Some("test-edit")),
            ("org.test.Files.desktop", Some("files")),
            ("org.other.Files.desktop", None),
            ("org.one.Shared.desktop", Some("duplicate")),
            ("org.two.Shared.desktop", Some("duplicate")),
            ("org.one.Tool.desktop", Some("EDIT")),
            ("org.two.Tool.desktop", Some("edit")),
            ("Edit.desktop", None),
            ("foo.desktop", None),
            ("FOO.desktop", None),
        ];
        for entries in [apps, {
            let mut reverse = apps;
            reverse.reverse();
            reverse
        }] {
            let index = Index::new(entries.into_iter());
            let lookup = |name| index.window(name).map(|slot| entries[slot].0);
            for name in [
                "test-edit",
                "org.TEST.Editor",
                "editor",
                "org.test.Editor.desktop",
            ] {
                assert_eq!(lookup(name), Some("org.test.Editor.desktop"));
            }
            assert_eq!(lookup("files"), Some("org.test.Files.desktop"));
            assert_eq!(lookup("org.other.Files"), Some("org.other.Files.desktop"));
            assert_eq!(lookup("edit"), Some("Edit.desktop"));
            assert_eq!(lookup("foo"), Some("foo.desktop"));
            assert_eq!(lookup("FOO.desktop"), Some("FOO.desktop"));
            for name in [
                "",
                ".desktop",
                "Foo",
                "Shared",
                "duplicate",
                "unknown",
                "third.party.Editor",
            ] {
                assert_eq!(lookup(name), None);
            }
        }
    }
}
