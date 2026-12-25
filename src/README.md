# Aster source guide

[Project overview](../README.md) · [Development guide](../docs/development.md)

Aster uses one GTK application for the Plasma preview and the nested COSMIC desktop. This guide groups the Phase 2 source files by feature.

## Application and desktop shell

| File | Purpose |
| --- | --- |
| [`main.rs`](main.rs) | Starts the GTK desktop, routes commands or runs the standalone MCP adapter. |
| [`shell.rs`](shell.rs) | Coordinates popups, keyboard shortcuts, focus and shutdown. |
| [`shell/layout.rs`](shell/layout.rs) | Fits the panel, terminal, sidebar and workspace tools to the available screen. |
| [`shell/hints.rs`](shell/hints.rs) | Draws tooltips above open popups without intercepting clicks. |
| [`nested.rs`](nested.rs) | Creates Wayland surfaces for the background, panel and overlays in COSMIC and clears old shadows as windows resize. |
| [`shortcuts.rs`](shortcuts.rs) | Requests and releases compositor shortcut capture while Aster has focus. |
| [`config.rs`](config.rs) | Loads global and per-project settings and replaces saved files atomically. |
| [`ui.rs`](ui.rs) | Provides shared GTK helpers for icons, buttons, labels and containers. |
| [`ui/picker.rs`](ui/picker.rs) | Browses local folders and SVG files on the active shell layer, with a path preview and keyboard cancellation. |

## Project workspaces

| File | Purpose |
| --- | --- |
| [`workspaces.rs`](workspaces.rs) | Keeps the project registry, validates folders and stores permissions for each workspace. |
| [`workspaces/picker.rs`](workspaces/picker.rs) | Lets users open folders, switch or archive projects and edit workspace permissions. |
| [`shell/projects.rs`](shell/projects.rs) | Saves pending edits before switching widgets, launchers, terminal tabs and AI sessions together. |

## Widgets and wallpaper controls

| File | Purpose |
| --- | --- |
| [`widgets.rs`](widgets.rs) | Manages the live canvas and saves each workspace’s widget layout and notes. |
| [`widgets/model.rs`](widgets/model.rs) | Defines widget recipes, sizes, colors and saved positions. |
| [`widgets/layout.rs`](widgets/layout.rs) | Fits widgets around one another while preserving their preferred positions. |
| [`widgets/views.rs`](widgets/views.rs) | Builds the clock, system gauges, editable notes and custom text cards. |
| [`widgets/data.rs`](widgets/data.rs) | Samples system usage and expands live fields in widget text. |
| [`widgets/editor.rs`](widgets/editor.rs) | Provides a widget editor and a template library shared across projects. |
| [`widgets/wallpaper.rs`](widgets/wallpaper.rs) | Imports SVG backgrounds and restores each workspace’s wallpaper and playback settings. |
| [`landscape.rs`](landscape.rs) | Draws and caches the built-in mountain landscape with Cairo. |
| [`widgets/tests.rs`](widgets/tests.rs) | Checks dragging, position locks and note persistence across workspace switches. |
| [`widgets/wallpaper/tests.rs`](widgets/wallpaper/tests.rs) | Checks that switching projects stops old animations and discards late imports. |

## Start and Quick Launch

| File | Purpose |
| --- | --- |
| [`launcher.rs`](launcher.rs) | Loads each workspace’s Start preferences, favorites and taskbar pins. |
| [`launcher/browser.rs`](launcher/browser.rs) | Filters installed apps as you type and handles paging and keyboard selection. |
| [`launcher/catalog.rs`](launcher/catalog.rs) | Discovers and launches apps through GIO and ranks search results. |
| [`launcher/settings.rs`](launcher/settings.rs) | Offers one-click changes to Start’s layout, accent and behavior. |
| [`launcher/pins.rs`](launcher/pins.rs) | Maintains pin order and notifies Start and the taskbar of changes. |
| [`launcher/actions.rs`](launcher/actions.rs) | Builds context menus shared by Start and running applications. |
| [`launcher/wayland_tests.rs`](launcher/wayland_tests.rs) | Tests search, app launches and separate favorites and pins for each workspace. |

## Taskbar and Dock

| File | Purpose |
| --- | --- |
| [`panel.rs`](panel.rs) | Builds the taskbar or Dock and displays the current project and agent activity. |
| [`panel/icons.rs`](panel/icons.rs) | Draws scalable icons for Aster’s built-in panel controls. |
| [`panel/model.rs`](panel/model.rs) | Defines layout preferences and decides when windows should hide the panel. |
| [`panel/preferences.rs`](panel/preferences.rs) | Builds the appearance, behavior and visible item settings. |
| [`panel/visibility.rs`](panel/visibility.rs) | Reveals or hides the panel in response to pointer and window events. |
| [`tasks.rs`](tasks.rs) | Displays the current workspace’s pins alongside running applications in a scrollable strip. |
| [`tasks/model.rs`](tasks/model.rs) | Matches windows to desktop entries and groups them around saved pins. |
| [`tasks/button.rs`](tasks/button.rs) | Handles app activation, window actions and drag reordering for each button. |
| [`tasks/tests.rs`](tasks/tests.rs) | Exercises pin dragging, context menus and grouped windows under Wayland. |

## Nested windows and Wayland protocols

| File | Purpose |
| --- | --- |
| [`windows.rs`](windows.rs) | Connects to nested COSMIC and exposes window updates and actions to the shell. |
| [`windows/model.rs`](windows/model.rs) | Combines window names, geometry, workspace membership and state under stable IDs. |
| [`windows/tests.rs`](windows/tests.rs) | Verifies window controls in COSMIC and isolation from the host Plasma session. |
| [`windows/protocols.rs`](windows/protocols.rs) | Generates Wayland client bindings from the bundled XML definitions. |
| [`windows/protocols/README.md`](windows/protocols/README.md) | Records the upstream protocol revision, license notices and compatibility requirements. |
| [`windows/protocols/cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml) | Defines COSMIC events describing open windows and their state. |
| [`windows/protocols/cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml) | Defines COSMIC requests to activate, minimize and close windows. |
| [`windows/protocols/cosmic-0.2.0/cosmic-workspace-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-workspace-unstable-v1.xml) | Supplies legacy workspace types referenced by the window protocols. |

## Terminal drawer

| File | Purpose |
| --- | --- |
| [`terminal.rs`](terminal.rs) | Manages the drop-down drawer, shell tabs and terminal shortcuts. |
| [`terminal/workspaces.rs`](terminal/workspaces.rs) | Keeps inactive tabs running and starts new shells in the selected project folder. |
| [`terminal/vte.rs`](terminal/vte.rs) | Wraps VTE’s native shell, rendering, selection and clipboard APIs. |
| [`terminal/geometry.rs`](terminal/geometry.rs) | Converts saved size and position percentages into a bounded drawer rectangle. |
| [`terminal/appearance.rs`](terminal/appearance.rs) | Validates font and opacity preferences and paints the terminal background. |
| [`terminal/settings.rs`](terminal/settings.rs) | Builds the controls for font, opacity, size and position. |
| [`terminal/tests.rs`](terminal/tests.rs) | Tests real terminal tabs and appearance changes in a private process. |
| [`terminal/tests/workspaces.rs`](terminal/tests/workspaces.rs) | Verifies working directories and shell variables survive project switches. |

## Clipboard and trash

| File | Purpose |
| --- | --- |
| [`tray.rs`](tray.rs) | Connects tray services to their popups and supplies shared list controls. |
| [`tray/clipboard.rs`](tray/clipboard.rs) | Captures clipboard changes, restores selected items and opens Plasma’s Klipper history. |
| [`tray/clipboard/history.rs`](tray/clipboard/history.rs) | Keeps a bounded, searchable in-memory history of text, images and file lists. |
| [`tray/trash.rs`](tray/trash.rs) | Updates the bin icon, previews deleted items and requests restoration through KDE. |
| [`tray/trash/files.rs`](tray/trash/files.rs) | Reads home trash metadata and checks restore destinations. |
| [`tray/integration.rs`](tray/integration.rs) | Tests real clipboard transfers and KDE trash operations in a disposable session. |

## Local AI assistant

| File | Purpose |
| --- | --- |
| [`assistant.rs`](assistant.rs) | Manages the sidebar, model selection and current chat session. |
| [`assistant/workspace.rs`](assistant/workspace.rs) | Separates project chats and saves recent exchanges when history is enabled. |
| [`assistant/ollama.rs`](assistant/ollama.rs) | Queries local Ollama models and sends chat requests asynchronously. |
| [`assistant/markdown.rs`](assistant/markdown.rs) | Renders replies as formatted GTK text, tables and copyable code blocks. |
| [`assistant/resize.rs`](assistant/resize.rs) | Handles sidebar resizing, expansion and remembered dimensions. |
| [`guidance.rs`](guidance.rs) | Shares the Aster guide with local models and turns recognized suggestions into clickable controls. |

## Agent Center

| File | Purpose |
| --- | --- |
| [`agents.rs`](agents.rs) | Manages drafts for each project and runs one local agent task at a time. |
| [`agents/model.rs`](agents/model.rs) | Defines agent roles, attachment limits, task status and optional result history. |
| [`agents/sources.rs`](agents/sources.rs) | Loads previews in the background and attaches selected text to a draft. |
| [`agents/view.rs`](agents/view.rs) | Builds the two-pane Agent Center and lists recent tasks and their status. |
| [`agents/view/compose.rs`](agents/view/compose.rs) | Lets users choose a role and model, write a task and review the request. |
| [`agents/view/project.rs`](agents/view/project.rs) | Displays the project overview, searchable file list and text previews. |
| [`agents/view/results.rs`](agents/view/results.rs) | Shows replies and controls for stopping tasks, copying answers and reusing prompts. |

## Project context

| File | Purpose |
| --- | --- |
| [`agents/context.rs`](agents/context.rs) | Scans project metadata and checks selected text for sensitive content before preview. |
| [`agents/context/files.rs`](agents/context/files.rs) | Restricts file reads to regular files inside the project and rejects symbolic links. |
| [`agents/context/report.rs`](agents/context/report.rs) | Infers likely languages, build files and entry points from filenames alone. |
| [`agents/context/tests.rs`](agents/context/tests.rs) | Tests scan limits, preview rules and unsafe paths using temporary projects. |

## Local Model Context Protocol (MCP)

| File | Purpose |
| --- | --- |
| [`mcp.rs`](mcp.rs) | Routes local requests, enforces sharing permissions and expires unanswered approval prompts. |
| [`mcp/protocol.rs`](mcp/protocol.rs) | Negotiates MCP versions and handles JSON-RPC requests for tools and the Aster guide. |
| [`mcp/tools.rs`](mcp/tools.rs) | Defines the available tools, validates arguments and applies approved desktop actions. |
| [`mcp/transport.rs`](mcp/transport.rs) | Creates and verifies private Unix sockets and exchanges bounded messages. |
| [`mcp/transport/stdio.rs`](mcp/transport/stdio.rs) | Handles client pipes, pending calls, cancellation and disconnects without blocking desktop input. |
| [`mcp/view.rs`](mcp/view.rs) | Provides session sharing settings and one-time approval controls for desktop requests. |

## SVG import and playback

| File | Purpose |
| --- | --- |
| [`svg.rs`](svg.rs) | Prepares imported or bundled artwork and normalizes playback settings. |
| [`svg/validate.rs`](svg/validate.rs) | Rejects active content, external references and excessively complex SVGs. |
| [`svg/scene.rs`](svg/scene.rs) | Compiles animation targets and produces static SVG frames at a chosen time. |
| [`svg/player.rs`](svg/player.rs) | Schedules playback on the display clock and reports the actual frame rate. |
| [`svg/frames.rs`](svg/frames.rs) | Buffers complete frames and smooths playback of changing vector artwork. |
| [`svg/raster.rs`](svg/raster.rs) | Renders SVG frames and transparent layers into Cairo buffers with librsvg. |
| [`svg/layers.rs`](svg/layers.rs) | Caches independent moving groups and computes each layer’s position and opacity. |
| [`svg/affine.rs`](svg/affine.rs) | Converts SVG transforms into matrices for positioning cached layers. |
| [`svg/gpu.rs`](svg/gpu.rs) | Composites cached textures with OpenGL through GTK. |
| [`svg/layers/cpu.rs`](svg/layers/cpu.rs) | Composites cached layers with Cairo when hardware acceleration is unavailable. |

## SVG animation timing and values

| File | Purpose |
| --- | --- |
| [`svg/animation.rs`](svg/animation.rs) | Samples declarative SMIL animation tracks at a given document time. |
| [`svg/animation/timing.rs`](svg/animation/timing.rs) | Calculates delays, repeats, easing and the final position of each track. |
| [`svg/animation/numeric.rs`](svg/animation/numeric.rs) | Interpolates lengths, paths, transforms and other numeric SVG attributes. |
| [`svg/animation/color.rs`](svg/animation/color.rs) | Parses CSS color formats and interpolates color and transparency. |
| [`svg/animation/tests.rs`](svg/animation/tests.rs) | Checks animation values, timing boundaries and invalid input at fixed timestamps. |

## CSS animation import

| File | Purpose |
| --- | --- |
| [`svg/css.rs`](svg/css.rs) | Translates supported CSS keyframes into the same tracks used for SMIL. |
| [`svg/css/syntax.rs`](svg/css/syntax.rs) | Splits CSS tokens while respecting quotes, comments and nested expressions. |
| [`svg/css/rules.rs`](svg/css/rules.rs) | Matches selectors and resolves declarations by specificity and source order. |
| [`svg/css/timing.rs`](svg/css/timing.rs) | Maps CSS animation settings into timed forward, reverse or alternating sequences. |
| [`svg/css/transform.rs`](svg/css/transform.rs) | Converts CSS angles, lengths and transform origins to SVG coordinates. |
| [`svg/css/tests.rs`](svg/css/tests.rs) | Verifies CSS conversion, style preservation and rejection of unsupported animations. |

## Shell integration tests and demo

| File | Purpose |
| --- | --- |
| [`shell/tests.rs`](shell/tests.rs) | Drives the full desktop on a private compositor and captures GTK screenshots. |
| [`shell/tests/projects.rs`](shell/tests/projects.rs) | Tests opening, switching, renaming and archiving projects and saving permissions. |
| [`shell/tests/agent_center.rs`](shell/tests/agent_center.rs) | Exercises Agent Center task workflows through the GTK interface. |
| [`shell/tests/local_mcp.rs`](shell/tests/local_mcp.rs) | Verifies that approved local MCP requests produce the expected desktop changes. |
| [`shell/tests/assistant.rs`](shell/tests/assistant.rs) | Tests sidebar resizing and long formatted replies. |
| [`shell/tests/panel.rs`](shell/tests/panel.rs) | Checks Dock layouts, edge activation, window coverage and tooltip stacking. |
| [`shell/tests/wallpaper.rs`](shell/tests/wallpaper.rs) | Exercises the wallpaper gallery, SVG import, playback and stopping behavior. |
| [`shell/tests/pacing.rs`](shell/tests/pacing.rs) | Measures wallpaper frames painted by the running shell. |
| [`shell/tests/project_tour.rs`](shell/tests/project_tour.rs) | Records a workspace review and local MCP approval with chapter headings and a pointer. |
| [`shell/tests/tour.rs`](shell/tests/tour.rs) | Records the original desktop tour and provides the FFmpeg encoder shared by both recordings. |
| [`shell/tests/iterator.rs`](shell/tests/iterator.rs) | Provides the Rust example compiled and tested during the terminal demo. |
