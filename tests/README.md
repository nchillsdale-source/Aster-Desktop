# Integration tests

[Project overview](../README.md) · [Verification commands](../docs/development.md#verification) · [Wayland harness](../docs/tray.md#wayland-test-harness)

The [Rust modules](../src/README.md) contain the unit tests and graphical assertions. This folder supplies an optional live-model check and the private compositor fixtures used by [`scripts/test-wayland`](../scripts/test-wayland).

| File | Purpose |
| --- | --- |
| [`ollama.rs`](ollama.rs) | Send a fixed test question to an explicitly selected, already installed local model. Ordinary test runs skip it. |
| [`wayland/session.sh`](wayland/session.sh) | Start a virtual KWin display, optionally nest COSMIC, and run each graphical case in a fresh process. |
| [`wayland/release.sh`](wayland/release.sh) | Exercise the release binary and launch scripts with real input in a disposable account environment. Record memory and idle CPU samples. |
| [`wayland/other.py`](wayland/other.py) | Open an independent GTK client to check shortcuts while another application has focus. |
| [`wayland/pulse.c`](wayland/pulse.c) | Issue a fixed sequence of pointer and keyboard events through the isolated KWin fixture. |
| [`wayland/vendor/fake-input.xml`](wayland/vendor/fake-input.xml) | Define the Wayland messages used to generate the test client's input bindings. |
| [`wayland/vendor/README.md`](wayland/vendor/README.md) | Record the protocol's upstream source, attribution and use in the test harness. |
| [`wayland/vendor/LGPL-2.1-or-later.txt`](wayland/vendor/LGPL-2.1-or-later.txt) | Preserve the upstream license for the test protocol. |

Use the test launcher for graphical checks. The helper scripts expect the temporary home directory, D-Bus session and virtual display that it creates.
