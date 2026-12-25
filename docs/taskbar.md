# Taskbar and Dock

Open **Taskbar & Dock** with the sliders icon, **Ctrl+Alt+P** or a right-click on unused panel space. The Aster symbol has separate [Start settings](launcher.md). Right-click a pinned or running application to manage that app.

Changes preview immediately and save automatically. **Done**, **Escape** and clicking outside all keep your changes. **Reset defaults** restores both layouts and leaves your pins intact.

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

![Dock appearance settings](media/appearance.png)

## Behavior

| Visibility | What happens |
| --- | --- |
| **Always visible** | Aster reserves panel space so maximized windows fit beside it. A fullscreen app can still take the whole screen. |
| **Auto-hide** | The panel slides away when your pointer leaves. |
| **Hide when covered** | Any visible app overlapping the panel's expanded rectangle hides it. A window beside a floating Dock does not count. |
| **Hide for the active window** | Only the focused window can trigger hiding by overlap. |
| **Hide when maximized** | A maximized or fullscreen app on this workspace hides the panel. |

An open menu or pointer over the panel keeps it visible. To reveal a hidden panel, touch the narrow highlighted strip at the selected edge. A Dock's reveal target stays aligned with its footprint. **Reveal edge** adjusts target thickness from 2 to 14 px. **Hide delay** allows 0–2,000 ms. **Reveal delay** allows 0–600 ms. **Slide animation** controls movement independently of both delays.

For a Windows-style bar that stays out of the way, select **Taskbar**, **Bottom**, **Auto-hide**, a 450 ms hide delay and a 4 px reveal target. For a floating macOS-style arrangement, select **Dock**, **Center**, turn on **Magnify on hover** and choose **Hide when covered**.

![Behavior and delays](media/behavior.png)

## Pins, tasks and tray items

In **Start**, click the pin beside an app, right-click the app, or select it and press **Ctrl+P**. Drag pinned apps left or right to reorder them. Their context menus also provide movement controls. A star marks a favorite in Start independently of pinning. If more tasks are open than fit, scroll over the task strip or use its arrows.

Inside COSMIC, selecting a running app focuses it. Selecting the focused app minimizes it. Selecting it again restores it. **Group app windows** combines windows of the same application and adds a count. Choose an individual window by its title. Right-click provides per-window actions. Applications may ask to save work or decline a close request.

**Items** controls Search, Terminal, Assistant, Widgets, Keyboard shortcuts, Clipboard, Recycle bin and the clock. The clock also has separate date and 24-hour controls. Hiding a button leaves its shortcut active. To stop clipboard collection, use Pause inside the clipboard popup. Start and the sliders remain available so settings cannot lock you out.

## What the panel can observe

In `./run --cosmic`, the panel follows actual app windows on the active workspace of the single nested output. Minimized windows and other workspaces are excluded from coverage. COSMIC may withhold geometry during a drag. The bar uses the new bounds once released. The adjustable built-in terminal participates in overlap detection in both modes. For example, put the bar at the top, select **Hide when covered** and open the default terminal with **F12**.

The ordinary `./run` preview is a KDE application. Its pins launch apps through the host. It only checks overlap with its own embedded terminal. It neither tracks host application windows nor moves or hides the Plasma panel.

## Calendar and information bubbles

Click the clock to open the calendar beside that button. At the top edge the calendar opens below it. At the bottom edge it opens above it. Start and tray popups follow their own buttons as the Dock moves. Each popup stays within the visible area.

Hovering a panel button briefly displays its label above open Aster popups. That label does not accept input or change keyboard focus. Clicks continue to reach the button or panel beneath it.

## Maintenance

`taskbar.json` stores two appearance profiles, visibility, timing, animation, clock and item choices. `launcher.json` stores desktop IDs for pins and favorites separately. See the [profile locations](usage.md#files-and-limitations). Choose **Reset defaults** from Taskbar & Dock to reset only the panel.

The model and policy live in `src/panel/model.rs`. The event-driven timers are in `src/panel/visibility.rs`. The preferences UI is in `src/panel/preferences.rs`. `src/tasks/` maps application IDs to pins and live tasks. `src/windows/` owns the Wayland protocol connection. `src/nested.rs` assigns surface roles and `src/shell/layout.rs` coordinates input regions, geometry and focus.

For popup placement and stacking, use the filters `calendar_follows_clock` and `panel_hints_above_calendar`. The focused checks are `scripts/test-wayland taskbar_and_dock`, `scripts/test-wayland pointer_at_edge` and `scripts/test-wayland task_strip`. Insert `--cosmic` before the filter to include real nested apps.
