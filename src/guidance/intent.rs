//! Recognize a single desktop request written by the user. Match the whole
//! input to avoid treating a quoted command or a fragment of chat as consent.
//! It has no access to the desktop. The shell must resolve names, validate
//! the proposed change and wait for the user's approval before acting.
use crate::widgets::wallpaper::{preset_name, PRESET_HELP};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    /// A tag from the fixed table in guidance.rs, never caller-supplied text.
    Action(&'static str),
    CenteredDock,
    SwitchProject(String),
    TerminalTabs(u8, Option<String>),
    /// Canonical picker label for a built-in preset. Never an SVG or path.
    Wallpaper(&'static str),
    GitStatus,
    AgentActivity,
}

type Parsed = Result<Intent, &'static str>;
const EXAMPLE: &str =
    "Try one Aster command, such as “Open calendar” or “Switch my wallpaper to Northlight”.";
const PROJECT: &str = "Use a saved workspace name, for example “Open my website development workspace”. For paths or special characters, use Ctrl+Alt+W.";
const TABS: &str =
    "Choose 1 to 6 terminal tabs, for example “Open three terminal tabs in this project”.";

/// Plain chat falls through. A leading /aster explicitly selects the local
/// interpreter. Even a malformed request in this mode must stay local.
pub(crate) fn parse(input: &str) -> Result<Option<Intent>, String> {
    let explicit = input
        .trim_start()
        .split_at_checked("/aster".len())
        .filter(|(head, tail)| {
            head.eq_ignore_ascii_case("/aster")
                && (tail.is_empty() || tail.starts_with(char::is_whitespace))
        })
        .map(|(_, tail)| tail);
    // Reject pasted blocks and invisible line separators before stripping
    // polite wrappers. Bound work even if the chat field contains a big log.
    let result = if input.len() > 320
        || input
            .chars()
            .any(|c| c.is_control() || (c.is_whitespace() && c != ' '))
    {
        Err("Use a single short line for an Aster command.")
    } else {
        recognize(explicit.unwrap_or(input).trim_matches(' '))
    };
    match result {
        Ok(intent) => Ok(Some(intent)),
        Err(reason) if explicit.is_some() => Err(reason.to_owned()),
        Err(_) => Ok(None),
    }
}

/// Compare complete English words, preserving the case and spelling of a
/// following project name. Never accept prefixes such as "open" in "opened".
fn after<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        let (head, tail) = text.split_at_checked(word.len())?;
        if !head.eq_ignore_ascii_case(word) {
            return None;
        }
        tail.strip_prefix(' ').map(|s| s.trim_start_matches(' '))
    })
}

fn recognize(command: &str) -> Parsed {
    let command = command.strip_suffix(['.', '!']).unwrap_or(command);
    let command = after(command, &["please", "please,"]).unwrap_or(command);
    let command = match command.rsplit_once(' ') {
        Some((body, please)) if please.eq_ignore_ascii_case("please") => {
            body.strip_suffix(',').unwrap_or(body)
        }
        _ => command,
    };
    // Keep the original words for project names. Only fixed English keywords
    // and button labels are case-insensitive in this module.
    let lower = command.to_ascii_lowercase();
    let words: Vec<_> = lower.split_ascii_whitespace().collect();
    let phrase = words.join(" ");
    if let Some(action) = super::ACTIONS
        .iter()
        .find(|a| a.label.eq_ignore_ascii_case(&phrase))
    {
        return Ok(Intent::Action(action.tag));
    }
    let (verb, object) = phrase.split_once(' ').ok_or(EXAMPLE)?;
    let object = after(object, &["my", "the", "a"]).unwrap_or(object);
    if let Some(intent) = fixed(verb, object) {
        return Ok(intent);
    }

    // Only these two command families admit free text. The remainder must
    // be a complete workspace name, with no command or argument tail.
    if let Some(args) = after(command, &["open", "create", "add"]) {
        if let Some(tabs) = terminal(args) {
            return tabs;
        }
    }
    if let Some(args) = after(command, &["open", "switch to", "go to"]) {
        return project(args, false).map(Intent::SwitchProject);
    }
    if matches!(verb, "set" | "change" | "switch")
        && (object.starts_with("wallpaper ") || object.starts_with("background "))
    {
        return Err(PRESET_HELP);
    }
    Err(EXAMPLE)
}

fn fixed(verb: &str, object: &str) -> Option<Intent> {
    let panel = match verb {
        "switch" if object.starts_with("to ") => after(object, &["to"]),
        "change" | "set" | "switch" | "move" => {
            after(object, &["taskbar to", "panel to", "dock to"])
        }
        "use" => Some(object),
        _ => None,
    };
    if let Some(goal) = panel {
        let goal = after(goal, &["a", "the"]).unwrap_or(goal);
        match goal {
            "centered dock" | "centred dock" => return Some(Intent::CenteredDock),
            "dock" => return Some(Intent::Action("dock")),
            "taskbar" => return Some(Intent::Action("taskbar")),
            "top" | "top of the screen" if verb == "move" => return Some(Intent::Action("top")),
            "bottom" | "bottom of the screen" if verb == "move" => {
                return Some(Intent::Action("bottom"))
            }
            _ => {}
        }
    }
    let preset = match verb {
        "set" | "change" | "switch" => after(object, &["wallpaper to", "background to"]),
        "use" => object
            .strip_suffix(" as my wallpaper")
            .or_else(|| object.strip_suffix(" wallpaper")),
        _ => None,
    };
    if let Some(name) = preset {
        return preset_name(name).map(Intent::Wallpaper);
    }

    let tag = match (verb, object) {
        ("open" | "show", "projects" | "workspaces" | "project workspaces") => "projects",
        ("open" | "show", "agents" | "agent center" | "agent centre") => "agents",
        ("open" | "show", "settings" | "aster settings" | "desktop settings") => "settings",
        ("open" | "show", "user guide" | "guide" | "aster guide" | "aster user guide") => "guide",
        ("open" | "show", "quick setup" | "first run setup") => "setup",
        (
            "open" | "show",
            "wallpaper settings"
            | "dynamic wallpapers"
            | "per-monitor wallpaper"
            | "per monitor wallpapers",
        ) => "wallpaper",
        (
            "open" | "show",
            "theme studio" | "theme settings" | "window decorations" | "glass effects",
        ) => "theme-studio",
        (
            "open" | "show",
            "effects"
            | "desktop effects"
            | "window effects"
            | "workspace transitions"
            | "alt tab animations"
            | "alt+tab animations",
        ) => "effects",
        ("open" | "show", "ai tools" | "ai settings") => "ai-tools",
        ("open" | "show", "help and setup" | "help & setup") => "help",
        ("open" | "show", "model monitor" | "ollama monitor") => "model-monitor",
        ("open" | "show", "session handoff" | "handoff") => "handoff",
        ("open" | "show", "taskbar settings" | "panel settings" | "dock settings") => "panel",
        ("open" | "show", "start settings" | "start menu settings") => "start",
        ("open" | "show", "widgets" | "widget library" | "widgets and wallpapers") => "widgets",
        ("open" | "show", "quick launch" | "app launcher" | "application launcher") => "apps",
        ("open" | "show", "shortcuts" | "keyboard shortcuts") => "keys",
        ("open" | "show", "command palette" | "palette") => "palette",
        ("open" | "show", "window overview" | "windows overview") => "overview",
        (
            "open" | "show",
            "window management" | "window settings" | "window snapping" | "snap settings"
            | "window placement" | "window positions" | "window sizes",
        ) => "windows",
        ("open" | "show", "system controls" | "quick settings") => "system",
        ("open" | "show", "display settings" | "displays" | "display" | "monitors") => "displays",
        ("open" | "show", "graphics settings" | "graphics" | "gpu settings") => "graphics",
        (
            "open" | "show",
            "network & wi-fi" | "network" | "wifi" | "wi-fi" | "network settings"
            | "wi-fi settings" | "wifi settings",
        ) => "network",
        ("open" | "show", "bluetooth settings" | "bluetooth") => "bluetooth",
        (
            "open" | "show",
            "sound settings" | "audio" | "sound" | "audio settings" | "microphone settings",
        ) => "audio",
        (
            "open" | "show",
            "power & battery" | "power settings" | "battery settings" | "brightness settings",
        ) => "power",
        (
            "open" | "show",
            "screen sharing settings"
            | "screen sharing"
            | "screenshot settings"
            | "screen recording settings"
            | "recording quality"
            | "video recording quality"
            | "recording quality settings"
            | "video recording quality settings",
        ) => "portals",
        (
            "open" | "show",
            "mouse" | "mouse settings" | "pointer settings" | "mouse speed" | "mouse acceleration"
            | "mouse smoothing",
        ) => "mouse",
        ("open" | "show", "keyboard layouts" | "keyboard layout settings") => "layouts",
        ("open" | "show", "accessibility settings" | "accessibility" | "text size settings") => {
            "accessibility"
        }
        ("open" | "show", "language & time" | "language settings" | "date settings") => "language",
        ("open" | "show", "default apps" | "default applications") => "default-apps",
        (
            "open" | "show",
            "file search settings" | "advanced file search settings" | "saved searches settings",
        ) => "file-search",
        ("open" | "show", "startup manager" | "startup apps" | "startup app settings") => {
            "startup-apps"
        }
        ("open" | "show", "startup insights" | "sign-in memory" | "startup memory") => {
            "startup-insights"
        }
        (
            "open" | "show",
            "gaming settings" | "gaming mode settings" | "performance overlay settings",
        ) => "gaming",
        ("open" | "show", "lumen settings" | "file thumbnail settings" | "thumbnail settings") => {
            "lumen-settings"
        }
        ("open" | "show", "launched apps settings" | "running apps settings") => "panel",
        ("open" | "show", "terminal settings" | "terminal preferences") => "terminal",
        (
            "open" | "show",
            "app compatibility"
            | "application compatibility"
            | "xwayland settings"
            | "xwayland video bridge settings"
            | "x11 settings",
        ) => "compatibility",
        ("open" | "show", "snap zones" | "custom snap zones" | "zone editor") => "snap-zones",
        (
            "open" | "show",
            "window tools" | "window groups" | "window tabs" | "always on top" | "desktop undo",
        ) => "window-tools",
        ("open" | "show", "project apps" | "project applications" | "project window settings") => {
            "project-apps"
        }
        (
            "open" | "show",
            "workspace & ai" | "workspace settings" | "workspace permissions" | "ai permissions",
        ) => "workspace",
        ("open" | "show", "local mcp" | "local mcp settings" | "mcp settings") => "mcp",
        // The Activity page displays current work. Its separate Settings
        // page edits how long to keep approvals and undo copies.
        ("open" | "show", "activity settings" | "agent activity settings") => "activity-settings",
        ("open" | "show", "system monitor" | "resource monitor" | "memory usage") => "monitor",
        (
            "open" | "show",
            "lock screen settings"
            | "lock wallpaper"
            | "lock screen wallpaper"
            | "fingerprint prompts",
        ) => "lock-screen",
        ("open" | "show", "lock & sleep" | "lock settings" | "sleep settings") => "session",
        ("open" | "show", "backup & restore" | "backups" | "backup settings") => "backups",
        (
            "open" | "show",
            "updates & recovery"
            | "updates and recovery"
            | "update settings"
            | "safe mode settings",
        ) => "updates",
        ("open" | "show", "calendar") => "calendar",
        ("open" | "show", "clipboard" | "clipboard history") => "clipboard",
        ("open" | "show", "trash" | "recycle bin") => "trash",
        ("auto-hide" | "autohide", "taskbar" | "panel" | "dock") => "autohide",
        ("hide", "panel when covered" | "taskbar when covered" | "dock when covered") => "covered",
        ("keep", "panel visible" | "taskbar visible" | "dock visible") => "visible",
        ("center" | "centre", "dock") => return Some(Intent::CenteredDock),
        (
            "create" | "add",
            "git status widget"
            | "git overview widget"
            | "widget showing my project's git status"
            | "widget showing my project’s git status"
            | "widget showing git status"
            | "widget for git status"
            | "git status widget for this project",
        ) => return Some(Intent::GitStatus),
        (
            "list" | "show" | "open",
            "agent activity"
            | "current agent activity"
            | "active agents"
            | "running agents"
            | "working agents"
            | "me which agents are currently working"
            | "me which agents are working"
            | "me which agents are running"
            | "me agent activity",
        ) => return Some(Intent::AgentActivity),
        _ => return None,
    };
    Some(Intent::Action(tag))
}

fn terminal(args: &str) -> Option<Parsed> {
    let (quantity, tail) = args.split_once(' ').unwrap_or((args, ""));
    let (count, subject) = match quantity.to_ascii_lowercase().as_str() {
        "terminal" => (1, args),
        "a" | "the" | "one" | "1" => (1, tail),
        "two" | "2" => (2, tail),
        "three" | "3" => (3, tail),
        "four" | "4" => (4, tail),
        "five" | "5" => (5, tail),
        "six" | "6" => (6, tail),
        _ => (0, tail),
    };
    let subject = subject.trim_start_matches(' ');
    let subject = after(subject, &["new"]).unwrap_or(subject);
    let lower = subject.to_ascii_lowercase();
    if !matches!(lower.split(' ').next(), Some("terminal" | "terminals")) {
        return None;
    }
    let nouns: &[&str] = if count == 1 {
        &["terminal tab", "terminal"]
    } else {
        &["terminal tabs", "terminals"]
    };
    if count == 0 {
        return Some(Err(TABS));
    }
    if nouns.contains(&lower.as_str()) {
        return Some(Ok(Intent::TerminalTabs(count, None)));
    }
    let Some(target) = after(subject, nouns) else {
        return Some(Err(TABS));
    };
    if target.eq_ignore_ascii_case("here") {
        return Some(Ok(Intent::TerminalTabs(count, None)));
    }
    let Some(target) = after(target, &["in", "for"]) else {
        return Some(Err(TABS));
    };
    let place = after(target, &["my", "the"]).unwrap_or(target);
    let workspace = match place.to_ascii_lowercase().as_str() {
        "this project" | "this workspace" | "current project" | "current workspace" => Ok(None),
        _ => project(target, true).map(Some),
    };
    Some(workspace.map(|name| Intent::TerminalTabs(count, name)))
}

fn project(target: &str, allow_bare: bool) -> Result<String, &'static str> {
    // “Open my X workspace” uses a possessive. In “Open workspace My X”
    // everything after the noun is the literal name, including “My”.
    let target = after(target, &["my", "the"]).unwrap_or(target);
    let explicit_name = after(target, &["project", "workspace"]);
    let name = if let Some(name) = explicit_name {
        name
    } else if let Some((name, _)) = target.rsplit_once(' ').filter(|(_, suffix)| {
        suffix.eq_ignore_ascii_case("project") || suffix.eq_ignore_ascii_case("workspace")
    }) {
        name.trim_end_matches(' ')
    } else if allow_bare || target.eq_ignore_ascii_case("Home") {
        target
    } else {
        return Err(PROJECT);
    };
    // The picker supports more names than the grammar. Leave conjunctions,
    // negations and extra clauses to the picker instead of guessing a target.
    const CONNECTORS: &[&str] = &[
        "and", "or", "then", "but", "if", "unless", "when", "after", "before", "also", "plus",
    ];
    const NEGATIVES: &[&str] = &[
        "not", "never", "no", "nor", "without", "instead", "except", "dont",
    ];
    const VERBS: &[&str] = &[
        "run", "execute", "open", "switch", "launch", "delete", "close",
    ];
    const REFERENCES: &[&str] = &["this", "current", "project", "workspace", "please"];
    if name.is_empty()
        // “Open a workspace” leaves the target unspecified. “Open workspace
        // A” names it literally, as the command examples tell users to do.
        || (explicit_name.is_none() && name.eq_ignore_ascii_case("a"))
        || name.chars().count() > 48
        || name.split(' ').any(|part| {
            let lower = part.to_ascii_lowercase();
            !part.starts_with(char::is_alphanumeric)
                || !part.ends_with(char::is_alphanumeric)
                || !part
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                || part.contains("..")
                || [CONNECTORS, NEGATIVES, VERBS, REFERENCES]
                    .iter()
                    .any(|group| group.contains(&lower.as_str()))
        })
    {
        return Err(PROJECT);
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str, expected: Intent) {
        for request in [
            text.to_owned(),
            format!("/aster {text}"),
            format!("Please, {text}"),
        ] {
            assert_eq!(parse(&request), Ok(Some(expected.clone())), "{request}");
        }
    }

    #[test]
    fn requested_desktop_commands() {
        check(
            "Open my website development workspace.",
            Intent::SwitchProject("website development".into()),
        );
        check(
            "Change my taskbar to a centered Dock.",
            Intent::CenteredDock,
        );
        check(
            "Open three terminal tabs in this project.",
            Intent::TerminalTabs(3, None),
        );
        check(
            "Create a widget showing my project's Git status.",
            Intent::GitStatus,
        );
        check(
            "Switch my wallpaper to Northlight.",
            Intent::Wallpaper("Northlight"),
        );
        check(
            "Show me which agents are currently working.",
            Intent::AgentActivity,
        );
    }

    #[test]
    fn embedded_actions_and_their_common_names_agree() {
        for action in super::super::ACTIONS {
            check(action.label, Intent::Action(action.tag));
        }
        for (phrase, tag) in [
            ("Open Workspaces", "projects"),
            ("Open the agent center", "agents"),
            ("Show my panel settings", "panel"),
            ("Open Start menu settings", "start"),
            ("Show thumbnail settings", "lumen-settings"),
            ("Open running apps settings", "panel"),
            ("Open the widget library", "widgets"),
            ("Open glass effects", "theme-studio"),
            ("Show window decorations", "theme-studio"),
            ("Show workspace transitions", "effects"),
            ("Open Alt+Tab animations", "effects"),
            ("Open per-monitor wallpaper", "wallpaper"),
            ("Show dynamic wallpapers", "wallpaper"),
            ("Open the app launcher", "apps"),
            ("Show keyboard shortcuts", "keys"),
            ("Show the calendar", "calendar"),
            ("Show the Wi-Fi settings", "network"),
            ("Open Keyboard Layouts", "layouts"),
            ("Open Mouse Settings", "mouse"),
            ("Show mouse smoothing", "mouse"),
            ("Show window placement", "windows"),
            ("Show the sound settings", "audio"),
            ("Open screen recording settings", "portals"),
            ("Show my recording quality", "portals"),
            ("Open video recording quality settings", "portals"),
            ("Open the window overview", "overview"),
            ("Show window snapping", "windows"),
            ("Open XWayland settings", "compatibility"),
            ("Open XWayland Video Bridge settings", "compatibility"),
            ("Open custom snap zones", "snap-zones"),
            ("Open project window settings", "project-apps"),
            ("Show startup apps", "startup-apps"),
            ("Open Startup Insights", "startup-insights"),
            ("Show sign-in memory", "startup-insights"),
            ("Show advanced file search settings", "file-search"),
            ("Show window tools", "window-tools"),
            ("Open Gaming settings", "gaming"),
            ("Show performance overlay settings", "gaming"),
            ("Show my local MCP settings", "mcp"),
            ("Show agent activity settings", "activity-settings"),
            ("Open updates and recovery", "updates"),
            ("Show safe mode settings", "updates"),
            ("Open my workspace permissions", "workspace"),
            ("OPEN MY CLIPBOARD HISTORY", "clipboard"),
            ("Open the trash", "trash"),
            ("Switch to a dock", "dock"),
            ("Change my Dock to the taskbar", "taskbar"),
            ("Auto-hide the taskbar", "autohide"),
            ("Hide my Dock when covered", "covered"),
            ("Keep the taskbar visible", "visible"),
            ("Move my panel to the top", "top"),
            ("Move the dock to the bottom", "bottom"),
        ] {
            assert!(super::super::ACTIONS.iter().any(|action| action.tag == tag));
            check(phrase, Intent::Action(tag));
        }
    }

    #[test]
    fn opening_preferences_never_grants_access_or_applies_changes() {
        check("Open Agent Activity", Intent::AgentActivity);
        for phrase in [
            "Enable XWayland",
            "Start safe mode",
            "Install updates",
            "Grant Local MCP access",
            "Clear agent activity",
            "Open updates and recovery and install updates",
        ] {
            assert!(parse(&format!("/aster {phrase}")).is_err(), "{phrase}");
        }
    }

    #[test]
    fn preserve_the_literal_name_for_exact_lookup() {
        // The prefix form makes a leading "My" part of the literal name.
        check("Open workspace A", Intent::SwitchProject("A".into()));
        check(
            "Open two terminal tabs for project A",
            Intent::TerminalTabs(2, Some("A".into())),
        );
        check(
            "Open workspace My API",
            Intent::SwitchProject("My API".into()),
        );
        check(
            "Open two terminal tabs for project My API",
            Intent::TerminalTabs(2, Some("My API".into())),
        );
        for name in [
            "Home",
            "Website v2",
            "Données",
            "写真",
            "site.dev",
            "Team-1",
            "a_b",
        ] {
            check(
                &format!("Open workspace {name}"),
                Intent::SwitchProject(name.into()),
            );
            check(
                &format!("Switch to {name} workspace"),
                Intent::SwitchProject(name.into()),
            );
            check(
                &format!("Open two terminal tabs for project {name}"),
                Intent::TerminalTabs(2, Some(name.into())),
            );
        }
    }

    #[test]
    fn bounded_counts_named_tabs_and_builtin_wallpapers() {
        for (i, name) in ["one", "two", "three", "four", "five", "six"]
            .into_iter()
            .enumerate()
        {
            let count = (i + 1) as u8;
            let noun = if count == 1 { "tab" } else { "tabs" };
            check(
                &format!("Open {name} terminal {noun}"),
                Intent::TerminalTabs(count, None),
            );
            check(
                &format!("Open {count} terminal {noun} in my Lab workspace"),
                Intent::TerminalTabs(count, Some("Lab".into())),
            );
        }
        check(
            "Open a new terminal tab here",
            Intent::TerminalTabs(1, None),
        );
        check(
            "Open two terminals in my current project",
            Intent::TerminalTabs(2, None),
        );
        check("Add a Git status widget!", Intent::GitStatus);
        check("Add a Git overview widget", Intent::GitStatus);
        check(
            "Create a widget showing my project’s Git status",
            Intent::GitStatus,
        );
        check("List current agent activity", Intent::AgentActivity);
        check("Use a centred dock", Intent::CenteredDock);
        for name in crate::widgets::wallpaper::preset_names() {
            check(
                &format!("Set the wallpaper to {}", name.to_lowercase()),
                Intent::Wallpaper(name),
            );
        }
        assert_eq!(
            parse("/ASTER open calendar, please!"),
            Ok(Some(Intent::Action("calendar")))
        );
    }

    #[test]
    fn never_extract_an_instruction_from_unrelated_text() {
        for text in [
            "What does “Open calendar” do?",
            "Please explain how to open the calendar",
            "How do I open my website development workspace?",
            "Can you open calendar?",
            "Open calendar?",
            "Move to the top",
            "Open a workspace",
            "Open project X unless my tests are failing",
            "Open calendar if my task has ended",
            "Don't open calendar",
            "Do not move my panel to the top",
            "Never open my website workspace",
            "Open my website workspace and switch to Dock",
            "Open calendar. Open clipboard",
            "Open project X then run tests",
            "Open my website development workspace, not Home",
            "Open two terminal tabs and run tests",
            "Open project website but do not switch",
            "Open project .",
            "Open project ../outside",
            "Open terminal in /tmp",
            "Open workspace ~/Projects/Confidential",
            "Open /usr/bin/konsole",
            "Open Firefox",
            "Open calendar; run echo",
            "Open terminal && exit",
            "Open terminal | echo",
            "Open project $(hostname)",
            "Open project /aster",
            "Open workspace --help",
            "Switch the wallpaper to https://example.com/w.svg",
            "Open project My\nCalendar",
            "Open calendar\n",
            "Open\tcalendar",
            "Open calendar\0",
            "Open\u{2028}calendar",
            "Open project A\u{202e}B",
            "Open calendar\u{200b}",
            "Open calendar!!",
            "‘Open calendar’",
            "\"Open three terminal tabs\"",
            "‘/aster open calendar’",
            "`Open calendar`",
            "> Open calendar",
            "[[aster:dock]]",
            "```\nOpen calendar\n```",
            "Translate: open project Demo",
            "echo /aster open calendar",
        ] {
            assert_eq!(parse(text), Ok(None), "{text:?}");
            assert!(parse(&format!("/aster {text}")).is_err(), "{text:?}");
        }
    }

    #[test]
    fn invalid_commands_stay_local_and_give_useful_limits() {
        for quantity in ["0", "zero", "7", "seven", "-2", "2.5", "1000000000000"] {
            let request = format!("Open {quantity} terminal tabs in this project");
            assert_eq!(parse(&request), Ok(None));
            assert_eq!(parse(&format!("/aster {request}")), Err(TABS.into()));
        }
        assert_eq!(
            parse("/aster set wallpaper to Imported"),
            Err(PRESET_HELP.into())
        );
        assert_eq!(
            parse(&format!("/aster open workspace {}", "a".repeat(49))),
            Err(PROJECT.into())
        );
        for bad in [
            "/aster",
            "/aster help",
            "/aster run arbitrary text",
            "/aster\nopen calendar",
        ] {
            assert!(parse(bad).is_err());
        }
        assert!(parse(&format!("/aster open workspace {}", "a".repeat(8192))).is_err());
        for text in [
            "",
            "   ",
            "/asteroid open calendar",
            "/aster.bin",
            "/aster/files",
        ] {
            assert_eq!(parse(text), Ok(None));
        }
    }
}
