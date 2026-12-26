"""A disposable Ollama-shaped server for the private Wayland test only.

The UI and curl use the production request path. This fixture has no model,
credentials or external endpoints. All exchanges live inside /case/fixture,
never in the visible screenshot output or a user profile.
"""
import itertools
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import time

ROOT = Path("/case/fixture/model")
CHAT = itertools.count(1)
TAGS = itertools.count(1)
STATUS = itertools.count(1)
REPLY = """## Check the empty input

The iterator returns **zero** when there are no even values.

1. Test a slice with an odd number.
2. Check that an empty slice also returns zero.

```rust
assert_eq!(sum_even(&[]), 0);
assert_eq!(sum_even(&[1, 3]), 0);
```"""
DOCK = """Open **Taskbar & Dock** with Ctrl+Alt+P, then choose **Dock** under Appearance.

[[aster:dock]]"""


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, body):
        data = json.dumps(body).encode()
        try:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            # Pressing Stop or disabling discovery closes the curl pipe.
            pass

    def do_GET(self):
        if self.path == "/api/ps":
            # Status requests never submit text or cause model discovery.
            n = next(STATUS)
            (ROOT / f"status-{n}").touch()
            deadline = time.monotonic() + 8
            while (ROOT / f"pause-status-{n}").exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            gib = 1024 ** 3
            loaded = [
                {"name": "sample-local:latest", "size": 8 * gib,
                 "size_vram": 6 * gib, "context_length": 8192},
                {"name": "small-code:3b", "size": 2 * gib,
                 "size_vram": 0, "context_length": 4096},
                {"name": "remote-only", "remote_host": "https://example.invalid"},
            ]
            self.respond({"models": [] if (ROOT / "empty-status").exists() else loaded})
            return
        assert self.path == "/api/tags"
        (ROOT / f"tags-{next(TAGS)}").touch()
        self.respond({"models": [{"name": "sample-local:latest"},
                                 {"name": "filtered-cloud"}]})

    def do_POST(self):
        assert self.path == "/api/chat"
        n = next(CHAT)
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        # Even a long reply must not evict the system guide or the input
        # that was reviewed. Check both steps on the actual HTTP request.
        assert body["truncate"] is False and body["shift"] is False
        # Rename after writing so the GUI test can use existence as a barrier.
        path = ROOT / f"chat-{n}.tmp"
        path.write_text(json.dumps(body))
        path.rename(path.with_suffix(".json"))
        deadline = time.monotonic() + 35
        while (ROOT / f"pause-{n}").exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        prompt = body["messages"][-1]["content"]
        answer = DOCK if "switch to the Dock" in prompt else REPLY
        self.respond({"done": True, "done_reason": "stop", "model": body["model"],
                      "eval_count": 64, "eval_duration": 2_000_000_000,
                      "message": {"role": "assistant", "content": answer}})


if __name__ == "__main__":
    if (os.environ.get("HOME") != "/case/fixture/home"
            or os.environ.get("XDG_RUNTIME_DIR") != "/case/fixture/runtime"
            or os.environ.get("ASTER_TEST_OUTPUT") != "/case/results"):
        raise SystemExit("Run this fixture only from scripts/test-wayland.")
    ROOT.mkdir(mode=0o700)
    with ThreadingHTTPServer(("127.0.0.1", 11434), Fixture) as server:
        (ROOT / "ready").touch()
        server.serve_forever()
