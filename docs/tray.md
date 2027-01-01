# System tray

Aster’s tray is shared across [project workspaces](workspaces.md). Drag a button onto another tray button to reorder it. **Aster Settings → Taskbar & Dock → Items** controls which buttons appear. Hiding a button leaves its service running. Click the clock for the [calendar](calendar.md).

The monitor icon and the bell open separate panels. You can show, hide and reorder them independently. Hiding a button leaves its keyboard shortcuts available.

## Notifications

Click the bell or press **Ctrl+Alt+N**. The inbox opens with keyboard focus on **Close**. It grows as messages arrive and shrinks as you dismiss them. Long histories scroll beneath the controls. Opening System Monitor leaves the unread count intact.

- Banners appear on the right, above a bottom taskbar or Dock and below a top one. They leave space for the panel to reappear when it is hidden.
- **Notifications** marks messages read while the inbox is open. Use **×** to dismiss one or **Clear All** to empty the inbox. Aster keeps up to 32 messages in memory for this session. Transient messages disappear on expiry.
- **Do Not Disturb** silences Aster banners and calendar sounds for this session. Messages still arrive. Open the clock to snooze or dismiss a reminder. Clearing a notification leaves the reminder itself alone.
- Calendar notices work in both modes. In the ordinary `./run` preview Plasma handles application notifications independently. In `./run --nested`, Aster accepts app messages on the private session bus when the notification service name is free. It never replaces another owner or imports Plasma history.
- Treat app names and messages as untrusted text. Aster omits images and app actions. Banners take no input and are suppressed while an Aster popup is open.

## System Monitor

Click the monitor icon or open **Aster Settings → System → System Monitor**. You can search Settings for **system info**, **GPU memory use**, **temperature** or **task manager**. Focus a tab and use **Left** or **Right** to move between **Overview**, **Tasks**, **History** and **Diagnostics**. **Home** and **End** select the first and last tabs. The tray overview also has shortcuts to Network, Bluetooth, Sound, Power and Screen Sharing.

### Overview

Use **Refresh** for a new snapshot. Aster samples processor use over a short interval and shows RAM, free space on `/`, local network link status and available power information. It reads local counters on demand. Opening the panel makes no internet probe.

Aster displays GPU names, load, used and total video memory, and CPU and GPU temperatures when the driver supplies them. Available fields vary by device. Shared graphics memory may have no separate VRAM counter. Values come from local Linux device and sensor files and, on supported NVIDIA systems, a time-limited `nvidia-smi` query. An AMD **Tctl** value is a control temperature and may differ from the die temperature. Missing readings remain unavailable.

### Tasks

Search by task name or PID. Select a column heading to sort by name, PID, CPU or memory. Press **Enter** in the search field to select the exact PID when present, or the first match. The list samples your processes on opening and on **Refresh**. It scans up to 4,096 process entries and marks a partial list. A reading of 100% CPU represents one logical processor. Resident memory can include pages shared with other processes.

If you came from a [performance report](system-diagnostics.md), select **Refresh** and verify the current name and PID. The report records a past sample.

A full Aster login allows **End Task…** for eligible tasks owned by your account. Preview sessions are read-only. Aster protects its own session and requires a verifiable process identity. If session protection cannot be verified, the list remains available in read-only mode.

Save your work first. Select a task, choose **End Task…** and check both the name and the PID. **Cancel** starts focused. **Escape** or switching away cancels the pending confirmation. Confirming **End Task** asks that process to exit with `SIGTERM`. An app can lose unsaved work or ignore the signal. Aster rechecks the process and uses its kernel handle to avoid targeting a reused PID. Use **Refresh** to check again.

### Memory and sound

Choose **App Mixer** in System Monitor’s **Overview** to open [Sound Settings](devices.md#app-mixer). Adjust one app’s volume, mute its playback or move it to another output.

**Memory by App** groups resident RAM by short Linux process name. Ollama is highlighted when detected. The initial five groups expand with **Show More**, up to 64 groups from the first 4,096 visible processes. Aster reads process names and resident counts without inspecting command lines or environment variables. Shared pages can count more than once, similar names can merge and GPU memory is excluded. Bars compare groups with the largest group.

**Shared Output → Load Controls** queries the desktop’s default audio output through a local `pactl` or `wpctl` connection when available. Move the slider and press **Set** to apply 0–100% equally to all channels. **Mute** and **Unmute** take effect immediately. **These changes can affect Plasma and other apps even in nested mode.**

Aster checks the default output, level and mute state again before sending a change to that device. If any of them changed, reload the controls and review the current settings. Closing the tray cancels pending local work. The audio service may already have accepted a change.

### History and diagnostics

Use [History](system-history.md) to compare CPU, memory and available graphics and temperature readings over one, five, fifteen or sixty minutes. Sampling pauses when the last History view closes unless you opt into background recording for this session.

Start a [performance check](system-diagnostics.md) in **Diagnostics**, switch to the slow app and repeat the action. Return after ten seconds to compare frame draws, interface delays and the busiest processes. The result stays in memory until cleared, replaced or the shell exits.

## Clipboard

Click the clipboard icon or press **Ctrl+Shift+V** while Aster has focus. In the terminal drawer that shortcut pastes into the terminal. Use the tray icon there to browse history.

- Type to narrow the list. Click a result or press **Enter** to copy the first match and close the popup. Paste in the destination application as usual.
- Use **Tab** to move to a specific result or its remove button. A new copy leaves focus on the same item. Removing the focused item returns you to the search field.
- Use **×** beside one item to forget it. The clear button removes the entire Aster history. The current system clipboard and Klipper history are independent.
- Pause before handling sensitive data. Resume with the play button. **Settings → Apps & Tools → Clipboard & Trash → Keep Clipboard History** stays in sync with the tray, even when Settings is already open. Pausing leaves existing entries intact. Only the preference is saved in `tray.json` in the [profile root](usage.md#files-and-limitations).
- On KDE, **Plasma History** asks [Klipper](https://github.com/KDE/plasma-workspace/blob/master/klipper/klipper.h) to show its own menu. This helps with copies made while Aster lacked focus. The button never downloads, edits or clears the Klipper database.

Long clipboard previews can be shortened, and invisible control characters can appear as spaces. Selecting a result copies the original entry.

Aster receives ordinary clipboard offers from GTK while the Wayland compositor makes them available. Switching back from another application can expose just the most recent copy. Aster does not watch mouse selections, poll another process or request privileged clipboard access. An isolated nested compositor may have a different clipboard from its parent desktop.

The session history holds up to 24 distinct entries and 4 MiB of payloads. Text and file lists have a 256 KiB limit each. PNG images have a 2 MiB limit each. Oversized entries are skipped. GTK may use additional memory during a transfer. The preview folds text into a single line while recall preserves indentation and newlines. File lists preserve their URIs and omit cut instructions, so a later paste requests a copy. PNGs stay compressed and use an image icon in the list.

Aster skips offers with recognized password-manager or sensitivity hints. Unmarked secrets can still enter memory. Aster never writes its history to a file, logs it or sends it to a model. [Agent Center](agents.md) and [Local MCP](mcp-clients.md) cannot browse it. Other clipboard managers maintain their own storage policies.

## Recycle Bin

Click or right-click the bin icon to see up to 12 recent items from the home volume. With the icon focused, press **Shift+F10** or the **Menu** key. The full or empty indicator reflects that volume. **Open Bin** opens [Lumen’s Recycle Bin](lumen.md) directly, including when a different file manager is the default. The tray and Lumen both show the home volume. For other volumes use a file manager with multi-volume Trash support.

Use the curved arrow beside an item to see its original location. Choose **Cancel** to leave the item in place, or **Restore** to ask KDE’s `ktrash6` helper to recover it. Aster first checks that the entry still matches the preview, the parent directory exists and no file or dangling symlink occupies the destination. KDE applies its own [restore checks](https://github.com/KDE/kio/blob/master/src/kioworkers/trash/kio_trash.cpp). Resolve name conflicts before restoring. If the helper is missing or metadata is incomplete, try a file manager with its own recovery tools.

### Empty the home bin

Choose **Empty Recycle Bin…** in the tray or at the bottom right of Lumen’s Recycle Bin. If you hide the tray icon, search Settings for **empty recycle bin** and choose **Clipboard & Trash → Manage Bin**.

Check the count before confirming. The action permanently removes **all items in the home drive’s Recycle Bin**, including hidden items and the contents of folders. The count includes items beyond the tray preview, current page and search results. Each top-level folder counts once. **Cancel** is the default. Emptying the bin requires no KDE helper. Other drives keep their own trash.

Aster checks the complete list before showing a count. A review can include up to 50,000 top-level items and 8 MiB of combined filename bytes. If either limit is exceeded, Aster stops without offering a partial deletion.

Lumen and the tray coordinate restores and emptying across Aster windows and processes. If the bin is busy, let that operation finish, then review again. The confirmation screen itself holds no lock. Other file managers can still change the bin.

If the list changes during review, check the refreshed bin and start again. New top-level items that arrive during deletion stay in the bin. Aster removes the contents of approved folders as it finds them, so avoid editing or restoring those folders while it runs. A changed or inaccessible item can remain after other items have been removed. Check any warning before retrying. Stopping an operation cannot bring back items already removed.

### How the preview works

The file monitor listens for changes in `$XDG_DATA_HOME/Trash/files`, normally `~/.local/share/Trash/files`. A manual refresh and every opening also update the list. One background scan at a time counts directory entries and keeps the newest metadata records. Changes during a scan trigger one follow-up scan. Incoming updates leave an open restore confirmation in place. **Cancel** removes the Restore button immediately. The tray preview reads metadata only. After confirmation, Aster handles the [home trash](https://specifications.freedesktop.org/trash/latest/) in a background worker. It checks the reviewed names and identities again, removes links without following them, leaves mounted directories alone, and removes a matching restore record only after removing the item. Directory traversal uses Linux [openat2](https://man7.org/linux/man-pages/man2/openat2.2.html). If it is unavailable, Aster leaves the bin alone.

## Source map

| Location | Responsibility |
| --- | --- |
| `src/tray.rs` | Tray services and shared popup layout |
| `src/shell/status.rs` | Inbox selection, device tab and temporary banners |
| `src/tray/notifications.rs` and `notifications/` | Session inbox, reminders and nested D-Bus service |
| `src/tray/system.rs` and `system/` | Snapshots, tasks, history, performance checks and optional audio controls |
| `src/devices/audio.rs` and `audio/quick.rs` | Shared audio worker and default output checks |
| `src/tray/clipboard.rs` | Asynchronous selection handling, search, recall and pause |
| `src/tray/clipboard/history.rs` | Limits, de-duplication and display text |
| `src/tray/trash.rs` | Change notifications, preview, confirmation and helper calls |
| `src/tray/trash/files.rs` | Home trash parsing, entry identity and restore validation |
| `src/tray/trash/empty.rs` | Shared home-bin review, identity checks and confirmed removal |
| `src/tray/trash/empty/tests.rs` | Temporary bins, moved folders, hard links and stale confirmations |
| `assets/tray.css` | Scoped popup styling |
| `src/tray/integration.rs` | Native GTK, Wayland clipboard and KDE restore fixture |

Run the isolated unit tests with `./dev cargo test --locked --bin aster-desktop tray::`. The real clipboard test is deliberately ignored in normal Cargo runs.

## Wayland test harness

Use the private harness from the repository root.

```bash
scripts/test-wayland tray::
scripts/test-wayland --nested tray::
scripts/test-wayland --nested notifications
```

The first two commands run filtered tests in a disposable Bubblewrap environment with a 1600 × 1000 virtual KWin output, private D-Bus, clipboard, home and runtime directories. The host Plasma socket, home and physical input devices are absent. Only `results/wayland/` is mounted writable from the project. Omit the filter to run the full graphical suite. The final command checks nested app notifications and needs Python GObject bindings and the screenshot tools listed in `scripts/test-wayland`.

On Fedora the test tools come from `bubblewrap`, `kwin`, `dbus-daemon`, `gcc`, `pkgconf-pkg-config`, `wayland-devel`, `jq`, `wl-clipboard`, `kf6-kio-core`, `mesa-libEGL` and `mesa-dri-drivers`. The host must allow user namespaces. KWin can allocate software framebuffers through `/dev/udmabuf` when accessible. Without that device the script warns and uses a dummy render node for client-side captures. These tests do not measure hardware acceleration or monitor compatibility.

The `--nested` tests start `dist/aster-comp` with the winit backend inside that KWin session. The regular checks use native Wayland. The startup suite also exercises optional XWayland. Tests can use an installed `aster-comp` and the system GTK Layer Shell library or the local library under `build/cosmic/usr/`. The isolated compositor may report missing optional services such as the journal, system bus or direct DRM rendering in this isolated environment.

`tests/wayland/pulse.c` sends synthetic input to the private KWin socket. Clipboard writes need a recent Wayland input serial, which emitting a GTK signal alone does not provide. The [upstream test protocol and license](../tests/wayland/vendor/README.md) apply to this fixture.

The tray check uses synthetic text, a file list and an image. It checks recall, search, sensitive hints, pause, clear, icon updates, cancellation and restoration of a disposable file. It also checks emptying a bin larger than the preview and preserving an item edited during confirmation. Inspect `results/wayland/tray-kwin.png` or `results/wayland/tray-cosmic.png` for the two popups rendered side by side. The normal UI opens one popup at a time.
