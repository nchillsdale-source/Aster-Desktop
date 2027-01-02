//! The transport check builds arguments offline. The ignored chat test
//! requires an explicit opt-in and a model installed by the developer.
//! No desktop content is attached. Force the test model to unload immediately.
//! Do not run while the same model is in use by another client.
#[path = "../src/assistant/ollama.rs"]
mod ollama;
#[path = "../src/text.rs"]
mod text;

use serde_json::Value;

#[test]
fn running_models_is_a_bounded_loopback_get_without_a_prompt() {
    // Examine the same arguments used by the live monitor. This test
    // never starts curl, even if Ollama is running on the developer's PC.
    assert_eq!(
        ollama::Query::Running.arguments(),
        [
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
            "4",
            "http://127.0.0.1:11434/api/ps",
        ]
    );
}

fn perform(request: Option<Value>) -> Value {
    use std::{cell::RefCell, rc::Rc};
    let event_loop = glib::MainLoop::new(None, false);
    let reply = Rc::new(RefCell::new(None));
    let result = reply.clone();
    let stop = event_loop.clone();
    let _task = ollama::request(request, move |message| {
        result.replace(Some(message));
        stop.quit();
    })
    .unwrap();
    event_loop.run();
    reply.take().unwrap().unwrap()
}

#[test]
#[ignore = "explicitly opt in with ASTER_TEST_MODEL, requires a running local Ollama"]
fn local_chat() {
    let model = std::env::var("ASTER_TEST_MODEL").expect("Choose a locally installed test model");
    let names = ollama::models(&perform(None)).unwrap();
    assert!(names.contains(&model));
    let mut body = ollama::question(
        ollama::ContextWindow::default().guide().into(),
        &model,
        ollama::ContextWindow::default(),
        &[],
        "Which keyboard shortcut opens Agent Center in Aster? Reply with only the shortcut.",
    );
    body["keep_alive"] = 0.into();
    body["options"]["num_predict"] = 96.into();
    body["options"]["temperature"] = 0.into();
    // Exercise the same input budget as a new workspace. Only limit the
    // output and retention to keep this opt-in check inexpensive.
    assert_eq!(body["options"]["num_ctx"], 8192);
    assert_eq!(body["truncate"], false);
    assert_eq!(body["shift"], false);
    let answer = ollama::answer(&perform(Some(body))).unwrap();
    let reply = ollama::Message::reply(&answer);
    assert_eq!(reply.role, "assistant");
    assert!(
        reply
            .content
            .to_lowercase()
            .replace(' ', "")
            .contains("ctrl+alt+a"),
        "The local model did not recall the Agent Center shortcut"
    );
}
