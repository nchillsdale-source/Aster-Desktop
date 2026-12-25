# Taskbar and Dock

Open **Taskbar & Dock** with the sliders icon, **Ctrl+Alt+P** or a right-click on unused panel space. The Aster symbol has separate [Start settings](launcher.md). Right-click a pinned or running application to manage that app.

Changes preview immediately and save automatically across all project workspaces in this profile. **Done**, **Escape** and clicking outside all keep your changes. **Reset defaults** restores both layouts and leaves your pins intact.

## Two starting layouts

| Setting | Traditional taskbar | Floating Dock |
| --- | --- | --- |
| Shape | Full width | Rounded, content-sized |
| Starting alignment | Left | Center |
| Starting icon size | 19 px | 31 px |
| Labels | Shown | Hidden |
| Hover magnification | Off | On |
| Opacity | 100% | 92% |
| Screen gap | Flush | 12 px |

The two layouts remember separate alignment, size, spacing, opacity, labels and magnification. Screen edge, visibility, timing and visible items are shared. Choose **Bottom** or **Top**. On a traditional bar, alignment moves the Start and task buttons in the space left by the tray. On a Dock, it moves the entire Dock. The Dock's gap adjusts the distance from the screen edge.

Icons can range from 16 to 40 logical pixels. Spacing ranges from 0 to 12 px, opacity from 35% to 100%, and the Dock gap from 0 to 30 px. Hover magnification reserves its enlarged space so neighboring controls stay under the pointer. The tray uses smaller icons. Compact windows can temporarily suppress labels and magnification and limit icon size or spacing to keep controls reachable. Your full-size preferences remain saved.

![Dock appearance settings](media/phase-1/appearance.png)

## Behavior

| Visibility | What happens |
| --- | --- |
| **Always visible** | Aster reserves panel space so maximized windows fit beside it. A fullscreen app can still take the whole screen. |
| **Auto-hide** | The panel slides away when your pointer leaves. |
| **Hide when covered** | Any visible app overlapping the panel's expanded rectangle hides it. A window beside a floating Dock does not count. |
| **Hide for the active window** | Only the focused window can trigger hiding by overlap. |
| **Hide when maximized** | A maximized or fullscreen app on the active COSMIC workspace hides the panel. |

An open menu or pointer over the panel keeps it visible. To reveal a hidden panel, touch the narrow highlighted strip at the selected edge. A Dock's reveal target stays aligned with its footprint. **Reveal edge** adjusts target thickness from 2 to 14 px. **Hide delay** allows 0–2,000 ms. **Reveal delay** allows 0–600 ms. **Slide animation** controls movement independently of both delays.

For a Windows-style bar that stays out of the way, select **Taskbar**, **Bottom**, **Auto-hide**, a 450 ms hide delay and a 4 px reveal target. For a floating macOS-style arrangement, select **Dock**, **Center**, turn on **Magnify on hover** and choose **Hide when covered**.

![Behavior and delays](media/phase-1/behavior.png)

## Pins, tasks and tray items

In **Start**, click the pin beside an app, right-click the app, or select it and press **Ctrl+P**. Drag pinned apps left or right to reorder them. Their context menus also provide movement controls. A star marks a favorite in Start independently of pinning. Home and each project keep separate pins and favorites. If more tasks are open than fit, scroll over the task strip or use its arrows.

Inside COSMIC, selecting a running app focuses it. Selecting the focused app minimizes it. Selecting it again restores it. **Group app windows** combines windows of the same application and adds a count. Choose an individual window by its title. Right-click provides per-window actions. Applications may ask to save work or decline a close request.

**Items** controls Search apps, Projects, Agents, Terminal, Assistant, Widgets, Clipboard, Recycle bin, Keyboard shortcuts and Clock. The clock has separate date and 24-hour controls. Hiding a button leaves its shortcut active and work running. To stop clipboard collection, use Pause inside the clipboard popup. Start and the sliders remain available.

## Projects and Agents

- **Projects** opens the [workspace picker](workspaces.md) with **Ctrl+Alt+W**. With labels visible, the button reads **Projects** on Home or shows the selected project's name. Hover over the folder for the full name. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle through open workspaces.
- **Agents** opens [Agent Center](usage.md#agent-center) for the current workspace with **Ctrl+Alt+A**. A green dot marks running or queued tasks across all workspaces. Hover for the count. A pending [Local MCP](usage.md#local-mcp) request also lights the dot and takes priority in the hover label. Press **Ctrl+Alt+M** to review it.

## What the panel can observe

In `./run --cosmic`, the panel follows app windows on the active COSMIC workspace of the single nested output. Minimized windows and other COSMIC workspaces are excluded from coverage. Switching Aster projects changes pins and terminal tabs while leaving those app windows visible. COSMIC may withhold geometry during a drag. The bar uses the new bounds once released. The built-in terminal participates in overlap detection in both modes. For example, put the bar at the top, select **Hide when covered** and open the default terminal with **F12**.

The ordinary `./run` preview is a KDE application. Its pins launch apps through the host. It only checks overlap with its own embedded terminal. It neither tracks host application windows nor moves or hides the Plasma panel.

## Calendar and information bubbles

Click the clock to open the calendar beside that button. At the top edge the calendar opens below it. At the bottom edge it opens above it. Start and tray popups follow their own buttons as the Dock moves. Each popup stays within the visible area.

Hovering a panel button briefly displays its label above open Aster popups. That label does not accept input or change keyboard focus. Clicks continue to reach the button or panel beneath it.

## Maintenance

`taskbar.json` in the [profile root](usage.md#files-and-limitations) stores both layouts, visibility, timing, animation, clock and item choices. Home uses `launcher.json` there. Each project's pins and favorites live in `projects/<id>/launcher.json`.

The model and policy live in `src/panel/model.rs`. The event-driven timers are in `src/panel/visibility.rs`. The preferences UI is in `src/panel/preferences.rs`. `src/tasks/` maps application IDs to pins and live tasks. `src/windows/` owns the Wayland protocol connection. `src/nested.rs` assigns surface roles and `src/shell/layout.rs` coordinates input regions, geometry and focus.

Run `scripts/test-wayland taskbar_and_dock` for layout and appearance. Other filters cover edge reveal (`pointer_at_edge`), apps (`task_strip`), project switching (`project_workspaces`), popup placement (`calendar_follows_clock`) and stacking (`panel_hints_above_calendar`). Insert `--cosmic` before the filter to run inside the nested compositor.
