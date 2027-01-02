//! Give Start and Quick Launcher a shared index of installed applications.
//! A desktop database change invalidates the cache. Existing menus keep
//! their snapshot until they ask for a new one.
//!
//! Use GIO for both discovery and launch so visibility rules, XDG search
//! paths, desktop entry field codes and D-Bus activation stay consistent.

use super::folders::{self, Category, Folder};
use super::index::Index;
use gio::prelude::*;
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};

type LaunchObserver = Box<dyn Fn(i32, Option<&str>, &str)>;

pub(super) struct Catalog {
    // Keep the monitor alive alongside the cache. Opening the desktop alone
    // never enumerates apps or asks the icon theme to load hundreds of icons.
    monitor: gio::AppInfoMonitor,
    cache: RefCell<Option<Rc<Apps>>>,
}

impl Catalog {
    pub fn new(changes: &Rc<super::pins::Changes>) -> Rc<Self> {
        let catalog = Rc::new(Self {
            monitor: gio::AppInfoMonitor::get(),
            cache: RefCell::new(None),
        });
        catalog
            .monitor
            .connect_changed(glib::clone!(@weak catalog, @weak changes => move |_| {
                // An open menu retains its snapshot so an install cannot change
                // which app is under the pointer. Re-read on the next opening.
                if let Some(previous) = catalog.cache.take() {
                    changes.notify(super::Change::Catalog(&previous));
                }
            }));
        catalog
    }

    pub fn snapshot(&self) -> Rc<Apps> {
        if let Some(apps) = self.cache.borrow().as_ref() {
            return apps.clone();
        }
        let mut apps: Vec<_> = gio::AppInfo::all()
            .into_iter()
            .filter(|app| app.should_show())
            .filter_map(App::new)
            .collect();
        apps.sort_by_cached_key(|app| (glib::CollationKey::from(&app.folded), app.id.clone()));
        let apps = Rc::new(Apps {
            entries: apps,
            index: OnceCell::new(),
        });
        self.cache.replace(Some(apps.clone()));
        apps
    }
}

/// A menu can keep a snapshot across a change notification. Its window
/// identities and icons must continue to refer to the same entries.
pub(crate) struct Apps {
    entries: Vec<App>,
    index: OnceCell<Index>,
}

impl std::ops::Deref for Apps {
    type Target = [App];
    fn deref(&self) -> &[App] {
        &self.entries
    }
}

impl Apps {
    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            Index::new(
                self.iter()
                    .map(|app| (app.id.as_str(), app.startup_class.as_deref())),
            )
        })
    }

    pub fn for_window(&self, app_id: &str) -> Option<&App> {
        self.get(self.index().window(app_id)?)
    }

    // Pinned and saved launchers require their original full desktop ID.
    // Never substitute a window alias when launching a program.
    pub fn by_id(&self, id: &str) -> Option<&App> {
        self.get(self.index().desktop(id)?)
            .filter(|app| app.id == id)
    }
}

pub(crate) struct App {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub info: gio::AppInfo,
    startup_class: Option<glib::GString>,
    pub(super) category: Category,
    pub(super) initial: char,
    // Only these two strings are searched on each keystroke. Fold at discovery
    // time, preserving the original localized display name for presentation.
    folded: String,
    aliases: String,
}

impl App {
    /// Match the complete desktop ID. No caller can make an absolute
    /// path, a component separator or hidden formatting part of a lookup.
    pub(crate) fn valid_id(id: &str) -> bool {
        id.len() <= 4096
            && id
                .strip_suffix(".desktop")
                .is_some_and(|name| !name.trim().is_empty())
            && !id.contains('/')
            && !id
                .chars()
                .any(|c| crate::text::invisible(c) || matches!(c, '\u{200b}' | '\u{feff}'))
    }

    /// A saved login app may have been uninstalled, hidden or replaced
    /// since the list was edited. Ask GIO for today's desktop entry,
    /// including the user's launcher overrides, without scanning all apps.
    pub(crate) fn installed(id: &str) -> Option<Self> {
        if !Self::valid_id(id) {
            return None;
        }
        let desktop = gio::DesktopAppInfo::new(id)?;
        if desktop.is_hidden() || !desktop.should_show() || desktop.id().as_deref() != Some(id) {
            return None;
        }
        Self::new(desktop.upcast())
    }

    /// Launching always looks up the current GIO entry by ID. The task
    /// strip needs replacement buttons only for a change to identity,
    /// matching, or presentation, not for a refreshed launch command.
    pub(crate) fn same_task(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.startup_class == other.startup_class
            && match (self.info.icon(), other.info.icon()) {
                (Some(a), Some(b)) => a.equal(Some(&b)),
                (None, None) => true,
                _ => false,
            }
    }

    /// Only the installed Aster browser has a matching built-in action.
    /// Names are localized and unrelated applications can also be called Lumen.
    pub(crate) fn is_lumen(&self) -> bool {
        self.id.strip_suffix(".desktop") == Some(crate::lumen::APP_ID)
    }

    /// Shared by the palette and launchers. The query has already been
    /// Unicode-folded once for this update.
    pub(crate) fn rank(&self, query: &str) -> Option<u8> {
        score(&self.folded, &self.aliases, query)
    }

    fn new(info: gio::AppInfo) -> Option<Self> {
        let id = info.id()?.to_string();
        if !Self::valid_id(&id) {
            return None;
        }
        let name = crate::text::external_label(&info.display_name(), 256);
        let name = if name.is_empty() { id.clone() } else { name };
        let desktop = info.downcast_ref::<gio::DesktopAppInfo>()?;
        let detail = crate::text::external_label(&desktop.generic_name().unwrap_or_default(), 256);
        // Include the final ID segment (e.g. "vscode") but never the common
        // ".desktop" suffix, which would make "desk" match every application.
        let short_id = id
            .trim_end_matches(".desktop")
            .rsplit('.')
            .next()
            .unwrap_or("");
        let mut aliases = format!("{} {} {}", info.name(), detail, short_id);
        for keyword in desktop.keywords() {
            aliases.push(' ');
            aliases.push_str(&keyword);
        }
        let folded = fold(&name);
        Some(Self {
            id,
            category: Category::from_tags(desktop.categories().as_deref().unwrap_or_default()),
            initial: folders::initial(&folded),
            folded,
            aliases: fold(&aliases),
            name,
            detail,
            startup_class: desktop.startup_wm_class(),
            info,
        })
    }
}

impl super::Launcher {
    /// A menu can outlive an install, edit or removal. Keep its visible rows
    /// stable, but resolve the exact desktop ID again before activation.
    pub(crate) fn launch_id(&self, id: &str, display: &gdk::Display) -> Result<(), glib::Error> {
        let app = App::installed(id).ok_or_else(|| {
            glib::Error::new(
                gio::IOErrorEnum::NotFound,
                crate::locale::tr("This app is no longer available."),
            )
        })?;
        self.launch(&app, display, &[])
    }

    /// Pass a launch context to forward the active display and event timestamp.
    /// In particular, never feed search text or desktop-file Exec lines to sh.
    pub(crate) fn launch(
        &self,
        app: &App,
        display: &gdk::Display,
        files: &[gio::File],
    ) -> Result<(), glib::Error> {
        self.dispatch(app, display, files, None)
    }

    /// Observe one specific request without replacing the preview task
    /// strip's listener. An existing D-Bus owner may receive it without
    /// starting a process. Both the PID and startup token are optional.
    /// The label comes from the same AppInfo as the launch request.
    pub(crate) fn launch_observed(
        &self,
        app: &App,
        display: &gdk::Display,
        files: &[gio::File],
        observer: impl Fn(i32, Option<&str>, &str) + 'static,
    ) -> Result<(), glib::Error> {
        self.dispatch(app, display, files, Some(Box::new(observer)))
    }

    fn dispatch(
        &self,
        app: &App,
        display: &gdk::Display,
        files: &[gio::File],
        observer: Option<LaunchObserver>,
    ) -> Result<(), glib::Error> {
        // The integrated shell walkthrough must never start user programs.
        // Independent launch tests use an isolated app database instead.
        if std::env::var_os("ASTER_TEST_MODE").is_some() {
            return Ok(());
        }
        let context = display.app_launch_context();
        if let Some(ctx) = &context {
            ctx.set_timestamp(gtk::current_event_time());
            ctx.set_icon(app.info.icon().as_ref());
            if let Some(observe) = observer {
                ctx.connect_launched(move |_, info, data| {
                    let token = glib::VariantDict::new(Some(data))
                        .lookup::<String>("startup-notification-id")
                        .ok()
                        .flatten();
                    observe(
                        super::launch_pid(data),
                        token.as_deref(),
                        &crate::text::external_label(&info.display_name(), 256),
                    );
                });
            }
            if let Some(listener) = self.launched.borrow().as_ref() {
                // GIO emits this once per successful launch, possibly after
                // returning for D-Bus activation. A weak reference prevents
                // late replies from resurrecting a disabled preview session.
                let listener = Rc::downgrade(listener);
                let id = app.id.clone();
                ctx.connect_launched(move |_, _, data| {
                    if let Some(notify) = listener.upgrade() {
                        notify(&id, super::launch_pid(data));
                    }
                });
            }
        }
        app.info.launch(files, context.as_ref())
    }
}

pub(crate) fn fold(text: &str) -> String {
    glib::normalize(glib::casefold(text), glib::NormalizeMode::AllCompose).to_string()
}

/// Every token must occur. As the user types, exact names outrank prefixes,
/// then name substrings, then keyword matches. A tie retains catalog order.
pub(crate) fn score(name: &str, aliases: &str, query: &str) -> Option<u8> {
    if name == query {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(1);
    }
    let mut score = 2;
    for term in query.split_whitespace() {
        if !name.contains(term) {
            if !aliases.contains(term) {
                return None;
            }
            score = 3;
        }
    }
    Some(score)
}

pub(super) const SETTINGS: &str = "Aster Settings";

// A built-in opens through the shell. It has no executable, desktop ID,
// favorite or pin and must never be confused with a catalog index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hit {
    App(usize),
    Folder(Folder, usize),
    Settings,
    Files,
    Guide,
    Setup,
}

pub(super) fn search(
    apps: &[App],
    text: &str,
    settings: bool,
    include: impl Fn(&App) -> bool,
) -> Vec<Hit> {
    let query = fold(text.trim());
    // The catalog is sorted once at discovery. Four rank buckets preserve
    // that order within a rank without sorting the whole list on each key.
    // With a blank search, collect the visible apps directly in one pass.
    let mut ranked: [Vec<Hit>; 4] = Default::default();
    let mut results = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        if !include(app) {
            continue;
        }
        if query.is_empty() {
            results.push(Hit::App(index));
        } else if let Some(rank) = app.rank(&query) {
            ranked[rank as usize].push(Hit::App(index));
        }
    }
    if !query.is_empty() {
        results = ranked.into_iter().flatten().collect();
    }
    // Keep the default list, generic "settings" searches and short prefixes
    // entirely for installed apps. Only offer Aster on an explicit query.
    if settings {
        let mut terms = query.split_whitespace();
        let requested = match (terms.next(), terms.next(), terms.next()) {
            (Some("aster"), None, None) => results.is_empty(),
            (Some("aster"), Some(prefix), None) => "settings".starts_with(prefix),
            _ => false,
        };
        // Preserve the explicit English shortcut in every language. A full
        // localized title is equally unambiguous, unlike a generic "settings"
        // query which should still find ordinary desktop applications.
        let title = crate::locale::tr(SETTINGS);
        if requested || (title != SETTINGS && query == fold(title)) {
            results.insert(0, Hit::Settings);
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_is_case_and_unicode_normalization_insensitive() {
        assert_eq!(fold("ÉDITEUR"), fold("e\u{0301}diteur"));
        assert_eq!(fold("Straße"), fold("STRASSE"));
    }

    #[test]
    fn exact_then_prefix_then_substring_then_alias() {
        let names = [
            ("code", ""),
            ("code editor", ""),
            ("visual studio code", ""),
            ("editor", "vscode"),
        ];
        let ranks = names.map(|(name, alias)| score(name, alias, "code"));
        assert_eq!(ranks, [Some(0), Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn every_term_must_match_even_across_fields() {
        assert_eq!(score("konsole", "terminal", "term   kon"), Some(3));
        assert_eq!(score("konsole", "terminal", "terminal shell"), None);
        assert_eq!(score("konsole", "terminal", ""), Some(1));
        assert_eq!(score("konsole", "terminal", "ko; echo"), None);
    }

    #[test]
    fn settings_need_an_explicit_query_and_a_registered_action() {
        for query in ["Aster", "aster se", " ASTER Settings ", "Aster  settings"] {
            assert_eq!(search(&[], query, true, |_| true), [Hit::Settings]);
            assert!(search(&[], query, false, |_| true).is_empty());
        }
        for query in [
            "",
            "as",
            "settings",
            "Aster Studios",
            "aster settings --run",
        ] {
            assert!(search(&[], query, true, |_| true).is_empty());
        }
    }

    #[test]
    fn desktop_ids_require_a_complete_visible_single_component() {
        for valid in [
            "org.example.Editor.desktop",
            "Música 2.desktop",
            "app-test.desktop",
        ] {
            assert!(App::valid_id(valid));
        }
        for bad in [
            ".desktop",
            " .desktop",
            "name",
            "dir/app.desktop",
            "prefix\0id.desktop",
            "a\u{202e}pp.desktop",
            "a\u{200b}pp.desktop",
        ] {
            assert!(!App::valid_id(bad));
            assert!(App::installed(bad).is_none());
        }
    }
}
