//! A searchable reference shared by Aster Settings and the keyboard tray
//! button. Only Settings can change the destination of Super+A. Searching
//! never invokes a binding or reserves a system key.
use super::*;
use crate::locale::tr;
use serde::{Deserialize, Serialize};

/// Keep the preferred launcher independent of the workspace's Start layout.
/// Profiles without a choice use the full palette without a migration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SuperA {
    #[default]
    Palette,
    Quick,
}

impl SuperA {
    const OPTIONS: [Self; 2] = [Self::Palette, Self::Quick];

    const fn label(self) -> &'static str {
        match self {
            Self::Palette => "Command Palette",
            Self::Quick => "Quick Launcher",
        }
    }
}

type Section = (&'static str, &'static [(&'static str, &'static str)]);

const LOGIN: Section = (
    "Aster Login",
    &[
        ("Lock Screen", "Super+L"),
        ("Power Menu", "Ctrl+Alt+Delete"),
        ("Screen Capture or Stop Recording", "Print"),
    ],
);

// These are handled by Aster's compositor. The Plasma preview has no
// permission to move host windows or override the host's app switcher.
const APPLICATIONS: Section = (
    "Application Windows",
    &[
        ("Move Window in Overview", "Ctrl+M"),
        ("Next Window", "Alt+Tab"),
        ("Previous Window", "Alt+Shift+Tab"),
        ("Move Left", "Super+Shift+←"),
        ("Move Right", "Super+Shift+→"),
        ("Move Up", "Super+Shift+↑"),
        ("Move Down", "Super+Shift+↓"),
        ("Maximize or Restore", "Super+M"),
        ("Window Tools", "Super+Alt+W"),
        ("Previous Window Tab", "Super+Alt+←"),
        ("Next Window Tab", "Super+Alt+→"),
        ("Snap Zones", "Super+Z"),
        ("Next Zone Layout", "Super+Alt+Z"),
        ("Move to Zone", "Super+Alt+1–9"),
        ("Always on Top", "Super+Ctrl+T"),
        ("Desktop Undo", "Super+Ctrl+Z"),
    ],
);

// Scope matters. For example Ctrl+Shift+V pastes at a terminal prompt and
// opens clipboard history at the desktop. Do not collapse the two matches.
const GROUPS: &[Section] = &[
    (
        "Desktop",
        &[
            ("Desktop Menu", "Shift+F10  /  Menu"),
            ("Window Overview", "Super+Tab"),
            ("Aster Canvas", "Super+Shift+Space"),
            ("Move Window in Canvas", "Ctrl+M"),
            ("Canvas Zoom", "Ctrl++ / Ctrl+- / Ctrl+0"),
            ("Transfer Manager", "Super+Shift+J"),
            (SuperA::Palette.label(), "Ctrl+Shift+P  /  Super+Shift+P"),
            (SuperA::Quick.label(), "Ctrl+Space"),
            ("Gaming Mode", "Super+Shift+G"),
            ("Performance Overlay", "Super+Shift+O"),
            ("Lumen Files", "Super+E  /  Ctrl+Alt+E"),
            ("Start App Menu", "Shift+F10  /  Menu"),
            ("Find Applications in Start", "Ctrl+F"),
            ("Terminal Drawer", "F12  /  Ctrl+`"),
            ("Audio Profiles", "Ctrl+Alt+U"),
            ("Display Profiles", "Ctrl+Alt+D"),
            ("Presentation Mode", "Ctrl+Alt+H"),
            ("Desktop Time Machine", "Super+Shift+T"),
            ("Aster Settings", "Ctrl+Alt+S"),
            ("Notifications", "Ctrl+Alt+N"),
            ("Taskbar and Dock", "Ctrl+Alt+P"),
            ("Clipboard History", "Ctrl+Shift+V"),
            ("Widgets", "Ctrl+Shift+W"),
            ("Assistant", "Ctrl+Shift+I"),
            ("Aster User Guide", "F1"),
            ("Fullscreen", "F11"),
            ("Capture or Release Keys", "Ctrl+Alt+K"),
        ],
    ),
    (
        "Projects and Agents",
        &[
            ("Project Workspaces", "Ctrl+Alt+W"),
            ("Switch Workspace", "Ctrl+Alt+←  /  Ctrl+Alt+→"),
            ("Agent Center", "Ctrl+Alt+A"),
            ("Report a Bug", "Ctrl+Alt+B"),
            ("Troubleshoot Terminal", "Ctrl+Alt+J"),
            ("Local MCP", "Ctrl+Alt+M"),
        ],
    ),
    (
        "Aster Windows",
        &[
            ("Minimize", "Alt+F9"),
            ("Maximize or Restore", "Alt+F10"),
            ("Tile Left or Right", "Super+←  /  Super+→"),
            ("Restore Layout", "Super+↓"),
            ("Close Window", "Alt+F4"),
            ("Clear Search or Go Back", "Esc"),
            ("Find in Settings", "Ctrl+F"),
            ("Settings Back or Forward", "Alt+←  /  Alt+→"),
            ("All Settings", "Alt+Home"),
        ],
    ),
    (
        "Command Palette",
        &[
            ("Move Selection", "↑  /  ↓"),
            ("Change Page", "Page Up  /  Page Down"),
            ("Change Category", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("Open Selection", "Enter"),
            ("Draft an Agent Task", "Ctrl+Enter"),
            ("Search Files", "Ctrl+F"),
            ("Advanced File Search", "Ctrl+G"),
            ("Show in Folder", "Shift+Enter"),
            ("Refresh File Index", "F5"),
        ],
    ),
    (
        "Terminal Drawer",
        &[
            ("Terminal Settings", "Ctrl+Shift+,"),
            ("Attach or Detach Terminal", "Ctrl+Shift+D"),
            ("Troubleshoot Selection", "Ctrl+Shift+J"),
            ("New Tab", "Ctrl+Shift+T"),
            ("Close Tab", "Ctrl+Shift+W"),
            ("Copy Selection", "Ctrl+Shift+C"),
            ("Paste Clipboard", "Ctrl+Shift+V"),
            ("Switch Tabs", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("Select Tab by Number", "Alt+1 … Alt+9"),
        ],
    ),
    (
        "Lumen File Browser",
        &[
            ("New Tab", "Ctrl+T"),
            ("Close Tab", "Ctrl+W"),
            ("Switch Tabs", "Ctrl+Tab  /  Ctrl+Shift+Tab"),
            ("New Window", "Ctrl+N"),
            ("New Folder", "Ctrl+Shift+N"),
            ("New File", "Ctrl+Shift+F"),
            ("Edit Location", "Ctrl+L"),
            ("Search Files", "Ctrl+F"),
            ("Advanced File Search", "Ctrl+G"),
            ("Back or Forward", "Alt+←  /  Alt+→"),
            ("Parent Folder", "Alt+↑  /  Backspace"),
            ("Home Folder", "Alt+Home"),
            ("Details, Icons, Compact, Tiles, Gallery", "Ctrl+1 … Ctrl+5"),
            ("Larger or Smaller Icons", "Ctrl++  /  Ctrl+−"),
            ("Reset Icon Size", "Ctrl+0"),
            ("Bookmark Folder", "Ctrl+D"),
            ("Show Hidden Files", "Ctrl+H"),
            ("Split View", "F3"),
            ("Switch Pane", "F6"),
            ("Toggle Preview", "F4"),
            ("Toggle Sidebar", "F9"),
            ("Resize Places", "Shift+F9"),
            ("Lumen Menu", "F10"),
            ("File Tools", "F8"),
            ("Transfer Manager", "Ctrl+J"),
            ("Connect to Server", "Ctrl+K"),
            ("File Shelf", "Ctrl+Shift+S"),
            ("Add to Shelf", "Ctrl+Shift+A"),
            ("Color Tag", "Ctrl+Shift+T"),
            ("Refresh", "F5  /  Ctrl+R"),
            ("Select All on This Page", "Ctrl+A"),
            ("Rename Selection", "F2"),
            ("Copy", "Ctrl+C"),
            ("Cut", "Ctrl+X"),
            ("Paste", "Ctrl+V"),
            ("Copy Path", "Ctrl+Shift+C"),
            ("Properties", "Alt+Enter"),
            ("Move to Trash", "Delete"),
            ("Lumen Help", "F1"),
        ],
    ),
    (
        "Calendar",
        &[
            ("Move by Day or Week", "←  /  →  /  ↑  /  ↓"),
            ("Previous or Next Month", "Page Up  /  Page Down"),
            ("Previous or Next Year", "Ctrl+Page Up  /  Ctrl+Page Down"),
            ("Today", "Home"),
            ("Choose Date", "Enter  /  Space"),
        ],
    ),
];

// Accept a key name or combination, including common names for Super.
// Keep one-letter searches precise. "Ctrl+T" must not match Ctrl+Tab.
fn exact_query(text: &str) -> bool {
    let text = text.trim_end();
    text.contains('+') && (!text.ends_with('+') || text.ends_with("++"))
}

fn tokens(text: &str) -> String {
    text.to_lowercase()
        .replace("++", " plus ")
        .replace("+-", " minus ")
        .replace('−', " minus ")
        .replace('←', " left ")
        .replace('→', " right ")
        .replace('↑', " up ")
        .replace('↓', " down ")
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '+' | '/' | '-'))
        .filter(|s| !s.is_empty())
        .map(|word| match word {
            "start" | "meta" | "windows" | "win" => "super",
            "control" => "ctrl",
            "mayús" | "mayus" | "mayúsculas" => "shift",
            "escape" => "esc",
            "return" | "intro" => "enter",
            "espacio" => "space",
            "izquierda" => "left",
            "derecha" => "right",
            "arriba" => "up",
            "abajo" => "down",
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
            alternatives: match binding {
                "Alt+1 … Alt+9" => (1..=9).map(|n| format!("alt {n}")).collect(),
                "Ctrl+1 … Ctrl+5" => (1..=5).map(|n| format!("ctrl {n}")).collect(),
                "Super+Alt+1–9" => (1..=9).map(|n| format!("super alt {n}")).collect(),
                _ => binding.split('/').map(tokens).collect(),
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
    /// Both the compositor action and the windowed preview follow this choice.
    pub(crate) fn toggle_super_a(self: &Rc<Self>) {
        self.toggle(match self.super_a.get() {
            SuperA::Palette => Page::Palette,
            SuperA::Quick => Page::Quick,
        });
    }

    fn super_a_picker(self: &Rc<Self>, input: &gtk::SearchEntry) -> gtk::Box {
        let row = ui::hbox(12);
        let label = tr("Super+A opens");
        let choice = gtk::ComboBoxText::new();
        choice.set_widget_name("shortcut-super-a");
        ui::accessible_name(&choice, label);
        ui::preferences::scroll_page_first(&choice);
        for target in SuperA::OPTIONS {
            choice.append_text(tr(target.label()));
        }
        choice.set_active(Some(self.super_a.get() as u32));
        choice.connect_changed(glib::clone!(@weak self as shell, @weak input => move |choice| {
            if !shell.in_front(choice) || !choice.is_sensitive() {
                return;
            }
            let Some(&new) = choice.active().and_then(|i| SuperA::OPTIONS.get(i as usize)) else { return; };
            let old = shell.super_a.get();
            if old == new {
                return;
            }
            if crate::config::save("super-a", &new).is_err() {
                choice.set_active(Some(old as u32));
                shell.message(tr("Could not save this choice. Check that your profile is writable."));
                return;
            }
            shell.super_a.set(new);
            // Refresh the binding and the matches even for a live Win+A query.
            input.emit_by_name::<()>("changed", &[]);
        }));
        row.add(&ui::label(label, "pref-caption"));
        row.pack_start(&choice, true, true, 0);
        row
    }

    pub(super) fn active_shortcut_search(&self) -> Option<gtk::SearchEntry> {
        let standalone = self.active_page() == Some(Page::Keys);
        self.shortcut_search[usize::from(standalone)].upgrade()
    }

    pub(super) fn refresh_capture(&self) {
        if let Some(button) = self.capture_button.upgrade() {
            if self.capture.borrow().is_some() {
                button.style_context().add_class("capturing");
            } else {
                button.style_context().remove_class("capturing");
            }
        }
        for button in self
            .shortcut_capture
            .iter()
            .filter_map(glib::WeakRef::upgrade)
            .filter(WidgetExt::is_mapped)
        {
            button.set_label(self.capture_action());
        }
    }

    fn capture_action(&self) -> &'static str {
        if self.capture.borrow().is_some() {
            tr("Release Shortcuts")
        } else {
            tr("Capture Shortcuts")
        }
    }

    pub(super) fn keyboard_menu(self: &Rc<Self>, standalone: bool) -> gtk::Widget {
        let root = ui::vbox(11);
        root.set_width_request(410);
        root.set_vexpand(true);
        let header = ui::hbox(12);
        if standalone {
            header.pack_start(&ui::label(tr("Keyboard Shortcuts"), "title"), true, true, 0);
        }
        let action = ui::button(self.capture_action(), "secondary");
        action.set_widget_name("shortcut-capture");
        let slot = usize::from(standalone);
        self.shortcut_capture[slot].set(Some(&action));
        // The tray and Ctrl+Alt+K remain available while this page is
        // minimized. A stale Release button must never request capture.
        action.connect_map(glib::clone!(@weak self as shell => move |button| {
            button.set_label(shell.capture_action());
        }));
        action.connect_clicked(glib::clone!(@weak self as shell => move |button| {
            if !shell.in_front(button) || !button.is_sensitive() { return; }
            let intent = shell.capture_action();
            if button.label().as_deref() == Some(intent) {
                shell.toggle_capture();
            } else {
                button.set_label(intent);
            }
        }));
        let input = gtk::SearchEntry::new();
        input.set_widget_name("shortcut-search");
        input.style_context().add_class("aster-search");
        input.set_placeholder_text(Some(tr("Find an action or key combination")));
        self.shortcut_search[slot].set(Some(&input));
        if standalone {
            header.add(&action);
            root.add(&header);
            root.add(&input);
        } else {
            root.add(&self.super_a_picker(&input));
            header.pack_start(&input, true, true, 0);
            header.add(&action);
            root.add(&header);
        }
        if let Some(info) = input.accessible() {
            info.set_name(tr("Search Keyboard Shortcuts"));
        }
        let body = ui::vbox(12);
        body.set_margin_end(10);
        let scroll = ui::scroll(&body);
        scroll.set_widget_name("shortcut-results");
        // All rows are labels. Give Page Up and Page Down a focus target
        // without making keyboard users tab through every single command.
        scroll.set_can_focus(true);
        if let Some(info) = scroll.accessible() {
            info.set_name(tr("Keyboard Shortcuts"));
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
            let heading = tr(group);
            section.add(&ui::label(heading, "shortcut-group"));
            let mut entries = Vec::new();
            for &(name, binding) in shortcuts {
                let row = ui::hbox(10);
                let label = tr(name);
                let action = ui::label(label, "shortcut-label");
                action.set_ellipsize(pango::EllipsizeMode::End);
                row.pack_start(&action, true, true, 0);
                // A shortcut from the English guide still finds its local
                // label. The actual binding is always indexed separately.
                let mut terms = format!("{group} {name}");
                if heading != group || label != name {
                    terms.push_str(&format!(" {heading} {label}"));
                }
                let keys = ui::label(binding, "keycap");
                row.add(&keys);
                row.set_tooltip_text(Some(&format!("{heading} · {label} · {binding}")));
                // Include Super+A in both the visible keycap and the search
                // terms of just the selected action, including in the tray.
                let extra = SuperA::OPTIONS
                    .into_iter()
                    .find(|t| t.label() == name)
                    .map(|target| {
                        let extended = if target == SuperA::Palette
                            && crate::accessibility::reading_width(410) < 380
                        {
                            format!("Super+A\n{binding}")
                        } else {
                            format!("Super+A  /  {binding}")
                        };
                        keys.set_justify(gtk::Justification::Right);
                        let update = move |row: &gtk::Box, selected: SuperA| {
                            let active = selected == target;
                            let text = if active { extended.as_str() } else { binding };
                            if keys.text().as_str() != text {
                                keys.set_text(text);
                                row.set_tooltip_text(Some(&format!(
                                    "{heading} · {label} · {text}"
                                )));
                            }
                            active
                        };
                        update(&row, self.super_a.get());
                        (update, Index::new(&terms, "Super+A"))
                    });
                section.add(&row);
                entries.push((row, Index::new(&terms, binding), extra));
            }
            body.add(&section);
            sections.push((section, entries));
        }
        let empty = ui::paragraph(
            tr("No shortcuts found. Try an action like “preview” or a key like “F12”."),
            "muted",
        );
        empty.set_max_width_chars(38);
        empty.set_widget_name("shortcut-empty");
        empty.set_no_show_all(true);
        body.add(&empty);
        let adjustment = scroll.vadjustment();
        input.connect_changed(glib::clone!(@weak self as shell => move |field| {
            let text = field.text();
            let query = tokens(&text);
            let exact = exact_query(&text);
            let mut found = false;
            for (section, rows) in &sections {
                let mut matched = false;
                for (row, index, extra) in rows {
                    let active_match = extra.as_ref().is_some_and(|(update, super_a)| {
                        update(row, shell.super_a.get()) && super_a.matches(&query, exact)
                    });
                    let show = active_match || index.matches(&query, exact);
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
        }));
        root.pack_start(&scroll, true, true, 0);
        let detail = ui::paragraph(
            tr(if crate::session::standalone() {
                "Super is the Windows key. Lock with Super+L. For power and sign-out, press Ctrl+Alt+Delete."
            } else if self.nested {
                "Super is the Windows key. Use Super+Shift+P for the palette inside other apps. Ctrl+Alt+K releases captured keys."
            } else {
                "Super is the Windows key. If Plasma reserves a key, request capture while Aster has focus. Ctrl+Alt+K releases it."
            }),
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
    fn shortcut_search_includes_every_zone_and_distinguishes_zoom_keys() {
        let zones = Index::new("Move to Zone", "Super+Alt+1–9");
        for number in 1..=9 {
            assert!(zones.matches(&tokens(&format!("Super+Alt+{number}")), true));
        }
        assert!(!zones.matches(&tokens("Super+Alt+0"), true));
        assert!(!zones.matches(&tokens("Alt+3"), true));
        let zoom = Index::new("Larger or Smaller Icons", "Ctrl++  /  Ctrl+−");
        for query in [
            "Ctrl++",
            "Ctrl+−",
            "Ctrl+-",
            "control plus",
            "control minus",
        ] {
            assert!(zoom.matches(&tokens(query), exact_query(query)), "{query}");
            assert!(!Index::new("New tab", "Ctrl+T").matches(&tokens(query), exact_query(query)));
        }
        assert!(!exact_query("Ctrl+"));
    }

    #[test]
    fn locale_shortcuts_keep_the_guide_alias_and_exact_modifiers() {
        let launch = Index::new(
            "Desktop Quick Launcher Escritorio Lanzador rápido",
            "Super+A / Ctrl+Space",
        );
        for query in ["quick launcher", "escritorio", "lanzador", "Ctrl+Espacio"] {
            assert!(launch.matches(&tokens(query), query.contains('+')));
        }
        let detach = Index::new(
            "Attach or Detach Terminal Acoplar o separar la terminal",
            "Ctrl+Shift+D",
        );
        assert!(detach.matches(&tokens("Ctrl+Mayús+D"), true));
        assert!(!detach.matches(&tokens("Ctrl+D"), true));
    }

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
        let layout = Index::new("Lumen view", "Ctrl+1 … Ctrl+5");
        assert!(layout.matches(&tokens("Ctrl+5"), true));
        assert!(!layout.matches(&tokens("Ctrl+6"), true));
        assert!(Index::new("Tile left", "Super+←").matches(&tokens("windows left"), false));
    }
}
