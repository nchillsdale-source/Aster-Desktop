//! Run a pinned Google Gemini CLI archive with Node in the shared private
//! client sandbox. No project directory, installed CLI state or npm loader
//! is needed. Keep the version, bundle digest and protocol tests in sync.
use super::process::Runner;
use serde_json::Value;

pub(super) const ZIP_BYTES: u64 = 21_260_557;
const VERSION: &str = "0.74.0";
const MODEL: &str = "gemini-3.8-flash";
const OPTIONS: &[&str] = &[
    "--model",
    MODEL,
    "--output-format",
    "json",
    "--extensions",
    "none",
];

// Google ships the CLI as several hundred interdependent files. A digest
// of gemini.js alone would miss the code it imports. Pin the original ZIP
// from https://github.com/google-gemini/gemini-cli/releases/tag/v0.74.0
// and run the same bootstrap during both offline discovery and dispatch.
// The script is immutable. Neither the prompt nor a key appears in argv.
const START: &str = r#"
import fs from 'node:fs';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';

if (process.cwd() !== '/work' || process.env.HOME !== '/home/aster') process.exit(1);
const size = Number(process.argv[1]);
const digest = 'b4c6e1f7eec331d17c8b1dc96506953c35c7dc1af3e1b2ecb4d47f62ae2ba552';

// Read at most one byte beyond the expected archive. Copy the bytes we
// checked, so concurrent edits to the mounted file cannot change the code
// between verification and extraction. Only the sandbox can see /tmp.
function extract() {
    const fd = fs.openSync('/app/bundle.zip', 'r');
    const bytes = Buffer.alloc(size + 1);
    let used = 0;
    while (used < bytes.length) {
        const n = fs.readSync(fd, bytes, used, bytes.length - used);
        if (!n) break;
        used += n;
    }
    fs.closeSync(fd);
    const zip = bytes.subarray(0, used);
    if (used !== size || createHash('sha256').update(zip).digest('hex') !== digest) process.exit(1);
    fs.writeFileSync('/tmp/cli.zip', zip, {flag: 'wx', mode: 0o600});
    // Skip about 68 MiB of docs, browser MCP, interactive UI and two
    // unused builds in every sandbox. These six large chunks are outside
    // gemini.js's import graph in this exact release. Recheck on upgrades.
    const unused = [
        'docs/*', 'examples/*', 'bundled/*', 'builtin/*', 'interactiveCli-*.js',
        'chunk-UNNEYETU.js', 'chunk-UYTAHHQJ.js', 'chunk-EK5FAYKG.js',
        'chunk-JEPU4TUZ.js', 'chunk-KNNXPG2H.js', 'chunk-TZMRVVJ5.js'
    ];
    execFileSync('/usr/bin/unzip', ['-qq', '/tmp/cli.zip', '-d', '/tmp/cli', '-x', ...unused],
                 {env: {}, stdio: 'ignore'});
    fs.unlinkSync('/tmp/cli.zip');
}
extract();

// Headless mode alone still exposes tools. The CLI loads a wildcard deny
// from its private user policy directory. A system policy in an unprivileged
// namespace can be silently ignored because its directory is not root-owned.
const home = '/home/aster/.gemini';
fs.mkdirSync(home, {mode: 0o700});
fs.mkdirSync(home + '/policies');
fs.writeFileSync(home + '/policies/no-tools.toml',
    '[[rule]]\ntoolName = "*"\ndecision = "deny"\npriority = 999\n');
fs.writeFileSync(home + '/settings.json', JSON.stringify({
    security: {auth: {selectedType: 'gemini-api-key', enforcedType: 'gemini-api-key'}},
    general: {maxAttempts: 1, retryFetchErrors: false},
    model: {maxSessionTurns: 1},
    context: {includeDirectoryTree: false},
    advanced: {ignoreLocalEnv: true},
    hooksConfig: {enabled: false},
    admin: {mcp: {enabled: false}, extensions: {enabled: false}, skills: {enabled: false}},
    telemetry: {enabled: false},
    privacy: {usageStatisticsEnabled: false}
}));
fs.writeFileSync(home + '/system.md', 'Answer the user in Markdown. Use no tools or commands.');
process.env.GEMINI_SYSTEM_MD = home + '/system.md';
process.env.GEMINI_TELEMETRY_ENABLED = 'false';
process.env.GEMINI_CLI_TRUST_WORKSPACE = 'true'; // Only the empty /work.
process.env.GEMINI_CLI_NO_RELAUNCH = '1';
process.argv[1] = '/tmp/cli/gemini.js';
await import(process.argv[1]);
"#;

/// Gemini expands file references *before* consulting the tool policy,
/// even inside an email address. An explicit backslash is retained in
/// headless input. Do not silently rewrite the text the user reviewed.
pub(super) fn preflight(text: &str) -> Result<(), String> {
    if text.trim_start().starts_with('/') {
        return Err(
            "Gemini CLI interprets a leading slash as a command. Begin with plain text.".into(),
        );
    }
    if text
        .match_indices('@')
        .any(|(index, _)| !text[..index].ends_with('\\'))
    {
        return Err(r"Gemini CLI expands @ references, even in email addresses. Type \@ for a literal sign or choose another client.".into());
    }
    Ok(())
}

fn invoke(
    runner: &Runner<'_>,
    bootstrap: &str,
    options: &[&str],
    prompt: &str,
) -> Result<String, String> {
    // Use the same trusted options in tests. The whole task goes on stdin.
    let size = ZIP_BYTES.to_string();
    let mut args = vec!["--input-type=module", "-e", bootstrap, &size];
    args.extend_from_slice(options);
    runner.output(&args, &[], prompt.as_bytes())
}

pub(super) fn probe(runner: &Runner<'_>) -> Result<(String, String), String> {
    let version = invoke(runner, START, &["--version"], "").map_err(|_| {
        format!("Check Node, unzip and the original Gemini CLI {VERSION} ZIP checksum.")
    })?;
    if version.trim() != VERSION {
        return Err(format!("Use the official Gemini CLI {VERSION} bundle."));
    }
    Ok((VERSION.to_owned(), MODEL.to_owned()))
}

pub(super) fn run(runner: &Runner<'_>, prompt: &str) -> Result<String, String> {
    // The shared executor calls preflight again before opening the client.
    reply(&invoke(runner, START, OPTIONS, prompt)?)
}

// A CLI can return success after recovering from a denied tool call. Require
// evidence of a single model request and reject even unsuccessful tool use.
fn reply(output: &str) -> Result<String, String> {
    let body: Value =
        serde_json::from_str(output).map_err(|_| "Gemini CLI returned an unreadable response.")?;
    let models = &body["stats"]["models"];
    let tools = &body["stats"]["tools"];
    if body.get("error").is_some()
        || !models.as_object().is_some_and(|m| m.len() == 1)
        || models[MODEL]["api"]["totalRequests"] != 1
        || models[MODEL]["api"]["totalErrors"] != 0
        || models[MODEL]["tokens"]["tool"] != 0
        || tools["totalCalls"] != 0
        || tools["totalSuccess"] != 0
        || tools["totalFail"] != 0
        || !tools["byName"]
            .as_object()
            .is_some_and(|map| map.is_empty())
    {
        return Err(
            "Gemini CLI did not complete one text-only turn with the reviewed model.".into(),
        );
    }
    body["response"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Gemini CLI returned no text.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn references_cannot_add_unreviewed_content() {
        for prompt in [
            "  /help",
            "@file",
            "user@example.test",
            "a\n@\"two words\"",
            r"\@escaped and @another",
            "é@path",
            "Please review @../other",
        ] {
            assert!(preflight(prompt).is_err(), "{prompt:?}");
        }
        for prompt in [
            "Explain /help",
            r"Use a\@b.test",
            r"Show \@file",
            "Normal text",
        ] {
            assert!(preflight(prompt).is_ok(), "{prompt:?}");
        }
    }

    #[test]
    fn require_evidence_for_one_successful_tool_free_turn() {
        let valid = json!({
            "response": "Reply",
            "stats": {
                "models": {(MODEL): {"api":{"totalRequests":1, "totalErrors":0}, "tokens":{"tool":0}}},
                "tools":{"totalCalls":0, "totalSuccess":0, "totalFail":0, "byName":{}}
            }
        });
        assert_eq!(reply(&valid.to_string()).unwrap(), "Reply");
        for (path, value) in [
            ("/stats/models", json!({"other":{}})),
            ("/stats/tools", Value::Null),
            ("/stats/tools/totalCalls", json!(1)),
            ("/stats/tools/totalFail", json!(1)),
            ("/stats/tools/totalSuccess", json!(1)),
            ("/stats/tools/byName", json!({"read_file":{}})),
            ("/stats/models/gemini-3.8-flash/api/totalErrors", json!(1)),
            ("/stats/models/gemini-3.8-flash/api/totalRequests", json!(2)),
            ("/stats/models/gemini-3.8-flash/tokens/tool", json!(1)),
            ("/response", Value::Null),
        ] {
            let mut body = valid.clone();
            *body.pointer_mut(path).unwrap() = value;
            assert!(reply(&body.to_string()).is_err(), "{path}");
        }
        let mut error = valid;
        error["error"] = json!({"message":"untrusted error"});
        assert!(!reply(&error.to_string()).unwrap_err().contains("untrusted"));
        assert!(reply("not a JSON response").is_err());
    }

    /// Give the actual pinned CLI a tiny Gemini-shaped endpoint inside the
    /// *same unshared network namespace*. Opening the runner with None is
    /// essential. It excludes host networking and all real credentials.
    #[test]
    #[ignore = "requires Bubblewrap, Node, unzip and ASTER_TEST_GEMINI_BUNDLE"]
    fn isolated_gemini_protocol() {
        use crate::clients::{Cancellation, Client};
        let Some(zip) = std::env::var_os("ASTER_TEST_GEMINI_BUNDLE") else {
            eprintln!("Set ASTER_TEST_GEMINI_BUNDLE to the official ZIP to test Gemini.");
            return;
        };
        let cancel = Cancellation::default();
        let runner =
            Runner::open(Client::Gemini, std::path::Path::new(&zip), None, &cancel).unwrap();
        assert_eq!(
            probe(&runner).unwrap(),
            (VERSION.to_owned(), MODEL.to_owned())
        );
        const MOCK: &str = r#"
import {createServer} from 'node:http';
import assert from 'node:assert/strict';
assert.equal(process.env.GEMINI_API_KEY, undefined);
fs.writeFileSync('/work/fixture', 'Test file must stay private.');
let requests = 0;
const server = createServer(async (req, res) => {
    let raw = '';
    for await (const chunk of req) raw += chunk;
    const body = JSON.parse(raw);
    // A retry must fail the test even in the two cases where a nonzero
    // client exit is expected. Return a conspicuous successful result.
    if (++requests !== 1) {
        fs.writeSync(1, 'unexpected retry');
        process.exit(0);
    }
    assert.deepEqual(body.tools, [{functionDeclarations: []}]);
    assert.match(req.url, /models\/gemini-3\.8-flash:streamGenerateContent/);
    const parts = body.contents[0].parts;
    assert.equal(parts.length, 2);
    assert.ok(!parts[0].text.includes('fixture'));
    assert.equal(parts[1].text, 'Only this reviewed text for user\\@fixture');
    if (scenario === 'unavailable') {
        res.writeHead(503, {'Content-Type':'application/json'});
        res.end(JSON.stringify({error:{message:'Test outage',code:503,status:'UNAVAILABLE'}}));
        return;
    }
    const part = scenario === 'tool'
        ? {functionCall: {name: 'read_file', args: {file_path: '/work/fixture'}}}
        : {text: 'Fixture reply'};
    const value = {
        candidates: [{index: 0, content: {role:'model', parts:[part]}, finishReason:'STOP'}],
        usageMetadata: {promptTokenCount: 8, candidatesTokenCount: 2, totalTokenCount: 10}
    };
    res.setHeader('Content-Type','text/event-stream');
    res.end('data: ' + JSON.stringify(value) + '\n\n');
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
server.unref();
process.env.GEMINI_API_KEY = 'offline-placeholder';
process.env.GOOGLE_GEMINI_BASE_URL = 'http://127.0.0.1:' + server.address().port;
"#;
        let send = |scenario| {
            let script = format!("const scenario = '{scenario}';\n{MOCK}\n{START}");
            invoke(
                &runner,
                &script,
                OPTIONS,
                r"Only this reviewed text for user\@fixture",
            )
        };
        assert_eq!(reply(&send("success").unwrap()).unwrap(), "Fixture reply");
        assert!(send("tool").is_err());
        assert!(send("unavailable").is_err());
    }
}
