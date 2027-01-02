//! Rank names before paths. Keep only a bounded heap of best candidates;
//! a popular extension must never allocate one result per match.
use super::{filters::Matcher, index::Kind, walk::Plan, Criteria, Location, UNAVAILABLE};
use std::{
    collections::{BinaryHeap, HashSet},
    ffi::OsStr,
    fs::File,
    io,
    path::{Path, PathBuf},
};

pub(super) fn fold(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        crate::launcher::fold(s)
    }
}

pub(crate) const LIMIT: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub path: PathBuf,
    pub folder: bool,
    pub identity: (u64, u64, Option<u64>),
    pub drive: bool,
    pub reveal_only: bool,
}

impl Hit {
    pub fn name(&self) -> String {
        crate::text::clean(&self.path.file_name().unwrap_or_default().to_string_lossy())
    }

    pub fn location(&self) -> String {
        let dir = self.path.parent().unwrap_or(Path::new("/"));
        let shown = dir
            .strip_prefix(glib::home_dir())
            .map_or_else(|_| dir.to_owned(), |tail| Path::new("~").join(tail));
        crate::text::clean(&shown.to_string_lossy())
    }
}

type Rank = (u8, bool, usize, usize);
#[derive(PartialEq, Eq, Ord, PartialOrd)]
struct Candidate(Rank, PathBuf, Kind);

pub(super) struct Query<'a> {
    home: &'a Path,
    text: &'a str,
    pub words: Vec<&'a str>,
    // Absolute paths and ~/ may contain spaces. Keep them as one term.
    folder: Option<String>,
    best: BinaryHeap<Candidate>,
    plan: Option<&'a Plan>,
    scope: Option<&'a Location>,
    matcher: Matcher,
    last: Option<(PathBuf, File)>,
    // A few fresh folders can supersede whole sections of an old index.
    pub fresh: HashSet<PathBuf>,
}

impl<'a> Query<'a> {
    pub fn new(home: &'a Path, text: &'a str) -> Self {
        let folder = if text.starts_with('/') || text.starts_with("~/") {
            let (dir, _) = text.rsplit_once('/').unwrap();
            let dir = dir.trim_end_matches('/');
            Some(if dir.is_empty() {
                "/".into()
            } else if dir == "~" || dir.starts_with("~/") {
                format!("{}{}", fold(&home.to_string_lossy()), &dir[1..])
            } else {
                dir.into()
            })
        } else {
            None
        };
        let words = if folder.is_some() {
            vec![text.rsplit('/').next().unwrap()]
        } else {
            text.split_whitespace().collect()
        };
        Self {
            home,
            text,
            words,
            folder,
            best: BinaryHeap::new(),
            plan: None,
            scope: None,
            matcher: Matcher::default(),
            last: None,
            fresh: HashSet::new(),
        }
    }

    pub fn restrict(
        &mut self,
        plan: &'a Plan,
        criteria: &'a Criteria,
        week_start: i32,
    ) -> io::Result<()> {
        if !criteria.advanced() {
            return Ok(());
        }
        self.scope = criteria.location.as_ref();
        if self.scope.is_some_and(|scope| plan.verify(scope).is_none()) {
            return Err(io::Error::new(io::ErrorKind::NotConnected, UNAVAILABLE));
        }
        self.plan = Some(plan);
        self.matcher = criteria.filters.compile(week_start)?;
        Ok(())
    }

    pub fn includes(&self, dir: &Path) -> bool {
        self.scope
            .is_none_or(|scope| self.plan.is_some_and(|plan| plan.contains(scope, dir)))
    }

    pub fn root(&self) -> Option<&Path> {
        self.scope.map(|scope| scope.path.as_path())
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref().map(Path::new)
    }

    pub fn consider(&mut self, dir: &Path, parent: &str, raw: &OsStr, name: &str, kind: Kind) {
        if self.folder.as_deref().is_some_and(|dir| dir != parent) {
            return;
        }
        let mut filename = false;
        let mut all_in_name = true;
        for word in &self.words {
            if let Some((prefix, tail)) = word.rsplit_once('/') {
                if !name.contains(tail) || (!prefix.is_empty() && !parent.ends_with(prefix)) {
                    return;
                }
                if word.starts_with('/') && !prefix.is_empty() && parent != prefix {
                    return;
                }
                filename = true;
            } else if name.contains(word) {
                filename = true;
            } else if self.words.len() > 1 && parent.contains(word) {
                all_in_name = false;
            } else {
                return;
            }
        }
        // A match on the parent alone should return the folder itself, not
        // its entire subtree. Multiple words may deliberately narrow by path.
        if (!filename && !(self.words.is_empty() && self.plan.is_some()))
            || !self.includes(dir)
            || !self
                .matcher
                .category
                .matches(Path::new(raw), kind == Kind::Folder)
        {
            return;
        }
        let last = self.text.rsplit('/').next().unwrap_or(self.text);
        let quality = if name == last {
            0
        } else if name
            .strip_prefix(last)
            .is_some_and(|rest| rest.starts_with('.'))
        {
            1
        } else if name.starts_with(last) {
            2
        } else if all_in_name {
            3
        } else {
            4
        };
        let rank = (
            quality,
            !dir.starts_with(self.home),
            name.len(),
            dir.as_os_str().len(),
        );
        if self.best.len() == LIMIT * 2 && self.best.peek().is_some_and(|worst| rank > worst.0) {
            return;
        }
        if self.fresh.contains(dir) {
            return;
        }
        let item = Candidate(rank, dir.join(raw), kind);
        if self.matcher.needs_metadata() {
            if self.best.len() == LIMIT * 2 && self.best.peek().is_some_and(|worst| item >= *worst)
            {
                return;
            }
            if !self
                .plan
                .is_some_and(|plan| plan.matches(dir, raw, kind, self.matcher, &mut self.last))
            {
                return;
            }
        }
        if self.best.len() < LIMIT * 2 {
            self.best.push(item);
        } else if let Some(mut worst) = self.best.peek_mut() {
            if item < *worst {
                *worst = item;
            }
        }
    }

    #[cfg(test)]
    pub fn paths(self) -> Vec<PathBuf> {
        let mut sorted = self.best.into_sorted_vec();
        // A very large fresh folder may hit the bounded read limit. Its
        // earlier rows and cached rows can then both supply the same path.
        sorted.dedup();
        sorted.into_iter().map(|c| c.1).collect()
    }

    pub fn finish(self, plan: &Plan, cancelled: &impl Fn() -> bool) -> Vec<Hit> {
        let mut sorted = self.best.into_sorted_vec();
        // A very large fresh folder may hit the bounded read limit. Its
        // earlier rows and cached rows can then both supply the same path.
        sorted.dedup();
        sorted
            .into_iter()
            .take_while(|_| !cancelled())
            .filter_map(|Candidate(_, path, kind)| plan.inspect_matching(&path, kind, self.matcher))
            .take(LIMIT + 1)
            .collect()
    }
}
