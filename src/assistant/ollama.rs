//! Local Ollama transport. Use the system HTTPS/HTTP client only on demand,
//! with fixed arguments and no shell. Piping JSON to stdin keeps prompt text
//! out of process listings. The GTK thread never waits on model inference.
use gio::SubprocessFlags as Flags;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::OsStr;

const MAX_CHAT_REPLY: usize = 128 * 1024;
const MAX_MODEL_RECORDS: usize = 1024;

/// Aster's system message includes the manual, desktop capabilities and the
/// action catalogue. On some tokenizers this alone exceeds 4,096 tokens.
/// Keep the default modest, never grow the model automatically with a large
/// paste, and let a workspace defer to an already tuned Ollama installation.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) enum ContextWindow {
    #[default]
    #[serde(rename = "8192")]
    EightK,
    #[serde(rename = "16384")]
    SixteenK,
    #[serde(rename = "32768")]
    ThirtyTwoK,
    #[serde(rename = "server")]
    Server,
}

impl ContextWindow {
    pub(crate) const ALL: [Self; 4] =
        [Self::EightK, Self::SixteenK, Self::ThirtyTwoK, Self::Server];

    /// Choose the complete public reference for this profile before adding
    /// the safety policy, current mode or user data. Never drop a message or
    /// silently expand the user's memory budget to fit a growing handbook.
    pub(crate) fn guide(self) -> &'static str {
        match self {
            Self::EightK => include_str!("../../docs/assistant-reference.md"),
            Self::SixteenK | Self::ThirtyTwoK | Self::Server => {
                include_str!("../../docs/aster-guide.md")
            }
        }
    }

    pub(crate) fn tokens(self) -> Option<u32> {
        match self {
            Self::EightK => Some(8192),
            Self::SixteenK => Some(16384),
            Self::ThirtyTwoK => Some(32768),
            Self::Server => None,
        }
    }

    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Serialize)]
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
        // Match the live chat to its persistence budget. Preserve older
        // long replies on restore too. End with our own plain-text notice,
        // so a partial example cannot become a final desktop action tag.
        const NOTICE: &str = "\n\n[Reply shortened at 128 KiB. Ask for a shorter section.]";
        let content = if text.len() > MAX_CHAT_REPLY {
            let end = text.floor_char_boundary(MAX_CHAT_REPLY - NOTICE.len());
            format!("{}{NOTICE}", &text[..end])
        } else {
            text.into()
        };
        Self {
            role: "assistant",
            content,
        }
    }
}

#[test]
fn long_chat_replies_keep_a_unicode_prefix_and_an_explicit_notice() {
    let exact = "x".repeat(MAX_CHAT_REPLY);
    assert_eq!(Message::reply(&exact).content, exact);
    let long = format!("a{}\n[[aster:dock]]", "🌱".repeat(MAX_CHAT_REPLY / 4));
    let saved = Message::reply(&long).content;
    assert!(saved.starts_with("a🌱") && saved.len() <= MAX_CHAT_REPLY);
    assert!(saved.ends_with("Ask for a shorter section.]"));
    assert_eq!(Message::reply(&saved).content, saved);
    assert!(!saved.contains("[[aster:dock]]"));
}

/// The service at localhost can itself offer cloud models. Hide recognized
/// remote records and conventional cloud tags. Aster never pulls a model or
/// attempts to configure any service. Local server routing remains its own.
pub(crate) fn models(tags: &Value) -> Result<Vec<String>, String> {
    let array = tags["models"].as_array().ok_or("Unexpected model list")?;
    // Even a bounded JSON response could generate thousands of GTK rows.
    // Never truncate a list before checking all remote aliases.
    if array.len() > MAX_MODEL_RECORDS {
        return Err("Ollama returned too many model entries (limit 1024).".into());
    }
    let mut names = Vec::new();
    let mut remote = std::collections::HashSet::new();
    for record in array {
        let Some(name) = record["name"].as_str() else {
            continue;
        };
        if name.len() > 128
            || name.is_empty()
            || name.contains(char::is_whitespace)
            || name.contains(crate::text::invisible)
            || name.contains(['\u{200b}', '\u{2060}', '\u{feff}', '\u{00ad}'])
            || name.to_ascii_lowercase().contains("cloud")
        {
            continue;
        }
        // Both Assistant and Agent Center submit only the name. A local
        // looking duplicate cannot safely disambiguate a name also listed
        // with remote metadata, regardless of the server's response order.
        if !record["remote_model"].is_null()
            || !record["remote_host"].is_null()
            || record["model"]
                .as_str()
                .is_some_and(|id| id.to_ascii_lowercase().contains("cloud"))
        {
            remote.insert(name);
        } else {
            names.push(name);
        }
    }
    names.sort_unstable();
    names.dedup();
    Ok(names
        .into_iter()
        .filter(|name| !remote.contains(name))
        .map(str::to_owned)
        .collect())
}

#[test]
fn selectors_reject_disguised_labels_and_oversized_model_lists() {
    let tags = json!({"models": [
        {"name":"Desktop Only"}, {"name":"local "}, {"name":"a\u{202e}b"},
        {"name":"a\u{200b}b"}, {"name":"dev"}, {"name":"音声:1"}
    ]});
    assert_eq!(models(&tags).unwrap(), ["dev", "音声:1"]);
    let mut records = vec![json!({"name":"dev"}); 1024];
    assert_eq!(models(&json!({"models":records})).unwrap(), ["dev"]);
    // Reject the entire oversized list so truncation cannot hide a remote alias.
    records.push(json!({"name":"dev", "remote_host":"test"}));
    assert!(models(&json!({"models":records})).is_err());
}

#[test]
fn an_ambiguous_model_name_cannot_hide_remote_routing() {
    let tags = json!({"models": [
        {"name":"alias", "model":"provider:Cloud"},
        {"name":"one"}, {"name":"one","remote_model":"other"},
        {"name":"two","remote_host":"host"}, {"name":"two"},
        {"name":"dev","model":"dev"}, {"name":"dev"}
    ]});
    assert_eq!(models(&tags).unwrap(), vec!["dev"]);
}

pub(crate) fn question(
    guide: String,
    model: &str,
    context: ContextWindow,
    history: &[Message],
    prompt: &str,
) -> Value {
    // The guide lives outside the rolling conversation. It is regenerated
    // for every call, including fresh tasks and chats after Clear, and is
    // never accumulated in history or stored alongside user messages.
    // Move the guide and serialize each borrowed message directly. Cloning
    // a full transcript here used to copy over a MiB before JSON encoding.
    let mut messages = Vec::with_capacity(history.len() + 2);
    let mut system = json!({"role":"system"});
    system["content"] = guide.into();
    messages.push(system);
    messages.extend(history.iter().map(|message| json!(message)));
    messages.push(json!({"role":"user", "content":prompt}));
    let mut options = json!({"num_predict":1024});
    if let Some(tokens) = context.tokens() {
        options["num_ctx"] = tokens.into();
    }
    // Bytes are a poor predictor of token count, especially for source code
    // and non-Latin scripts. Have Ollama check the real, templated request.
    // Refuse to clip input at submission (truncate) or drop earlier guide
    // tokens while generating a long answer near the window edge (shift).
    let mut body = json!({
        "model":model,
        "stream":false,
        "keep_alive":"2m",
        "truncate":false,
        "shift":false,
        "options":options
    });
    body["messages"] = Value::Array(messages);
    body
}

/// Agent Center may save a failed job. A service's diagnostic can quote
/// private prompts or attachments, so return only local, fixed messages.
fn request_error(message: &str) -> String {
    if message.contains("exceeds the available context size")
        || message.contains("exceeds the context length")
    {
        return "Ollama context is full. Increase it in Workspace & AI. For chat, copy your draft before clearing history. For tasks, choose Reuse task and attach less.".into();
    }
    match message {
        "model unavailable" | "model not found" => message.into(),
        _ => {
            "Ollama could not complete this request. Check the local service or try another model."
                .into()
        }
    }
}

fn checked_response(value: Value) -> Result<Value, String> {
    if let Some(error) = value.get("error").filter(|e| !e.is_null()) {
        return Err(request_error(error.as_str().unwrap_or_default()));
    }
    Ok(value)
}

#[test]
fn service_errors_cannot_copy_private_input_into_job_history() {
    for error in [
        json!("model unavailable\nPrivate attachment text"),
        json!("Private attachment text exceeds the context length"),
        json!({"description":"Private attachment text"}),
    ] {
        let reply =
            json!({"error":error, "done":true, "message":{"content":"Private attachment text"}});
        let message = checked_response(reply).unwrap_err();
        assert!(!message.contains("Private") && !message.is_empty());
    }
    let ok = json!({"models":[]});
    assert_eq!(checked_response(ok.clone()).unwrap(), ok);
}

#[test]
fn small_context_has_its_own_complete_reference() {
    let short = ContextWindow::EightK.guide();
    // A size guard for documentation edits. Token counts vary by model.
    assert!(short.len() <= 8192 && short.ends_with("for Local MCP.\n"));
    assert!(short.contains("Ctrl+Alt+A") && short.contains("Agent Center"));
    assert!(!short.contains('@'));
    let full = include_str!("../../docs/aster-guide.md");
    assert_ne!(short, full);
    for option in [
        ContextWindow::SixteenK,
        ContextWindow::ThirtyTwoK,
        ContextWindow::Server,
    ] {
        assert_eq!(option.guide(), full);
    }
}

#[test]
fn context_limits_keep_the_whole_request_or_report_overflow() {
    let guide = "A reference guide. ".repeat(1024);
    let question_text = "📝λ".repeat(8192);
    let history = [Message::user("one"), Message::reply("two")];
    for limit in ContextWindow::ALL {
        let body = question(guide.clone(), "local", limit, &history, &question_text);
        assert_eq!(body["messages"].as_array().unwrap().len(), 4);
        assert_eq!(body["messages"][0]["content"], guide);
        assert_eq!(body["messages"][1], json!({"role":"user","content":"one"}));
        assert_eq!(
            body["messages"][2],
            json!({"role":"assistant","content":"two"})
        );
        assert_eq!(body["messages"][3]["content"], question_text);
        assert_eq!(body["truncate"], false);
        assert_eq!(body["shift"], false);
        assert_eq!(body["options"]["num_predict"], 1024);
        match limit.tokens() {
            Some(tokens) => assert_eq!(body["options"]["num_ctx"], tokens),
            None => assert!(body["options"].get("num_ctx").is_none()),
        }
        assert_eq!(limit.is_default(), limit.tokens() == Some(8192));
    }
    let overflow = "request (4261 tokens) exceeds the available context size (4096 tokens)";
    assert!(request_error(overflow).contains("Workspace & AI"));
    assert_eq!(request_error("model unavailable"), "model unavailable");
}

#[test]
fn incomplete_answers_cannot_offer_actions_or_structured_edits() {
    for mut response in [
        json!({"done":true,"done_reason":"length"}),
        json!({"done":false}),
        json!({}),
        json!({"done":true,"done_reason":"cancelled"}),
        json!({"done":true,"done_reason":false}),
        json!({"done":"true"}),
    ] {
        assert!(answer(&response).unwrap_err().contains("incomplete"));
        response["message"] = json!({"content":"Partial text\n[[aster:dock]]"});
        let text = answer(&response).unwrap();
        assert!(text.starts_with("Partial text") && !text.ends_with("[[aster:dock]]"));
        response["message"]["content"] = r#"{"path":"a.rs","content":"text"}"#.into();
        assert!(proposal_answer(&response).is_err());
    }
    let mut draft = json!({"message":{"content":"{}"}});
    assert!(proposal_answer(&draft).is_err());
    draft["done"] = true.into();
    assert_eq!(proposal_answer(&draft).unwrap(), "{}");
}

fn interrupted(response: &Value) -> bool {
    // Require explicit completion and a normal stop if a reason is supplied.
    response["done"] != true
        || response
            .get("done_reason")
            .is_some_and(|reason| reason != "stop")
}

/// A proposal may happen to be valid JSON even if the model was stopped.
/// Never offer an incomplete action for review, even as an editable draft.
pub(crate) fn proposal_answer(response: &Value) -> Result<String, String> {
    if interrupted(response) {
        return Err("Ollama returned an incomplete proposal. Ask for a smaller change.".into());
    }
    answer(response)
}

pub(crate) fn answer(response: &Value) -> Result<String, String> {
    let text = response["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim_matches(['\r', '\n']);
    if text.trim().is_empty() {
        if interrupted(response) {
            return Err("Ollama returned an incomplete reply. Ask for a shorter section or increase Ollama context in Workspace & AI.".into());
        }
        return Err("No reply from this model. Try another model or a shorter question.".into());
    }
    // Preserve meaningful Markdown indentation. GTK uses NUL-terminated
    // strings for labels and clipboard data, even when JSON used an escape.
    let mut reply = text.replace('\0', "�");
    if interrupted(response) {
        // Keep useful partial text, but never leave a clickable action tag
        // on the final line of a reply that was cut off.
        reply.push_str("\n\n[Incomplete Ollama reply. Ask for a shorter section.]");
    }
    Ok(reply)
}

pub(crate) fn request(
    body: Option<Value>,
    finished: impl FnOnce(Result<Value, String>) + 'static,
) -> Result<gio::Subprocess, String> {
    body.map_or(Query::Tags, Query::Chat).send(finished)
}

/// Restrict the transport to three fixed local endpoints. A status read
/// cannot contain a prompt, start a model or enumerate installed models.
pub(super) enum Query {
    Running,
    Tags,
    Chat(Value),
}

impl Query {
    /// -q must come first to bypass personal curl configuration. Neither
    /// proxies nor redirects may move a request off the loopback endpoint.
    pub(super) fn arguments(&self) -> Vec<&'static str> {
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
        match self {
            Self::Running => args.extend(["4", "http://127.0.0.1:11434/api/ps"]),
            Self::Tags => args.extend(["4", "http://127.0.0.1:11434/api/tags"]),
            Self::Chat(_) => {
                args.extend(["180", "--json", "@-", "http://127.0.0.1:11434/api/chat"])
            }
        }
        args
    }

    pub(super) fn send(
        self,
        finished: impl FnOnce(Result<Value, String>) + 'static,
    ) -> Result<gio::Subprocess, String> {
        let argv: Vec<_> = self.arguments().into_iter().map(OsStr::new).collect();
        let mut flags = Flags::STDOUT_PIPE | Flags::STDERR_SILENCE;
        let body = if let Self::Chat(body) = self {
            flags |= Flags::STDIN_PIPE;
            Some(body.to_string())
        } else {
            None
        };
        let process =
            gio::Subprocess::newv(&argv, flags).map_err(|_| "Install curl to talk to Ollama.")?;
        let task = process.clone();
        process.communicate_utf8_async(body, gio::Cancellable::NONE, move |reply| {
            let result = (|| {
                let (out, _) = reply.map_err(|_| "Ollama request interrupted.")?;
                if !task.is_successful() {
                    return Err(
                        "Couldn’t reach Ollama. Check the local service and try again.".to_string(),
                    );
                }
                let value: Value = serde_json::from_str(out.as_deref().unwrap_or_default())
                    .map_err(|_| "Ollama returned an unreadable response.")?;
                checked_response(value)
            })();
            finished(result);
        });
        Ok(process)
    }
}
