# Inside Aster Desktop

[Project overview](../README.md) · [Phase 2 tour](#phase-2-tour) · [Phase 1 tour](#tour) · [Animated preview](media/phase-1/aster-preview.gif) · [Using Aster](usage.md)

These captures show the working shell in disposable Wayland sessions. Select a screenshot to open it at full size. Open [Preview.html](../Preview.html) from a local checkout to browse all 30 screenshots and both videos offline.

## Phase 2 tour

https://github.com/user-attachments/assets/998cfcec-e920-4401-8768-179307a56bf2

[Download the Phase 2 MP4](media/phase-2-tour.mp4) · 39 seconds · 1280 × 800 · 30 fps · Silent

The walkthrough uses a sample project and a fixed model reply. A local client makes a real MCP request in the test session. The recorder adds a pointer and chapter headings to the GTK frames.

| Time | What happens |
| --- | --- |
| 0–7 s | Start in Dataset Tools. Open Projects and browse to the Iterator Lab folder. |
| 7–15 s | Enable file previews for this workspace and ask a Reviewer about a Rust function. |
| 15–21 s | Inspect the project, preview `src/lib.rs` and attach just that file. |
| 21–28 s | Read the prompt and code before sending. The sample reply suggests tests for two edge cases. |
| 28–35 s | Enable local MCP and desktop requests. Approve one request to switch the panel to a Dock. |
| 35–39 s | Return to Dataset Tools and its saved wallpaper and note. |

## Phase 2 alpha · Project workspaces

In `0.2.0-alpha.1`, press **Ctrl+Alt+W** to switch projects. Here **Dataset tools** is the current workspace. **Embedding Lab** still has work running, and **Inference server** is archived. Select **Restore** to bring it back. [Open a folder and set permissions](workspaces.md)

[![Project workspaces showing Dataset tools selected, Embedding Lab active and a Restore button beside Inference server](media/workspaces.png)](media/workspaces.png)

| Choose a folder | Set permissions for this project |
| --- | --- |
| [![The themed folder browser in Aster highlights a project and shows its full path](media/project-folder.png)](media/project-folder.png) | [![Workspace settings with separate switches for project metadata, file previews, local AI and saved history](media/workspace-settings.png)](media/workspace-settings.png) |
| Press **Escape** to return to the form with your draft intact. | New workspaces start with file previews and saved history off. |

## Agent Center

Press **Ctrl+Alt+A** to create a task. In this example, a Reviewer checks the Rust function `sum_even` in **Iterator Lab**. The answer suggests testing an empty slice and a slice with only odd numbers. **Reuse task** opens the prompt for editing. Attach any source files again before running it.

| Explore the project offline | Draft a Reviewer task |
| --- | --- |
| [![Iterator Lab's overview identifies Rust source files and build metadata](media/agent-overview.png)](media/agent-overview.png) | [![A Reviewer prompt about sum_even beside a local model selector](media/agents.png)](media/agents.png) |
| **Review the prompt and code** | **Read the result** |
| [![The selected Rust function and prompt awaiting review before the model runs](media/agent-review.png)](media/agent-review.png) | [![A completed Reviewer task, a stopped Debugger task and two copyable Rust assertions](media/agent-result.png)](media/agent-result.png) |

The [test fixture](../tests/wayland/model.py) supplies a repeatable example. The result screenshot shows saved history enabled. The video leaves it off. [Walk through a review](agents.md)

## Local MCP

Press **Ctrl+Alt+M** to [connect a local client](mcp-clients.md). The first switch allows read-only access to desktop status. A client can request a change only after you enable desktop requests. Review the action and approve it once or let it expire.

| Set up the local connection | Review a Dock request |
| --- | --- |
| [![Local MCP settings with a sample client command and access disabled](media/local-mcp.png)](media/local-mcp.png) | [![A local client asks to switch to a Dock with a time limit for approval](media/mcp-approval.png)](media/mcp-approval.png) |

## Built-in help and wallpaper import

| Aster guide · F1 | Import an SVG |
| --- | --- |
| [![The built-in guide with current desktop mode and access flags](media/aster-guide.png)](media/aster-guide.png) | [![Aster's file browser shows the selected SVG and its path](media/svg-picker.png)](media/svg-picker.png) |
| Read the [same instructions](aster-guide.md) supplied to local chat and agent tasks. | Choose an [animated wallpaper](wallpapers.md) from inside Aster. |

## Tour

The following recording and gallery show the earlier Phase 1 desktop. [Download the Phase 1 MP4](media/phase-1/aster-tour.mp4)

https://github.com/user-attachments/assets/79a04f7a-cc1f-4179-8f11-582f35506cd7

The silent recording lasts 26 seconds. The conversation uses a fixed example so the tour works without a model. The second terminal tab compiles [a matching Rust file](../src/shell/tests/iterator.rs) and runs three tests. The assistant never runs the command.

| Time | What happens |
| --- | --- |
| 0–4 s | The full-width taskbar switches to a centered Dock. |
| 4–6 s | The clock opens a calendar. A clipboard hint appears in front of it. |
| 6–11 s | The widget library opens and the Dusk background changes to animated Northlight. |
| 11–13 s | Typing `kon` filters the Quick Launch list. |
| 13–18 s | The assistant explains how to sum even numbers. Its panel expands and returns to its previous size. |
| 18–22 s | A second terminal tab displays the function, compiles it and runs its tests. |
| 22–26 s | The result and explanation sit side by side. The drawer and assistant close to reveal the canvas. |

## Two layouts, one desktop

| Traditional taskbar | Floating Dock |
| --- | --- |
| [![Full-width panel with labels and a right-aligned tray](media/phase-1/taskbar.png)](media/phase-1/taskbar.png) | [![Centered Dock with icons and a clock](media/phase-1/dock.png)](media/phase-1/dock.png) |
| [Adjust the visible items](media/phase-1/items.png) | [Choose the size, alignment and spacing](media/phase-1/appearance.png) |

Right-click the panel to switch layouts. Choose [auto-hide or hide when covered](media/phase-1/behavior.png). The [calendar follows the clock](media/phase-1/calendar.png), and [hover labels remain visible](media/phase-1/hover.png) above open panels.

## Local AI and a terminal

[![Two terminal tabs and the assistant side by side, with three passing Rust tests](media/phase-1/workspace.png)](media/phase-1/workspace.png)

| Assistant | Drop-down terminal |
| --- | --- |
| [![Formatted answer with a code block, numbered steps and a table of expected results](media/phase-1/assistant.png)](media/phase-1/assistant.png) | [![Two terminal tabs with three passing tests in the active tab](media/phase-1/terminal.png)](media/phase-1/terminal.png) |
| [See the resized panel](media/phase-1/assistant-resized.png) | [Change font, opacity and placement](media/phase-1/terminal-settings.png) |

## Launch and personalize

| Start | Quick Launch |
| --- | --- |
| [![Application catalog with favorites and pin controls](media/phase-1/start.png)](media/phase-1/start.png) | [![Search for kon with matching apps in the center of the screen](media/phase-1/quick-launch.png)](media/phase-1/quick-launch.png) |
| [Configure the Start menu](media/phase-1/start-settings.png) | [Search shortcuts](launcher.md) |

| Widget editor | Clipboard and recycle bin |
| --- | --- |
| [![Create a widget with live time and resource fields](media/phase-1/widget-editor.png)](media/phase-1/widget-editor.png) | [![Clipboard and trash popups with sample text, files and an image](media/phase-1/tray.png)](media/phase-1/tray.png) |
| [Write a reusable template](widgets.md) | [Two separate tray popups shown together with sample data](tray.md) |

## Northlight

[![An animated aurora above layered mountains, a moonlit lake and pine trees behind the widget canvas](media/phase-1/canvas.png)](media/phase-1/canvas.png)

Try the [bundled SVG](../assets/wallpapers/aurora.svg) or import your own. [Motion settings](media/phase-1/motion.png) show measured fps and the active renderer. The [wallpaper guide](wallpapers.md) covers smoothing, lower frame rates and SVG authoring.
