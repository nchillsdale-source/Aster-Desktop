# Inside Aster Desktop

[Project overview](../README.md) · [Watch the MP4](media/aster-tour.mp4) · [Animated preview](media/aster-preview.gif) · [Using Aster](usage.md)

These are captures of the working shell in disposable Wayland sessions. Open any screenshot at full size to read the controls. After downloading the project, open [Preview.html](../Preview.html) for an offline gallery with a video player.

## Tour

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
| [![Full-width panel with labels and a right-aligned tray](media/taskbar.png)](media/taskbar.png) | [![Centered Dock with icons and a clock](media/dock.png)](media/dock.png) |
| [Adjust the visible items](media/items.png) | [Choose the size, alignment and spacing](media/appearance.png) |

Right-click the panel to switch layouts. Choose [auto-hide or hide when covered](media/behavior.png). The [calendar follows the clock](media/calendar.png), and [hover labels remain visible](media/hover.png) above open panels.

## Local AI and a terminal

[![Two terminal tabs and the assistant side by side, with three passing Rust tests](media/workspace.png)](media/workspace.png)

| Assistant | Drop-down terminal |
| --- | --- |
| [![Formatted answer with a code block, numbered steps and a table of expected results](media/assistant.png)](media/assistant.png) | [![Two terminal tabs with three passing tests in the active tab](media/terminal.png)](media/terminal.png) |
| [See the resized panel](media/assistant-resized.png) | [Change font, opacity and placement](media/terminal-settings.png) |

## Launch and personalize

| Start | Quick Launch |
| --- | --- |
| [![Application catalog with favorites and pin controls](media/start.png)](media/start.png) | [![Search for kon with matching apps in the center of the screen](media/quick-launch.png)](media/quick-launch.png) |
| [Configure the Start menu](media/start-settings.png) | [Search shortcuts](launcher.md) |

| Widget editor | Clipboard and recycle bin |
| --- | --- |
| [![Create a widget with live time and resource fields](media/widget-editor.png)](media/widget-editor.png) | [![Clipboard and trash popups with sample text, files and an image](media/tray.png)](media/tray.png) |
| [Write a reusable template](widgets.md) | [Two separate tray popups shown together with sample data](tray.md) |

## Northlight

[![An animated aurora above layered mountains, a moonlit lake and pine trees behind the widget canvas](media/canvas.png)](media/canvas.png)

Try the [bundled SVG](../assets/wallpapers/aurora.svg) or import your own. [Motion settings](media/motion.png) show measured fps and the active renderer. The [wallpaper guide](wallpapers.md) covers smoothing, lower frame rates and SVG authoring.
