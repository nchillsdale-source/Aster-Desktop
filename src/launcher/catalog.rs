//! Give Start and Quick Launch a shared index of installed applications.
//! A desktop database change invalidates the cache. Existing menus keep
//! their snapshot until they ask for a new one.
//!
//! Use GIO for both discovery and launch so visibility rules, XDG search
//! paths, desktop entry field codes and D-Bus activation stay consistent.

use gio::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub(super) struct Catalog {
    // Keep the monitor alive alongside the cache. Opening the desktop alone
    // never enumerates apps or asks the icon theme to load hundreds of icons.
    monitor: gio::AppInfoMonitor,
    cache: RefCell<Option<Rc<Vec<App>>>>,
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
                catalog.cache.take();
                changes.notify();
            }));
        catalog
    }

    pub fn snapshot(&self) -> Rc<Vec<App>> {
        if let Some(apps) = self.cache.borrow().as_ref() {
            return apps.clone();
        }
        let mut apps: Vec<_> = gio::AppInfo::all()
            .into_iter()
            .filter(|app| app.should_show())
            .filter_map(App::new)
            .collect();
        apps.sort_by_cached_key(|app| (glib::CollationKey::from(&app.folded), app.id.clone()));
        let apps = Rc::new(apps);
        self.cache.replace(Some(apps.clone()));
        apps
    }
}

pub(crate) struct App {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub info: gio::AppInfo,
    pub startup_class: Option<glib::GString>,
    // Only these two strings are searched on each keystroke. Fold at discovery
    // time, preserving the original localized display name for presentation.
    folded: String,
    aliases: String,
}

impl App {
    fn new(info: gio::AppInfo) -> Option<Self> {
        let id = info.id()?.to_string();
        let name = info.display_name().to_string();
        let desktop = info.downcast_ref::<gio::DesktopAppInfo>()?;
        let detail = desktop.generic_name().unwrap_or_default().to_string();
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
        Some(Self {
            id,
            folded: fold(&name),
            aliases: fold(&aliases),
            name,
            detail,
            startup_class: desktop.startup_wm_class(),
            info,
        })
    }

    /// Pass a launch context to forward the active display and event timestamp.
    /// In particular, never feed search text or desktop-file Exec lines to sh.
    pub fn launch(&self, display: &gdk::Display) -> Result<(), glib::Error> {
        // The integrated shell walkthrough must never start user programs.
        // Independent launch tests use an isolated app database instead.
        if std::env::var_os("ASTER_TEST_MODE").is_some() {
            return Ok(());
        }
        let context = display.app_launch_context();
        if let Some(ctx) = &context {
            ctx.set_timestamp(gtk::current_event_time());
            ctx.set_icon(self.info.icon().as_ref());
        }
        self.info.launch(&[], context.as_ref())
    }
}

fn fold(text: &str) -> String {
    glib::normalize(glib::casefold(text), glib::NormalizeMode::AllCompose).to_string()
}

/// Every token must occur. As the user types, exact names outrank prefixes,
/// then name substrings, then keyword matches. A tie retains catalog order.
fn score(name: &str, aliases: &str, query: &str) -> Option<u8> {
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

pub(super) fn search(apps: &[App], text: &str, include: impl Fn(&str) -> bool) -> Vec<usize> {
    let query = fold(text.trim());
    let mut matches = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        if include(&app.id) {
            if let Some(rank) = score(&app.folded, &app.aliases, &query) {
                matches.push((rank, index));
            }
        }
    }
    // The unique index tie-breaker makes an unstable, in-place sort safe.
    if !query.is_empty() {
        matches.sort_unstable();
    }
    matches.into_iter().map(|(_, index)| index).collect()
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
}
