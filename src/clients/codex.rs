//! A private Codex app-server on anonymous pipes. Read-only `codex exec`
//! still exposes tools. The app-server protocol lets us require a positive
//! acknowledgement of an empty, isolated tool catalog *before* turn/start.
use super::process::{Pipe, Runner};
use serde_json::{json, Value};

const UNSUPPORTED: &str = "This Codex CLI could not confirm a private, tool-free session. Use a release with isolatedDynamicTools support.";
const FAILED: &str = "Codex did not finish the task. Check the API key, network and model access.";
const PROTOCOL: &str = "Codex returned an unexpected message. The task has been stopped.";

// A dedicated provider pins both the destination and the credential source.
// app-server's built-in provider may otherwise expect an interactive login.
// Neither the selected model nor the retry limits come from user settings.
#[rustfmt::skip] // Keep option names next to their values for review.
const ARGS: &[&str] = &[
    "app-server",
    "--listen", "stdio://",
    "--strict-config",
    "-c", r#"model_provider="aster""#,
    "-c", r#"model_providers.aster={name="OpenAI",wire_api="responses",env_key="CODEX_API_KEY",base_url="https://api.openai.com/v1",request_max_retries=0,stream_max_retries=0}"#,
    "-c", r#"approval_policy="never""#,
    "-c", r#"sandbox_mode="read-only""#,
    "-c", r#"web_search="disabled""#,
    "-c", r#"shell_environment_policy.inherit="none""#,
    "-c", "project_doc_max_bytes=0",
    "-c", "analytics.enabled=false",
    "-c", "check_for_update_on_startup=false",
    "--disable", "api_key_model_discovery",
    "--disable", "unbounded_connection_retries",
    "--disable", "daemon_auto_start",
    "--disable", "daemon_updates",
    "--disable", "hooks",
    "--disable", "plugins",
    "--disable", "apps",
    "--disable", "memories",
    "--disable", "shell_tool",
    "--disable", "shell_snapshot",
    "--disable", "browser_use",
    "--disable", "computer_use",
    "--disable", "image_generation",
    "--disable", "multi_agent",
    "--disable", "multi_agent_v2",
    "--disable", "view_image",
    "--disable", "skill_mcp_dependency_install",
];

fn send(pipe: &mut Pipe<'_>, message: Value) -> Result<(), String> {
    let mut line = message.to_string();
    line.push('\n');
    pipe.send(line.as_bytes())
}

fn receive(pipe: &mut Pipe<'_>) -> Result<Value, String> {
    let line = pipe.line()?.ok_or(FAILED)?;
    let message: Value = serde_json::from_slice(&line).map_err(|_| PROTOCOL)?;
    if !message.is_object() || (message.get("id").is_some() && message.get("method").is_some()) {
        // Never answer a server-initiated request, even to approve a read.
        return Err(PROTOCOL.into());
    }
    if message.get("error").is_some() || message["method"] == "error" {
        return Err(FAILED.into());
    }
    Ok(message)
}

fn request(pipe: &mut Pipe<'_>, id: u32, method: &str, params: Value) -> Result<Value, String> {
    send(pipe, json!({"id":id,"method":method,"params":params}))?;
    loop {
        let mut message = receive(pipe)?;
        if message["id"] == id && message["result"].is_object() {
            return Ok(message["result"].take());
        }
        // Startup warnings and thread notifications can interleave with
        // ordinary responses. No other request can be outstanding.
        if message.get("id").is_some() || !message["method"].is_string() {
            return Err(PROTOCOL.into());
        }
    }
}

fn identifier(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 96
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        })
        .map(str::to_owned)
        .ok_or_else(|| PROTOCOL.into())
}

/// Both the offline check and the approved request perform the same
/// handshake. No prompt is available to this function. Older clients may
/// silently ignore an experimental input field, so inspect the result too.
fn handshake(pipe: &mut Pipe<'_>, model: Option<&str>) -> Result<(String, String), String> {
    request(
        pipe,
        1,
        "initialize",
        json!({
            "clientInfo":{"name":"aster","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{
                "experimentalApi":true,
                "optOutNotificationMethods":["item/agentMessage/delta","item/reasoning/textDelta"]
            }
        }),
    )?;
    send(pipe, json!({"method":"initialized","params":{}}))?;
    let result = request(
        pipe,
        2,
        "thread/start",
        json!({
            "ephemeral":true,
            "isolatedDynamicTools":true,
            "dynamicTools":[],
            "environments":[],
            "baseInstructions":"Answer the user in text or Markdown. Do not use tools.",
            "developerInstructions":"Use only the user's reviewed message.",
            "allowProviderModelFallback":false,
            "model":model,
            "cwd":"/work",
            "approvalPolicy":"never",
            "sandbox":"read-only"
        }),
    )?;
    if result["isolatedDynamicTools"] != true
        || result["thread"]["ephemeral"] != true
        || result["modelProvider"] != "aster"
        || result["approvalPolicy"] != "never"
        || result["cwd"] != "/work"
        || result["runtimeWorkspaceRoots"] != json!([])
        || result["instructionSources"] != json!([])
        || result["sandbox"]["type"] != "readOnly"
        || result["sandbox"]["networkAccess"] != false
    {
        return Err(UNSUPPORTED.into());
    }
    let selected = identifier(&result["model"])?;
    if model.is_some_and(|requested| requested != selected) {
        return Err("Codex selected a different model. Refresh and review the task again.".into());
    }
    Ok((identifier(&result["thread"]["id"])?, selected))
}

const ENV: &[(&str, &str)] = &[("CODEX_HOME", "/home/aster/codex")];

pub(super) fn probe(runner: &Runner<'_>) -> Result<String, String> {
    let mut pipe = runner.start(ARGS, ENV)?;
    handshake(&mut pipe, None)
        .map(|(_, model)| model)
        .map_err(|_| UNSUPPORTED.into())
}

pub(super) fn run(runner: &Runner<'_>, model: &str, prompt: &str) -> Result<String, String> {
    let mut pipe = runner.start(ARGS, ENV)?;
    let (thread, _) = handshake(&mut pipe, Some(model))?;
    let result = request(
        &mut pipe,
        3,
        "turn/start",
        json!({
            "threadId":thread, "input":[{"type":"text","text":prompt}]
        }),
    )?;
    let turn = identifier(&result["turn"]["id"])?;
    let mut reply = None;
    loop {
        let msg = receive(&mut pipe)?;
        let params = &msg["params"];
        match msg["method"].as_str().ok_or(PROTOCOL)? {
            "item/started" | "item/completed" => {
                if params["threadId"] != thread || params["turnId"] != turn {
                    return Err(PROTOCOL.into());
                }
                let item = &params["item"];
                match item["type"].as_str() {
                    Some("agentMessage") => {
                        // Commentary and partial output are not a final answer.
                        if msg["method"] == "item/completed"
                            && (item["phase"].is_null() || item["phase"] == "final_answer")
                        {
                            reply = Some(item["text"].as_str().ok_or(PROTOCOL)?.to_owned());
                        }
                    }
                    Some("userMessage" | "reasoning") => {}
                    _ => return Err(PROTOCOL.into()),
                }
            }
            "turn/completed" => {
                if params["threadId"] != thread
                    || params["turn"]["id"] != turn
                    || params["turn"]["status"] != "completed"
                    || !params["turn"]["error"].is_null()
                {
                    return Err(FAILED.into());
                }
                // Dropping the private server also disposes of the thread.
                return reply.ok_or_else(|| "Codex returned no final text.".into());
            }
            _ => {} // Token usage, progress, and other non-request events.
        }
    }
}
