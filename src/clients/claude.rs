//! One Claude Code print invocation. --bare alone still leaves built-in tools
//! available. Disable those, MCP, artifacts and command expansion separately.
use super::process::Runner;
use serde_json::Value;

const MODEL: &str = "sonnet";
const ENV: &[(&str, &str)] = &[
    ("CLAUDE_CONFIG_DIR", "/home/aster/claude"),
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
    ("CLAUDE_CODE_DISABLE_ARTIFACT", "1"),
    ("CLAUDE_CODE_MAX_RETRIES", "0"),
    ("CLAUDE_CODE_NONSTREAMING_TIMEOUT_RETRIES", "0"),
    ("CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK", "1"),
    ("CLAUDE_CODE_DISABLE_REFUSAL_FALLBACK", "1"),
];

#[rustfmt::skip] // Keep option names next to their values for review.
const ARGS: &[&str] = &[
    "--print",
    "--bare",
    "--safe-mode",
    "--restricted",
    "--disable-slash-commands",
    "--no-session-persistence",
    "--tools", "",
    "--disallowedTools", "mcp__*",
    "--strict-mcp-config",
    "--mcp-config", r#"{"mcpServers":{}}"#,
    "--permission-mode", "dontAsk",
    "--model", MODEL,
    "--max-turns", "1",
    // A client-side estimate checked between API calls, never a billing guarantee.
    "--max-budget-usd", "1",
    "--system-prompt", "Answer the user in text or Markdown. Do not use tools.",
    "--output-format", "json",
];

pub(super) fn probe(runner: &Runner<'_>, version: &str) -> Result<String, String> {
    // Before 2.1.286 bare mode still allowed background tasks and injected
    // system reminders. The version alone doesn't establish flag support.
    let mut parts = version.split('.').map(|v| v.parse::<u32>());
    if !matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(Ok(2)), Some(Ok(minor)), Some(Ok(patch)), None) if (minor, patch) >= (1, 286)
    ) {
        return Err(
            "Use a supported Claude Code 2.x release with full bare mode (2.1.286 or newer)."
                .into(),
        );
    }
    let help = runner.output(&["--help"], ENV, b"")?;
    // Claude accepts --max-turns in print mode but omits it from --help.
    let options = ARGS
        .iter()
        .filter(|a| a.starts_with("--") && **a != "--max-turns");
    for flag in options {
        if !help
            .split_whitespace()
            .any(|s| s.trim_end_matches(',') == *flag)
        {
            return Err(format!(
                "This Claude Code release lacks {flag} for isolated tasks."
            ));
        }
    }
    Ok(MODEL.into())
}

pub(super) fn run(runner: &Runner<'_>, prompt: &str) -> Result<String, String> {
    let text = runner.output(ARGS, ENV, prompt.as_bytes())?;
    answer(&text)
}

fn answer(text: &str) -> Result<String, String> {
    let response: Value =
        serde_json::from_str(text).map_err(|_| "Claude Code returned an unreadable response.")?;
    if response["type"] != "result"
        || response["subtype"] != "success"
        || response["is_error"] != false
        || (!response["num_turns"].is_null() && response["num_turns"] != 1)
        || (!response["stop_reason"].is_null() && response["stop_reason"] != "end_turn")
        || response
            .get("permission_denials")
            .is_some_and(|d| d.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err("Claude Code did not complete a single text-only turn.".into());
    }
    response["result"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Claude Code returned no text.".into())
}

#[test]
fn only_a_successful_single_turn_can_be_displayed() {
    use serde_json::json;
    let ok = json!({"type":"result","subtype":"success","result":"  code","is_error":false,"num_turns":1,"stop_reason":"end_turn"});
    assert_eq!(answer(&ok.to_string()).unwrap(), "  code");
    for (field, value) in [
        ("is_error", json!(true)),
        ("subtype", json!("error_max_budget_usd")),
        ("type", json!("assistant")),
        ("stop_reason", json!("max_tokens")),
        ("num_turns", json!(2)),
        ("permission_denials", json!([{}])),
        ("permission_denials", json!({"tool":"unexpected"})),
        ("result", json!({"text":"uncertain"})),
    ] {
        let mut bad = ok.clone();
        bad[field] = value;
        assert!(answer(&bad.to_string()).is_err(), "{field}");
    }
    assert!(answer("malformed").is_err());
}
