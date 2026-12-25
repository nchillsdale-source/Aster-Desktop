//! The IPC receiver checks the schema independently of MCP discovery. A
//! same-user process may speak to the Unix socket without using our stdio
//! adapter, so every argument is untrusted until converted into an enum.
use super::transport::Call;
use crate::{
    guidance::{Action, Target, ACTIONS},
    shell::Shell,
};
use serde_json::{json, Value};
use std::rc::Rc;

fn schema(name: &str, description: &str, read: bool, properties: Value) -> Value {
    let required: Vec<_> = properties.as_object().unwrap().keys().collect();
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
            .filter(|item| matches!(item.target, Target::Panel(_)) == panel)
            .map(|item| item.tag)
            .collect::<Vec<_>>()
    };
    vec![
        schema("aster_status","Read Aster version, mode, panel layout, task counts and connection permissions. No paths or desktop content.",true,json!({})),
        schema("aster_workspaces","List non-archived project names and IDs only when locally enabled. No paths.",true,json!({})),
        schema("aster_open","Ask the person at the desktop to open an Aster control. Requires local approval in Ctrl+Alt+M.",false,json!({"view":{"type":"string","enum":choices(false)}})),
        schema("aster_set_panel","Request one reversible layout, edge or visibility change. Requires local approval in Ctrl+Alt+M.",false,json!({"setting":{"type":"string","enum":choices(true)}})),
        schema("aster_switch_workspace","Switch to an existing workspace ID from aster_workspaces. Requires local approval in Ctrl+Alt+M.",false,json!({"id":{"type":"integer","minimum":0}})),
        schema("aster_prepare_task","Request an editable draft in Agent Center. Requires local approval in Ctrl+Alt+M. Never runs a model, shell command or file edit.",false,json!({
            "role":{"type":"string","enum":["Planner","Reviewer","Debugger"]},
            "prompt":{"type":"string","minLength":1,"maxLength":8192}
        })),
    ]
}

pub(super) enum Tool {
    Status,
    Workspaces,
    Native(&'static Action),
    Switch(u64),
    Draft { role: String, text: String },
}

impl Tool {
    pub fn parse(call: Call) -> Result<Self, String> {
        let name = call.name.as_str();
        let data = call
            .args
            .as_object()
            .ok_or("Arguments must be a JSON object.")?;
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
                ACTIONS
                    .iter()
                    .find(|a| a.tag == key && matches!(a.target, Target::Panel(_)) == panel)
                    .map(Self::Native)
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
                    || prompt
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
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
            _ => Err("Unknown tool or invalid arguments.".into()),
        }
    }

    /// Approval text for actions is chosen by Aster, never rendered as
    /// markup from the caller. The draft body gets its own read-only view.
    pub fn description(&self, shell: &Shell, names: bool) -> Result<String, String> {
        match self {
            Self::Native(action) => Ok(action.label.into()),
            Self::Switch(id) if names => shell
                .workspace_registry()
                .find(*id)
                .filter(|p| !p.archived)
                .map(|p| format!("Switch to workspace “{}” (ID {})", p.name, p.id))
                .ok_or_else(|| "Unknown workspace.".into()),
            Self::Switch(_) => Err("Workspace sharing is off.".into()),
            Self::Draft { role, .. } => Ok(format!("Prepare a {role} draft for local review")),
            _ => Err("Expected a desktop action.".into()),
        }
    }

    /// Called only after the user presses Approve once in Aster itself.
    pub fn apply(&self, shell: &Rc<Shell>) -> Result<String, String> {
        match self {
            Self::Native(action) => {
                match action.target {
                    Target::Open(page) => shell.show(page),
                    Target::Panel(action) => shell.adjust_panel(action),
                }
                Ok(format!("Approved and applied. {}", action.label))
            }
            Self::Switch(id) => {
                shell.switch_workspace(*id)?;
                Ok("Workspace switched.".into())
            }
            Self::Draft { role, text } => {
                shell.prepare_agent(role, text)?;
                Ok("Draft opened for review. No model request was sent.".into())
            }
            _ => Err("Expected a desktop action.".into()),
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
    fn advertised_actions_use_the_same_enum_as_assistant_buttons() {
        let list = catalog();
        for action in ACTIONS {
            let (name, field) = match action.target {
                Target::Open(_) => ("aster_open", "view"),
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
