//! The same small, data-only design is used by the editor, live shell and
//! Lumen. A shared theme never contains paths, CSS, desktop commands, monitor
//! identifiers, or another person's accessibility and motion preferences.
use super::decorations::{Decorations, Style};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub(super) const LIMIT: usize = 32;
const BYTES: u64 = 16 * 1024;
// Allow ample room for legacy formatting of all 32 saved themes.
pub(super) const LIBRARY_BYTES: u64 = 2 * 1024 * 1024;
pub(super) const KEY: &str = "appearance";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Tone {
    #[default]
    Midnight,
    Graphite,
    Ocean,
    Plum,
    Pine,
    Mocha,
}

pub(super) const TONES: [(Tone, &str); 6] = [
    (Tone::Midnight, "Midnight"),
    (Tone::Graphite, "Graphite"),
    (Tone::Ocean, "Ocean"),
    (Tone::Plum, "Plum"),
    (Tone::Pine, "Pine"),
    (Tone::Mocha, "Mocha"),
];

impl Tone {
    pub fn base(self) -> Rgb {
        Rgb(match self {
            Self::Midnight => [22, 25, 34],
            Self::Graphite => [24, 24, 26],
            Self::Ocean => [12, 28, 42],
            Self::Plum => [31, 22, 40],
            Self::Pine => [12, 30, 28],
            Self::Mocha => [33, 23, 22],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Rgb(pub [u8; 3]);

pub(super) const ACCENTS: [(Rgb, &str); 8] = [
    (Rgb([255, 179, 139]), "Apricot"),
    (Rgb([125, 208, 255]), "Sky"),
    (Rgb([198, 174, 255]), "Lilac"),
    (Rgb([107, 224, 181]), "Mint"),
    (Rgb([255, 158, 195]), "Rose"),
    (Rgb([249, 211, 107]), "Honey"),
    (Rgb([115, 222, 229]), "Aqua"),
    (Rgb([226, 231, 245]), "Pearl"),
];

impl Rgb {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let s = text.strip_prefix('#').unwrap_or(text);
        if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
        Some(Self([r, g, b]))
    }

    pub fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn rgb(self) -> String {
        let [r, g, b] = self.0;
        format!("{r},{g},{b}")
    }

    pub fn mix(self, other: Self, percent: u8) -> Self {
        let p = u16::from(percent.min(100));
        Self(std::array::from_fn(|i| {
            ((u16::from(self.0[i]) * (100 - p) + u16::from(other.0[i]) * p + 50) / 100) as u8
        }))
    }

    pub(super) fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|c| {
            let x = f64::from(c) / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    // Preserve the hue of a dark custom color while keeping accent text
    // legible even on a raised control or the light edge of a glass card.
    pub fn readable(self) -> Self {
        self.readable_on(Rgb([65, 70, 84]))
    }

    pub fn readable_on(self, background: Self) -> Self {
        let minimum = 4.5 * (background.luminance() + 0.05) - 0.05;
        for amount in 0..=100 {
            let next = self.mix(Rgb([255; 3]), amount);
            if next.luminance() >= minimum {
                return next;
            }
        }
        Rgb([255; 3])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Glass {
    pub enabled: bool,
    pub transparency: u8,
    pub blur: u8,
    pub reflection: u8,
    pub shadow: u8,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            enabled: false,
            transparency: 18,
            blur: 6,
            reflection: 12,
            shadow: 40,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Design {
    pub tone: Tone,
    pub accent: Rgb,
    pub glass: Glass,
    pub decorations: Decorations,
}

impl Default for Design {
    fn default() -> Self {
        Self {
            tone: Tone::Midnight,
            accent: ACCENTS[0].0,
            glass: Glass::default(),
            decorations: Decorations::default(),
        }
    }
}

impl Design {
    pub fn valid(self) -> bool {
        self.decorations.normalized() == self.decorations
            && self.glass.transparency <= 30
            && self.glass.reflection <= 40
            && self.glass.shadow <= 80
            && self.glass.blur <= 14
    }
}

pub(super) fn presets() -> [(&'static str, Design); 6] {
    let preset = |tone, accent: usize, style, radius, blur, transparency| Design {
        tone,
        accent: ACCENTS[accent].0,
        glass: Glass {
            enabled: blur > 0,
            transparency,
            blur,
            ..Glass::default()
        },
        decorations: Decorations {
            style,
            radius,
            ..Decorations::default()
        },
    };
    [
        ("Aster", Design::default()),
        ("Glacier", preset(Tone::Ocean, 1, Style::Round, 16, 9, 24)),
        ("Orchid", preset(Tone::Plum, 2, Style::Color, 18, 7, 19)),
        ("Evergreen", preset(Tone::Pine, 3, Style::Round, 12, 5, 16)),
        ("Café", preset(Tone::Mocha, 5, Style::Classic, 10, 4, 15)),
        ("Carbon", preset(Tone::Graphite, 7, Style::Classic, 3, 0, 0)),
    ]
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 40
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_().".contains(c))
        && name.chars().any(char::is_alphanumeric)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Named {
    pub name: String,
    pub design: Design,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    aster_theme: u8,
    theme: Named,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "StoredLibrary")]
pub(super) struct Library {
    pub current: Design,
    pub saved: Vec<Named>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StoredLibrary {
    current: Design,
    saved: Vec<Named>,
}

impl TryFrom<StoredLibrary> for Library {
    type Error = &'static str;
    fn try_from(value: StoredLibrary) -> Result<Self, Self::Error> {
        let library = Self {
            current: value.current,
            saved: value.saved,
        };
        library
            .valid()
            .then_some(library)
            .ok_or("Invalid or duplicate theme")
    }
}

impl Library {
    pub fn load() -> Self {
        // Invalid profiles follow the same recovery-copy path as a
        // syntax error, preserving the original library before any edit.
        crate::config::load_for_limited(0, KEY, LIBRARY_BYTES)
    }

    pub fn valid(&self) -> bool {
        let mut keys: std::collections::HashSet<_> =
            presets().iter().map(|(s, _)| s.to_lowercase()).collect();
        self.saved.len() <= LIMIT
            && self.current.valid()
            && self.saved.iter().all(|item| {
                valid_name(&item.name)
                    && item.design.valid()
                    && keys.insert(item.name.to_lowercase())
            })
    }

    pub fn write(&self) -> io::Result<()> {
        if !self.valid() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        crate::config::save(KEY, self)
    }
}

pub(super) fn read_theme(path: &Path) -> io::Result<Named> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(meta.len() + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != meta.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let exported: Document = serde_json::from_slice(&bytes)?;
    if exported.aster_theme != 1
        || !exported.theme.design.valid()
        || !valid_name(&exported.theme.name)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(exported.theme)
}

// Avoid hidden output files. A leading dot in a display name is fine
// inside the document, and publication never overwrites a destination.
pub(super) fn export(folder: &Path, theme: Named) -> io::Result<String> {
    if !valid_name(&theme.name) || !theme.design.valid() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let prefix = if theme.name.starts_with('.') {
        "Aster"
    } else {
        ""
    };
    let name = format!("{prefix}{}.aster-theme.json", theme.name);
    let bytes = serde_json::to_vec_pretty(&Document {
        aster_theme: 1,
        theme,
    })?;
    let dir = crate::config::export::new_file(&folder.canonicalize()?, name.as_ref(), &bytes)?;
    // The file is complete and has already been synced. Some removable
    // filesystems do not implement fsync on directories.
    let _ = dir.sync_all();
    Ok(name)
}
