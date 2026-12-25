# Clipboard and recycle bin

These controls appear in Aster’s own tray. They leave the Plasma panel and its settings alone.

Clipboard history and the recycle bin are shared across [project workspaces](workspaces.md). Switching projects leaves the tray intact. [Agent Center](agents.md) and [Local MCP](mcp-clients.md) cannot browse clipboard history.

## Clipboard

Click the clipboard icon or press **Ctrl+Shift+V** while Aster has focus. In the terminal drawer that shortcut pastes into the terminal. Use the tray icon there to browse history.

- Type to narrow the list. Click a result or press **Enter** to copy the first match and close the popup. Paste in the destination application as usual.
- Use **×** beside one item to forget it. The clear button removes the entire Aster history. The current system clipboard and Klipper history are independent.
- Pause collection before handling sensitive data. Resume with the play button. Pausing leaves existing entries intact. Only this preference is saved in `$XDG_CONFIG_HOME/aster-desktop/tray.json`, normally `~/.config/aster-desktop/tray.json`.
- On KDE, **Plasma history** asks [Klipper](https://github.com/KDE/plasma-workspace/blob/master/klipper/klipper.h) to show its own menu. This helps with copies made while Aster lacked focus. The button never downloads, edits or clears the Klipper database.

Aster receives ordinary clipboard offers from GTK while the Wayland compositor makes them available. Switching back from another application can expose just the most recent copy. Aster does not watch mouse selections, poll another process or request privileged clipboard access. An isolated nested compositor may have a different clipboard from its parent desktop.

The session history holds up to 24 distinct entries and 4 MiB of payloads. Text and file lists have a 256 KiB limit each. PNG images have a 2 MiB limit each. Oversized entries are skipped. GTK may use additional memory during a transfer. The preview folds text into a single line while recall preserves indentation and newlines. File lists preserve their URIs and omit cut instructions, so a later paste requests a copy. PNGs stay compressed and use an image icon in the list.

Aster skips offers with recognized password-manager or sensitivity hints. Any unmarked text, including API keys, could still enter memory. Aster’s history is never written to a file, logged or sent to a model. Other clipboard managers on the desktop maintain their own storage policies.

## Recycle bin

Click the bin icon to see up to 12 recent items from the home volume. The full or empty indicator reflects that volume. **Open bin** opens the file manager for the complete view, including other mounted volumes supported by the host. On KDE this uses `kioclient exec trash:/`. Aster falls back to the default GIO handler for `trash:///` if necessary.

Use the curved arrow beside an item to see its original location. Choose **Cancel** to leave the item in place, or **Restore** to ask KDE’s `ktrash6` helper to recover it. Aster first checks that the entry still matches the preview, the parent directory exists and no file or dangling symlink occupies the destination. KDE applies its own [restore checks](https://github.com/KDE/kio/blob/master/src/kioworkers/trash/kio_trash.cpp). Use the file manager if the name is occupied, the helper is unavailable or metadata is incomplete. Aster offers no permanent deletion or empty-bin operation.

The file monitor listens for changes in `$XDG_DATA_HOME/Trash/files`, normally `~/.local/share/Trash/files`. A manual refresh and every opening also update the list. A background task counts directory entries and keeps the newest metadata records. It reads no trashed file contents and never walks deleted directories.

## Source map

| Location | Responsibility |
| --- | --- |
| `src/tray.rs` | Tray services and shared popup layout |
| `src/tray/clipboard.rs` | Asynchronous selection handling, search, recall and pause |
| `src/tray/clipboard/history.rs` | Limits, de-duplication and display text |
| `src/tray/trash.rs` | Change notifications, preview, confirmation and helper calls |
| `src/tray/trash/files.rs` | Home trash parsing, entry identity and restore validation |
| `assets/tray.css` | Scoped popup styling |
| `src/tray/integration.rs` | Native GTK, Wayland clipboard and KDE restore fixture |

Run the isolated unit tests with `./dev cargo test --locked --bin aster-desktop tray::`. The real clipboard test is deliberately ignored in normal Cargo runs.

## Wayland test harness

Use the project’s private harness from the repository root. These commands run the tray integration alone or all of the graphical tests.

```bash
scripts/test-wayland tray
scripts/test-wayland --cosmic tray
scripts/test-wayland
scripts/test-wayland --cosmic
```

The last optional argument accepts a Rust test name or substring. A filter matching no ignored tests fails explicitly. The harness builds the test executable on the host with Cargo’s locked dependencies, then starts a disposable Bubblewrap environment. It creates a 1600 × 1000 virtual KWin output, private D-Bus, clipboard, home, configuration and runtime directories. The real Plasma socket, home, GPU and physical input devices are absent. Only `results/wayland/` is mounted writable from the project. Each test runs in its own process.

On Fedora the test tools come from `bubblewrap`, `kwin`, `dbus-daemon`, `gcc`, `pkgconf-pkg-config`, `wayland-devel`, `jq`, `wl-clipboard`, `kf6-kio-core`, `mesa-libEGL` and `mesa-dri-drivers`. The host must allow user namespaces. KWin can allocate software framebuffers through `/dev/udmabuf` when accessible. Without that device the script warns and uses a dummy render node for client-side captures. These tests do not measure hardware acceleration or monitor compatibility.

The `--cosmic` mode starts `cosmic-comp` with the winit backend and XWayland disabled inside that KWin session. It prefers the compositor and GTK Layer Shell library under `build/cosmic/usr/` and can use system copies instead. Bare COSMIC may report missing optional services such as the journal, system bus or direct DRM rendering in this isolated environment.

`tests/wayland/pulse.c` sends a fixed Shift tap to the private KWin socket. Clipboard writes need a recent Wayland input serial, which emitting a GTK signal alone does not provide. A single connection stays attached through the session so the nested compositor sees a stable virtual input device. The [upstream test protocol and license](../tests/wayland/vendor/README.md) are only used to build this test fixture.

The tray check uses synthetic text, a file list and an image. It checks recall, search, sensitive hints, pause, clear, icon updates, cancellation and restoration of a disposable file. Inspect `results/wayland/tray-kwin.png` or `results/wayland/tray-cosmic.png` for the two popups rendered side by side. The normal UI opens one popup at a time.
