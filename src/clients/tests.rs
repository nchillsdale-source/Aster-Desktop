//! The installed-client check is a separate opt-in. The remaining tests
//! use only local fixtures and never read an API key from the environment.
use super::*;
use std::os::unix::fs::PermissionsExt;
use tempfile::TempDir;

const DUMMY: &str = "test-only-value";

#[test]
fn cancelled_probe_stops_before_discovery_or_opening_a_client() {
    let cancel = Cancellation::default();
    cancel.cancel();
    for client in Client::ALL {
        assert_eq!(probe(client, &cancel).unwrap_err(), "Client check stopped.");
        assert_eq!(
            probe_at(client, Path::new("never-open"), &cancel).unwrap_err(),
            "Client check stopped."
        );
    }
}

#[test]
fn client_probe_rejects_misleading_canonical_paths_before_opening_a_runner() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a\u{202e}b", "a\u{200b}b", "a\nb", "a\u{2066}b"] {
        let file = dir.path().join(name);
        fs::write(&file, "inert").unwrap();
        let error = probe_at(Client::Codex, &file, &Cancellation::default()).unwrap_err();
        assert!(error.contains("displayed safely"), "{name:?}");
    }
}

#[test]
fn client_selection_has_stable_unique_keys() {
    for (index, client) in Client::ALL.iter().enumerate() {
        assert_eq!(serde_json::to_value(client).unwrap(), client.key());
        assert!(!Client::ALL[..index].contains(client));
    }
}

#[test]
fn discovery_skips_relative_directories_and_unsupported_wrappers() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = dir.path().join("npm");
    let native = dir.path().join("standalone");
    fs::create_dir(&wrapper).unwrap();
    fs::create_dir(&native).unwrap();
    for (dir, header) in [
        (&wrapper, "#!/usr/bin/env node\n"),
        (&native, "\x7fELF fixture"),
    ] {
        let file = dir.join("codex");
        fs::write(&file, header).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(native_path(Client::Codex, [wrapper.clone()].into_iter())
        .unwrap_err()
        .contains("standalone"));
    let dirs = [PathBuf::new(), PathBuf::from("."), wrapper, native.clone()];
    assert_eq!(
        native_path(Client::Codex, dirs.into_iter()).unwrap(),
        native.join("codex")
    );
}

#[test]
fn oversized_invalid_and_credential_echoes_are_never_returned() {
    for text in [
        "  ".into(),
        "bad\0data".into(),
        "é".repeat(32769),
        format!("Oops {DUMMY}!"),
    ] {
        let error = validate(text, DUMMY).unwrap_err();
        assert!(!error.contains(DUMMY));
    }
    let safe = "  markdown\n\n[[aster:dock]]";
    assert_eq!(validate(safe.into(), DUMMY).unwrap(), safe);
}

/// Launch only in a disposable environment. The scripts have no host
/// commands available, and use shell builtins to check their anonymous pipes.
pub(super) fn script(home: &TempDir, body: &str) -> PathBuf {
    let path = home.path().join("test client");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

#[test]
#[ignore = "requires Bubblewrap and user namespaces"]
fn isolated_claude_text_and_binary_identity() {
    let dir = tempfile::tempdir().unwrap();
    let script = script(
        &dir,
        r#"
[ "$HOME" = /home/aster ] && [ "$PWD" = /work ]
[ -z "${CODEX_API_KEY:-}${DBUS_SESSION_BUS_ADDRESS:-}${WAYLAND_DISPLAY:-}" ]
case "$1" in
    --version) [ -z "${ANTHROPIC_API_KEY:-}" ]; echo '2.1.310 (Claude Code)'; exit ;;
    --help) [ -z "${ANTHROPIC_API_KEY:-}" ]
        echo '--bare --safe-mode --restricted --disable-slash-commands --no-session-persistence --tools --disallowedTools --strict-mcp-config --mcp-config --permission-mode --model --max-budget-usd --system-prompt --output-format --print'; exit ;;
    --print) [ "$ANTHROPIC_API_KEY" = test-only-value ] ;;
    *) exit 1 ;;
esac
case "$*" in *private-text*|*test-only-value*) exit 2 ;; esac
[ "$CLAUDE_CODE_MAX_RETRIES" = 0 ]
while [ "$#" -gt 0 ]; do
    case "$1" in
        --tools) [ -z "$2" ]; no_tools=yes ;;
        --max-turns) [ "$2" = 1 ]; one_turn=yes ;;
        --strict-mcp-config) strict=yes ;;
        --max-budget-usd) [ "$2" = 1 ]; limited=yes ;;
    esac
    shift
done
[ "$no_tools$one_turn$strict$limited" = yesyesyesyes ]
IFS= read -r input
[ "$input" = 'private-text $(false) * ; "literal"' ]
echo '{"type":"result","subtype":"success","is_error":false,"result":"reply"}'
"#,
    );
    let app = probe_at(Client::Claude, &script, &Cancellation::default()).unwrap();
    let prompt = "private-text $(false) * ; \"literal\"\n";
    let cancel = Cancellation::default();
    assert_eq!(execute(&app, prompt, &cancel, DUMMY).unwrap(), "reply");
    fs::rename(&script, dir.path().join("old")).unwrap();
    fs::copy(dir.path().join("old"), &script).unwrap();
    assert!(execute(&app, prompt, &cancel, DUMMY)
        .unwrap_err()
        .contains("changed"));
    // A changed wrapper is unsupported at discovery, probe and launch, even
    // if the previous executable at this path already passed review.
    fs::write(&script, b"#!/usr/bin/env node\n").unwrap();
    assert!(!process::supported_executable(&script).unwrap());
    assert!(probe_at(Client::Claude, &script, &cancel)
        .unwrap_err()
        .contains("standalone"));
    assert!(execute(&app, prompt, &cancel, DUMMY)
        .unwrap_err()
        .contains("standalone"));
}

const ACK: &str = r#"{"id":2,"result":{"thread":{"id":"T","ephemeral":true},"model":"test-model","isolatedDynamicTools":true,"cwd":"/work","modelProvider":"aster","approvalPolicy":"never","runtimeWorkspaceRoots":[],"instructionSources":[],"sandbox":{"type":"readOnly","networkAccess":false}}}"#;
const FINISH: &str = r#"{"method":"turn/completed","params":{"threadId":"T","turn":{"id":"R","status":"completed"}}}"#;

fn codex_script(dir: &TempDir, handshake: &str, finish: &str) -> PathBuf {
    script(
        dir,
        &format!(
            r#"
[ -z "${{ANTHROPIC_API_KEY:-}}" ]
if [ "$1" = --version ]; then echo 'codex-cli 0.180.0'; exit; fi
[ "$1" = app-server ] && [ "$3" = stdio:// ]
IFS= read -r init
echo '{{"id":1,"result":{{}}}}'
IFS= read -r initialized
IFS= read -r thread
case "$thread" in *'"dynamicTools":[]'*'"environments":[]'*'"isolatedDynamicTools":true'*) ;; *) exit 1 ;; esac
echo '{handshake}'
IFS= read -r turn
[ "$CODEX_API_KEY" = test-only-value ]
case "$turn" in *'"method":"turn/start"'*'the reviewed text'*) ;; *) exit 2 ;; esac
echo '{{"id":3,"result":{{"turn":{{"id":"R"}}}}}}'
echo '{{"method":"item/completed","params":{{"threadId":"T","turnId":"R","item":{{"type":"agentMessage","text":"final","phase":"final_answer"}}}}}}'
echo '{finish}'
"#
        ),
    )
}

#[test]
#[ignore = "requires Bubblewrap and user namespaces"]
fn isolated_codex_requires_explicit_ack_and_final_status() {
    let dir = tempfile::tempdir().unwrap();
    for ack in [
        ACK.replace("\"isolatedDynamicTools\":true,", ""),
        ACK.replace("\"networkAccess\":false", "\"networkAccess\":true"),
        ACK.replace(
            "\"instructionSources\":[]",
            "\"instructionSources\":[\"file\"]",
        ),
    ] {
        let path = codex_script(&dir, &ack, FINISH);
        assert!(probe_at(Client::Codex, &path, &Cancellation::default()).is_err());
    }
    for finish in [
        FINISH.into(),
        FINISH.replace("completed\"", "failed\""),
        FINISH.replace("\"id\":\"R\"", "\"id\":\"wrong\""),
        r#"{"id":4,"method":"item/commandExecution/requestApproval"}"#.into(),
    ] {
        let path = codex_script(&dir, ACK, &finish);
        let mut app = probe_at(Client::Codex, &path, &Cancellation::default()).unwrap();
        let run =
            |app: &Installation| execute(app, "the reviewed text", &Cancellation::default(), DUMMY);
        if finish == FINISH {
            assert_eq!(run(&app).unwrap(), "final");
            app.model = "unavailable".into();
            assert!(run(&app).unwrap_err().contains("different model"));
        } else {
            assert!(run(&app).is_err());
        }
    }
}

/// Run explicitly with ASTER_TEST_INSTALLED_CLIENTS=1. The general Wayland
/// harness also lists ignored tests and intentionally has no host clients.
#[test]
#[ignore = "opt in to installed Codex and Claude discovery only"]
fn installed_clients_probe() {
    if env::var("ASTER_TEST_INSTALLED_CLIENTS").as_deref() != Ok("1") {
        eprintln!("Skipping installed clients. Set ASTER_TEST_INSTALLED_CLIENTS=1 to opt in.");
        return;
    }
    for client in [Client::Codex, Client::Claude] {
        let app = probe(client, &Cancellation::default()).unwrap();
        println!("{} {} · {}", client.label(), app.version, app.model);
    }
    if let Some(zip) = env::var_os("ASTER_TEST_GEMINI_BUNDLE") {
        let app = probe_at(
            Client::Gemini,
            &PathBuf::from(zip),
            &Cancellation::default(),
        )
        .unwrap();
        println!("{} {} · {}", app.client.label(), app.version, app.model);

        // A plausible file length is only an early rejection test. The
        // bootstrap must also reject a replacement with the same length.
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("replacement.zip");
        fs::File::create(&bad)
            .unwrap()
            .set_len(gemini::ZIP_BYTES)
            .unwrap();
        assert!(probe_at(Client::Gemini, &bad, &Cancellation::default()).is_err());
    }
}

#[test]
fn prompt_validation_precedes_client_launch() {
    for client in Client::ALL {
        assert!(preflight(client, "   ").is_err());
        assert!(preflight(client, "x\0y").is_err());
        assert!(preflight(client, &"x".repeat(65537)).is_err());
        assert!(preflight(client, "Review this sentence.").is_ok());
    }
    assert!(preflight(Client::Gemini, "Read @file").is_err());
    assert!(preflight(Client::Codex, "Read @file").is_ok());
}
