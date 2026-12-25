# Using Aster Desktop

[Back to the overview](../README.md) · [Build from source](development.md#run-and-rebuild) · [Screenshot gallery](preview.md)

After building Aster and setting up COSMIC, run this command from the project root to start the nested desktop.

```bash
./run --cosmic
```

For a clickable launcher, run `scripts/launchers` from the project root. Open **Aster Desktop (COSMIC)** in Dolphin and choose **Execute** if asked. Both shortcuts stay in the project folder.

| Mode | What you get |
| --- | --- |
| **Aster Desktop (COSMIC)** · `./run --cosmic` | A Wayland compositor in a window, with its own taskbar, running apps, window switching, minimize/restore, overlap detection and private shortcuts. |
| **Aster Desktop** · `./run` | A lighter Wayland window on Plasma. Applications open in KDE. Pins work here, and the panel responds to the embedded terminal. Aster does not inspect the host's other windows. Press **F11** to go fullscreen. |

Maximize the outer COSMIC window for more room. **Save work in any nested apps before quitting.** The power icon closes Aster and its private compositor. Closing the outer window directly can end apps and terminals without a prompt. The two modes have separate preferences.

![Aster desktop with the full-width bar](media/taskbar.png)

## Make it yours

- **Taskbar** — Right-click an empty part of the bar, click the sliders or press **Ctrl+Alt+P**. Choose **Taskbar** or **Dock**. In **Behavior**, select **Auto-hide** or **Hide when covered**, then move to the configured edge to bring it back. Each layout remembers its own look. [All settings](taskbar.md)
- **Start** — Click the Aster symbol. Pin apps to the bar, drag to reorder them, or click a star for Favorites. Right-click the Aster symbol to change the grid, density, accent, search position and launch behavior. [Start and Quick Launch](launcher.md)
- **Widgets** — Right-click blank wallpaper to open the library. Try **Create widget**, give it a name, and insert `{cpu}`, `{ram}` or `{time}`. Check **Save a reusable template**. Drag a widget by its header or clock face. The canvas contains no desktop icons. [Widget guide](widgets.md) · [Examples](../examples/templates.json)
- **Wallpaper** — Choose **Widgets → Change wallpaper → Northlight** or import an animated SVG with **Choose SVG…**. Try **Sync** and **Smooth motion between frames**. The live fps counter appears next to **Animated SVG**. [Playback and authoring](wallpapers.md)
- **Terminal** — Press **F12** or click Terminal. Use the gear for position, dimensions, background opacity, font and point size. Use **Ctrl+Shift+T** for a tab. Hiding the terminal keeps shells running. [Terminal controls](terminal.md)
- **Tray** — Calendar opens next to the clock. Hover labels stay above the calendar and other Aster popups. The clipboard offers searchable session history for text, file lists and small PNGs. Use Pause before copying secrets. The recycle bin previews the home volume, with **Open bin** for the full view and a confirmation before restoring an item. [Tray and privacy](tray.md)

![The same desktop with a floating Dock](media/dock.png)

## Shortcuts

| Action | Keys |
| --- | --- |
| Search installed applications | **Super+A** or **Ctrl+Space**, then type, use the arrows and press **Enter** |
| Toggle the terminal | **F12** or **Ctrl + backtick** |
| Open taskbar settings | **Ctrl+Alt+P** |
| Toggle widgets | **Ctrl+Shift+W** |
| Open clipboard history | **Ctrl+Shift+V** |
| Open the assistant | **Ctrl+Shift+I** |
| Close the active popup | **Escape** |
| Toggle focused shortcut capture | **Ctrl+Alt+K** |

In COSMIC, **Super+A** and **F12** are bound inside the nested session even when one of its apps has focus. The other shortcuts are local to Aster. In a focused terminal, **Ctrl+Shift+W** closes a tab and **Ctrl+Shift+V** pastes.

Plasma or Yakuake can intercept **Super+A** or **F12** before the preview receives them. The alternate keys work when Aster has focus. In the normal KDE window, the keyboard icon also offers focused shortcut capture if the compositor permits it. Capture affects all compositor shortcuts while focused. The inner compositor cannot overrule bindings on the outer KDE window.

A running Plasma preview also accepts `./run --launcher`, `./run --terminal`, `./run --widgets`, `./run --assistant` and `./run --taskbar`. These commands can be bound in KDE if you want a system-wide shortcut. The project installs no such bindings.

## Local AI

The assistant is optional. Install curl on Fedora with `sudo dnf install curl` if `/usr/bin/curl` is missing, then follow the [Ollama Linux guide](https://docs.ollama.com/linux). If the service is not already running, start it in a separate terminal with `ollama serve`. Run `ollama list` to see installed models. If the list is empty, choose a local model that fits your machine and run `ollama pull MODEL`, replacing `MODEL` with its name. A model download can take several gigabytes. [Ollama CLI reference](https://docs.ollama.com/cli)

Press **Ctrl+Shift+I** or click **Assistant**. Drag the left edge, bottom edge or lower-left corner to resize the sidebar. The square button expands or restores it. Aster remembers the size without saving your chat.

Replies use headings, lists, tables, emphasis and selectable code. **Copy code** copies a single block. The copy button beside **Assistant** copies the entire reply as Markdown. Long replies open at their heading. [See the formatted test reply](media/assistant.png)

The assistant talks to a running Ollama service at `127.0.0.1:11434`. Open the sidebar, choose an installed model, type a question and press **Enter**. **Shift+Enter** inserts a newline. Use Stop to cancel or Clear to forget the conversation. The rest of Aster works without Ollama.

Aster lists models only when the assistant is opened. It never downloads a model, runs generated commands or automatically attaches clipboard, files, terminal output, notes or screenshots. Only your submitted conversation goes to the configured local service. Aster filters known remote aliases, but actual inference and logging depend on that service. Conversation history stays in Aster's memory for up to eight exchanges. Raw HTML, links and images are inert. Unusually large or complex responses fall back to selectable plain text.

## Files and limitations

The normal profile lives under `~/.config/aster-desktop/` and the COSMIC profile under `~/.config/aster-desktop/nested/aster-desktop/`. Both respect `XDG_CONFIG_HOME`. Notes, templates and preferences are unencrypted JSON. An imported wallpaper is stored as a local SVG copy. Back up these folders before moving machines.

The nested desktop uses one virtual display, a private Wayland socket and its own D-Bus session. Applications still run as your Linux user with access to your normal files. XWayland is off. An X11-only program or one that insists on reusing its existing host process may not open inside COSMIC. Clipboard history is limited to what the compositor offers Aster. This prototype does not install a login session or replace Plasma.

For a fresh checkout, build with `scripts/build`, obtain the optional COSMIC dependencies with `scripts/fetch-cosmic` on Fedora and regenerate local launcher paths with `scripts/launchers`. See the [developer guide](development.md) for requirements, verification commands and architecture.
