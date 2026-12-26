//! XKB publishes language, layout and variant identifiers in evdev.lst.
//! Keep the exact identifiers alongside the display text. A search string
//! never becomes part of a configuration path or a keyboard definition.
use super::Result;
use std::{collections::BTreeMap, fs::File, io::Read};

pub(super) const MAX: usize = 4;
pub(super) const SWITCHES: [(&str, &str); 4] = [
    ("grp:shifts_toggle", "Both Shift Keys"),
    ("grp:alt_shift_toggle", "Alt + Shift"),
    ("grp:ctrl_shift_toggle", "Ctrl + Shift"),
    ("grp:win_space_toggle", "Super + Space"),
];
const MISSING: &str =
    "The system XKB catalog is unavailable. Check the xkeyboard-config installation.";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub code: String,
    pub variant: String,
}

impl Key {
    pub fn new(code: &str, variant: &str) -> Self {
        Self {
            code: code.into(),
            variant: variant.into(),
        }
    }

    pub fn tag(&self) -> String {
        if self.variant.is_empty() {
            self.code.clone()
        } else {
            format!("{} · {}", self.code, self.variant)
        }
    }
}

pub(super) struct Catalog {
    pub names: BTreeMap<Key, String>,
    pub switches: Vec<(&'static str, &'static str)>,
    search: Vec<(String, Key)>,
}

pub(super) fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl Catalog {
    pub fn load() -> Result<Self> {
        const LIMIT: usize = 256 * 1024;
        let mut text = String::new();
        File::open("/usr/share/X11/xkb/rules/evdev.lst")
            .map_err(|_| MISSING)?
            .take((LIMIT + 1) as u64)
            .read_to_string(&mut text)
            .map_err(|_| MISSING)?;
        if text.len() > LIMIT {
            return Err(MISSING);
        }
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut part = "";
        let mut names = BTreeMap::new();
        let mut switches = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(section) = line.strip_prefix('!') {
                part = section.trim();
                continue;
            }
            let Some((name, description)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            if part == "option" {
                if let Some(option) = SWITCHES.iter().find(|(id, _)| *id == name) {
                    switches.push(*option);
                }
                continue;
            }
            if !token(name) {
                continue;
            }
            let (key, title) = match part {
                "layout" if name != "custom" => (Key::new(name, ""), description),
                "variant" => {
                    let Some((code, label)) = description.split_once(':') else {
                        continue;
                    };
                    let code = code.trim();
                    if !names.contains_key(&Key::new(code, "")) {
                        continue;
                    }
                    (Key::new(code, name), label)
                }
                _ => continue,
            };
            let title = title.trim();
            if !title.is_empty()
                && title.len() <= 160
                && !title.contains(char::is_control)
                && names.len() < 2048
            {
                names.insert(key, title.to_owned());
            }
        }
        if !names.contains_key(&Key::new("us", "")) || switches.is_empty() {
            return Err(MISSING);
        }
        let mut search: Vec<_> = names
            .iter()
            .map(|(k, v)| {
                (
                    format!("{v} {} {}", k.code, k.variant).to_lowercase(),
                    k.clone(),
                )
            })
            .collect();
        search.sort();
        Ok(Self {
            names,
            switches,
            search,
        })
    }

    pub fn matching(&self, query: &str) -> Vec<&Key> {
        let lower = query.to_lowercase();
        let words = lower.split_whitespace().take(12).collect::<Vec<_>>();
        let mut result = self
            .search
            .iter()
            .filter(|(text, _)| words.iter().all(|word| text.contains(word)))
            .map(|(_, key)| key)
            .collect::<Vec<_>>();
        // An exact two-letter country code should surface its basic layout
        // before every regional variant, especially for short searches.
        result.sort_by_key(|key| (key.code != lower.trim(), !key.variant.is_empty()));
        result
    }
}
