# Aster Desktop assets

[Back to the project overview](../README.md)

Aster embeds the GTK stylesheets and Northlight wallpaper when it builds. Rebuild after editing them. The nested compositor loads its keyboard bindings at startup.

## Artwork and shortcuts

| File | Purpose |
| --- | --- |
| [`aster.svg`](aster.svg) | Aster’s star icon for desktop launchers, the project overview and the offline gallery. |
| [`wallpapers/aurora.svg`](wallpapers/aurora.svg) | The bundled Northlight wallpaper with independently moving curtains of light above a glacial inlet. |
| [`shortcuts.ron`](shortcuts.ron) | Nested COSMIC bindings for Quick Launch, terminal, projects, Agent Center, MCP and window actions. |

## Shared GTK styles

| File | Purpose |
| --- | --- |
| [`base.css`](base.css) | Sets the shell’s typography, colors, shared surfaces and focus states for controls. |
| [`shell.css`](shell.css) | Styles notifications, shortcut labels, calendar dates, panel hints and assistant resize handles. |
| [`panel.css`](panel.css) | Defines the taskbar and Dock appearance, clock, reveal strip and panel preferences. |
| [`tasks.css`](tasks.css) | Distinguishes active and minimized tasks, grouped windows and pin drop targets. |

## Feature styles

| File | Purpose |
| --- | --- |
| [`launcher.css`](launcher.css) | Styles Start and Quick Launch search fields, app tiles, favorites and accent choices. |
| [`widgets.css`](widgets.css) | Defines card tints, clock sizes, monitor readings, note text and widget editor controls. |
| [`terminal.css`](terminal.css) | Styles the terminal drawer, tab strip, close buttons and appearance sliders. |
| [`workspaces.css`](workspaces.css) | Highlights the active project, busy workspaces, permission checkboxes and archive confirmation. |
| [`picker.css`](picker.css) | Styles the folder sidebar, path buttons, file rows and selections inside Aster's browser. |
| [`assistant.css`](assistant.css) | Formats Markdown replies with headings, quotations, code blocks, copy buttons and tables. |
| [`agents.css`](agents.css) | Styles Agent Center, task status, approvals, permission switches and project controls. |
| [`tray.css`](tray.css) | Styles clipboard and recycle bin rows, counts, empty states and action buttons. |
