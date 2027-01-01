//! Color tags belong to this Aster profile. They are path bookmarks rather
//! than extended attributes, so adding a tag never writes to the item.
use super::*;
use gtk::ResponseType as Response;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
};

const KEY: &str = "lumen-tags";
const LIMIT: usize = 2_048;
const BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Color {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Color {
    const ALL: [Self; 6] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];
    fn label(self) -> &'static str {
        tr(match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        })
    }

    // A distinct shape, the written name in tooltips and status, and text
    // filters in Tagged Items keep meaning independent of color perception.
    fn symbol(self) -> String {
        let (hex, shape) = match self {
            Self::Red => ("#ff928e", "●"),
            Self::Orange => ("#ffb272", "◆"),
            Self::Yellow => ("#ffdf77", "▲"),
            Self::Green => ("#83e7ae", "■"),
            Self::Blue => ("#8fc9ff", "▼"),
            Self::Purple => ("#d5adff", "○"),
        };
        format!("<span foreground=\"{hex}\">{shape}</span>")
    }
}

type Tags = BTreeMap<PathBuf, Color>;
type Rows = Vec<(String, Color)>;

mod store;
use store::{run, Request};

fn moved(tags: &mut Tags, changes: &[(PathBuf, PathBuf)]) -> bool {
    if tags.is_empty() || changes.is_empty() {
        return false;
    }
    // Apply a batch from one snapshot. A swap or a chain must not move a
    // tag twice. Match component boundaries, including tagged descendants.
    let roots: HashMap<_, _> = changes
        .iter()
        .map(|(a, b)| (a.as_path(), b.as_path()))
        .collect();
    let before = tags.len();
    let mut edits = vec![];
    tags.retain(|path, color| {
        if let Some((source, dest)) = path.ancestors().find_map(|p| roots.get(p).map(|d| (p, *d))) {
            let new = if source == path {
                dest.to_owned()
            } else {
                dest.join(path.strip_prefix(source).unwrap())
            };
            if !network::transient(&new) {
                edits.push((new, *color));
            }
            false
        } else {
            true
        }
    });
    let changed = tags.len() != before;
    tags.extend(edits);
    changed
}

pub(super) fn relocate(changes: &[(PathBuf, PathBuf)]) {
    store::relocate(changes.to_vec());
}

#[derive(Default)]
pub(super) struct State {
    data: RefCell<Tags>,
    enabled: Cell<bool>,
    watch: RefCell<Option<gio::FileMonitor>>,
    pending: Cell<bool>,
}
impl State {
    pub fn close(&self) {
        if let Some(watch) = self.watch.take() {
            watch.cancel();
        }
    }
    pub fn label(&self, path: &Path) -> Option<&'static str> {
        if !self.enabled.get() {
            return None;
        }
        self.data.borrow().get(path).map(|c| c.label())
    }
    pub fn row(&self, place: &Place, entry: &model::Entry) -> (String, glib::GString) {
        let mut hint = entry.original.as_deref().map_or_else(
            || display(&entry.path),
            |original| format!("{} {}", tr("Restore to"), display(original)),
        );
        let data = self.data.borrow();
        let name = glib::markup_escape_text(&entry.name);
        let title = if let Some(color) = (self.enabled.get() && !data.is_empty())
            .then(|| data.get(&place.physical(&entry.path)))
            .flatten()
        {
            hint.push_str("  ·  ");
            hint.push_str(color.label());
            format!("{}  {name}", color.symbol())
        } else {
            name.into()
        };
        if let Some(total) = entry.folder_size {
            hint.push('\n');
            hint.push_str(&total.hint());
        }
        (title, glib::markup_escape_text(&hint))
    }
}
impl Browser {
    pub(super) fn connect_tags(self: &Rc<Self>) {
        let changed = glib::clone!(@weak self as browser=>move ||{
            if browser.tags.pending.replace(true){return;}
            glib::idle_add_local_once(glib::clone!(@weak browser=>move ||{
                browser.tags.pending.set(false);
                browser.refresh_tags();
            }));
        });
        self.tags
            .watch
            .replace(thumbnail_settings::observe(KEY, changed));
        self.refresh_tags();
    }

    fn refresh_tags(self: &Rc<Self>) {
        if self.closed.get() {
            return;
        }
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let next = run(Request::Read).await;
            if let (Some(browser), Ok(next)) = (owner.upgrade(), next) {
                browser.apply_tags(next);
            }
        });
    }

    // The existing File Tools monitor supplies this flag. Toggling an
    // unrelated preference no longer queues another read of the tag file.
    pub(super) fn show_tags(&self, enabled: bool) {
        if self.tags.enabled.replace(enabled) != enabled {
            self.update_tag_rows();
        }
    }

    fn apply_tags(&self, next: Tags) {
        if self.closed.get() || *self.tags.data.borrow() == next {
            return;
        }
        self.tags.data.replace(next);
        if self.tags.enabled.get() {
            self.update_tag_rows();
        }
    }

    fn update_tag_rows(&self) {
        if self.closed.get() || !self.loaded.get() || self.rendering.get() {
            return;
        }
        // Keep selection, scroll, keyboard cursor and thumbnail decoders
        // stable when another window updates a tag or changes the setting.
        let model = &self.view.model;
        let listing = self.listing.borrow();
        let tabs = self.tabs.borrow();
        let place = &tabs[self.active.get()].place;
        for (i, entry) in listing
            .entries
            .iter()
            .skip(self.page.get() * listing::PAGE)
            .take(listing::PAGE)
            .enumerate()
        {
            let Some(iter) = model.iter_nth_child(None, i as i32) else {
                break;
            };
            let (name, tooltip) = self.tags.row(place, entry);
            if model.value(&iter, 7).get::<String>().ok().as_ref() != Some(&name) {
                model.set(&iter, &[(5, &tooltip), (7, &name)]);
            }
        }
        drop(tabs);
        drop(listing);
        self.selection_changed();
    }
}

fn error(browser: &Browser) {
    browser.notice(tr(
        "Could not save the color tags. Check storage or remove unused tags.",
    ));
}

pub(super) fn choose(browser: &Rc<Browser>, paths: &[PathBuf]) {
    let Some(items) = browser.captured_items(paths) else {
        return;
    };
    if items.iter().any(|(p, _)| network::transient(p)) {
        browser.notice(tr(
            "Color tags need a permanent location. Copy the items to a local folder first.",
        ));
        return;
    }
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    let dialog = view::dialog(
        &parent,
        tr("Color Tag"),
        "user-bookmarks-symbolic",
        (382, -1),
        &[(tr("Cancel"), Response::Cancel)],
    );
    dialog.set_widget_name("lumen-tags");
    let content = dialog.content_area();
    content.set_spacing(10);
    let description = if let [path] = paths {
        basename(path)
    } else {
        tr("{count} selected").replace("{count}", &paths.len().to_string())
    };
    content.add(&ui::short(&description, "lumen-tools-heading", 32));
    let saved = browser.tags.data.borrow();
    let current = saved.get(&items[0].0);
    let mixed = items.iter().any(|(p, _)| saved.get(p) != current);
    let tagged = mixed || current.is_some();
    let summary = if mixed {
        tr("Mixed tags").to_owned()
    } else if let Some(color) = current {
        tr("Current tag · {color}").replace("{color}", color.label())
    } else {
        tr("No tag").to_owned()
    };
    content.add(&ui::paragraph(&summary, "muted"));
    let grid = gtk::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(6);
    grid.set_column_homogeneous(true);
    for (i, color) in Color::ALL.into_iter().enumerate() {
        let button = gtk::Button::new();
        let label = gtk::Label::new(None);
        label.set_markup(&format!(
            "{}  {}",
            color.symbol(),
            glib::markup_escape_text(color.label())
        ));
        button.add(&label);
        if !mixed && current == Some(&color) {
            view::state(&button, true);
        }
        ui::accessible_name(&button, color.label());
        button.set_widget_name(&format!("lumen-tag-{i}"));
        button.set_height_request(40);
        button.connect_clicked(
            glib::clone!(@weak dialog=>move |_|dialog.response(Response::Other(i as u16))),
        );
        grid.attach(&button, (i % 2) as i32, (i / 2) as i32, 1, 1);
    }
    content.add(&grid);
    let remove = ui::button(tr("Remove Tag"), "secondary");
    remove.set_widget_name("lumen-tag-clear");
    remove.set_sensitive(tagged);
    remove.connect_clicked(glib::clone!(@weak dialog=>move |_|dialog.response(Response::Apply)));
    content.add(&remove);
    content.add(&ui::paragraph(
        tr("Tags stay in this Aster profile. They never change the files."),
        "muted",
    ));
    let owner = Rc::downgrade(browser);
    glib::spawn_future_local(async move {
        let response = view::dialog_response(&dialog).await;
        if !matches!(response, Response::None | Response::DeleteEvent) {
            dialog.close();
        }
        let color = match response {
            Response::Other(i) if (i as usize) < Color::ALL.len() => Some(Color::ALL[i as usize]),
            Response::Apply => None,
            _ => return,
        };
        let result = run(Request::Set(items, color)).await;
        let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
            return;
        };
        match result {
            Ok(data) => browser.apply_tags(data),
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
                browser.notice(tr("Selection changed. Refresh the folder and try again."));
                return;
            }
            Err(_) => {
                error(&browser);
                return;
            }
        }
        if !settings::options().tags && color.is_some() {
            browser.notice(tr(
                "Tag saved. Turn on Show Color Tags in Lumen Settings to see it here.",
            ));
        }
    });
}

mod browser;
pub(super) use browser::browse;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_tags_move_once_with_batch_swaps() {
        let mut tags = Tags::from([
            ("/a".into(), Color::Red),
            ("/b".into(), Color::Blue),
            ("/a/data/file".into(), Color::Purple),
            ("/aa".into(), Color::Green),
        ]);
        assert!(moved(
            &mut tags,
            &[("/a".into(), "/b".into()), ("/b".into(), "/a".into())]
        ));
        assert_eq!(tags[Path::new("/b")], Color::Red);
        assert_eq!(tags[Path::new("/a")], Color::Blue);
        assert_eq!(tags[Path::new("/b/data/file")], Color::Purple);
        assert_eq!(tags[Path::new("/aa")], Color::Green);
        assert!(!moved(&mut tags, &[("/missing".into(), "/new".into())]));
    }
    #[test]
    fn tag_keys_keep_arbitrary_filename_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/data/50% #? <b>\xff"));
        let uri = glib::filename_to_uri(path, None).unwrap();
        assert_eq!(model::local_uri(&uri).as_deref(), Some(path));
    }
}
