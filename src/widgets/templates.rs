//! The shared library can be copied in from another machine. Keep the input
//! and gallery bounded, and never treat an unreadable library as an empty
//! one when saving a new template. Desktop notes use separate storage.
use super::model::Recipe;
use crate::config;
use serde::{
    de::{self, SeqAccess, Visitor},
    Deserialize, Deserializer,
};
use std::{fmt, io, path::Path};

const FILE: &str = "templates.json";
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_RECIPES: usize = 256;
const MAX_TEXT: usize = 64 * 1024;
pub(super) const TITLE_CHARS: i32 = 52;

fn valid(recipe: &Recipe) -> bool {
    recipe.title.chars().count() <= TITLE_CHARS as usize
        && !recipe.title.chars().any(crate::text::invisible)
        && recipe.text.len() <= MAX_TEXT
        && !recipe
            .text
            .chars()
            .any(|c| !matches!(c, '\t' | '\n' | '\r') && crate::text::invisible(c))
}

struct Library(Vec<Recipe>);

impl<'de> Deserialize<'de> for Library {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Templates;
        impl<'de> Visitor<'de> for Templates {
            type Value = Library;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a widget template library")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Library, A::Error> {
                let mut items = Vec::new();
                while let Some(recipe) = seq.next_element::<Recipe>()? {
                    if items.len() == MAX_RECIPES || !valid(&recipe) {
                        return Err(de::Error::custom("Invalid widget template library."));
                    }
                    items.push(recipe);
                }
                Ok(Library(items))
            }
        }
        deserializer.deserialize_seq(Templates)
    }
}

fn read(path: &Path) -> io::Result<Vec<Recipe>> {
    match config::read_limited::<Library>(path, MAX_BYTES) {
        Ok(library) => Ok(library.0),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

pub(super) fn load() -> io::Result<Vec<Recipe>> {
    match config::ProfileDir::open(&config::directory(), 0, false) {
        Ok(dir) => read(&dir.path().join(FILE)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

pub(super) enum Edit<'a> {
    Remember(&'a Recipe),
    Remove(usize, &'a Recipe),
}

impl Edit<'_> {
    pub(super) fn save(self) -> io::Result<()> {
        self.save_at(&config::directory())
    }

    fn save_at(self, root: &Path) -> io::Result<()> {
        let dir = config::ProfileDir::open(root, 0, true)?;
        let path = dir.path().join(FILE);
        let mut saved = read(&path)?;
        match self {
            Self::Remember(recipe) => {
                if saved.contains(recipe) {
                    return Ok(());
                }
                if saved.len() == MAX_RECIPES || recipe.kind.unique() || !valid(recipe) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                saved.push(recipe.clone());
            }
            Self::Remove(index, recipe) => {
                if saved.get(index) != Some(recipe) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                saved.remove(index);
            }
        }
        let mut bytes = serde_json::to_vec_pretty(&saved)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        config::write_bytes(&path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::Kind;
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };

    #[test]
    fn portable_templates_round_trip_and_preserve_changed_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, include_str!("../../examples/templates.json")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let examples = read(&path).unwrap();
        assert_eq!(examples.len(), 4);
        let mut recipe = Recipe::new(Kind::Custom);
        recipe.title = "日".repeat(TITLE_CHARS as usize);
        recipe.text = "ملاحظة 👩\u{200d}💻\n\t{time}".into();
        for _ in 0..2 {
            Edit::Remember(&recipe).save_at(dir.path()).unwrap();
        }
        let saved = read(&path).unwrap();
        assert_eq!(saved.len(), examples.len() + 1);
        assert_eq!(saved.last(), Some(&recipe));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(Edit::Remove(0, &recipe).save_at(dir.path()).is_err());
        assert_eq!(read(&path).unwrap(), saved);
        Edit::Remove(examples.len(), &recipe)
            .save_at(dir.path())
            .unwrap();
        assert_eq!(read(&path).unwrap(), examples);
        assert!(Edit::Remember(&Recipe::new(Kind::GitOverview))
            .save_at(dir.path())
            .is_err());
    }

    #[test]
    fn invalid_libraries_never_turn_into_empty_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for invalid in [
            "[".to_string(),
            r#"[{"title":"name\u202e"}]"#.into(),
            r#"[{"title":"a\nb"}]"#.into(),
            r#"[{"text":"x\u0000y"}]"#.into(),
            serde_json::json!([{"title": "a".repeat(TITLE_CHARS as usize + 1)}]).to_string(),
            serde_json::json!([{"text": "a".repeat(MAX_TEXT + 1)}]).to_string(),
            format!("[{}{{}}]", "{},".repeat(MAX_RECIPES)),
            format!("[]{}", " ".repeat(MAX_BYTES as usize)),
        ] {
            fs::write(&path, &invalid).unwrap();
            assert!(read(&path).is_err());
            assert!(Edit::Remember(&Recipe::default())
                .save_at(dir.path())
                .is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
        let other = dir.path().join("other");
        fs::rename(&path, &other).unwrap();
        fs::write(&other, "[]").unwrap();
        symlink(&other, &path).unwrap();
        assert!(read(&path).is_err());
        assert!(Edit::Remember(&Recipe::default())
            .save_at(dir.path())
            .is_err());
        assert_eq!(fs::read_to_string(&other).unwrap(), "[]");
        assert!(path.is_symlink());
    }

    #[test]
    fn library_round_trip_respects_the_encoded_size_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut recipe = Recipe::new(Kind::Custom);
        recipe.text = "\n".repeat(MAX_TEXT);
        for index in 0..15 {
            recipe.title = index.to_string();
            Edit::Remember(&recipe).save_at(dir.path()).unwrap();
        }
        recipe.title = "last".into();
        assert!(Edit::Remember(&recipe).save_at(dir.path()).is_err());
        assert_eq!(read(&path).unwrap().len(), 15);
    }
}
