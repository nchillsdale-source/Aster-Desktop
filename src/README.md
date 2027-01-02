# Aster source guide

[Project overview](../README.md) · [Development guide](../docs/development.md) · [Integration tests](../tests/README.md) · [Verification results](../docs/verification.md)

Aster Desktop runs the same Rust and GTK shell in three modes. [`./run`](../run) opens a window on the current Wayland desktop. `./run --nested` starts a private instance of Aster’s `aster-comp` compositor inside that desktop. The [standalone login](../docs/packaging.md) starts `aster-comp` under a session supervisor.

This index covers Beta 1 RC 1. See [verification results](../docs/verification.md) for tested configurations. The [page catalog](shell/settings/catalog.rs) lists the pages in all seven Settings groups. The [page builder](shell/settings.rs) opens each page on demand. For an integration failure, look up the [shell tests](#integrated-shell-tests) and the [private Wayland harness](../tests/README.md#graphical-checks).

- [Shell and Settings](#shell-and-settings)
- [Projects and AI](#projects-and-ai)
- [Applications and windows](#applications-and-windows)
- [Tray and calendar](#tray-and-calendar)
- [Devices and displays](#devices-and-displays)
- [Lumen file manager](#lumen-file-manager)
- [Widgets and wallpaper](#widgets-and-wallpaper)
- [Integrated shell tests](#integrated-shell-tests)

## Shell and Settings

[Development guide](../docs/development.md) · [Aster compositor](../docs/compositor.md) · [Settings](../docs/settings.md) · [Language & Time](../docs/language.md) · [Backup & Restore](../docs/backups.md)

### Startup and sessions

| File | Responsibility |
| --- | --- |
| [`main.rs`](main.rs) | Routes startup requests to the desktop, Lumen or MCP and prevents concurrent writes to the same profile. |
| [`config.rs`](config.rs) | Loads global and project preferences and replaces saved files atomically. |
| [`text.rs`](text.rs) | Shares plain text validation, external labels and bounded previews across tools. |
| [`config/export.rs`](config/export.rs) | Publishes a private theme or backup inside the chosen directory and refuses to overwrite an existing file. |
| [`config/setup.rs`](config/setup.rs) | Stages Quick Setup changes together, rolls back an incomplete commit and applies the new state only after saving. |
| [`session.rs`](session.rs) | Distinguishes previews from a verified Aster login and selects normal or safe startup. |
| [`session/lock_screen.rs`](session/lock_screen.rs) | Prepares a private PNG and the keyboard layout preference for the [lock screen](../docs/lock-screen.md). |
| [`shell/session/lock_screen.rs`](shell/session/lock_screen.rs) | Builds the lock background preview and explains the sensor prompt. |
| [`session/power.rs`](session/power.rs) | Checks idle protection and sends power requests to logind on a worker thread. |
| [`session/power/lock_hint.rs`](session/power/lock_hint.rs) | Watches the shell's own login session for a lock notification so pending private reviews can be cleared. |
| [`nested.rs`](nested.rs) | Separates wallpaper, panel and overlays into Wayland layers so app windows can stack between them. |
| [`nested/outputs.rs`](nested/outputs.rs) | Tracks the primary connector across display changes and rebuilds affected surfaces. |
| [`shortcuts.rs`](shortcuts.rs) | Requests Wayland shortcut capture for the focused surface and releases it on demand. |

### Shell behavior

| File | Responsibility |
| --- | --- |
| [`shell.rs`](shell.rs) | Coordinates tools, popups, keyboard routing and focus restoration. |
| [`shell/actions.rs`](shell/actions.rs) | Rechecks each approved desktop action against the current desktop state before applying it. |
| [`shell/frame.rs`](shell/frame.rs) | Moves, resizes, snaps and restores Aster tool windows. |
| [`shell/frame/animation.rs`](shell/frame/animation.rs) | Paints transient tool-window effects and releases the canvas as soon as motion stops. |
| [`shell/hints.rs`](shell/hints.rs) | Places panel tooltips above popups and lets clicks pass through. |
| [`shell/keyboard.rs`](shell/keyboard.rs) | Finds shortcuts by key or action, selects the Super+A destination and controls shortcut capture. |
| [`shell/layout.rs`](shell/layout.rs) | Positions panel popups and fits the terminal drawer to the available space. |
| [`shell/overview.rs`](shell/overview.rs) | Lists running apps and minimized tools for switching windows. |
| [Canvas](shell/canvas.rs) · [map](shell/canvas/map.rs) · [input](shell/canvas/input.rs) | Maps project desktops, tracks window placement and handles keyboard and pointer moves. |
| [Alt+Tab](shell/overview/carousel.rs) · [layout](shell/overview/carousel/geometry.rs) · [GPU](svg/gpu/carousel.rs) · [device check](svg/gpu/carousel/device.rs) | Selects Classic or a hardware-backed, full-screen window ring. |
| [Live cards](shell/overview/carousel/view/live.rs) · [artwork](shell/overview/carousel/art.rs) · [guest test](shell/tests/carousel_live.rs) | Matches visible cards to window identities, renders changing content or an icon and discards old images on dismissal. |
| [Transfer summaries](shell/transfers.rs) · [panel](panel/transfers.rs) | Shows counts and progress from verified local peers without filenames. |
| [`shell/overview/projects.rs`](shell/overview/projects.rs) | Handles the move destinations in Overview, keyboard navigation, pointer drags and shared windows. |
| [`shell/overview/transitions.rs`](shell/overview/transitions.rs) | Animates the Alt+Tab indicator and traces the activated window while leaving pointer events available to the app. |
| [`shell/palette.rs`](shell/palette.rs) | Searches commands, apps, local files, Settings pages, workspaces and windows. |
| [`shell/palette/files.rs`](shell/palette/files.rs) | Merges file matches asynchronously, preserves selection and opens or reveals a verified path. |
| [`file_search.rs`](file_search.rs) | Schedules on-demand file indexing and handles attached drives, private cache replacement and idle release. |
| [`file_search/filters.rs`](file_search/filters.rs) | Checks dates, size bounds and file types for the palette and Lumen. |
| [`file_search/form.rs`](file_search/form.rs) | Presents the shared filter form with accessible labels, validation and focus recovery. |
| [`file_search/location.rs`](file_search/location.rs) | Confirms project and drive identity before exposing results or rerunning a saved search. |
| [`file_search/index.rs`](file_search/index.rs) | Stores names in parent groups and skips unrelated blocks using a trigram filter. |
| [`file_search/query.rs`](file_search/query.rs) | Matches names and paths and keeps a bounded set of ranked candidates. |
| [`file_search/walk.rs`](file_search/walk.rs) | Walks local mounts separately, checks access and refreshes recent names. |
| [`file_search/settings.rs`](file_search/settings.rs) | Controls file search scope, progress, refresh and removal of the index. |
| [`file_search/tests.rs`](file_search/tests.rs) | Exercises changes to drives and permissions, cache validation, ranking and filter selectivity. |
| [`shell/stack.rs`](shell/stack.rs) | Keeps tools open across window switches and restores focus when they come forward. |
| [`shell/desktop.rs`](shell/desktop.rs) | Anchors the desktop context menu at the pointer and supports keyboard navigation. |
| [`shell/welcome.rs`](shell/welcome.rs) | Previews Taskbar and Dock choices, tracks untouched preferences and handles Finish and Skip. |
| [`shell/handoff.rs`](shell/handoff.rs) | Stores a local next-steps note for a project and optionally shows it when the user returns. |
| [`shell/frame/native.rs`](shell/frame/native.rs) | Builds independent Wayland windows and delegates focus, movement and resizing to the compositor. |
| [`shell/session.rs`](shell/session.rs) | Presents power confirmations and idle lock preferences for Aster logins. |
| [`shell/status.rs`](shell/status.rs) | Refreshes system status and marks notifications read when the inbox opens. |

### Settings and window placement

| File | Responsibility |
| --- | --- |
| [`shell/settings.rs`](shell/settings.rs) | Creates a page’s controls and requests its data only when the page opens. |
| [`shell/settings/catalog.rs`](shell/settings/catalog.rs) | Shares stable page IDs, translated sort keys and searchable labels across Settings and the command palette. |
| [`shell/settings/effects.rs`](shell/settings/effects.rs) | Shows the window renderer, edits drag and animation preferences and explains how Reduce Motion affects them. |
| [`shell/settings/mouse.rs`](shell/settings/mouse.rs) | Edits the mouse profile, coalesces slider changes and reports what the login compositor could apply. |
| [`shell/settings/tools.rs`](shell/settings/tools.rs) | Builds Help & Setup and AI Tools, including shortcuts into the guide and troubleshooting workflows. |
| [`shell/settings/navigation.rs`](shell/settings/navigation.rs) | Lays out alphabetized groups and pages while preserving history and keyboard focus across resizes. |
| [`shell/settings/startup_apps.rs`](shell/settings/startup_apps.rs) | Manages the list of applications to open at sign-in. |
| [`shell/settings/startup_apps/helpers.rs`](shell/settings/startup_apps/helpers.rs) | Identifies Aster’s session helpers and checks status without starting services. |
| [`shell/settings/startup_apps/model.rs`](shell/settings/startup_apps/model.rs) | Stores startup entries and checks them against installed applications. |
| [`shell/settings/startup_apps/login.rs`](shell/settings/startup_apps/login.rs) | Starts eligible apps in a normal login and tracks requests. |
| [`shell/settings/startup_apps/insights.rs`](shell/settings/startup_apps/insights.rs) | Connects Startup Manager, Project Apps and System Monitor to Startup Insights. |
| [`shell/settings/startup_apps/insights/record.rs`](shell/settings/startup_apps/insights/record.rs) | Schedules three opt-in measurements for a normal sign-in and cancels pending work on opt-out. |
| [`shell/settings/startup_apps/insights/process.rs`](shell/settings/startup_apps/insights/process.rs) | Reads proportional memory and checks launch evidence and user services. |
| [`shell/settings/startup_apps/insights/history.rs`](shell/settings/startup_apps/insights/history.rs) | Validates and stores five aggregate sign-in readings. |
| [`shell/settings/startup_apps/insights/comparisons.rs`](shell/settings/startup_apps/insights/comparisons.rs) | Compares sign-ins and marks incomplete totals. |
| [`shell/settings/startup_apps/insights/inspect.rs`](shell/settings/startup_apps/insights/inspect.rs) | Filters a temporary process snapshot by app, origin, name or PID. |
| [`shell/settings/startup_apps/insights/fixture.rs`](shell/settings/startup_apps/insights/fixture.rs) | Supplies process and memory examples for display tests. |
| [`shell/settings/startup.rs`](shell/settings/startup.rs) | Offers XWayland preferences and a one-time safe start. |
| [`shell/settings/verify.rs`](shell/settings/verify.rs) | Asks the verification helper to check an RPM against a trusted fingerprint before installation. |
| [`shell/settings/windows.rs`](shell/settings/windows.rs) | Requests renderer details from the compositor, controls automatic position and size memory, edits per-app placement rules and manages named layouts. |
| [`shell/settings/windows/service.rs`](shell/settings/windows/service.rs) | Validates layout data and passes placement requests to the compositor’s private socket. |
| [`shell/settings/windows/tiles.rs`](shell/settings/windows/tiles.rs) | Draws keyboard-accessible diagrams for choosing window positions. |
| [`shell/settings/windows/organize.rs`](shell/settings/windows/organize.rs) | Uses live window IDs for grouping, tabs and Always on Top. |
| [`shell/settings/windows/zones.rs`](shell/settings/windows/zones.rs) | Lists Snap Zone layouts and controls the active layout. |
| [`shell/settings/windows/zones/editor.rs`](shell/settings/windows/zones/editor.rs) | Edits the rectangles in a custom zone layout. |

### Shared controls, accessibility and language

| File | Responsibility |
| --- | --- |
| [`ui.rs`](ui.rs) | Provides reusable GTK controls and reserves space for scrollbars beside content. |
| [`ui/picker.rs`](ui/picker.rs) | Embeds folder, file and SVG selection in the active Aster window. |
| [`ui/preferences.rs`](ui/preferences.rs) | Shares labeled choice groups, sliders and weak change observers between live preference editors. |
| [`ui/preferences/font.rs`](ui/preferences/font.rs) | Filters font families in a keyboard-accessible popover sized to the available space. |
| [`ui/reorder.rs`](ui/reorder.rs) | Tracks local drag gestures without exporting data to other applications. |
| [`ui/system_icons.rs`](ui/system_icons.rs) | Loads and caches the SVG symbols used by the shell, tray and Settings. |
| [`ui/symbolic.rs`](ui/symbolic.rs) | Tints the [Split View and Preview masks](../assets/lumen-controls/) at the current scale and foreground color. |
| [`ui/window.rs`](ui/window.rs) | Shares Lumen’s title bar and window controls with Aster tools. |
| [`accessibility.rs`](accessibility.rs) | Saves text size, high contrast and reduced motion together and preserves previous choices on failure. |
| [`effects.rs`](effects.rs) | Resolves and saves the shared motion policy and sends it to Aster’s compositor. |
| [`shell/gaming.rs`](shell/gaming.rs) | Updates the shell, motion and background blur when Gaming Mode changes. |
| [`shell/gaming/controls.rs`](shell/gaming/controls.rs) | Provides Gaming Mode and performance overlay preferences. |
| [`shell/gaming/overlay.rs`](shell/gaming/overlay.rs) | Presents the live performance overlay. |
| [`appearance.rs`](appearance.rs) | Applies themes across Aster and Lumen and publishes the compositor preferences. |
| [`appearance/model.rs`](appearance/model.rs) | Checks portable theme values, manages saved designs and supplies the six presets. |
| [`appearance/style.rs`](appearance/style.rs) | Applies the active palette and glass settings to the bundled GTK stylesheets. |
| [`appearance/blur.rs`](appearance/blur.rs) | Negotiates background blur on mapped Wayland surfaces and clears requests when glass is disabled. |
| [`appearance/decorations.rs`](appearance/decorations.rs) | Builds the Aster title bar controls and updates their order and appearance. |
| [`appearance/decorations/editor.rs`](appearance/decorations/editor.rs) | Connects button side, style, height and radius controls to the draft. |
| [`appearance/decorations/tests.rs`](appearance/decorations/tests.rs) | Checks control order, visible labels and keyboard behavior. |
| [`appearance/studio.rs`](appearance/studio.rs) | Builds [Theme Studio](../docs/appearance.md) and keeps the draft apart from the applied profile. |
| [`appearance/studio/colors.rs`](appearance/studio/colors.rs) | Wires the palette, accent swatches and custom hexadecimal color. |
| [`appearance/studio/glass.rs`](appearance/studio/glass.rs) | Edits transparency, background blur, reflection and shadow. |
| [`appearance/studio/files.rs`](appearance/studio/files.rs) | Previews imported theme data and handles exporting designs. |
| [`appearance/preview.rs`](appearance/preview.rs) | Renders the sample wallpaper, glass, accent and window controls locally. |
| [`appearance/tests.rs`](appearance/tests.rs) | Checks portable theme validation, names, presets, storage and color contrast. |
| [`accessibility/style.rs`](accessibility/style.rs) | Scales bundled font declarations for Aster and Lumen while retaining control dimensions. |
| [`locale.rs`](locale.rs) | Manages display language, date order and week start for the current profile. |
| [`locale/decorations.rs`](locale/decorations.rs) | Translates title bar and window decoration controls into Spanish. |
| [`locale/scenes.rs`](locale/scenes.rs) | Translates dynamic wallpaper settings and display choices. |
| [`locale/studio.rs`](locale/studio.rs) | Translates Theme Studio controls, status and error messages. |
| [`locale/transitions.rs`](locale/transitions.rs) | Translates switching and motion controls. |
| [`locale/dates.rs`](locale/dates.rs) | Formats dates and clock periods independently of alarm scheduling. |
| [`locale/spanish.rs`](locale/spanish.rs) | Supplies Spanish labels and guidance for the interface. |
| [`locale/capture.rs`](locale/capture.rs) | Localizes the Print Screen chooser, recording states and annotation controls. |
| [`locale/adaptive_sync.rs`](locale/adaptive_sync.rs) | Translates display refresh options and VRR status. |
| [`locale/appimage.rs`](locale/appimage.rs) | Translates AppImage launch and permission prompts. |
| [`locale/calculator.rs`](locale/calculator.rs) | Translates calculator actions and errors. |
| [`locale/devices.rs`](locale/devices.rs) | Translates hardware controls and device messages. |
| [`locale/diagnostics.rs`](locale/diagnostics.rs) | Translates performance checks and findings. |
| [`locale/extract.rs`](locale/extract.rs) | Translates archive extraction steps. |
| [`locale/gaming.rs`](locale/gaming.rs) | Translates Gaming Mode and overlay labels. |
| [`locale/history.rs`](locale/history.rs) | Translates system history controls and time ranges. |
| [`locale/launcher.rs`](locale/launcher.rs) | Translates Start views and application groups. |
| [`locale/settings_forms.rs`](locale/settings_forms.rs) | Translates Settings forms and their actions. |
| [`locale/startup_apps.rs`](locale/startup_apps.rs) | Translates Startup Manager controls and launch status. |
| [`locale/startup_insights.rs`](locale/startup_insights.rs) | Translates sign-in history and process evidence. |
| [`locale/project_windows.rs`](locale/project_windows.rs) | Translates app reopening and project window actions. |
| [`locale/advanced_search.rs`](locale/advanced_search.rs) | Translates file filters and saved searches. |
| [`locale/tray.rs`](locale/tray.rs) | Translates tray commands and messages. |
| [`locale/widgets.rs`](locale/widgets.rs) | Translates the widget gallery and desktop tools. |
| [`locale/window_tools.rs`](locale/window_tools.rs) | Translates window groups, tabs and arrangement controls. |

### Settings backups

| File | Responsibility |
| --- | --- |
| [`shell/time_machine.rs`](shell/time_machine.rs) | Connects [checkpoints](backups/timeline.rs), [individual fields](backups/selection.rs), [window review](shell/time_machine/review.rs) and the [optional preference monitor](shell/time_machine/watch.rs) to Settings. |
| [`shell/presentation.rs`](shell/presentation.rs) | Coordinates Presentation Mode, [covered tools](shell/presentation/guard.rs) and the [Settings switch](shell/presentation/controls.rs). |
| [`backups.rs`](backups.rs) | Compares groups of settings and schedules a restore or undo. |
| [`backups/files.rs`](backups/files.rs) | Bounds file sizes and protects existing files during export. |
| [`backups/picker.rs`](backups/picker.rs) | Keeps backup file selection inside the Settings window. |
| [`backups/schema.rs`](backups/schema.rs) | Lists the preferences eligible for transfer between profiles. |
| [`backups/recovery.rs`](backups/recovery.rs) | Rolls back interrupted restores while preserving subsequent edits. |
| [`backups/tests.rs`](backups/tests.rs) | Checks private data exclusions, malformed backups and rollback. |

## Projects and AI

[Project Workspaces](../docs/workspaces.md) · [Agent Center](../docs/agents.md) · [Project context](../docs/agent-context.md) · [Aster Guide](../docs/aster-guide.md) · [Client integrations](../docs/client-integrations.md) · [Local MCP](../docs/mcp-clients.md)

### Project Workspaces

| File | Responsibility |
| --- | --- |
| [`workspaces.rs`](workspaces.rs) | Associates profiles with folders, validates paths and rejects edits made against stale workspace data. |
| [`workspaces/picker.rs`](workspaces/picker.rs) | Opens folders, switches or archives projects and edits workspace permissions. |
| [`workspaces/history.rs`](workspaces/history.rs) | Resumes interrupted deletion of saved chats and agent results. |
| [`shell/projects.rs`](shell/projects.rs) | Saves pending changes before switching widgets, launcher state, terminals and AI sessions together. |
| [`shell/projects/transition.rs`](shell/projects/transition.rs) | Transitions between workspace wallpapers and shortens or cancels interrupted animations. |
| [`shell/projects/apps.rs`](shell/projects/apps.rs) | Stores each project’s app list and the decision to pass the folder to each app. |
| [`shell/projects/apps/reopen.rs`](shell/projects/apps/reopen.rs) | Reviews a workspace’s launch list and rechecks the approved apps at sign-in. |

### Assistant and desktop guide

| File | Responsibility |
| --- | --- |
| [`assistant.rs`](assistant.rs) | Switches between local chat and desktop command handling. |
| [`assistant/actions.rs`](assistant/actions.rs) | Presents action suggestions for review and passes task drafts to Agent Center. |
| [`assistant/explain.rs`](assistant/explain.rs) | Rechecks the selected local model and reviewed text. Displays a plain reply outside conversation history and command handling. |
| [`shell/reports.rs`](shell/reports.rs) | Routes reports and reviewed evidence to a workspace and retires pending requests at lock or permission changes. |
| [`support.rs`](support.rs) · [review](support/review.rs) · [field](support/field.rs) | Builds a local draft with an editable review and separate, explicit copy and handoff actions. |
| [Evidence](support/evidence.rs) · [journal](support/logs.rs) · [privacy filters](support/scrub.rs) | Collects only selected sources and masks common sensitive details before review. |
| [`support/image.rs`](support/image.rs) | Passes a user-selected screenshot through Studio and accepts the edited pixels. |
| [`assistant/markdown.rs`](assistant/markdown.rs) | Renders model replies as formatted text, tables and copyable code blocks. |
| [`assistant/ollama.rs`](assistant/ollama.rs) | Filters remote model aliases and performs local Ollama requests asynchronously. |
| [`assistant/monitor.rs`](assistant/monitor.rs) | Shows the local Ollama model inventory and pauses optional polling while the monitor is inactive. |
| [`assistant/workspace.rs`](assistant/workspace.rs) | Routes incoming replies and saved chat history to the originating project. |
| [`guidance.rs`](guidance.rs) | Supplies the bundled desktop guide to models and connects supported requests to Aster actions. |
| [`guidance/intent.rs`](guidance/intent.rs) | Recognizes complete requests while ignoring commands inside quoted text. |
| [`guidance/view.rs`](guidance/view.rs) | Shows the offline guide and the instructions included in Ollama requests. |

### Task queue and context

| File | Responsibility |
| --- | --- |
| [`agents.rs`](agents.rs) | Maintains a draft per project and dispatches one task at a time. |
| [`agents/model.rs`](agents/model.rs) | Defines agent roles, attachment limits and task history records. |
| [`agents/delivery.rs`](agents/delivery.rs) | Keeps queued requests tied to the client selected during review. |
| [`agents/activity.rs`](agents/activity.rs) | Records activity without retaining prompts or file paths. |
| [`agents/context.rs`](agents/context.rs) | Inventories directory entries and metadata, then screens text on explicit preview requests. |
| [`agents/context/search.rs`](agents/context/search.rs) | Limits local text search to eligible project files and checks selected excerpts before attachment. |
| [`agents/context/search/tests.rs`](agents/context/search/tests.rs) | Exercises bounded searches, cancellation, skipped files and excerpt validation. |
| [`agents/context/files.rs`](agents/context/files.rs) | Restricts file previews and Git metadata reads to the project root. |
| [`agents/context/report.rs`](agents/context/report.rs) | Infers likely languages and entry points from filenames. |
| [`agents/context/tests.rs`](agents/context/tests.rs) | Exercises scan bounds and safeguards for individual file previews. |
| [`agents/sources.rs`](agents/sources.rs) | Loads requested previews and attaches selected text to a task. |

### Agent Center screens

| File | Responsibility |
| --- | --- |
| [`agents/view.rs`](agents/view.rs) | Assembles task navigation, the active page and recent results. |
| [`agents/view/compose.rs`](agents/view/compose.rs) | Collects instructions and attachments for review before sending. |
| [`agents/view/search.rs`](agents/view/search.rs) | Lets the user inspect matching lines and choose which excerpts to add to the task. |
| [`agents/view/destination.rs`](agents/view/destination.rs) | Checks a selected AI client on request. |
| [`agents/view/manual.rs`](agents/view/manual.rs) | Shows the exact text available to copy into another chat. |
| [`agents/view/project.rs`](agents/view/project.rs) | Displays the project overview and searchable file previews. |
| [`agents/view/results.rs`](agents/view/results.rs) | Shows replies and lets users reuse an earlier prompt. |
| [`agents/view/actions_page.rs`](agents/view/actions_page.rs) | Presents proposed edits and the inputs to each check before approval. |
| [`agents/view/activity_page.rs`](agents/view/activity_page.rs) | Lists active requests, prior approvals and available undo actions. |
| [`agents/view/activity_settings.rs`](agents/view/activity_settings.rs) | Configures retention of approvals and undo data by workspace. |

### Reviewed edits and commands

| File | Responsibility |
| --- | --- |
| [`agents/actions.rs`](agents/actions.rs) | Separates permission to edit files from permission to run checks and prepares one-time approvals. |
| [`agents/actions/files.rs`](agents/actions/files.rs) | Rechecks file identity and content before installing reviewed text. |
| [`agents/actions/diff.rs`](agents/actions/diff.rs) | Produces a unified diff for the review screen in linear time. |
| [`agents/actions/undo.rs`](agents/actions/undo.rs) | Keeps a bounded set of inverse edits and drops them on permission changes. |
| [`agents/actions/commands.rs`](agents/actions/commands.rs) | Runs supported checks in isolation against copies of the reviewed files. |
| [`agents/actions/filter.rs`](agents/actions/filter.rs) | Restricts system calls available to sandboxed Python tests. |
| [`agents/actions/worker.rs`](agents/actions/worker.rs) | Moves file review and check execution off the GTK thread. |
| [`agents/actions/tests.rs`](agents/actions/tests.rs) | Exercises stale edits, metadata preservation and command isolation. |
| [`agents/actions/tests/panel.rs`](agents/actions/tests/panel.rs) | Checks edit approval, cancellation and undo through the Agent Center interface. |

### Outbound AI clients

| File | Responsibility |
| --- | --- |
| [`clients.rs`](clients.rs) | Checks executable identities and keeps provider credentials out of unrelated apps. |
| [`clients/process.rs`](clients/process.rs) | Isolates client processes and limits runtime and reply size. |
| [`clients/claude.rs`](clients/claude.rs) | Disables tools, MCP and command expansion for a Claude Code print request. |
| [`clients/codex.rs`](clients/codex.rs) | Requires confirmation of an empty tool catalog before starting a Codex turn. |
| [`clients/gemini.rs`](clients/gemini.rs) | Verifies the pinned Gemini CLI archive and rejects prompts that trigger file expansion. |
| [`clients/tests.rs`](clients/tests.rs) | Exercises discovery, changed executables and replies that echo credentials. |

### Local MCP bridge

| File | Responsibility |
| --- | --- |
| [`mcp.rs`](mcp.rs) | Applies sharing preferences and expires unanswered requests. |
| [`mcp/protocol.rs`](mcp/protocol.rs) | Negotiates protocol versions and decodes tool and guide requests. |
| [`mcp/tools.rs`](mcp/tools.rs) | Validates tool arguments and plans the requested desktop operation. |
| [`mcp/review.rs`](mcp/review.rs) | Binds approval to the exact operation shown in the desktop. |
| [`mcp/transport.rs`](mcp/transport.rs) | Checks local socket ownership and bounds the size of each message. |
| [`mcp/transport/stdio.rs`](mcp/transport/stdio.rs) | Handles cancellation and closed pipes while waiting for approval. |
| [`mcp/view.rs`](mcp/view.rs) | Displays sharing preferences and individual requests for review. |

## Applications and windows

[Start and Quick Launch](../docs/launcher.md) · [Default applications](../docs/default-apps.md) · [Taskbar and Dock](../docs/taskbar.md) · [Windows](../docs/windows.md) · [Terminal](../docs/terminal.md)

### Start Menu, Quick Launcher and Default Apps

| File | Responsibility |
| --- | --- |
| [`launcher.rs`](launcher.rs) | Restores Start preferences, favorites and pins when the active project changes. |
| [`launcher/catalog.rs`](launcher/catalog.rs) | Discovers installed apps through GIO, caches entries and ranks typed queries. |
| [`launcher/index.rs`](launcher/index.rs) | Maps desktop IDs and unambiguous aliases to application entries. |
| [`launcher/folders.rs`](launcher/folders.rs) | Groups local applications by category and first letter for Start. |
| [`launcher/browser.rs`](launcher/browser.rs) | Pages through search results and announces the keyboard selection. |
| [`launcher/browser/navigation.rs`](launcher/browser/navigation.rs) | Combines the Start view selector with the current folder breadcrumb. |
| [`launcher/wayland_tests/folders.rs`](launcher/wayland_tests/folders.rs) | Exercises folder navigation and searching in Start. |
| [`launcher/actions.rs`](launcher/actions.rs) | Anchors the shared Start and taskbar menus to the selected app. |
| [`launcher/order.rs`](launcher/order.rs) | Persists one order for built-in tools and pinned apps using distinct identifiers. |
| [`launcher/pins.rs`](launcher/pins.rs) | Propagates pin changes between Start, the taskbar and Dock. |
| [`launcher/settings.rs`](launcher/settings.rs) | Previews layout and accent in both Settings and the Start Menu editor. |
| [`launcher/wayland_tests.rs`](launcher/wayland_tests.rs) | Checks Wayland launch behavior, removed app entries and project favorites. |
| [`default_apps.rs`](default_apps.rs) | Reviews proposed handler changes for individual file types. |
| [`default_apps/catalog.rs`](default_apps/catalog.rs) | Validates app identities and current MIME defaults before saving a choice. |
| [`default_apps/catalog/tests.rs`](default_apps/catalog/tests.rs) | Tests desktop IDs, duplicate selections and profile write safeguards. |

### Taskbar and Dock

| File | Responsibility |
| --- | --- |
| [`panel.rs`](panel.rs) | Builds the taskbar or Dock and reflects changes in projects, agent activity and notifications. |
| [`panel/model.rs`](panel/model.rs) | Defines panel styles and the rules for deciding when a window covers the panel. |
| [`panel/icons.rs`](panel/icons.rs) | Draws built-in controls alongside themed application icons. |
| [`panel/order.rs`](panel/order.rs) | Preserves tray order independently of project shortcuts. |
| [`panel/preferences.rs`](panel/preferences.rs) | Edits appearance, hiding behavior and the set of visible tray items. |
| [`panel/preferences/family.rs`](panel/preferences/family.rs) | Presents the panel font family picker. |
| [`panel/preferences/animation.rs`](panel/preferences/animation.rs) | Previews separate hide and reveal transitions for the Taskbar and Dock. |
| [`panel/motion.rs`](panel/motion.rs) | Calculates reversible panel motion and opacity. |
| [`panel/wave.rs`](panel/wave.rs) | Places the Dock wave above windows while preserving clicks and dragging. |
| [`panel/wave/curve.rs`](panel/wave/curve.rs) | Calculates the position and scale of neighboring icons. |
| [`panel/wave/icon.rs`](panel/wave/icon.rs) | Draws enlarged icons for Dock magnification. |
| [`shell/tests/panel/motion.rs`](shell/tests/panel/motion.rs) | Checks hide and reveal choices and the settings preview. |
| [`shell/tests/panel/wave.rs`](shell/tests/panel/wave.rs) | Checks Dock wave input, layout, motion and accessibility. |
| [`panel/visibility.rs`](panel/visibility.rs) | Responds to pointer entry, screen edges and window overlap to show or hide the panel. |
| [`tasks.rs`](tasks.rs) | Fits pins and running window groups into a scrollable strip. |
| [`tasks/model.rs`](tasks/model.rs) | Matches windows to saved pins and keeps ambiguous matches separate. |
| [`tasks/button.rs`](tasks/button.rs) | Launches an app or offers actions for its open windows. |
| [`tasks/order.rs`](tasks/order.rs) | Handles shortcut drags while excluding transient window entries from the saved order. |
| [`tasks/preview.rs`](tasks/preview.rs) | Follows launch process lifetimes and service ownership in the standalone preview without reading the host window list. |
| [`tasks/projects.rs`](tasks/projects.rs) | Tracks assignments and per-project focus, filters the task strip and asks the compositor to switch the visible windows. |
| [`tasks/tests.rs`](tasks/tests.rs) | Exercises pin dragging, context menus and grouped window actions on Wayland. |
| [`tasks/tests/launches.rs`](tasks/tests/launches.rs) | Exercises app launches, browser handoffs, D-Bus batches and Lumen file handlers on a private bus. |
| [`tasks/tests/projects.rs`](tasks/tests/projects.rs) | Checks project launch lists and per-window assignments in Settings and task menus. |

### Wayland windows and protocol definitions

The [project window extension](../compositor/src/aster-project-windows-v1.xml) is specific to Aster. The other XML files retain their upstream names for compatibility. See the [protocol notes](windows/protocols/README.md) for their origin.

| File | Responsibility |
| --- | --- |
| [`windows.rs`](windows.rs) | Reports window changes and panel coverage on Aster outputs. |
| [`windows/model.rs`](windows/model.rs) | Tracks geometry, state and workspace membership by stable window ID. |
| [`windows/tests.rs`](windows/tests.rs) | Checks window actions under Aster and verifies isolation from the host desktop in preview mode. |
| [`windows/protocols.rs`](windows/protocols.rs) | Generates Wayland client bindings from the bundled toplevel protocols. |
| [`windows/protocols/README.md`](windows/protocols/README.md) | Records the upstream revision, licenses and legacy workspace dependency. |
| [`cosmic-toplevel-info-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-toplevel-info-unstable-v1.xml) | Defines events for window titles, application IDs, geometry and state. |
| [`cosmic-toplevel-management-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-toplevel-management-unstable-v1.xml) | Defines requests to activate, minimize and close windows. |
| [`cosmic-workspace-unstable-v1.xml`](windows/protocols/cosmic-0.2.0/cosmic-workspace-unstable-v1.xml) | Supplies legacy workspace types referenced by the toplevel definitions. |

### Drop-Down Terminal

| File | Responsibility |
| --- | --- |
| [`terminal.rs`](terminal.rs) | Creates the drawer on demand and retains its tabs while hidden. |
| [`terminal/vte.rs`](terminal/vte.rs) | Binds GTK 3 to VTE 0.72+ for interactive shells, selections and bounded terminal excerpts. |
| [`terminal/workspaces.rs`](terminal/workspaces.rs) | Keeps each project’s live terminal tabs together across switches. |
| [`terminal/geometry.rs`](terminal/geometry.rs) | Fits the drawer’s saved size and position to the available area. |
| [`terminal/drag.rs`](terminal/drag.rs) | Detaches the drawer as the user drags it away from the top and reattaches it on return. |
| [`terminal/troubleshoot.rs`](terminal/troubleshoot.rs) | Prepares a reviewable troubleshooting draft from a selection or a limited tail of terminal text. |
| [`terminal/appearance.rs`](terminal/appearance.rs) | Validates the font and applies opacity to the terminal background. |
| [`terminal/settings.rs`](terminal/settings.rs) | Keeps the settings popover steady as the user adjusts appearance and geometry. |
| [`terminal/settings/preview.rs`](terminal/settings/preview.rs) | Shows sample text and a draggable miniature drawer in Settings. |
| [`terminal/tests.rs`](terminal/tests.rs) | Exercises live tabs, shortcuts and appearance changes. |
| [`terminal/tests/preferences.rs`](terminal/tests/preferences.rs) | Checks the Settings page before and after the first terminal opens. |
| [`terminal/tests/workspaces.rs`](terminal/tests/workspaces.rs) | Verifies working directories and shell state across project switches. |

## Tray and calendar

[System Tray](../docs/tray.md) · [Application indicators](../docs/indicators.md) · [Calendar](../docs/calendar.md)

### Clipboard and Recycle Bin

| File | Responsibility |
| --- | --- |
| [`tray.rs`](tray.rs) | Keeps clipboard history and trash monitoring active between visits. |
| [`tray/clipboard.rs`](tray/clipboard.rs) | Checks offered clipboard formats and honors private content hints before reading data. |
| [`tray/clipboard/history.rs`](tray/clipboard/history.rs) | Maintains a searchable, memory-limited list of distinct copies. |
| [`tray/trash.rs`](tray/trash.rs) | Monitors the home trash directory, refreshes the preview and opens the full bin in Lumen. |
| [`tray/trash/files.rs`](tray/trash/files.rs) | Rechecks metadata and original paths before restoring an item. |
| [`tray/trash/empty.rs`](tray/trash/empty.rs) | Counts the whole home bin for Lumen and the tray, then removes reviewed entries after confirmation. |
| [`tray/trash/empty/tests.rs`](tray/trash/empty/tests.rs) | Checks cancellation, stale reviews, links and interrupted directory removal in temporary bins. |
| [`tray/integration.rs`](tray/integration.rs) | Exercises clipboard transfers, restoration and confirmed emptying with a temporary home. |

### Notifications and system status

| File | Responsibility |
| --- | --- |
| [`tray/notifications.rs`](tray/notifications.rs) | Presents banners, calendar reminders and a session inbox. |
| [`tray/notifications/bus.rs`](tray/notifications/bus.rs) | Limits notification service registration to a verified Aster login or private nested bus. |
| [`tray/notifications/model.rs`](tray/notifications/model.rs) | Tracks notification replacements and expiry in a bounded history. |
| [`tray/notifications/integration.rs`](tray/notifications/integration.rs) | Exercises service ownership, quiet mode and banner expiry with D-Bus clients. |
| [`tray/system.rs`](tray/system.rs) | Takes a resource snapshot when the overview opens or the user requests a refresh. |
| [`tray/system/readings.rs`](tray/system/readings.rs) | Reads Linux counters and groups resident memory by app. |
| [`tray/system/hardware.rs`](tray/system/hardware.rs) | Samples GPU load, VRAM and available CPU and GPU temperatures from local providers. |
| [`tray/system/hardware/tests.rs`](tray/system/hardware/tests.rs) | Tests hardware readings and unavailable sensors. |
| [`tray/system/diagnostics.rs`](tray/system/diagnostics.rs) | Presents a short performance check and its findings. |
| [`tray/system/diagnostics/model.rs`](tray/system/diagnostics/model.rs) | Derives findings from frame and resource measurements. |
| [`tray/system/diagnostics/record.rs`](tray/system/diagnostics/record.rs) | Collects measurements for the current check. |
| [`tray/system/diagnostics/tests.rs`](tray/system/diagnostics/tests.rs) | Checks performance analysis against controlled input. |
| [`tray/system/history.rs`](tray/system/history.rs) | Provides time ranges and resource history controls. |
| [`tray/system/history/chart.rs`](tray/system/history/chart.rs) | Draws resource graphs over the selected interval. |
| [`tray/system/history/model.rs`](tray/system/history/model.rs) | Maintains sample ranges and shared CPU baselines. |
| [`tray/system/history/overlay.rs`](tray/system/history/overlay.rs) | Feeds read-only sensor data to the overlay independently of history recording. |
| [`tray/system/history/record.rs`](tray/system/history/record.rs) | Collects resource samples for the history view. |
| [`tray/system/history/tests.rs`](tray/system/history/tests.rs) | Verifies history calculations and graph behavior. |
| [`tray/system/tasks.rs`](tray/system/tasks.rs) | Presents a sortable task list and a foreground-only exit confirmation. |
| [`tray/system/tasks/process.rs`](tray/system/tasks/process.rs) | Verifies user and process identity, protects session processes and signals the reviewed process by its kernel handle. |
| [`tray/system/tasks/process/tests.rs`](tray/system/tasks/process/tests.rs) | Exercises process identity checks for task actions. |
| [`tray/system/audio.rs`](tray/system/audio.rs) | Makes explicit requests to query or change shared volume and mute state. |
| [`tray/system/tests.rs`](tray/system/tests.rs) | Checks resource readings and sound controls with simulated devices. |

### Application indicators

| File | Responsibility |
| --- | --- |
| [`indicators.rs`](indicators.rs) | Hosts StatusNotifier items in Aster’s own session and leaves the Plasma preview disconnected. |
| [`indicators/bus.rs`](indicators/bus.rs) | Ties registrations and click requests to the original D-Bus owner. |
| [`indicators/data.rs`](indicators/data.rs) | Validates item properties and chooses an icon at panel size. |
| [`indicators/artwork.rs`](indicators/artwork.rs) | Selects bundled tray artwork for recognized applications. |
| [`indicators/preferences.rs`](indicators/preferences.rs) | Separates saved icon choices from per-registration visibility in Settings. |
| [`indicators/menu.rs`](indicators/menu.rs) | Fetches application submenus through DBusMenu when opened. |
| [`indicators/strip.rs`](indicators/strip.rs) | Releases menus and service names as the panel closes. |

### Calendar

| File | Responsibility |
| --- | --- |
| [`calendar.rs`](calendar.rs) | Schedules reminders from the taskbar clock. |
| [`calendar/view.rs`](calendar/view.rs) | Presents month navigation, the selected day’s agenda and pending alerts. |
| [`calendar/grid.rs`](calendar/grid.rs) | Aligns day numbers, selection and keyboard focus in the month grid. |
| [`calendar/model.rs`](calendar/model.rs) | Calculates local date ranges, recurring alerts and snooze times across clock changes. |
| [`calendar/editor.rs`](calendar/editor.rs) | Edits event durations, tasks and alarms inside the clock menu. |
| [`calendar/editor/clock.rs`](calendar/editor/clock.rs) | Uses the selected 12-hour or 24-hour format for start, end, due and alarm fields. |
| [`calendar/picker.rs`](calendar/picker.rs) | Selects another date while preserving the current draft. |
| [`calendar/draft.rs`](calendar/draft.rs) | Validates entries proposed by clients and leaves saving to the user in the editor. |
| [`calendar/color.rs`](calendar/color.rs) | Checks event colors and groups markers for overlapping entries. |
| [`calendar/dots.rs`](calendar/dots.rs) | Paints event markers and color choices without allocating a widget per dot. |
| [`calendar/tests.rs`](calendar/tests.rs) | Checks inclusive date ranges, midnight endings and recurring alarms. |

## Devices and displays

[Device controls](../docs/devices.md) · [Displays](../docs/displays.md) · [Keyboard Layouts](../docs/layouts.md) · [Screen Sharing](../docs/portals.md)

### Hardware controls

| File | Responsibility |
| --- | --- |
| [`devices.rs`](devices.rs) | Opens hardware controls without running a permanent device monitor. |
| [`devices/model.rs`](devices/model.rs) | Associates each operation with a specific device and timeout. |
| [`devices/bus.rs`](devices/bus.rs) | Opens short-lived system bus connections for device requests. |
| [`devices/view.rs`](devices/view.rs) | Cancels scans and outstanding confirmations when the user leaves the page. |
| [`devices/audio/mixer/profiles.rs`](devices/audio/mixer/profiles.rs) | Matches saved apps and outputs, watches playback changes and coordinates the Audio Profiles editor. |
| [`devices/audio.rs`](devices/audio.rs) | Rechecks mixer identities before changing speakers or microphones. |
| [`devices/audio/quick.rs`](devices/audio/quick.rs) | Revalidates the chosen output before applying a tray volume change. |
| [`devices/audio/mixer.rs`](devices/audio/mixer.rs) | Groups playback streams by application and routes mixer requests. |
| [`devices/audio/mixer/panel.rs`](devices/audio/mixer/panel.rs) | Exposes per-app volume, mute and output choices. |
| [`devices/audio/mixer/tests.rs`](devices/audio/mixer/tests.rs) | Tests stream discovery, routing and idle polling. |
| [`devices/network.rs`](devices/network.rs) | Lists NetworkManager access points and verifies the target when joining Wi-Fi. |
| [`devices/bluetooth.rs`](devices/bluetooth.rs) | Limits discovery to the active page and handles pairing through BlueZ. |
| [`devices/power.rs`](devices/power.rs) | Reads battery status and controls backlight brightness and power profiles. |
| [`devices/fixture.rs`](devices/fixture.rs) | Simulates discovery, stale targets and rejected requests offline. |

### Monitors

| File | Responsibility |
| --- | --- |
| [`displays/profiles.rs`](displays/profiles.rs) | Stores named monitor setups and validates compatibility before handing changes to the display trial. |
| [`displays.rs`](displays.rs) | Presents display options and asks the user to confirm a trial layout. |
| [`displays/report.rs`](displays/report.rs) | Reads display scale, output mode, color processing and profile type for a report, omitting serial numbers and profile paths. |
| [`displays/form.rs`](displays/form.rs) | Links search results to individual controls and keeps the draft summary and actions current. |
| [`displays/modes.rs`](displays/modes.rs) | Offers compatible resolutions and refresh rates, precise scale and rotation. |
| [`displays/diagram.rs`](displays/diagram.rs) | Aligns monitors using pointer dragging or arrow keys. |
| [`displays/color.rs`](displays/color.rs) | Presents per-display brightness, color, HDR and motion settings and shared X11 scaling. |
| [`displays/color/profiles.rs`](displays/color/profiles.rs) | Loads a bounded local ICC or ICM file and selects a calibrated RGB profile. |
| [`displays/calibration.rs`](displays/calibration.rs) | Builds an HDR white reference and a clearly labeled SDR fallback for the timed trial. |
| [`displays/calibration/client.rs`](displays/calibration/client.rs) | Tags the PQ reference on a Wayland subsurface when supported. |
| [`displays/confirm.rs`](displays/confirm.rs) | Shows the applied display mode and countdown in a compact confirmation dialog. |
| [`displays/layout.rs`](displays/layout.rs) | Validates rotations and positions and protects newer layouts during rollback. |
| [`displays/wire.rs`](displays/wire.rs) | Submits changes against the latest Wayland output serial. |
| [`displays/adaptive_sync.rs`](displays/adaptive_sync.rs) | Manages per-output Adaptive Sync choices and capabilities. |
| [`displays/tests/adaptive_sync.rs`](displays/tests/adaptive_sync.rs) | Checks availability and saved VRR settings. |
| [`displays/tests/picture.rs`](displays/tests/picture.rs) | Tests picture capability checks, rollback, search, ICC import and compact Settings layouts. |
| [`displays/wire/tests.rs`](displays/wire/tests.rs) | Exercises display protocol requests and timing. |
| [`displays/wire/tests/transcript.rs`](displays/wire/tests/transcript.rs) | Provides protocol transcripts for display tests. |
| [`displays/guard.rs`](displays/guard.rs) | Runs the confirmation deadline in a separate process so a stalled shell can still revert. |
| [`displays/resume.rs`](displays/resume.rs) | Recommits the active modes after a QEMU guest with virtio-gpu wakes up. |
| [`displays/protocols.rs`](displays/protocols.rs) | Generates the WLR, COSMIC and Aster output management clients. |
| [`aster-output-management-v1.xml`](../compositor/src/aster-output-management-v1.xml) | Attaches per-display capabilities, picture state and requests to WLR transactions. |
| [`picture.rs`](../compositor/src/picture.rs) | Validates and encodes picture settings shared by the compositor and shell. |
| [`icc.rs`](../compositor/src/icc.rs) | Reads RGB monitor calibration matrices and tone curves. |
| [`wlr-output-management-unstable-v1.xml`](displays/protocols/wlr-output-management-unstable-v1.xml) | Defines the wlroots requests for applying monitor settings together. |
| [`cosmic-output-management-unstable-v1.xml`](displays/protocols/cosmic-output-management-unstable-v1.xml) | Extends output management with precise scale and mirroring options. |
| [`displays/tests.rs`](displays/tests.rs) | Covers rotation, monitor replacement and rollback conflicts. |

### Keyboard Layouts and capture portals

| File | Responsibility |
| --- | --- |
| [`layouts.rs`](layouts.rs) | Restricts keyboard layout changes to a verified Aster login. |
| [`layouts/catalog.rs`](layouts/catalog.rs) | Searches XKB layout names, language variants and codes. |
| [`layouts/editor.rs`](layouts/editor.rs) | Lets users preview and reorder layouts before applying them. |
| [`layouts/config.rs`](layouts/config.rs) | Saves supported keyboard groups and preserves custom keymaps. |
| [`layouts/xkb.rs`](layouts/xkb.rs) | Compiles proposed groups against system XKB data before applying changes. |
| [`layouts/tests.rs`](layouts/tests.rs) | Checks variants, stale settings and four simultaneous groups. |
| [`portals.rs`](portals.rs) | Ends active capture on lock or logout and stops a sharing test when it expires. |
| [`portals/capture.rs`](portals/capture.rs) | Owns one confirmed capture at a time, the panel indicator and the lock and cancellation paths. |
| [`portals/capture/chooser.rs`](portals/capture/chooser.rs) | Lists sources, previews the scaled display dimensions and collects options for one capture. |
| [`portals/capture/area.rs`](portals/capture/area.rs) | Maps mouse and keyboard selections to original display pixels and shows the scaled recording dimensions. |
| [`portals/capture/preferences.rs`](portals/capture/preferences.rs) | Shares the quality, scale and frame rate controls with the chooser. Saves defaults, delay and pointer options in Screen Sharing. |
| [`portals/capture/picture.rs`](portals/capture/picture.rs) | Manages the read-only Picture-in-Picture window. |
| [`portals/capture/picture/layout.rs`](portals/capture/picture/layout.rs) | Fits a floating view around the selected capture region. |
| [`portals/frames.rs`](portals/frames.rs) | Verifies the Wayland peer and receives image capture events off the GTK thread. |
| [`portals/frames/sources.rs`](portals/frames/sources.rs) | Resolves the selected output or window again by compositor identity. |
| [`portals/frames/buffer.rs`](portals/frames/buffer.rs) | Validates shared memory layouts and maps output rotations and reflections. |
| [`portals/live.rs`](portals/live.rs) | Delivers cropped live frames with one outstanding frame per view. |
| [`portals/previews.rs`](portals/previews.rs) | Coordinates capture permission and revocation for task buttons and 3D Alt+Tab. |
| [Carousel streams](portals/previews/cards.rs) · [tests](portals/previews/cards/tests.rs) | Schedules short-lived window reads, bounds the buffer pool and cancels work when a card disappears. |
| [`portals/recording.rs`](portals/recording.rs) | Schedules frames in real time and stops safely when the selected source disappears. |
| [`portals/capture/studio.rs`](portals/capture/studio.rs) | Shares audio, encoder and replay controls across Settings and Print Screen. Keeps unsaved replay available for retry. |
| [Encoder](portals/recording/encoder.rs) · [backend](portals/recording/backend.rs) | Probes optional hardware before recording, scales frames and bounds the input queue. |
| [`portals/recording/audio.rs`](portals/recording/audio.rs) | Checks PipeWire sources, streams only selected audio and reports disconnection to the recorder. |
| [`portals/recording/replay.rs`](portals/recording/replay.rs) | Limits replay in memory and reconstructs a playable clip starting at a keyframe. |
| [`portals/recording/output.rs`](portals/recording/output.rs) | Stages private WebM and MKV clips and publishes completed files without replacing existing entries. |
| [Clip editor](clip_editor.rs) · [layout](clip_editor/layout.rs) · [media](clip_editor/media.rs) | Previews a local file, sets trim bounds, runs restricted media helpers and verifies a WebM or GIF copy before saving. |
| [`portals/capture/tests.rs`](portals/capture/tests.rs) | Checks review, lock, cancellation, recording controls and compact layouts. |
| [`portals/frames/tests.rs`](portals/frames/tests.rs) | Measures pixels, pointer visibility and orientation against real compositor output in a test session. |
| [`portals/recording/tests.rs`](portals/recording/tests.rs) | Compares decoded detail and file size across presets. Checks crop boundaries, timing, stop requests, output failures and source loss. |
| [`portals/protocol.rs`](portals/protocol.rs) | Validates screen selections and PipeWire connections on a dedicated session bus connection. |
| [`portals/view.rs`](portals/view.rs) | Shows portal support and offers screenshot and screen sharing checks. |

## Lumen file manager

[Lumen guide](../docs/lumen.md) · [Show File Thumbnails](../docs/lumen.md#show-file-thumbnails) · [Default Apps](../docs/default-apps.md)

**Aster Settings → Apps & Tools → Lumen** and the **F10 → Show File Thumbnails** menu share a profile preference, enabled by default. Only visible local files enter the thumbnail queue. Each visible pane has one thumbnail worker and an in-memory cache of up to 128 results. The selected-file preview pane has its own cancellation and size limits.

Use the [private Wayland harness](../tests/README.md#graphical-checks) for graphical tests. Run `scripts/test-wayland thumbnail_lifecycle` for the list, grid and Settings switch, or `scripts/test-wayland lumen::preview::thumbnail` for isolated decoders. Recycle Bin tests must use temporary bins or the harness’s disposable home. Never run deletion tests against a real user’s bin.

### Navigation and devices

| File | Responsibility |
| --- | --- |
| [`lumen.rs`](lumen.rs) | Starts Lumen as an independent Wayland file manager. |
| [`lumen/view.rs`](lumen/view.rs) | Assembles the title bar, file views and adjustable preview pane. |
| [`lumen/menu.rs`](lumen/menu.rs) | Positions context menus inside the available Lumen window area. |
| [`lumen/file_manager.rs`](lumen/file_manager.rs) | Handles folder, item and properties requests through FileManager1. |
| [`lumen/views.rs`](lumen/views.rs) | Stores layout, icon size and spacing preferences and switches the active file view. |
| [`lumen/views/folders.rs`](lumen/views/folders.rs) | Keeps bounded per-folder layout preferences separate from the Lumen defaults. |
| [`lumen/folder_sizes.rs`](lumen/folder_sizes.rs) | Schedules background folder totals and updates the visible listing. |
| [`lumen/folder_sizes/cache.rs`](lumen/folder_sizes/cache.rs) | Shares watched directory totals and handles invalidation. |
| [`lumen/folder_sizes/cache/tests.rs`](lumen/folder_sizes/cache/tests.rs) | Verifies cache eviction order and invalidation. |
| [`lumen/folder_sizes/session.rs`](lumen/folder_sizes/session.rs) | Transfers valid totals and watches to the Aster shell between launches. |
| [`lumen/folder_sizes/measure.rs`](lumen/folder_sizes/measure.rs) | Totals local folder contents in the background. |
| [`lumen/folder_sizes/watch.rs`](lumen/folder_sizes/watch.rs) | Tracks changes inside counted directories. |
| [`lumen/folder_sizes/integration.rs`](lumen/folder_sizes/integration.rs) | Tests the folder size service with filesystem changes. |
| [`lumen/views/controls.rs`](lumen/views/controls.rs) | Presents layout choices, shortcuts, size, spacing and reset controls in Lumen and Settings. |
| [`lumen/input.rs`](lumen/input.rs) | Connects keyboard and pointer handlers once and saves deliberate divider moves. |
| [`lumen/navigation.rs`](lumen/navigation.rs) | Keeps navigation history, selection and scroll position for each tab. |
| [`lumen/devices/space/status.rs`](lumen/devices/space/status.rs) | Updates free space for the open folder independently of the Devices sidebar. |
| [`lumen/devices/space/tests.rs`](lumen/devices/space/tests.rs) | Exercises capacity reporting for mounted drives. |
| [`lumen/places.rs`](lumen/places.rs) | Builds the sidebar from bookmarks, projects and XDG user folders. |
| [`lumen/listing.rs`](lumen/listing.rs) | Pages large folders and combines repeated changes to the current listing. |
| [`lumen/model.rs`](lumen/model.rs) | Performs bounded folder searches and sorts names in natural order. |
| [`lumen/search.rs`](lumen/search.rs) | Applies filters to the active pane and rechecks the selected location. |
| [`lumen/search/library.rs`](lumen/search/library.rs) | Provides keyboard controls to run and manage named searches. |
| [`lumen/search/store.rs`](lumen/search/store.rs) | Locks the private search library across processes and detects stale edits. |
| [`lumen/mount.rs`](lumen/mount.rs) | Detects bind mounts while walking folders for search or copy. |
| [`lumen/devices.rs`](lumen/devices.rs) | Mounts and ejects drives and tracks tabs affected by removal. |
| [`lumen/devices/space.rs`](lumen/devices/space.rs) | Queries drive capacity and available bytes asynchronously, rejecting stale mounts. |
| [`lumen/dividers.rs`](lumen/dividers.rs) | Restores the Places and Preview widths, manages keyboard resizing and follows Settings changes. |
| [`lumen/actions.rs`](lumen/actions.rs) | Routes file commands and rejects stale requests to open items. |
| [`lumen/associations.rs`](lumen/associations.rs) | Offers a one-time file handler or an explicit change of default app. |

### File Tools and split view

| File | Responsibility |
| --- | --- |
| [`lumen/split.rs`](lumen/split.rs) | Pairs two browsers, tracks active-pane keyboard ownership and checks cross-pane transfers. |
| [`lumen/appimage.rs`](lumen/appimage.rs) | Presents a review before running a local AppImage. |
| [`lumen/appimage/file.rs`](lumen/appimage/file.rs) | Validates the selected program and pins the file for review. |
| [`lumen/appimage/process.rs`](lumen/appimage/process.rs) | Starts the approved file by descriptor without a command shell. |
| [`lumen/appimage/tests.rs`](lumen/appimage/tests.rs) | Exercises validation, permissions and launch review. |
| [`lumen/tools.rs`](lumen/tools.rs) | Builds File Tools and validates each captured selection and destination before dispatch. |
| [`lumen/settings.rs`](lumen/settings.rs) | Shares File Tools preferences and four fixed launch requests with searchable Aster Settings. |
| [`lumen/network.rs`](lumen/network.rs) | Validates a server address and requests a runtime mount through KIO Fuse or GVfs. |
| [`lumen/tags.rs`](lumen/tags.rs) | Displays accessible color markers and tracks tags through renames and moves. |
| [`lumen/tags/store.rs`](lumen/tags/store.rs) | Serializes profile tag updates on a worker and preserves Unix filename bytes. |
| [`lumen/tags/browser.rs`](lumen/tags/browser.rs) | Filters saved tags and reveals items in their original folders. |
| [`lumen/shelf.rs`](lumen/shelf.rs) | Collects file identities across windows and reviews transfers without changing the clipboard. |
| [`lumen/shelf/tests.rs`](lumen/shelf/tests.rs) | Tests shelf capacity, dismissal, stale selections and mixed-folder transfers. |
| [`lumen/batch.rs`](lumen/batch.rs) | Snapshots a selection in listing order, presents the rename dialog and runs a reviewed batch. |
| [`lumen/batch/editor.rs`](lumen/batch/editor.rs) | Updates the live name preview and explains blocked actions. |
| [`lumen/batch/plan.rs`](lumen/batch/plan.rs) | Builds names and checks patterns, numbering, extensions and conflicts. |
| [`lumen/batch/apply.rs`](lumen/batch/apply.rs) | Applies no-replace renames and accounts for rollback or partial failure. |
| [`lumen/batch/fixture.rs`](lumen/batch/fixture.rs) | Shares disposable native-window test helpers for the file tools. |
| [`lumen/batch/tests.rs`](lumen/batch/tests.rs) | Checks rename previews, conflicts, stale paths and rollback. |
| [`lumen/archive.rs`](lumen/archive.rs) | Manages the archive viewer, cancellable loading and extraction. |
| [`lumen/archive/catalog.rs`](lumen/archive/catalog.rs) | Verifies entry names, declared sizes, types and source identity. |
| [`lumen/archive/reader.py`](lumen/archive/reader.py) | Reads ZIP and TAR streams inside the decoder sandbox, with no access to the destination. |
| [`lumen/archive/extract.rs`](lumen/archive/extract.rs) | Stages private output below a pinned directory and publishes without replacing an existing folder. |
| [`lumen/archive/viewer.rs`](lumen/archive/viewer.rs) | Handles directory navigation, archive-wide filtering, paging and selection. |
| [`lumen/archive/tests.rs`](lumen/archive/tests.rs) | Covers archive formats, cancellation, damaged files and a sandboxed extraction. |
| [`lumen/inspect.rs`](lumen/inspect.rs) | Runs cancellable checksums, disk usage and duplicate scans on workers. |
| [`lumen/inspect/walk.rs`](lumen/inspect/walk.rs) | Bounds directory traversal and accounts for allocated space and file size. |
| [`lumen/inspect/files.rs`](lumen/inspect/files.rs) | Computes digests and checks candidate duplicate groups byte for byte. |
| [`lumen/inspect/results.rs`](lumen/inspect/results.rs) | Renders file verification, usage bars, drill-down and file groups. |
| [`lumen/inspect/tests.rs`](lumen/inspect/tests.rs) | Checks byte comparisons, read limits, sparse content, identities and the inspection windows. |
| [`lumen/tests/workbench.rs`](lumen/tests/workbench.rs) | Exercises pane focus, real transfers, tags, Settings, network cancellation and Spanish with larger text. |

### Icons and browser checks

| File | Responsibility |
| --- | --- |
| [`lumen/icons.rs`](lumen/icons.rs) | Caches SVG icons at the sizes needed by each file view. |
| [`lumen/icons/classify.rs`](lumen/icons/classify.rs) | Chooses icons using metadata, extensions and MIME hints. |
| [`lumen/icons/fallback.rs`](lumen/icons/fallback.rs) | Draws fallback symbols when SVG rendering is unavailable. |
| [`lumen/icons/tests.rs`](lumen/icons/tests.rs) | Checks icon coverage, editable artwork and misleading suffixes. |
| [`lumen/thumbnail_settings.rs`](lumen/thumbnail_settings.rs) | Synchronizes the Settings switch and Lumen menu through a separate profile preference. |
| [`lumen/thumbnails.rs`](lumen/thumbnails.rs) | Queues visible rows, caches results by file identity and fits thumbnails into fixed-size icons. |
| [`lumen/thumbnails/tests.rs`](lumen/thumbnails/tests.rs) | Checks actual list and grid pixels after scrolling, replacement, cancellation and rapid navigation. |
| [`lumen/tests.rs`](lumen/tests.rs) | Exercises navigation, selection across pages and compact views. |
| [`lumen/tests/advanced.rs`](lumen/tests/advanced.rs) | Tests live search results, saving, location changes and compact layouts. |
| [`lumen/tests/associations.rs`](lumen/tests/associations.rs) | Tests one-time handlers, relocated trash and disconnected drives. |
| [`lumen/tests/preview_width.rs`](lumen/tests/preview_width.rs) | Checks that selection changes and compact windows preserve the preferred pane width. |
| [`lumen/tests/drive_startup.rs`](lumen/tests/drive_startup.rs) | Checks that slow drive discovery leaves the browser responsive. |
| [`lumen/tests/file_manager.rs`](lumen/tests/file_manager.rs) | Tests service ownership and selection of externally requested files. |
| [`lumen/tests/menus.rs`](lumen/tests/menus.rs) | Checks menu placement, keyboard access and translated labels. |
| [`lumen/tests/drag_selection.rs`](lumen/tests/drag_selection.rs) | Checks drag selection and file transfers in each view. |
| [`lumen/tests/pointer.rs`](lumen/tests/pointer.rs) | Sends pointer and key sequences through the test compositor. |
| [`lumen/tests/view_options.rs`](lumen/tests/view_options.rs) | Checks layouts, selection, keyboard targets, zoom and saved preferences across tabs. |
| [`lumen/tests/tab_style.rs`](lumen/tests/tab_style.rs) | Checks the continuous tab highlight, title bar spacing and close target at two text sizes. |

### Transfers and file changes

| File | Responsibility |
| --- | --- |
| [`lumen/transfer.rs`](lumen/transfer.rs) | Limits external drops to copies and asks for review before moving between Lumen views. |
| [`lumen/operations.rs`](lumen/operations.rs) | Runs cancellable batches and reports partially completed transfers. |
| [Transfer Manager](lumen/operations/transfers.rs) · [queue](lumen/operations/transfers/flow.rs) · [recovery](lumen/operations/transfers/journal.rs) | Schedules file jobs, handles conflict decisions, verification and review of interrupted copies. |
| [Browser downloads](downloads.rs) · [setup](downloads/setup.rs) · [host](downloads/host.rs) · [protocol](downloads/protocol.rs) | Registers opt-in connectors and exchanges bounded download status and browser commands. |
| [Browser tab](downloads/view.rs) · [peer checks](session/peers.rs) | Lists active sources on the user bus and directs actions back to the initiating profile. |
| [`lumen/operations/clipboard.rs`](lumen/operations/clipboard.rs) | Handles KDE and GNOME offers and associates each cut request with its own files. |
| [`lumen/operations/dialogs.rs`](lumen/operations/dialogs.rs) | Presents confirmation and name conflict choices. |
| [`lumen/operations/engine.rs`](lumen/operations/engine.rs) | Runs operations on captured paths and file identities independently of the active view. |
| [`lumen/operations/copy_tree.rs`](lumen/operations/copy_tree.rs) | Stages folder copies privately and publishes each finished item without replacement. |
| [`lumen/operations/manifest.rs`](lumen/operations/manifest.rs) | Rechecks both sides of a cross-volume move before sending the original to trash. |
| [`lumen/operations/tests.rs`](lumen/operations/tests.rs) | Covers name conflicts, changed sources and cancelled directory copies. |
| [`lumen/operations/integration.rs`](lumen/operations/integration.rs) | Exercises GTK transfers, conflict prompts and trash recovery. |

### Preview pane

| File | Responsibility |
| --- | --- |
| [`lumen/preview.rs`](lumen/preview.rs) | Waits for the selection to settle before loading a visible preview. |
| [`lumen/preview/inspect.rs`](lumen/preview/inspect.rs) | Inspects file types and limits text excerpts and folder counts. |
| [`lumen/preview/process.rs`](lumen/preview/process.rs) | Passes one file handle to a restricted decoder and reaps cancelled helpers. |
| [`lumen/preview/decode.rs`](lumen/preview/decode.rs) | Validates pixel buffers from FFmpeg and Poppler before passing them to GTK. |
| [`lumen/preview/decode/jpeg.rs`](lumen/preview/decode/jpeg.rs) | Checks the primary JPEG header for Motion Photo and HDR gain map tags so Lumen can edit the still and protect the original. |
| [`lumen/preview/thumbnail.rs`](lumen/preview/thumbnail.rs) | Checks the local filesystem, size and file identity before requesting a still, cover or first PDF page. |
| [`lumen/preview/stage.rs`](lumen/preview/stage.rs) | Fits pictures, waveforms and text inside the width set by the user. |
| [`lumen/preview/detail.rs`](lumen/preview/detail.rs) | Requests a larger image or PDF preview for zooming and panning. |
| [`lumen/preview/detail/editor.rs`](lumen/preview/detail/editor.rs) | Shares crop, transforms, drawing, undo and preview gestures between Lumen and Screen Capture. |
| [Screenshot review](lumen/preview/detail/studio.rs) · [OCR](lumen/preview/detail/studio/ocr.rs) · [recognizer](lumen/preview/detail/studio/recognize.py) | Shares highlight and redaction tools with report attachments. Runs recognition on selected pixels with installed language data. |
| [`lumen/preview/detail/editor/toolbar.rs`](lumen/preview/detail/editor/toolbar.rs) | Adapts editing controls and keyboard shortcuts to the active tool. |
| [`lumen/preview/detail/editor/color.rs`](lumen/preview/detail/editor/color.rs) | Connects preset swatches, hex input and RGB sliders to a single brush color. |
| [`lumen/preview/detail/editor/export.rs`](lumen/preview/detail/editor/export.rs) | Offers copy, save and save-as actions and handles errors in the editor. |
| [`lumen/preview/detail/plan.rs`](lumen/preview/detail/plan.rs) | Applies edits at source resolution, independent of preview scaling. |
| [`lumen/preview/detail/file.rs`](lumen/preview/detail/file.rs) | Checks the input identity and stages image files before publishing the edited pixels. |
| [`lumen/preview/detail/screenshot.rs`](lumen/preview/detail/screenshot.rs) | Reviews unsaved screenshot pixels and offers explicit clipboard or file export. |
| [`lumen/preview/player.rs`](lumen/preview/player.rs) | Handles playback, seeking and audio with at most one pending video frame. |
| [`lumen/preview/tests.rs`](lumen/preview/tests.rs) | Checks preview limits, media controls and decoder cleanup. |

## Widgets and wallpaper

[Widgets](../docs/widgets.md) · [Wallpapers](../docs/wallpapers.md) · [SVG animation](../docs/svg-animation.md) · [CSS animation](../docs/svg-css.md)

### Desktop widgets

| File | Responsibility |
| --- | --- |
| [`widgets.rs`](widgets.rs) | Manages cards, defers note saves and skips refreshes for hidden widgets. |
| [`widgets/model.rs`](widgets/model.rs) | Separates a reusable widget recipe from the position of each copy. |
| [`widgets/grid.rs`](widgets/grid.rs) | Stores workspace grid spacing, draws placement guides and aligns movement. |
| [`widgets/grid/tests.rs`](widgets/grid/tests.rs) | Checks grid options, persistence, keyboard use and placement. |
| [`widgets/layout.rs`](widgets/layout.rs) | Fits neighboring cards to the current canvas while preserving saved positions. |
| [`widgets/views.rs`](widgets/views.rs) | Builds clocks, resource gauges, editable notes and text cards. |
| [`widgets/calculator.rs`](widgets/calculator.rs) | Coordinates the keypad, editable expression, memory and history. |
| [`widgets/calculator/engine.rs`](widgets/calculator/engine.rs) | Parses arithmetic and scientific expressions with depth and length limits. |
| [`widgets/calculator/edit.rs`](widgets/calculator/edit.rs) | Handles expression entry and edits. |
| [`widgets/calculator/keys.rs`](widgets/calculator/keys.rs) | Builds the calculator keypad and scientific controls. |
| [`widgets/calculator/tests.rs`](widgets/calculator/tests.rs) | Exercises calculations, editing and stored results. |
| [`widgets/checklist.rs`](widgets/checklist.rs) | Keeps one list and draft per card. |
| [`widgets/focus.rs`](widgets/focus.rs) | Updates each countdown and handles the end of a session. |
| [`widgets/converter.rs`](widgets/converter.rs) | Converts quantities between compatible units. |
| [`widgets/data.rs`](widgets/data.rs) | Shares system readings across widgets and expands live fields in custom text. |
| [`widgets/editor.rs`](widgets/editor.rs) | Edits cards and saves templates for reuse across projects. |
| [`widgets/activity.rs`](widgets/activity.rs) | Displays the active project’s agent queue. |
| [`widgets/changes.rs`](widgets/changes.rs) | Shows recent file changes and clears stale events when the project changes. |
| [`widgets/git.rs`](widgets/git.rs) | Provides a manual Git summary and optional live updates for approved workspaces. |
| [`widgets/git/metadata.rs`](widgets/git/metadata.rs) | Reads local branch and commit information directly from Git metadata. |
| [`widgets/watch.rs`](widgets/watch.rs) | Combines bursts of inotify events for file activity and live Git updates. |
| [`widgets/tests.rs`](widgets/tests.rs) | Exercises dragging, note persistence and workspace permissions for live data. |

### Wallpaper selection and playback

| File | Responsibility |
| --- | --- |
| [`widgets/wallpaper.rs`](widgets/wallpaper.rs) | Shares the editor between Settings and the widget gallery and restores project backgrounds. |
| [`widgets/wallpaper/outputs.rs`](widgets/wallpaper/outputs.rs) | Tracks connector choices, secondary surfaces and their background players. |
| [`widgets/wallpaper/scenes.rs`](widgets/wallpaper/scenes.rs) | Connects lighting and weather to the selected workspace or display. |
| [`widgets/wallpaper/gallery.rs`](widgets/wallpaper/gallery.rs) | Builds compact previews without starting animation players. |
| [`widgets/wallpaper/tests.rs`](widgets/wallpaper/tests.rs) | Checks failed imports, project changes and hidden widgets. |
| [`landscape.rs`](landscape.rs) | Caches the built-in high-resolution landscape and combines repeated resize requests. |
| [`landscape/workers.rs`](landscape/workers.rs) | Coordinates shutdown with active background drawing for landscapes and SVG wallpapers. |
| [`landscape/daylight.rs`](landscape/daylight.rs) | Resolves time of day and simulated weather locally for dynamic scenes. |
| [`landscape/daylight/paint.rs`](landscape/daylight/paint.rs) | Draws Daybreak and Breakwater at the target resolution. |
| [`svg.rs`](svg.rs) | Prepares bundled and imported SVG artwork off the GTK thread. |
| [`svg/validate.rs`](svg/validate.rs) | Rejects external content and excessive complexity before and after CSS expansion. |
| [`svg/scene.rs`](svg/scene.rs) | Compiles animated XML ranges into tracks and produces a static SVG for each sampled time. |
| [`svg/player.rs`](svg/player.rs) | Uses the display frame clock, keeps one render job active and stops ticking when playback is idle. |
| [`svg/frames.rs`](svg/frames.rs) | Blends neighboring frames for smooth playback and keeps strict frame caps in phase. |
| [`svg/raster.rs`](svg/raster.rs) | Rasterizes SVG artwork and crops transparent edges for the layer cache. |
| [`svg/affine.rs`](svg/affine.rs) | Converts SVG transform lists to matrices for cached layers. |
| [`svg/layers.rs`](svg/layers.rs) | Budgets texture memory and samples the position and opacity of cached groups. |
| [`svg/layers/cpu.rs`](svg/layers/cpu.rs) | Reuses Cairo scaling buffers and releases them when GPU compositing takes over. |
| [`svg/gpu.rs`](svg/gpu.rs) | Composites layers and animated frames with OpenGL. |
| [`svg/gpu/tests.rs`](svg/gpu/tests.rs) | Compares GPU output, texture reuse and fallback to Cairo. |

### Animation parsing and interpolation

| File | Responsibility |
| --- | --- |
| [`svg/animation.rs`](svg/animation.rs) | Compiles SMIL attributes into tracks that can be sampled at any document time. |
| [`svg/animation/timing.rs`](svg/animation/timing.rs) | Resolves repeats, easing and the final value of finite animations. |
| [`svg/animation/color.rs`](svg/animation/color.rs) | Parses CSS colors and interpolates color and transparency. |
| [`svg/animation/numeric.rs`](svg/animation/numeric.rs) | Interpolates path coordinates, lengths and SVG transforms. |
| [`svg/animation/tests.rs`](svg/animation/tests.rs) | Checks SMIL timing boundaries and exact values at chosen timestamps. |
| [`svg/css.rs`](svg/css.rs) | Compiles CSS animations into reusable playback tracks. |
| [`svg/css/rules.rs`](svg/css/rules.rs) | Matches selectors and resolves competing style declarations. |
| [`svg/css/syntax.rs`](svg/css/syntax.rs) | Splits CSS tokens while preserving quoted strings and nested expressions. |
| [`svg/css/timing.rs`](svg/css/timing.rs) | Maps playback direction and easing to SMIL timing cycles. |
| [`svg/css/transform.rs`](svg/css/transform.rs) | Resolves CSS units and transform origins in SVG coordinates. |
| [`svg/css/tests.rs`](svg/css/tests.rs) | Checks keyframe timing, style precedence and rendered pixels. |

## Integrated shell tests

[Wayland harness](../docs/tray.md#wayland-test-harness) · [Verification commands](../docs/development.md#verification) · [Test fixtures and release checks](../tests/README.md)

### Desktop behavior

| File | Responsibility |
| --- | --- |
| [`shell/tests.rs`](shell/tests.rs) | Drives the integrated shell on the private Wayland display. |
| [`shell/tests/appearance.rs`](shell/tests/appearance.rs) | Exercises the editor, file actions, live styling, keyboard access and compact layouts. |
| [`shell/tests/frames.rs`](shell/tests/frames.rs) | Exercises dragging, tool restoration and terminal settings placement. |
| [`shell/tests/reopen.rs`](shell/tests/reopen.rs) | Checks saved geometry against the compositor after a window reopens. |
| [`shell/tests/reopen/projects.rs`](shell/tests/reopen/projects.rs) | Verifies focus, project assignment, manual minimization, dialogs and linked windows in Aster. |
| [`shell/tests/overview.rs`](shell/tests/overview.rs) | Checks focus transfers and restoration of minimized tools. |
| [`shell/tests/palette.rs`](shell/tests/palette.rs) | Verifies ranking, keyboard selection and preservation of drafts. |
| [`shell/tests/panel.rs`](shell/tests/panel.rs) | Tests Dock placement, shortcut dragging and tooltip stacking above the calendar. |
| [`shell/tests/calendar.rs`](shell/tests/calendar.rs) | Covers multi-day events, colored markers, alarm fields and failed saves. |
| [`shell/tests/indicators.rs`](shell/tests/indicators.rs) | Exercises indicator actions and watcher ownership on D-Bus. |
| [`shell/tests/wallpaper.rs`](shell/tests/wallpaper.rs) | Checks SVG imports, final animation frames and pauses behind full-screen apps. |
| [`shell/tests/pacing.rs`](shell/tests/pacing.rs) | Measures painted frames using the shell’s existing draw events. |
| [`shell/tests/gaming.rs`](shell/tests/gaming.rs) | Exercises Gaming Mode and the performance overlay. |
| [`shell/tests/window_tools.rs`](shell/tests/window_tools.rs) | Tests grouping, window tabs and desktop arrangement actions. |

### Settings and session checks

| File | Responsibility |
| --- | --- |
| [`shell/tests/settings.rs`](shell/tests/settings.rs) | Exercises navigation, scrollbars, startup choices and window arrangements. |
| [`shell/tests/welcome.rs`](shell/tests/welcome.rs) | Covers Quick Setup, compact displays, keyboard access and synchronization across open editors. |
| [`shell/tests/accessibility.rs`](shell/tests/accessibility.rs) | Checks scaled text, high contrast and reduced motion in GTK. |
| [`shell/tests/locale.rs`](shell/tests/locale.rs) | Verifies language changes in search, clocks and calendar controls. |
| [`shell/tests/time_machine.rs`](shell/tests/time_machine.rs) | Exercises the four new shortcuts, field restore, undo, write failure, automatic capture and reflow. |
| [`shell/tests/presenting.rs`](shell/tests/presenting.rs) | Covers presentation privacy, notification delivery, window titles and the keyboard exit. |
| [`shell/tests/backups.rs`](shell/tests/backups.rs) | Exercises file selection, export and restore review from Settings. |
| [`shell/tests/default_apps.rs`](shell/tests/default_apps.rs) | Tests handler selection when an app changes or disappears. |
| [`shell/tests/devices.rs`](shell/tests/devices.rs) | Covers device approval, focus during prompts and recovery from failure. |
| [`shell/tests/displays.rs`](shell/tests/displays.rs) | Exercises monitor arrangement, scale previews and timed rollback. |
| [`shell/tests/layouts.rs`](shell/tests/layouts.rs) | Checks keyboard layout editing and read-only behavior in previews. |
| [`shell/tests/portals.rs`](shell/tests/portals.rs) | Covers sharing consent, stop controls and unexpected portal disconnects. |
| [`shell/tests/lock_screen.rs`](shell/tests/lock_screen.rs) | Exercises independent lock wallpaper choices. |
| [`shell/tests/startup_apps.rs`](shell/tests/startup_apps.rs) | Verifies Startup Manager preferences and sign-in behavior. |

### Project and AI checks

| File | Responsibility |
| --- | --- |
| [`shell/tests/projects.rs`](shell/tests/projects.rs) | Exercises workspace permissions, archiving and failures during history cleanup. |
| [`shell/tests/assistant.rs`](shell/tests/assistant.rs) | Checks saved geometry and resizing with long model replies. |
| [`shell/tests/agent_center.rs`](shell/tests/agent_center.rs) | Uses an isolated Ollama fixture to check task review, history and suggested actions. |
| [`shell/tests/agent_center/project_search.rs`](shell/tests/agent_center/project_search.rs) | Tests permission changes, search results and the text approved for an Agent Center request. |
| [`shell/tests/developer_tools.rs`](shell/tests/developer_tools.rs) | Checks terminal troubleshooting, draft review, local model requests and desktop shortcuts. |
| [`shell/tests/model_monitor.rs`](shell/tests/model_monitor.rs) | Verifies that inactive monitors stop loading models and that refresh resumes on demand. |
| [`shell/tests/session_handoff.rs`](shell/tests/session_handoff.rs) | Checks that project-specific notes stay local and follow the right workspace. |
| [`shell/tests/desktop_actions.rs`](shell/tests/desktop_actions.rs) | Checks stale approvals after workspace changes and the preservation of existing terminal tabs. |
| [`shell/tests/handoffs.rs`](shell/tests/handoffs.rs) | Exercises desktop command approval and handoff to external clients. |
| [`shell/tests/local_mcp.rs`](shell/tests/local_mcp.rs) | Covers review of local requests, calendar drafts and client disconnects. |

### Walkthroughs

| File | Responsibility |
| --- | --- |
| [`shell/tests/tour.rs`](shell/tests/tour.rs) | Captures frames from the disposable GTK desktop and encodes the tour video. |
| [`shell/tests/project_tour.rs`](shell/tests/project_tour.rs) | Records the project, Agent Center and MCP workflow with chapter titles and a pointer. |
| [`shell/tests/iterator.rs`](shell/tests/iterator.rs) | Provides the standalone Rust example compiled during the tour, including three tests for summing even numbers. |
