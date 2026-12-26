//! One catalog drives the settings index, section sidebar, search and
//! command palette. Labels may change. The IDs are stable deep links.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Panel,
    Start,
    Wallpaper,
    Widgets,
    Windows,
    Compatibility,
    Updates,
    Displays,
    Audio,
    Power,
    Graphics,
    Network,
    Bluetooth,
    Portals,
    Layouts,
    Keyboard,
    Accessibility,
    Language,
    DefaultApps,
    Terminal,
    Clipboard,
    ProjectApps,
    Workspace,
    Mcp,
    Activity,
    System,
    Session,
    Backups,
}

pub(super) struct Group {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
}

pub(super) const GROUPS: &[Group] = &[
    Group {
        id: "desktop",
        label: "Desktop",
        icon: "aster-theme",
    },
    Group {
        id: "devices",
        label: "Devices",
        icon: "aster-devices",
    },
    Group {
        id: "connections",
        label: "Connections",
        icon: "aster-network",
    },
    Group {
        id: "input",
        label: "Input & access",
        icon: "aster-input",
    },
    Group {
        id: "apps",
        label: "Apps & tools",
        icon: "aster-apps",
    },
    Group {
        id: "projects",
        label: "Projects & AI",
        icon: "aster-projects",
    },
    Group {
        id: "system",
        label: "System",
        icon: "aster-computer",
    },
];

pub(in crate::shell) struct Entry {
    pub(super) section: Section,
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub terms: &'static str,
    pub(super) group: usize,
    pub(super) summary: &'static str,
    pub(super) scope: &'static str,
    pub(super) effect: &'static str,
}

use Section::*;

#[rustfmt::skip]
pub(in crate::shell) const ENTRIES: &[Entry] = &[
    Entry { section: Panel, id: "panel", label: "Taskbar & Dock", group: 0, icon: "aster-taskbar",
        summary: "Position, size and pinned tools", scope: "All workspaces", effect: "Applies immediately",
        terms: "layout appearance position alignment icons items size behavior visibility auto-hide autohide auto hide covered opacity floating compact task bar screen edge" },
    Entry { section: Start, id: "start", label: "Start menu", group: 0, icon: "aster-start",
        summary: "Menu layout, favorites and accent", scope: "This workspace", effect: "Applies immediately",
        terms: "apps launcher list grid compact spacing favorite search accent color pin" },
    Entry { section: Wallpaper, id: "wallpaper", label: "Wallpaper", group: 0, icon: "aster-wallpaper",
        summary: "Background, motion and speed", scope: "This workspace", effect: "Applies immediately",
        terms: "animated background svg motion smooth animation frames fps refresh rate dusk night plain northlight emberfall tidelight starveil pause scale" },
    Entry { section: Widgets, id: "widgets", label: "Widgets", group: 0, icon: "aster-widgets",
        summary: "Add, edit or arrange widgets", scope: "This workspace", effect: "",
        terms: "clock system monitor notes git overview template create lock positions" },
    Entry { section: Windows, id: "windows", label: "Window management", group: 0, icon: "aster-windows",
        summary: "Snap, save layouts and place apps", scope: "This profile", effect: "Applies immediately",
        terms: "placement rules snapping edges corners quarter half drag preview window positions restore arrange" },
    Entry { section: Displays, id: "displays", label: "Displays", group: 1, icon: "aster-displays",
        summary: "Arrange, scale and rotate displays", scope: "Aster session", effect: "Try before keeping",
        terms: "monitor display layout output arrangement fractional scale resolution rotate refresh Hz primary" },
    Entry { section: Audio, id: "audio", label: "Sound", group: 1, icon: "aster-speaker",
        summary: "Speakers, volume and microphone", scope: "This computer", effect: "",
        terms: "audio output input speaker headphone microphone volume default mute" },
    Entry { section: Power, id: "power", label: "Power & battery", group: 1, icon: "aster-battery",
        summary: "Battery, brightness and power mode", scope: "This computer", effect: "",
        terms: "brightness battery power charge energy performance profiles backlight" },
    Entry { section: Graphics, id: "graphics", label: "Graphics", group: 1, icon: "aster-graphics",
        summary: "Wallpaper acceleration and driver", scope: "All workspaces", effect: "Applies immediately",
        terms: "hardware acceleration gpu renderer software cairo opengl driver performance fps diagnose" },
    Entry { section: Network, id: "network", label: "Network & Wi-Fi", group: 2, icon: "aster-wifi",
        summary: "Wi-Fi, Ethernet and nearby networks", scope: "This computer", effect: "",
        terms: "wifi wi-fi wireless ethernet network internet connect" },
    Entry { section: Bluetooth, id: "bluetooth", label: "Bluetooth", group: 2, icon: "aster-bluetooth",
        summary: "Pair, connect or disconnect devices", scope: "This computer", effect: "",
        terms: "bluetooth pair nearby wireless connect headphones devices" },
    Entry { section: Portals, id: "portals", label: "Screen sharing", group: 2, icon: "aster-share",
        summary: "Screenshots and sharing permissions", scope: "Aster session", effect: "",
        terms: "screen share cast capture screenshots print permission privacy portal wayland pipewire" },
    Entry { section: Layouts, id: "layouts", label: "Keyboard layouts", group: 3, icon: "aster-keyboard",
        summary: "Input sources and layout switching", scope: "Aster session", effect: "",
        terms: "language keymap input source xkb layout variant switch keyboard type international" },
    Entry { section: Keyboard, id: "keyboard", label: "Keyboard shortcuts", group: 3, icon: "aster-keys",
        summary: "Find keyboard commands", scope: "This session", effect: "",
        terms: "keyboard keys bindings hotkeys capture release quick launch fullscreen" },
    Entry { section: Accessibility, id: "accessibility", label: "Accessibility", group: 3, icon: "aster-accessibility",
        summary: "Text size, contrast and reduced motion", scope: "All workspaces", effect: "Applies immediately",
        terms: "font type size large larger high contrast focus reduced motion zoom pause animation accessibility vision reading text accesibilidad contraste movimiento" },
    Entry { section: Language, id: "language", label: "Language & time", group: 3, icon: "aster-language",
        summary: "Language, dates and clock format", scope: "All workspaces", effect: "Applies immediately",
        terms: "spanish english region localization idioma español time date first day of week 12 24 hour format calendar event alarm task AM PM schedule calendario alarma hora" },
    Entry { section: DefaultApps, id: "default-apps", label: "Default apps", group: 4, icon: "aster-apps",
        summary: "Web links, mail, files and folders", scope: "Your account", effect: "",
        terms: "applications browser email text PDF open with file associations video audio image mime editor manager preferred programs default" },
    Entry { section: Terminal, id: "terminal", label: "Terminal", group: 4, icon: "aster-terminal",
        summary: "Font, opacity, size and position", scope: "All workspaces", effect: "Applies immediately",
        terms: "drawer tabs shell text font size family width height alignment position opacity transparency drop down f12" },
    Entry { section: Clipboard, id: "clipboard", label: "Clipboard & trash", group: 4, icon: "aster-clipboard",
        summary: "History, privacy and deleted files", scope: "All workspaces", effect: "",
        terms: "copies copy paste history pause privacy recycle bin" },
    Entry { section: Compatibility, id: "compatibility", label: "App compatibility", group: 4, icon: "aster-compatibility",
        summary: "XWayland for older apps and games", scope: "This profile", effect: "Next session",
        terms: "legacy x11 xwayland xorg games support native x server" },
    Entry { section: ProjectApps, id: "project-apps", label: "Project apps", group: 5, icon: "aster-project-apps",
        summary: "Launch apps and assign windows", scope: "This workspace", effect: "",
        terms: "application launch workspace windows assign shortcuts folder set" },
    Entry { section: Workspace, id: "workspace", label: "Workspace & AI", group: 5, icon: "aster-privacy",
        summary: "Workspace name and AI permissions", scope: "This workspace", effect: "Save to apply",
        terms: "permissions projects folders names file previews edits commands access privacy ollama local ai external clients agent center assistant chat history codex claude gemini antigravity context window length limit tokens 8k 16k 32k 8192 16384 32768 num ctx server default contexto de ventana tamaño longitud límite limite valor del servidor" },
    Entry { section: Mcp, id: "mcp", label: "Local MCP", group: 5, icon: "aster-bridge",
        summary: "Local clients and approval requests", scope: "This session", effect: "",
        terms: "permissions bridge client sharing requests tools stdio configure json model context protocol" },
    Entry { section: Activity, id: "agent-activity", label: "Agent activity", group: 5, icon: "aster-agent-activity",
        summary: "Approvals, cancellation and undo", scope: "This workspace", effect: "Applies immediately",
        terms: "agent center history ai review record activity changes stop cancel undo copies retention" },
    Entry { section: System, id: "system", label: "System monitor", group: 6, icon: "aster-computer",
        summary: "CPU, RAM and storage", scope: "This session", effect: "",
        terms: "system resources usage memory ram cpu apps processes storage disk drive ollama" },
    Entry { section: Session, id: "session", label: "Lock & sleep", group: 6, icon: "aster-lock",
        summary: "Idle timer and lock", scope: "Aster login", effect: "",
        terms: "suspend power off turn off shutdown sign out log out lock screen autolock timer idle password restart sleep" },
    Entry { section: Backups, id: "backups", label: "Backup & restore", group: 6, icon: "aster-restore",
        summary: "Save or load settings", scope: "This profile", effect: "",
        terms: "backup restore transfer profile preferences export import rollback undo recover" },
    Entry { section: Updates, id: "updates", label: "Updates & recovery", group: 6, icon: "aster-updates",
        summary: "Packages and safe mode", scope: "This profile", effect: "",
        terms: "signed updates releases rpm safe start mode recovery rollback downgrade package signature key upgrade version" },
];
/// Search only this public catalog. Never probe a radio, read a project,
/// create the matching controls, or open a file while the user is typing.
fn tokens(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn results(query: &str) -> Vec<&'static Entry> {
    let words = tokens(query);
    // Keep English discoverable for people following setup guides even
    // while the locale is different. Only static interface text is translated.
    let searchable = |value: &str| {
        let local = crate::locale::tr(value);
        if local == value {
            tokens(value)
        } else {
            tokens(&format!("{local} {value}"))
        }
    };
    let mut ranked = Vec::new();
    if words.is_empty() {
        return Vec::new();
    }
    for entry in ENTRIES {
        let label = searchable(entry.label);
        let summary = searchable(entry.summary);
        let group = searchable(GROUPS[entry.group].label);
        let mut rank = 0;
        let matches = words.split_whitespace().all(|word| {
            let weight = if label.starts_with(word) {
                12
            } else if label.contains(word) {
                9
            } else if summary.contains(word) {
                6
            } else if group.contains(word) {
                4
            } else if entry.terms.contains(word) {
                2
            } else {
                return false;
            };
            rank += weight;
            true
        });
        if matches {
            ranked.push((rank, entry));
        }
    }
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_reachable_by_id_and_title() {
        let mut ids = std::collections::HashSet::new();
        for page in ENTRIES {
            assert!(ids.insert(page.id));
            assert_eq!(results(page.label)[0].id, page.id);
            assert!(crate::ui::system_icons::lookup(page.icon).is_some());
        }
        for (i, group) in GROUPS.iter().enumerate() {
            assert!(ENTRIES.iter().any(|page| page.group == i), "{}", group.id);
        }
    }

    #[test]
    fn matches_purpose_and_spelling_across_categories() {
        for (query, target) in [
            ("auTo-hide", "panel"),
            ("Wi‑Fi", "network"),
            ("wifi", "network"),
            ("pair headphones", "bluetooth"),
            ("speaker", "audio"),
            ("microphone", "audio"),
            ("keyboard layouts", "layouts"),
            ("Terminal opacity", "terminal"),
            ("GPU", "graphics"),
            ("clipboard privacy", "clipboard"),
            ("AI permissions", "workspace"),
            ("Ollama context", "workspace"),
            ("32K tokens", "workspace"),
            ("Contexto de Ollama", "workspace"),
            ("límite de tokens", "workspace"),
            ("model context protocol", "mcp"),
            ("Starveil", "wallpaper"),
            ("file edits", "workspace"),
            ("undo copies", "agent-activity"),
            ("placement rules", "windows"),
            ("X11", "compatibility"),
            ("safe mode", "updates"),
            ("power mode", "power"),
        ] {
            assert_eq!(
                results(query).first().map(|e| e.id),
                Some(target),
                "{query}"
            );
        }
        assert!(results(" ! ").is_empty());
    }
}
