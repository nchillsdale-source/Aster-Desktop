//! Keep a bounded history of distinct clipboard payloads in memory for this
//! session. Aster's history is independent of any history Plasma maintains.
//!
//! Search and preview may use a shortened label or decoded filename. Keep
//! the original data intact for paste, including URI list comments, text
//! whitespace and compressed PNG bytes.

use crate::locale::tr;
use std::{collections::VecDeque, rc::Rc};

pub const TEXT_LIMIT: usize = 256 * 1024;
pub const PNG_LIMIT: usize = 2 * 1024 * 1024;
const BYTE_LIMIT: usize = 4 * 1024 * 1024;
const ITEM_LIMIT: usize = 24;

#[derive(PartialEq, Eq)]
pub enum Clip {
    Text(String),
    Uris(String),
    // Keep the compressed PNG. Merely opening clipboard history must never
    // allocate a full-resolution bitmap or run an image decoder.
    Png(Vec<u8>),
}

impl Clip {
    fn bytes(&self) -> usize {
        match self {
            Self::Text(s) | Self::Uris(s) => s.len(),
            Self::Png(png) => png.len(),
        }
    }

    fn valid(&self) -> bool {
        match self {
            Self::Text(s) | Self::Uris(s) => {
                !s.is_empty() && !s.contains('\0') && s.len() <= TEXT_LIMIT
            }
            Self::Png(png) => png.len() <= PNG_LIMIT && png.starts_with(b"\x89PNG\r\n\x1a\n"),
        }
    }

    pub fn matches(&self, lowercase_query: &str) -> bool {
        if lowercase_query.is_empty() {
            return true;
        }
        match self {
            Self::Text(s) => s.to_lowercase().contains(lowercase_query),
            Self::Uris(s) => {
                // Match both the raw URL and the filename a person sees.
                // A displayed "team notes" can be encoded as "team%20notes".
                s.to_lowercase().contains(lowercase_query)
                    || s.lines()
                        .filter(|uri| uri.starts_with("file://"))
                        .any(|uri| {
                            glib::filename_from_uri(uri).is_ok_and(|(file, _)| {
                                file.to_string_lossy()
                                    .to_lowercase()
                                    .contains(lowercase_query)
                            })
                        })
            }
            Self::Png(_) => {
                "png image".contains(lowercase_query)
                    || tr("PNG image").to_lowercase().contains(lowercase_query)
            }
        }
    }

    /// Display strings are deliberately separate from the exact bytes for
    /// recall. Flattening newlines for the preview must not alter pasted code.
    pub fn description(&self) -> (&'static str, String, String) {
        use super::super::preview;

        match self {
            Self::Text(s) => {
                let title = if s.trim().is_empty() {
                    tr("Whitespace").to_owned()
                } else {
                    preview(s.trim_start())
                };
                let count = s.chars().count();
                let unit = if count == 1 {
                    "character"
                } else {
                    "characters"
                };
                (
                    "text-x-generic-symbolic",
                    title,
                    format!("{}  ·  {count} {}", tr("Text"), tr(unit)),
                )
            }
            Self::Uris(s) => {
                // Preserve the whole list and comments for file managers.
                let mut uris = s.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
                let first = uris.next().unwrap_or("");
                let title = glib::filename_from_uri(first)
                    .ok()
                    .and_then(|(p, _)| p.file_name().map(|f| preview(&f.to_string_lossy())))
                    .unwrap_or_else(|| preview(first));
                let count = 1 + uris.count();
                let subtitle = if count == 1 {
                    tr("File or link").to_owned()
                } else {
                    tr("{count} items").replace("{count}", &count.to_string())
                };
                ("folder-symbolic", title, subtitle)
            }
            Self::Png(png) => (
                "image-x-generic-symbolic",
                tr("PNG image").to_owned(),
                format!("{}  ·  {} KiB", tr("Image"), png.len().div_ceil(1024)),
            ),
        }
    }
}

#[derive(Default)]
pub struct History {
    pub items: VecDeque<Rc<Clip>>,
}

impl History {
    /// One entry per distinct payload. Cap both item count and retained
    /// bytes. A list of tiny text clips and a list of screenshots have
    /// very different memory costs. Do not truncate oversized input.
    pub fn remember(&mut self, clip: Rc<Clip>) -> bool {
        if !clip.valid() || self.items.front() == Some(&clip) {
            return false;
        }
        self.items.retain(|old| old != &clip);
        self.items.push_front(clip);
        let mut bytes: usize = self.items.iter().map(|item| item.bytes()).sum();
        while self.items.len() > ITEM_LIMIT || bytes > BYTE_LIMIT {
            if let Some(oldest) = self.items.pop_back() {
                bytes -= oldest.bytes();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_existing_value_to_front_without_normalizing() {
        let mut history = History::default();
        let item = Rc::new(Clip::Text("    fn café() {}\n".into()));
        assert!(history.remember(item.clone()));
        assert!(!history.remember(item.clone()));
        history.remember(Rc::new(Clip::Text("hello".into())));
        assert!(history.remember(item));
        assert_eq!(history.items.len(), 2);
        assert!(history.items[0].matches("café"));
        assert!(matches!(&*history.items[0], Clip::Text(s) if s == "    fn café() {}\n"));
    }

    #[test]
    fn caps_both_count_and_payloads() {
        let mut history = History::default();
        for i in 0..=ITEM_LIMIT {
            history.remember(Rc::new(Clip::Text(i.to_string())));
        }
        assert_eq!(history.items.len(), ITEM_LIMIT);
        assert!(matches!(&**history.items.back().unwrap(), Clip::Text(s) if s == "1"));
        for i in 0..3 {
            let mut png = vec![i; PNG_LIMIT];
            png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
            assert!(history.remember(Rc::new(Clip::Png(png))));
        }
        assert_eq!(history.items.len(), 2);
        assert!(!history.remember(Rc::new(Clip::Text("x".repeat(TEXT_LIMIT + 1)))));
        assert!(!history.remember(Rc::new(Clip::Text("x\0x".into()))));
        assert!(!history.remember(Rc::new(Clip::Png(vec![]))));
    }

    #[test]
    fn file_lists_remain_intact() {
        let uris = "# desktop\r\nfile:///tmp/hello%20world\r\nfile:///tmp/second\r\n";
        let copy = Clip::Uris(uris.to_string());
        let (_, title, subtitle) = copy.description();
        assert_eq!(title, "hello world");
        assert_eq!(subtitle, "2 items");
        assert!(copy.matches("hello world"));
        assert!(copy.matches("second"));
        assert!(matches!(copy, Clip::Uris(s) if s == uris));
    }
}
