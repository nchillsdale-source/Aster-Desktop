# Aster Desktop guides and media

[Back to the project overview](../README.md)

Start with the everyday controls or watch the recorded tours. The screenshot links below open the original captures from disposable Wayland sessions.

## Getting started

| File | What it covers |
| --- | --- |
| [`usage.md`](usage.md) | Run Aster in Plasma or nested COSMIC, learn shortcuts and connect a local Ollama model. |
| [`preview.md`](preview.md) | Follow both tours by timestamp and explore the screenshot gallery. |
| [`development.md`](development.md) | Build the shell, locate its Rust modules and run isolated Wayland tests. |

## Projects and AI

| File | What it covers |
| --- | --- |
| [`workspaces.md`](workspaces.md) | Link project folders, switch profiles, manage access and restore archived workspaces. |
| [`agents.md`](agents.md) | Review a Rust function, queue work and reuse results in Agent Center. |
| [`agent-context.md`](agent-context.md) | Understand file selection, size limits, exclusions and snapshot safety. |
| [`aster-guide.md`](aster-guide.md) | Read the operating instructions embedded in Assistant, Agent Center and the MCP server. |
| [`mcp-clients.md`](mcp-clients.md) | Configure a local stdio client, check access and review each desktop action. |
| [`client-integrations.md`](client-integrations.md) | Compare proposed future ways for the AI widget to hand work to another client. |

## Phase 2 screenshots and video

| File | What it shows |
| --- | --- |
| [`media/phase-2-tour.mp4`](media/phase-2-tour.mp4) | A 39-second tour at 1280 × 800 and 30 fps, from selecting a folder to approving a local MCP request. |
| [`media/workspaces.png`](media/workspaces.png) | Current, available and archived project folders in the workspace picker. |
| [`media/project-folder.png`](media/project-folder.png) | Selecting a project folder with the full path visible beneath the list. |
| [`media/workspace-settings.png`](media/workspace-settings.png) | Per-project access to file previews, local AI and saved history. |
| [`media/agents.png`](media/agents.png) | A new Reviewer task and local model selector. |
| [`media/agent-overview.png`](media/agent-overview.png) | A Rust project's layout inferred from names and metadata. |
| [`media/agent-review.png`](media/agent-review.png) | The exact prompt and source code awaiting approval. |
| [`media/agent-result.png`](media/agent-result.png) | The test model's reply, copyable Rust assertions and task history. |
| [`media/aster-guide.png`](media/aster-guide.png) | Aster's bundled instructions with the active mode and permission flags. |
| [`media/local-mcp.png`](media/local-mcp.png) | Local access off at startup with a sample client command. |
| [`media/mcp-approval.png`](media/mcp-approval.png) | A request to switch to the Dock with its scope and expiration time. |

## Desktop controls

| File | What it covers |
| --- | --- |
| [`launcher.md`](launcher.md) | Customize Start, filter apps in Quick Launch and manage favorites and pins. |
| [`taskbar.md`](taskbar.md) | Switch between the taskbar and Dock, set hiding rules and group running windows. |
| [`terminal.md`](terminal.md) | Position the terminal drawer, style its background and manage live shell tabs. |
| [`tray.md`](tray.md) | Search or pause clipboard history and restore items from the recycle bin. |
| [`widgets.md`](widgets.md) | Create a live monitor, arrange cards and share reusable JSON templates. |

## Wallpaper and animation

| File | What it covers |
| --- | --- |
| [`wallpapers.md`](wallpapers.md) | Import an SVG, choose how it fits and tune playback speed and smoothing. |
| [`svg-animation.md`](svg-animation.md) | Build an orbit animation with SVG elements and check supported timing and easing options. |
| [`svg-css.md`](svg-css.md) | Write CSS keyframes for SVG shapes within the supported selector and transform rules. |
| [`media/wallpaper-pacing.txt`](media/wallpaper-pacing.txt) | Compare measured Northlight frame intervals under KWin and nested COSMIC using Cairo and OpenGL. |

## Recordings

| File | What it shows |
| --- | --- |
| [`media/phase-1/aster-tour.mp4`](media/phase-1/aster-tour.mp4) | The 26-second desktop tour at 1600 × 1000 and 60 fps, ending with three passing Rust tests. |
| [`media/phase-1/aster-preview.gif`](media/phase-1/aster-preview.gif) | A smaller 768 × 480 animation of the tour for inline viewing in the project overview. |

## Panel, launcher and tray screenshots

| File | What it shows |
| --- | --- |
| [`media/phase-1/taskbar.png`](media/phase-1/taskbar.png) | A full-width bar with labeled buttons and a right-aligned tray. |
| [`media/phase-1/dock.png`](media/phase-1/dock.png) | The floating Dock centered below the widget canvas. |
| [`media/phase-1/appearance.png`](media/phase-1/appearance.png) | Dock controls for alignment, spacing, icon size, opacity and magnification. |
| [`media/phase-1/behavior.png`](media/phase-1/behavior.png) | Visibility rules, hide and reveal delays, and the screen-edge target. |
| [`media/phase-1/items.png`](media/phase-1/items.png) | Switches for panel shortcuts, tray buttons and clock details. |
| [`media/phase-1/start.png`](media/phase-1/start.png) | The installed app catalog with separate star and pin controls. |
| [`media/phase-1/start-settings.png`](media/phase-1/start-settings.png) | Start preferences for layout, search placement, accent and launch behavior. |
| [`media/phase-1/quick-launch.png`](media/phase-1/quick-launch.png) | The centered launcher filtering applications for `kon`. |
| [`media/phase-1/calendar.png`](media/phase-1/calendar.png) | The calendar opening beside the panel clock. |
| [`media/phase-1/hover.png`](media/phase-1/hover.png) | The clipboard shortcut hint staying visible over the open calendar. |
| [`media/phase-1/tray.png`](media/phase-1/tray.png) | Clipboard and recycle bin popups placed side by side for comparison with sample data. |

## Assistant and terminal screenshots

| File | What it shows |
| --- | --- |
| [`media/phase-1/workspace.png`](media/phase-1/workspace.png) | A sample assistant explanation alongside the matching Rust test results. |
| [`media/phase-1/assistant.png`](media/phase-1/assistant.png) | A formatted reply with a copyable code block, steps and a table of expected results. |
| [`media/phase-1/assistant-resized.png`](media/phase-1/assistant-resized.png) | The chat sidebar after resizing, with its drag handles and expand control. |
| [`media/phase-1/terminal.png`](media/phase-1/terminal.png) | Two shell tabs with test output in the active tab. |
| [`media/phase-1/terminal-settings.png`](media/phase-1/terminal-settings.png) | A live terminal preview with Adwaita Mono at 13 pt and 80% background opacity. |

## Widget and wallpaper screenshots

| File | What it shows |
| --- | --- |
| [`media/phase-1/widget-editor.png`](media/phase-1/widget-editor.png) | The custom widget editor with live fields and the reusable template option. |
| [`media/phase-1/canvas.png`](media/phase-1/canvas.png) | Northlight’s aurora, mountains and lake behind the clock, monitor and note. |
| [`media/phase-1/motion.png`](media/phase-1/motion.png) | Animation settings with the live frame counter and active renderer. |
| [`media/svg-picker.png`](media/svg-picker.png) | A selected SVG and its path before wallpaper import. |
