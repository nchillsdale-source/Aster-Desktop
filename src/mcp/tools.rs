//! A same-user process may speak to the Unix socket without our stdio
//! adapter. Check every argument again here before planning an action.
//! Discovery lists static capabilities only, even when Aster is offline.
use super::transport::Call;
use crate::{
    calendar,
    guidance::{Action, Target, ACTIONS},
    shell::{Page, Shell},
    widgets::{wallpaper::preset_names, Kind},
};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Page(Page),
    Lumen,
    Bin,
    Activity,
}

// Preserve all existing Assistant tags. In particular, "trash" opens the
// tray and "terminal" opens preferences. Neither starts an application.
const VIEWS: &[(&str, &str, Destination)] = &[
    ("menu", "Open Start Menu", Destination::Page(Page::Menu)),
    (
        "assistant",
        "Open Assistant",
        Destination::Page(Page::Assistant),
    ),
    (
        "notifications",
        "Open Notifications",
        Destination::Page(Page::Status(true)),
    ),
    (
        "agent-activity",
        "Open Agent Activity",
        Destination::Activity,
    ),
    (
        "lumen",
        "Open Workspace Folder in Lumen",
        Destination::Lumen,
    ),
    ("lumen-bin", "Open Recycle Bin in Lumen", Destination::Bin),
];

const WIDGETS: &[(&str, Kind)] = &[
    ("clock", Kind::Clock),
    ("monitor", Kind::Monitor),
    ("note", Kind::Note),
    ("agent-queue", Kind::AgentQueue),
    ("git-overview", Kind::GitOverview),
    ("file-changes", Kind::FileChanges),
];

fn schema(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let read = matches!(name, "aster_status" | "aster_workspaces");
    json!({
        "name":name,
        "description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read,"destructiveHint":false,"openWorldHint":false}
    })
}

pub(super) fn catalog() -> Vec<Value> {
    let choices = |panel: bool| {
        ACTIONS
            .iter()
            .filter(move |item| matches!(item.target, Target::Panel(_)) == panel)
            .map(|item| item.tag)
    };
    let views: Vec<_> = choices(false).chain(VIEWS.iter().map(|v| v.0)).collect();
    let panel: Vec<_> = choices(true).chain(["centered-dock"]).collect();
    let pages: Vec<_> = Shell::setting_destinations().map(|(id, _)| id).collect();
    let widgets: Vec<_> = WIDGETS.iter().map(|w| w.0).collect();
    let date = json!({"type":"string","pattern":"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"});
    let clock = json!({"type":"string","pattern":"^([01][0-9]|2[0-3]):[0-5][0-9]$"});
    vec![
        schema(
            "aster_status",
            "Read Aster version, mode, panel layout, task counts and connection permissions. No \
             paths or desktop content.",
            json!({}),
            &[],
        ),
        schema(
            "aster_workspaces",
            "List non-archived project names and IDs only when locally enabled. No paths.",
            json!({}),
            &[],
        ),
        schema(
            "aster_open",
            "Request a panel or open Lumen in the active workspace or Recycle Bin. 'terminal' \
             opens settings. The client cannot inspect any view.",
            json!({"view":{"type":"string","enum":views}}),
            &["view"],
        ),
        schema(
            "aster_set_panel",
            "Request a layout, edge or visibility change across workspaces.",
            json!({"setting":{"type":"string","enum":panel}}),
            &["setting"],
        ),
        schema(
            "aster_switch_workspace",
            "Request a switch to an existing ID from aster_workspaces. Requires workspace name \
             sharing.",
            json!({"id":{"type":"integer","minimum":0}}),
            &["id"],
        ),
        schema(
            "aster_prepare_task",
            "Request an editable Agent Center draft up to 8 KiB. Never runs a model, command or \
             file edit.",
            json!({
                "role":{"type":"string","enum":["Planner","Reviewer","Debugger"]},
                "prompt":{"type":"string","minLength":1,"maxLength":8192}
            }),
            &["role", "prompt"],
        ),
        schema(
            "aster_open_settings",
            "Request an Aster Settings page. The user chooses any changes there.",
            json!({"page":{"type":"string","enum":pages}}),
            &["page"],
        ),
        schema(
            "aster_set_wallpaper",
            "Request a built-in wallpaper for this workspace. No custom files, URLs or SVG \
             input.",
            json!({"preset":{"type":"string","enum":preset_names().collect::<Vec<_>>()}}),
            &["preset"],
        ),
        schema(
            "aster_open_terminal",
            "Request new interactive tabs in the active workspace. Usual shell startup files \
             run. No command, input, output or path arguments.",
            json!({"tabs":{"type":"integer","minimum":1,"maximum":6}}),
            &["tabs"],
        ),
        schema(
            "aster_add_widget",
            "Request a built-in widget for this workspace. Notes start blank. Git overview and \
             File changes need Project overview access. No content is returned.",
            json!({"kind":{"type":"string","enum":widgets}}),
            &["kind"],
        ),
        schema(
            "aster_set_clock",
            "Request a clock format for the desktop panel and calendar.",
            json!({"format":{"type":"string","enum":["12h","24h"]}}),
            &["format"],
        ),
        schema(
            "aster_set_do_not_disturb",
            "Request pausing or resuming banners and calendar sounds in this session. Messages \
             still reach the inbox.",
            json!({"enabled":{"type":"boolean"}}),
            &["enabled"],
        ),
        schema(
            "aster_prepare_calendar",
            "Request an editable local draft. The user must still choose Add. Use YYYY-MM-DD \
             and local 24-hour HH:MM. Events take both time and end_time or neither for all \
             day. End date defaults to date and is inclusive for all-day events. Alarms need \
             time. Tasks do not repeat.",
            json!({
                "kind":{"type":"string","enum":["event","alarm","task"]},
                "title":{"type":"string","minLength":1,"maxLength":120},
                "date":date,"time":clock,"end_date":date,"end_time":clock,
                "color":{"type":"string","pattern":"^#[A-Fa-f0-9]{6}$","description":"Event dot color only."},
                "notes":{"type":"string","maxLength":600,"description":"One line of plain text."},
                "repeat":{"type":"string","enum":["once","daily","weekdays","weekly"]},
                "reminder_minutes":{"type":"integer","minimum":0,"maximum":1440,"description":"Minutes before a timed event or task."},
                "sound":{"type":"boolean","description":"Alarms only. Defaults to true."}
            }),
            &["kind", "title", "date"],
        ),
    ]
}

pub(super) enum Tool {
    Status,
    Workspaces,
    Native(&'static Action),
    Open(Destination, &'static str),
    Setting {
        id: &'static str,
        label: &'static str,
    },
    CenteredDock,
    Switch(u64),
    Draft {
        role: String,
        text: String,
    },
    Calendar(Box<calendar::Draft>),
    Wallpaper(&'static str),
    Terminal(u8),
    Widget(Kind),
    Clock(bool),
    Silent(bool),
}

impl Tool {
    pub fn parse(call: Call) -> Result<Self, String> {
        let name = call.name.as_str();
        let data = call
            .args
            .as_object()
            .ok_or("Arguments must be a JSON object.")?;
        // Both task and calendar drafts display client-supplied text.
        // Reject misleading controls before creating a review or editor.
        if data
            .values()
            .filter_map(Value::as_str)
            .any(|s| !crate::support::reviewable(s))
        {
            return Err("Use readable plain text in desktop requests.".into());
        }
        let arg = |key: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .ok_or("Missing text argument.")
        };
        match name {
            "aster_status" if data.is_empty() => Ok(Self::Status),
            "aster_workspaces" if data.is_empty() => Ok(Self::Workspaces),
            "aster_open" | "aster_set_panel" if data.len() == 1 => {
                let panel = name == "aster_set_panel";
                let key = arg(if panel { "setting" } else { "view" })?;
                if let Some(action) = ACTIONS
                    .iter()
                    .find(|a| a.tag == key && matches!(a.target, Target::Panel(_)) == panel)
                {
                    return Ok(Self::Native(action));
                }
                if panel {
                    return (key == "centered-dock")
                        .then_some(Self::CenteredDock)
                        .ok_or_else(|| "Unknown panel setting.".into());
                }
                VIEWS
                    .iter()
                    .find(|v| v.0 == key)
                    .map(|v| Self::Open(v.2, v.1))
                    .ok_or_else(|| "Unknown Aster control.".into())
            }
            "aster_switch_workspace" if data.len() == 1 => {
                let id = data
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or("Workspace ID must be an unsigned integer.")?;
                Ok(Self::Switch(id))
            }
            "aster_prepare_task" if data.len() == 2 => {
                let role = arg("role")?;
                let prompt = arg("prompt")?;
                if !matches!(role, "Planner" | "Reviewer" | "Debugger")
                    || prompt.len() > 8192
                    || prompt.trim().is_empty()
                {
                    return Err(
                        "Expected a supported role and a readable draft up to 8 KiB.".into(),
                    );
                }
                Ok(Self::Draft {
                    role: role.into(),
                    text: prompt.into(),
                })
            }
            "aster_open_settings" if data.len() == 1 => {
                let page = arg("page")?;
                Shell::setting_destinations()
                    .find(|(id, _)| *id == page)
                    .map(|(id, label)| Self::Setting { id, label })
                    .ok_or_else(|| "Unknown Aster Settings page.".into())
            }
            "aster_set_wallpaper" if data.len() == 1 => {
                let preset = arg("preset")?;
                preset_names()
                    .find(|name| *name == preset)
                    .map(Self::Wallpaper)
                    .ok_or_else(|| "Choose a built-in wallpaper.".into())
            }
            "aster_open_terminal" if data.len() == 1 => {
                let count = data
                    .get("tabs")
                    .and_then(Value::as_u64)
                    .filter(|n| (1..=6).contains(n))
                    .ok_or("Choose one to six tabs.")?;
                Ok(Self::Terminal(count as u8))
            }
            "aster_add_widget" if data.len() == 1 => {
                let kind = arg("kind")?;
                WIDGETS
                    .iter()
                    .find(|w| w.0 == kind)
                    .map(|w| Self::Widget(w.1))
                    .ok_or_else(|| "Unknown widget.".into())
            }
            "aster_set_clock" if data.len() == 1 => match arg("format")? {
                "12h" => Ok(Self::Clock(false)),
                "24h" => Ok(Self::Clock(true)),
                _ => Err("Choose 12h or 24h.".into()),
            },
            "aster_set_do_not_disturb" if data.len() == 1 => data
                .get("enabled")
                .and_then(Value::as_bool)
                .map(Self::Silent)
                .ok_or_else(|| "Expected enabled to be a boolean.".into()),
            "aster_prepare_calendar" => {
                Ok(Self::Calendar(Box::new(calendar::Draft::parse(call.args)?)))
            }
            _ => Err("Unknown tool or invalid arguments.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unknown_actions_extra_fields_and_untyped_input() {
        for (name, args) in [
            ("aster_open", json!({"view":"exec"})),
            ("aster_open", json!({"view":"dock"})),
            ("aster_set_panel", json!({"setting":"apps"})),
            ("aster_set_panel", json!({"setting":"dock","shell":"text"})),
            ("aster_switch_workspace", json!({"id":"4"})),
            ("aster_status", json!({"path":"private"})),
            ("aster_open", json!({"view":"lumen","path":"/tmp"})),
            ("aster_open", json!({"view":"lumen-bin","empty":true})),
            ("aster_open", json!({"view":"quit"})),
            ("aster_open_settings", json!({"page":"unknown"})),
            (
                "aster_open_settings",
                json!({"page":"network","enabled":true}),
            ),
            ("aster_set_wallpaper", json!({"preset":"/tmp/picture.svg"})),
            ("aster_set_wallpaper", json!({"preset":"<svg/>"})),
            ("aster_set_wallpaper", json!({"preset":"dusk"})),
            ("aster_add_widget", json!({"kind":"custom"})),
            ("aster_add_widget", json!({"kind":"note","text":"hidden"})),
            ("aster_open_terminal", json!({"tabs":0})),
            ("aster_open_terminal", json!({"tabs":7})),
            ("aster_open_terminal", json!({"tabs":1.5})),
            ("aster_open_terminal", json!({"tabs":1,"command":"pwd"})),
            ("aster_open_terminal", json!({"tabs":1,"cwd":"/tmp"})),
            ("aster_set_clock", json!({"format":24})),
            ("aster_set_clock", json!({"format":"12H"})),
            ("aster_set_do_not_disturb", json!({"enabled":"true"})),
            (
                "aster_prepare_calendar",
                json!({"kind":"task","date":"2030-01-01","title":"Trip","save":true}),
            ),
            (
                "aster_prepare_task",
                json!({"role":"Reviewer","prompt":"\0"}),
            ),
            (
                "aster_prepare_task",
                json!({"role":"unknown","prompt":"text"}),
            ),
        ] {
            assert!(Tool::parse(Call {
                name: name.into(),
                args
            })
            .is_err());
        }
    }

    #[test]
    fn incoming_drafts_must_be_readable_without_rewriting_the_request() {
        let draft = |prompt: &str| {
            Tool::parse(Call {
                name: "aster_prepare_task".into(),
                args: json!({"role":"Reviewer", "prompt":prompt}),
            })
        };
        for prompt in [
            "one\rtwo",
            "a\u{202e}b",
            "a\u{2067}b",
            "a\u{200b}b",
            "a\u{ad}b",
        ] {
            assert!(draft(prompt).is_err(), "{prompt:?}");
        }
        let prompt = "عائلة 👩\u{200d}💻\r\n\té";
        assert!(matches!(draft(prompt), Ok(Tool::Draft { text, .. }) if text == prompt));
        assert!(Tool::parse(Call {
            name: "aster_prepare_calendar".into(),
            args: json!({"kind":"task","title":"A\u{200b}B","date":"2032-02-01"}),
        })
        .is_err());
    }

    #[test]
    fn discovery_and_receiver_agree_on_every_destination() {
        let list = catalog();
        let find = |name: &str| list.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(list.len(), 13);
        for tool in &list {
            let name = tool["name"].as_str().unwrap();
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
            assert_eq!(
                tool["annotations"]["readOnlyHint"],
                matches!(name, "aster_status" | "aster_workspaces")
            );
        }
        for (name, field) in [
            ("aster_open", "view"),
            ("aster_set_panel", "setting"),
            ("aster_open_settings", "page"),
            ("aster_add_widget", "kind"),
            ("aster_set_wallpaper", "preset"),
            ("aster_set_clock", "format"),
        ] {
            let options = find(name)["inputSchema"]["properties"][field]["enum"]
                .as_array()
                .unwrap();
            for (index, choice) in options.iter().enumerate() {
                assert!(
                    !options[..index].contains(choice),
                    "duplicate {name} {choice}"
                );
                let call = Call {
                    name: name.into(),
                    args: json!({(field):choice}),
                };
                assert!(Tool::parse(call).is_ok(), "{name} {choice}");
            }
        }
        let settings = &find("aster_open_settings")["inputSchema"]["properties"]["page"]["enum"];
        assert_eq!(
            settings,
            &json!(Shell::setting_destinations()
                .map(|(id, _)| id)
                .collect::<Vec<_>>())
        );
        for tabs in 1..=6 {
            assert!(
                matches!(Tool::parse(Call {name:"aster_open_terminal".into(),args:json!({"tabs":tabs})}), Ok(Tool::Terminal(n)) if n==tabs)
            );
        }
    }

    #[test]
    fn approval_history_never_contains_proposed_content() {
        for (name, args) in [
            (
                "aster_prepare_calendar",
                json!({"kind":"task","date":"2033-12-01","title":"private title","notes":"private notes"}),
            ),
            (
                "aster_prepare_task",
                json!({"role":"Debugger","prompt":"private prompt"}),
            ),
        ] {
            let tool = Tool::parse(Call {
                name: name.into(),
                args,
            })
            .unwrap();
            assert!(!tool.audit_title().contains("private"));
        }
    }

    #[test]
    fn advertised_actions_use_the_same_enum_as_assistant_buttons() {
        let list = catalog();
        for action in ACTIONS {
            let (name, field) = match action.target {
                Target::Open(_) | Target::Setting(_) => ("aster_open", "view"),
                Target::Panel(_) => ("aster_set_panel", "setting"),
            };
            let entry = list.iter().find(|tool| tool["name"] == name).unwrap();
            assert!(entry["inputSchema"]["properties"][field]["enum"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == action.tag));
            let call = Call {
                name: name.into(),
                args: json!({(field):action.tag}),
            };
            assert!(matches!(Tool::parse(call), Ok(Tool::Native(_))));
        }
    }
}
