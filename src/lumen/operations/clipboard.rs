//! A cut is an instruction attached to a particular clipboard offer.
//! Keep file lists typed so that Dolphin, GNOME Files and Aster's existing
//! clipboard history interoperate. Recalling a history entry offers only
//! text/uri-list, which deliberately pastes as a copy.

use super::engine::Stamp;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

const URI: &str = "text/uri-list";
const GNOME: &str = "x-special/gnome-copied-files";
const KDE: &str = "application/x-kde-cutselection";
const LIMIT: usize = 4 * 1024 * 1024;
const MAX_ITEMS: usize = 16_384;
const CHANGED: &str = "The clipboard changed. Paste again.";

/// The selection belongs to GTK's clipboard, shared by every Lumen window
/// on this main thread. GTK alone holds a strong reference to the offer.
/// Its private identity map never goes on the wire to other applications.
pub(in crate::lumen) type Cut = HashMap<PathBuf, Stamp>;

pub(super) enum Offer {
    Copy(Vec<PathBuf>),
    Cut(Cut),
}

impl Offer {
    fn touches(&self, root: &Path) -> bool {
        match self {
            Self::Copy(paths) => paths.iter().any(|path| path.starts_with(root)),
            Self::Cut(items) => items.keys().any(|path| path.starts_with(root)),
        }
    }
}

thread_local! {
    static OFFER: RefCell<Weak<Offer>> = const { RefCell::new(Weak::new()) };
}

pub(super) fn current_offer() -> Weak<Offer> {
    OFFER.with_borrow(Clone::clone)
}

pub(super) struct Selection {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
    pub owner: Weak<Offer>,
}

pub(super) struct Files {
    board: gtk::Clipboard,
    generation: Rc<Cell<u64>>,
    signal: Option<glib::SignalHandlerId>,
}

impl Drop for Files {
    fn drop(&mut self) {
        if let Some(signal) = self.signal.take() {
            self.board.disconnect(signal);
        }
    }
}

impl Files {
    pub fn new() -> Self {
        let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let generation = Rc::new(Cell::new(0_u64));
        let changed = generation.clone();
        // Wayland can change the owner in between separate requests for
        // the KDE cut marker and its URI list. Never combine different offers.
        let signal = board.connect_local("owner-change", false, move |_| {
            changed.set(changed.get().wrapping_add(1));
            None
        });
        Self {
            board,
            generation,
            signal: Some(signal),
        }
    }

    pub fn offer(&self, paths: &[PathBuf], snapshot: Option<Cut>) -> Result<(), &'static str> {
        if paths.is_empty() || paths.len() > MAX_ITEMS {
            return Err("Choose between 1 and 16,384 items.");
        }
        if snapshot
            .as_ref()
            .is_some_and(|items| paths.iter().any(|p| !items.contains_key(p)))
        {
            return Err("The selection changed. Select the items again.");
        }
        let cut = snapshot.is_some();
        let mut uris = String::new();
        let mut copied = String::from(if cut { "cut" } else { "copy" });
        for path in paths {
            let uri = glib::filename_to_uri(path, None).map_err(|_| "Cannot copy that path.")?;
            uris.push_str(&uri);
            uris.push_str("\r\n");
            copied.push('\n');
            copied.push_str(&uri);
            if uris.len().max(copied.len()) > LIMIT {
                return Err("The selection is too large. Copy fewer items.");
            }
        }
        let entry = |name, id| gtk::TargetEntry::new(name, gtk::TargetFlags::empty(), id);
        let targets = [entry(URI, 0), entry(GNOME, 1), entry(KDE, 2)];
        let owner = Rc::new(match snapshot {
            Some(items) => Offer::Cut(items),
            None => Offer::Copy(paths.to_vec()),
        });
        let weak = Rc::downgrade(&owner);
        let success = self.board.set_with_data(&targets, move |_, selection, id| {
            // Only the selection owner holds a strong reference. Once GTK
            // releases these bytes an old transfer cannot clear a newer copy.
            let _claim = &owner;
            let value = match id {
                0 => uris.as_str(),
                1 => copied.as_str(),
                _ if cut => "1",
                _ => "0",
            };
            selection.set(&selection.target(), 8, value.as_bytes());
        });
        if !success {
            return Err("The clipboard is not available.");
        }
        OFFER.set(weak);
        Ok(())
    }

    /// A disconnected path can immediately be reused by a different disk.
    /// Only GTK's currently owned Lumen offer can be invalidated here.
    pub fn device_gone(&self, root: &Path) {
        if current_offer()
            .upgrade()
            .is_some_and(|offer| offer.touches(root))
        {
            self.board.clear();
        }
    }

    pub fn consume(&self, owner: &Weak<Offer>, remaining: &[PathBuf]) {
        let Some(offer) = owner.upgrade() else {
            return;
        };
        let Offer::Cut(snapshot) = offer.as_ref() else {
            return;
        };
        if !owner.ptr_eq(&current_offer()) {
            return;
        }
        if remaining.is_empty() {
            self.board.clear();
        } else {
            // Failed and skipped items stay available for a later retry.
            let retry = remaining
                .iter()
                .filter_map(|p| snapshot.get(p).map(|stamp| (p.clone(), *stamp)))
                .collect();
            let _ = self.offer(remaining, Some(retry));
        }
    }

    pub fn read(&self, done: impl FnOnce(Result<Selection, &'static str>) + 'static) {
        let generation = self.generation.clone();
        let at = generation.get();
        let owner = current_offer();
        let finish = move |result: Result<(Vec<PathBuf>, bool), &'static str>| {
            if generation.get() != at {
                done(Err(CHANGED));
            } else {
                done(result.map(|(paths, cut)| Selection { paths, cut, owner }));
            }
        };
        self.board
            .request_contents(&gdk::Atom::intern("TARGETS"), move |board, data| {
                let names: Vec<_> = data
                    .targets()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|atom| atom.name())
                    .collect();
                let has = |target: &str| names.iter().any(|name| name.as_str() == target);
                // Never request text or a path from a protected selection.
                if names.iter().any(|name| {
                    let name = name.to_ascii_lowercase();
                    ["password", "keepass", "sensitive", "secret"]
                        .iter()
                        .any(|hint| name.contains(hint))
                }) {
                    return finish(Err("This clipboard selection is private."));
                }
                if has(GNOME) {
                    // A single payload carries both the operation and the paths.
                    board.request_contents(&gdk::Atom::intern(GNOME), move |_, data| {
                        finish(payload(data).and_then(|bytes| decode(&bytes, true, None)));
                    });
                } else if has(URI) {
                    let kde = has(KDE);
                    board.request_contents(&gdk::Atom::intern(URI), move |board, data| {
                        let bytes = match payload(data) {
                            Ok(bytes) => bytes,
                            Err(error) => return finish(Err(error)),
                        };
                        if kde {
                            board.request_contents(&gdk::Atom::intern(KDE), move |_, data| {
                                finish(
                                    payload(data)
                                        .and_then(|marker| decode(&bytes, false, Some(&marker))),
                                );
                            });
                        } else {
                            finish(decode(&bytes, false, None));
                        }
                    });
                } else {
                    finish(Err("Copy or cut files before pasting here."));
                }
            });
    }
}

fn payload(data: &gtk::SelectionData) -> Result<Vec<u8>, &'static str> {
    // GTK uses a negative length for a failed transfer. Check this before
    // asking gtk-rs to clone the underlying byte buffer.
    if !(1..=LIMIT as i32).contains(&data.length()) {
        return Err("The clipboard file list is unavailable or too large.");
    }
    Ok(data.data())
}

/// A drag and a clipboard offer both carry text/uri-list. Bound the raw
/// transfer before cloning it and accept or reject the whole list together.
pub(in crate::lumen) fn drop_paths(data: &gtk::SelectionData) -> Option<Vec<PathBuf>> {
    let bytes = payload(data).ok()?;
    decode(&bytes, false, None).ok().map(|(paths, _)| paths)
}

fn decode(
    data: &[u8],
    gnome: bool,
    marker: Option<&[u8]>,
) -> Result<(Vec<PathBuf>, bool), &'static str> {
    const INVALID: &str = "The clipboard file list is invalid.";
    let text = std::str::from_utf8(data).map_err(|_| INVALID)?;
    if text.contains('\0') || text.len() > LIMIT {
        return Err(INVALID);
    }
    let mut lines = text.lines();
    let cut = if gnome {
        match lines.next() {
            Some("cut") => true,
            Some("copy") => false,
            _ => return Err(INVALID),
        }
    } else {
        match marker {
            None | Some(b"0") => false,
            Some(b"1") => true,
            Some(_) => return Err(INVALID),
        }
    };
    let mut paths = Vec::new();
    for line in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if paths.len() >= MAX_ITEMS {
            return Err("Paste a smaller selection of local files only.");
        }
        let path = crate::lumen::model::local_uri(line).ok_or(INVALID)?;
        if path.file_name().is_none() {
            return Err("Only local files and folders can be pasted.");
        }
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(INVALID);
    }
    Ok((paths, cut))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_cut_requires_a_valid_explicit_instruction() {
        let list = b"# copied\r\nfile:///tmp/notes%20%232%3F.md\r\nfile:///tmp/a\r\n";
        let paths = vec![PathBuf::from("/tmp/notes #2?.md"), PathBuf::from("/tmp/a")];
        assert_eq!(decode(list, false, None).unwrap(), (paths.clone(), false));
        assert_eq!(
            decode(list, false, Some(b"1")).unwrap(),
            (paths.clone(), true)
        );
        assert_eq!(
            decode(list, false, Some(b"0")).unwrap(),
            (paths.clone(), false)
        );
        assert_eq!(
            decode(
                b"cut\nfile:///tmp/notes%20%232%3F.md\nfile:///tmp/a",
                true,
                None
            )
            .unwrap(),
            (paths, true)
        );
        assert!(decode(list, false, Some(b"10")).is_err());
        assert!(decode(list, true, None).is_err());
    }

    #[test]
    fn invalid_remote_or_mixed_selections_are_rejected_in_full() {
        for invalid in [
            "file:///tmp/../b",
            "file://other-server/path",
            "file:///tmp/good\nfile://elsewhere/tmp/also-local",
            "file:///tmp/%2e%2e/b",
            "file:///tmp/good\nhttps://example.com/other",
            "file:///",
            "file:///tmp/a?query",
            "file:///tmp/a%00b",
            "file:///tmp/a\0",
            "file:///tmp/a#frag",
            "/tmp/no-uri",
            "# only a comment",
        ] {
            assert!(
                decode(invalid.as_bytes(), false, None).is_err(),
                "{invalid:?}"
            );
        }
    }
}
