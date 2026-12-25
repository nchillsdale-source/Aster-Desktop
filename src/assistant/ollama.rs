//! Local Ollama transport. Use the system HTTPS/HTTP client only on demand,
//! with fixed arguments and no shell. Piping JSON to stdin keeps prompt text
//! out of process listings. The GTK thread never waits on model inference.
use gio::SubprocessFlags as Flags;
use serde::Serialize;
use serde_json::{json, Value};
use std::ffi::OsStr;

#[derive(Serialize, Clone)]
pub(crate) struct Message {
    pub role: &'static str,
    pub content: String,
}

impl Message {
    pub fn user(text: &str) -> Self {
        Self {
            role: "user",
            content: text.into(),
        }
    }
    pub fn reply(text: &str) -> Self {
        Self {
            role: "assistant",
            content: text.into(),
        }
    }
}

/// The service at localhost can itself offer cloud models. Hide recognized
/// remote records and conventional cloud tags. Aster never pulls a model or
/// attempts to configure any service. Local server routing remains its own.
pub(crate) fn models(tags: &Value) -> Result<Vec<String>, String> {
    let array = tags["models"].as_array().ok_or("Unexpected model list")?;
    let mut names = Vec::new();
    for record in array {
        if !record["remote_model"].is_null() || !record["remote_host"].is_null() {
            continue;
        }
        let Some(name) = record["name"].as_str() else {
            continue;
        };
        if name.len() > 128
            || name.trim().is_empty()
            || name.contains(char::is_control)
            || name.to_ascii_lowercase().contains("cloud")
        {
            continue;
        }
        names.push(name.to_owned());
    }
    names.sort();
    names.dedup();
    Ok(names)
}

pub(crate) fn question(guide: String, model: &str, history: &[Message], prompt: &str) -> Value {
    // The guide lives outside the rolling conversation. It is regenerated
    // for every call, including fresh tasks and chats after Clear, and is
    // never accumulated in history or stored alongside user messages.
    let mut messages = Vec::with_capacity(history.len() + 2);
    messages.push(Message {
        role: "system",
        content: guide,
    });
    messages.extend_from_slice(history);
    messages.push(Message::user(prompt));
    json!({
        "model":model,
        "messages":messages,
        "stream":false,
        "keep_alive":"2m",
        "options":{"num_predict":1024}
    })
}

pub(crate) fn answer(response: &Value) -> Result<String, String> {
    let text = response["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim_matches(['\r', '\n']);
    if text.trim().is_empty() {
        return Err("No reply from this model. Try another model or a shorter question.".into());
    }
    // Preserve meaningful Markdown indentation. GTK uses NUL-terminated
    // strings for labels and clipboard data, even when JSON used an escape.
    Ok(text.replace('\0', "�"))
}

/// One bounded subprocess per request. -q must come first to bypass personal
/// curl configuration. Neither proxy settings nor redirects may move a request
/// off the loopback endpoint. The server controls its own model configuration.
pub(crate) fn request(
    body: Option<Value>,
    finished: impl FnOnce(Result<Value, String>) + 'static,
) -> Result<gio::Subprocess, String> {
    let mut args = vec![
        "/usr/bin/curl",
        "-q",
        "--silent",
        "--noproxy",
        "*",
        "--connect-timeout",
        "2",
        "--max-filesize",
        "2097152",
        "--max-time",
    ];
    let mut flags = Flags::STDOUT_PIPE | Flags::STDERR_SILENCE;
    if body.is_some() {
        flags |= Flags::STDIN_PIPE;
        args.extend(["180", "--json", "@-", "http://127.0.0.1:11434/api/chat"]);
    } else {
        args.extend(["4", "http://127.0.0.1:11434/api/tags"]);
    }
    let argv: Vec<_> = args.into_iter().map(OsStr::new).collect();
    let process =
        gio::Subprocess::newv(&argv, flags).map_err(|_| "Install curl to talk to Ollama.")?;
    let task = process.clone();
    process.communicate_utf8_async(
        body.map(|v| v.to_string()),
        gio::Cancellable::NONE,
        move |reply| {
            let result = (|| {
                let (out, _) = reply.map_err(|_| "Ollama request interrupted.")?;
                if !task.is_successful() {
                    return Err(
                        "Couldn’t reach Ollama. Check the local service and try again.".to_string(),
                    );
                }
                let value: Value = serde_json::from_str(out.as_deref().unwrap_or_default())
                    .map_err(|_| "Ollama returned an unreadable response.")?;
                if let Some(e) = value["error"].as_str() {
                    return Err(e.replace('\0', "�").chars().take(220).collect());
                }
                Ok(value)
            })();
            finished(result);
        },
    );
    Ok(process)
}
