//! The compositor owns one RON key. Only read the flat XkbConfig schema
//! we understand. A custom keymap, new schema or unexpected syntax remains
//! untouched, including on a stale Settings page opened in another window.
use super::{
    catalog::{token, Catalog, Key, MAX},
    Result,
};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{ErrorKind, Read},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const BAD: &str =
    "This keyboard configuration uses unsupported XKB settings. Its file was left untouched.";
const LOCAL: &str = "Could not open Aster’s private compositor configuration.";
const CHANGED: &str = "Keyboard settings changed elsewhere. Reopen this page to load them.";
const LIMIT: usize = 16 * 1024;

#[derive(Clone, PartialEq)]
pub(super) struct Config {
    pub groups: Vec<Key>,
    pub toggle: String,
    pub rules: String,
    pub model: String,
    other: Vec<String>,
    delay: u32,
    rate: u32,
}

impl Config {
    pub fn default_map(catalog: &Catalog) -> Self {
        Self {
            groups: vec![Key::new("us", "")],
            toggle: catalog.switches[0].0.into(),
            rules: "evdev".into(),
            model: "pc105".into(),
            other: Vec::new(),
            delay: 600,
            rate: 25,
        }
    }

    pub fn parse(raw: &str, catalog: &Catalog) -> Result<Self> {
        let mut fields = fields(raw)?;
        let mut config = Self::default_map(catalog);
        let read = |key: &str| -> Result<&str> { fields.get(key).copied().ok_or(BAD) };
        let rules = read("rules")?;
        let model = read("model")?;
        if !matches!(rules, "" | "evdev" | "base") || (!model.is_empty() && !token(model)) {
            return Err(BAD);
        }
        config.rules = rules.to_owned();
        config.model = model.to_owned();
        let layouts = read("layout")?;
        let variants = read("variant")?.split(',').collect::<Vec<_>>();
        let codes = if layouts.is_empty() { "us" } else { layouts }
            .split(',')
            .collect::<Vec<_>>();
        if codes.len() > MAX || variants.len() > codes.len() {
            return Err(BAD);
        }
        config.groups = codes
            .iter()
            .enumerate()
            .map(|(i, name)| Key::new(name, variants.get(i).copied().unwrap_or("")))
            .collect();
        let mut has_toggle = false;
        for option in read("options")?.split(',').filter(|v| !v.is_empty()) {
            if option.starts_with("grp:") {
                if has_toggle {
                    return Err(BAD);
                }
                has_toggle = true;
                config.toggle = option.into();
            } else {
                config.other.push(option.into());
            }
        }
        if let Some(rate) = fields.remove("repeat_rate") {
            config.rate = rate.parse().map_err(|_| BAD)?;
        }
        if let Some(delay) = fields.remove("repeat_delay") {
            config.delay = delay.parse().map_err(|_| BAD)?;
        }
        config.validate(catalog)?;
        Ok(config)
    }

    pub fn validate(&self, catalog: &Catalog) -> Result<()> {
        if self.groups.is_empty()
            || self.groups.len() > MAX
            || self
                .groups
                .iter()
                .enumerate()
                .any(|(i, key)| !catalog.names.contains_key(key) || self.groups[..i].contains(key))
            || !catalog
                .switches
                .iter()
                .any(|(name, _)| *name == self.toggle)
            || self.delay > 60_000
            || self.rate > 1_000
        {
            return Err(BAD);
        }
        Ok(())
    }

    pub fn names(&self) -> (String, String, String) {
        let layouts = self
            .groups
            .iter()
            .map(|k| k.code.as_str())
            .collect::<Vec<_>>()
            .join(",");
        // Keep empty variant positions. Omitting the first placeholder can
        // silently assign a later language's variant to the wrong group.
        let variants = self
            .groups
            .iter()
            .map(|k| k.variant.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let mut options = self.other.clone();
        if self.groups.len() > 1 {
            options.push(self.toggle.clone());
        }
        (layouts, variants, options.join(","))
    }

    pub fn render(&self) -> String {
        let (layout, variant, options) = self.names();
        // An explicit empty option string keeps environment defaults from
        // injecting another group switch. All identifiers were allowlisted.
        format!("(\n    rules: {:?},\n    model: {:?},\n    layout: {layout:?},\n    variant: {variant:?},\n    options: Some({options:?}),\n    repeat_delay: {},\n    repeat_rate: {},\n)\n",
            self.rules,self.model,self.delay,self.rate)
    }
}

fn fields(raw: &str) -> Result<BTreeMap<&str, &str>> {
    let inner = raw
        .trim()
        .strip_prefix("XkbConfig")
        .unwrap_or(raw.trim())
        .trim_start();
    let mut data = inner
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or(BAD)?
        .trim();
    let mut result = BTreeMap::new();
    while !data.is_empty() {
        let (key, rest) = data.split_once(':').ok_or(BAD)?;
        let key = key.trim();
        let rest = rest.trim_start();
        let (value, tail) = match key {
            "repeat_rate" | "repeat_delay" => {
                let len = rest.bytes().take_while(u8::is_ascii_digit).count();
                rest.split_at(len)
            }
            "options" if rest.starts_with("None") => ("", &rest[4..]),
            "options" | "rules" | "model" | "layout" | "variant" => {
                let optional = key == "options";
                let arg = if optional {
                    rest.strip_prefix("Some(").ok_or(BAD)?.trim_start()
                } else {
                    rest
                };
                let (name, tail) = arg
                    .strip_prefix('"')
                    .and_then(|s| s.split_once('"'))
                    .ok_or(BAD)?;
                if !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_,-:!".contains(&b))
                {
                    return Err(BAD);
                }
                let tail = if optional {
                    tail.trim_start().strip_prefix(')').ok_or(BAD)?
                } else {
                    tail
                };
                (name, tail)
            }
            _ => return Err(BAD),
        };
        if result.insert(key, value).is_some() {
            return Err(BAD);
        }
        let tail = tail.trim();
        data = if tail.is_empty() {
            tail
        } else {
            tail.strip_prefix(',').ok_or(BAD)?.trim_start()
        };
    }
    Ok(result)
}

/// The login supervisor creates these directories before starting the
/// compositor. Open each level relative to its pinned parent, refusing
/// symlinks and shared writable directories even if they change mid-open.
fn directory(root: &Path) -> Result<File> {
    let open = |path: &Path| {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(path)
            .map_err(|_| LOCAL)?;
        let info = file.metadata().map_err(|_| LOCAL)?;
        // SAFETY: geteuid returns this process's effective user ID.
        if info.uid() != unsafe { libc::geteuid() } || info.mode() & 0o022 != 0 {
            return Err(LOCAL);
        }
        Ok(file)
    };
    let mut dir = open(root)?;
    for name in ["cosmic", "com.system76.CosmicComp", "v1"] {
        dir = open(&fd_path(&dir).join(name))?;
    }
    Ok(dir)
}

fn fd_path(dir: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()))
}

fn current(dir: &File) -> Result<Option<String>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(fd_path(dir).join("xkb_config"));
    let file = match file {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Ok(file) => file,
        _ => return Err(LOCAL),
    };
    let meta = file.metadata().map_err(|_| LOCAL)?;
    // Accept existing readable compositor defaults. Only the login user
    // may change the input map and it must have a single local name.
    // SAFETY: geteuid has no arguments or preconditions.
    if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o022 != 0 || meta.nlink() != 1 {
        return Err(LOCAL);
    }
    if !meta.is_file() || meta.len() > LIMIT as u64 {
        return Err(BAD);
    }
    let mut text = String::new();
    file.take((LIMIT + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| BAD)?;
    if text.len() as u64 != meta.len() {
        return Err(BAD);
    }
    Ok(Some(text))
}

pub(super) fn load(root: &Path, catalog: &Catalog) -> Result<(Config, Option<String>)> {
    let original = current(&directory(root)?)?;
    let config = match &original {
        None => Config::default_map(catalog),
        Some(s) => Config::parse(s, catalog)?,
    };
    Ok((config, original))
}

pub(super) fn store(root: &Path, old: Option<&str>, data: &str) -> Result<()> {
    let dir = directory(root)?;
    // SAFETY: the descriptor stays open through the atomic replace. A
    // conflicting save never blocks this worker waiting for the lock.
    if unsafe { libc::flock(dir.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(CHANGED);
    }
    if current(&dir)?.as_deref() != old {
        return Err(CHANGED);
    }
    if data.len() > LIMIT {
        return Err(BAD);
    }
    crate::config::write_bytes(&fd_path(&dir).join("xkb_config"), data.as_bytes())
        .map_err(|_| "Could not save keyboard layouts. Check the Aster configuration directory.")
}
