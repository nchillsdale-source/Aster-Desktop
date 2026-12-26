//! A searchable reference shared by Aster Settings and the keyboard tray
//! button. This view only filters display rows. It never invokes a binding
//! or reserves a system key while the user is typing.
use super::*;
use crate::locale::tr;

type Section = (&'static str, &'static [(&'static str, &'static str)]);

const LOGIN: Section = (
    "Aster login",
    &[
        ("Lock screen", "Super+L"),
        ("Power menu", "Ctrl+Alt+Delete"),
        ("Request a screenshot", "Print"),
    ],
);

// These are handled by Aster's compositor. The Plasma preview has no
// permission to move host windows or override the host's app switcher.
const APPLICATIONS: Section = (
    "Application windows",
    &[
        ("Next window", "Alt+Tab"),
        ("Previous window", "Alt+Shift+Tab"),
        ("Move left", "Super+Shift+←"),
        ("Move right", "Super+Shift+→"),
        ("Move up", "Super+Shift+↑"),
        ("Move down", "Super+Shift+↓"),
        ("Maximize or restore", "Super+M"),
    ],
);

// Scope matters. For example Ctrl+Shift+V pastes at a terminal prompt and
// opens clipboard history at the desktop. Do not collapse the two matches.
const GROUPS: &[Section] = &[
    (
        "Desktop",
        &[
            ("Window overview", "Super+Tab"),
            ("Quick launcher", "Super+A  /  Ctrl+Space"),
            ("Command palette", "Ctrl+Shift+P  /  Super+Shift+P"),
            ("Lumen files", "Super+E  /  Ctrl+Alt+E"),
            ("Start app menu", "Shift+F10  /  Menu"),
            ("Find applications in Start", "Ctrl+F"),
            ("Terminal drawer", "F12  /  Ctrl+`"),
            ("Aster Settings", "Ctrl+Alt+S"),
            ("System and notifications", "Ctrl+Alt+N"),
            ("Taskbar and Dock", "Ctrl+Alt+P"),
            ("Clipboard history", "Ctrl+Shift+V"),
            ("Widgets", "Ctrl+Shift+W"),
            ("Assistant", "Ctrl+Shift+I"),
            ("Aster guide", "F1"),
            ("Fullscreen", "F11"),
            ("Capture or release keys", "Ctrl+Alt+K"),
        ],
    ),
    (
        "Projects and agents",
        &[
            ("Project Workspaces", "Ctrl+Alt+W"),
            ("Switch workspace", "Ctrl+Alt+←  /  Ctrl+Alt+→"),
            ("Agent Center", "Ctrl+Alt+A"),
            ("Local MCP", "Ctrl+Alt+M"),
        ],
    ),
    (
        "Aster windows",
        &[
            ("Minimize", "Alt+F9"),
            ("Maximize or restore", "Alt+F10"),
            ("Tile left or right", "Super+←  /  Super+→"),
            ("Restore layout", "Super+↓"),
            ("Close window", "Alt+F4"),
            ("Clear search or go back", "Esc"),
            ("Find in Settings", "Ctrl+F"),
            ("Settings back or forward", "Alt+←  /  Alt+→"),
            ("All settings", "Alt+Home"),
        ],
    ),
    (
        "Command palette",
        &[
            ("Move selection", "↑  /  ↓"),
            ("Change page", "Page Up  /  Page Down"),
            ("Change category", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("Open selection", "Enter"),
            ("Draft an agent task", "Ctrl+Enter"),
        ],
    ),
    (
        "Terminal drawer",
        &[
            ("Terminal settings", "Ctrl+Shift+,"),
            ("New tab", "Ctrl+Shift+T"),
            ("Close tab", "Ctrl+Shift+W"),
            ("Copy selection", "Ctrl+Shift+C"),
            ("Paste clipboard", "Ctrl+Shift+V"),
            ("Switch tabs", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("Select tab by number", "Alt+1 … Alt+9"),
        ],
    ),
    (
        "Lumen file browser",
        &[
            ("New tab", "Ctrl+T"),
            ("Close tab", "Ctrl+W"),
            ("Switch tabs", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("New window", "Ctrl+N"),
            ("New folder", "Ctrl+Shift+N"),
            ("New file", "Ctrl+Shift+F"),
            ("Edit location", "Ctrl+L"),
            ("Search files", "Ctrl+F"),
            ("Back or forward", "Alt+←  /  Alt+→"),
            ("Parent folder", "Alt+↑  /  Backspace"),
            ("Home folder", "Alt+Home"),
            ("Details or grid", "Ctrl+1  /  Ctrl+2"),
            ("Bookmark folder", "Ctrl+D"),
            ("Show hidden files", "Ctrl+H"),
            ("Toggle preview", "F4"),
            ("Toggle sidebar", "F9"),
            ("Refresh", "F5  /  Ctrl+R"),
            ("Rename selection", "F2"),
            ("Copy path", "Ctrl+Shift+C"),
            ("Properties", "Alt+Enter"),
            ("Move to Trash", "Delete"),
            ("Lumen help", "F1"),
        ],
    ),
    (
        "Calendar",
        &[
            ("Move by day or week", "←  /  →  /  ↑  /  ↓"),
            ("Previous or next month", "Page Up  /  Page Down"),
            ("Previous or next year", "Ctrl+Page Up  /  Ctrl+Page Down"),
            ("Today", "Home"),
            ("Choose date", "Enter  /  Space"),
        ],
    ),
];

// Accept a key name or combination, including common names for Super.
// Keep one-letter searches precise. "Ctrl+T" must not match Ctrl+Tab.
fn tokens(text: &str) -> String {
    text.to_lowercase()
        .replace('←', " left ")
        .replace('→', " right ")
        .replace('↑', " up ")
        .replace('↓', " down ")
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '+' | '/' | '-'))
        .filter(|s| !s.is_empty())
        .map(|word| match word {
            "start" | "meta" | "windows" | "win" => "super",
            "control" => "ctrl",
            "escape" => "esc",
            "return" => "enter",
            "option" => "alt",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keep alternatives separate. Combining the modifiers from Ctrl+Space
/// and the letter from Super+A would incorrectly advertise Ctrl+A.
struct Index {
    action: String,
    alternatives: Vec<String>,
}

impl Index {
    fn new(action: &str, binding: &str) -> Self {
        Self {
            action: tokens(action),
            alternatives: if binding == "Alt+1 … Alt+9" {
                (1..=9).map(|n| format!("alt {n}")).collect()
            } else {
                binding.split('/').map(tokens).collect()
            },
        }
    }

    fn matches(&self, words: &str, exact: bool) -> bool {
        self.alternatives.iter().any(|keys| {
            if exact {
                // A complete combination with '+' requires its actual
                // modifiers. Plain word queries still allow fragments.
                return words.split_whitespace().count() == keys.split_whitespace().count()
                    && keys
                        .split_whitespace()
                        .all(|k| words.split_whitespace().any(|w| k == w));
            }
            words.split_whitespace().all(|word| {
                if word.chars().count() == 1 {
                    keys.split_whitespace().any(|token| token == word)
                        || self.action.split_whitespace().any(|token| token == word)
                } else {
                    keys.contains(word) || self.action.contains(word)
                }
            })
        })
    }
}

impl Shell {
    pub(super) fn refresh_capture(&self) {
        if let Some(button) = self.capture_button.upgrade() {
            if self.capture.borrow().is_some() {
                button.style_context().add_class("capturing");
            } else {
                button.style_context().remove_class("capturing");
            }
        }
        if let Some(button) = self.shortcut_capture.upgrade().filter(|b| b.is_mapped()) {
            button.set_label(self.capture_action());
        }
    }

    fn capture_action(&self) -> &'static str {
        if self.capture.borrow().is_some() {
            tr("Release shortcuts")
        } else {
            tr("Capture shortcuts")
        }
    }

    pub(super) fn keyboard_menu(self: &Rc<Self>, standalone: bool) -> gtk::Widget {
        let root = ui::vbox(11);
        root.set_width_request(410);
        root.set_vexpand(true);
        let header = ui::hbox(12);
        if standalone {
            header.pack_start(&ui::label("Keyboard shortcuts", "title"), true, true, 0);
        }
        let action = ui::button(self.capture_action(), "secondary");
        action.set_widget_name("shortcut-capture");
        // The tray and Ctrl+Alt+K remain available while this page is
        // minimized. A stale Release button must never request capture.
        action.connect_map(glib::clone!(@weak self as shell => move |button| {
            shell.shortcut_capture.set(Some(button));
            button.set_label(shell.capture_action());
        }));
        action.connect_clicked(glib::clone!(@weak self as shell => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            let intent = shell.capture_action();
            if button.label().as_deref() == Some(intent) {
                shell.toggle_capture();
            } else {
                button.set_label(intent);
            }
        }));
        let input = gtk::SearchEntry::new();
        input.set_widget_name("shortcut-search");
        input.set_placeholder_text(Some("Find an action or key combination"));
        self.shortcut_search.set(Some(&input));
        // A minimized Settings window may outlive a separate tray visit.
        input.connect_map(
            glib::clone!(@weak self as shell=>move |entry|shell.shortcut_search.set(Some(entry))),
        );
        if standalone {
            header.add(&action);
            root.add(&header);
            root.add(&input);
        } else {
            header.pack_start(&input, true, true, 0);
            header.add(&action);
            root.add(&header);
        }
        if let Some(info) = input.accessible() {
            info.set_name("Search keyboard shortcuts");
        }
        let body = ui::vbox(12);
        body.set_margin_end(10);
        let scroll = ui::scroll(&body);
        scroll.set_widget_name("shortcut-results");
        // All rows are labels. Give Page Up and Page Down a focus target
        // without making keyboard users tab through every single command.
        scroll.set_can_focus(true);
        if let Some(info) = scroll.accessible() {
            info.set_name(tr("Keyboard shortcuts"));
        }
        if standalone {
            // The tray visit gets a stable height even with one result.
            // Aster Settings expands the list to the available space.
            body.set_height_request(396);
            body.set_valign(gtk::Align::Start);
            scroll.set_propagate_natural_height(true);
            scroll.set_max_content_height(396);
        }
        let mut sections = Vec::new();
        let login = crate::session::standalone().then_some(LOGIN);
        let apps = self.nested.then_some(APPLICATIONS);
        for (group, shortcuts) in GROUPS.iter().copied().chain(apps).chain(login) {
            let section = ui::vbox(7);
            section.add(&ui::label(group, "shortcut-group"));
            let mut entries = Vec::new();
            for (name, binding) in shortcuts {
                let row = ui::hbox(10);
                let action = ui::label(name, "shortcut-label");
                action.set_ellipsize(pango::EllipsizeMode::End);
                row.pack_start(&action, true, true, 0);
                row.add(&ui::label(binding, "keycap"));
                row.set_tooltip_text(Some(&format!("{group} · {name} · {binding}")));
                section.add(&row);
                entries.push((row, Index::new(&format!("{group} {name}"), binding)));
            }
            body.add(&section);
            sections.push((section, entries));
        }
        let empty = ui::paragraph(
            "No shortcuts found. Try an action like “preview” or a key like “F12”.",
            "muted",
        );
        empty.set_max_width_chars(38);
        empty.set_widget_name("shortcut-empty");
        empty.set_no_show_all(true);
        body.add(&empty);
        let adjustment = scroll.vadjustment();
        input.connect_changed(move |field| {
            let query = tokens(&field.text());
            let exact = field.text().contains('+') && !field.text().trim_end().ends_with('+');
            let mut found = false;
            for (section, rows) in &sections {
                let mut matched = false;
                for (row, index) in rows {
                    let show = index.matches(&query, exact);
                    row.set_no_show_all(!show);
                    row.set_visible(show);
                    matched |= show;
                }
                section.set_no_show_all(!matched);
                section.set_visible(matched);
                found |= matched;
            }
            empty.set_visible(!found);
            adjustment.set_value(adjustment.lower());
        });
        root.pack_start(&scroll, true, true, 0);
        let detail = ui::paragraph(
            if crate::session::standalone() {
                "Super is the Windows key. Lock with Super+L. For power and sign-out, press Ctrl+Alt+Delete."
            } else if self.nested {
                "Super is the Windows key. Use Super+Shift+P for the palette inside other apps. Ctrl+Alt+K releases captured keys."
            } else {
                "Super is the Windows key. If Plasma reserves a key, request capture while Aster has focus. Ctrl+Alt+K releases it."
            },
            "caption",
        );
        detail.set_max_width_chars(52);
        root.add(&detail);
        root.upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_search_accepts_aliases_and_matches_complete_keys() {
        let launch = Index::new("Desktop Quick launcher", "Super+A  /  Ctrl+Space");
        for alias in ["win+a", "Start A", "meta+A", "control space", "quick"] {
            assert!(launch.matches(&tokens(alias), alias.contains('+')));
        }
        for false_match in ["ctrl+a", "win+space", "ctrl a", "super space"] {
            assert!(!launch.matches(&tokens(false_match), false_match.contains('+')));
        }
        assert!(!Index::new("Lumen tabs", "Ctrl+Tab").matches(&tokens("ctrl+t"), true));
        assert!(!Index::new("Agent Center", "Ctrl+Alt+A").matches(&tokens("ctrl+a"), true));
        assert!(Index::new("Select tab", "Alt+1 … Alt+9").matches(&tokens("Alt+5"), true));
        assert!(Index::new("Tile left", "Super+←").matches(&tokens("windows left"), false));
    }
}
