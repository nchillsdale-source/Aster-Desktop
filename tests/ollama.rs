//! Optional, explicit test against a model already installed by the developer.
//! No desktop content is attached. Force the test model to unload immediately.
//! Do not run while the same model is in use by another client.
#[path = "../src/assistant/ollama.rs"]
mod ollama;

use serde_json::Value;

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
        include_str!("../docs/aster-guide.md").into(),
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
