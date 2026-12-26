# Taskbar and Dock

Press **Ctrl+Alt+P**, right-click unused panel space or run `./run --taskbar` to open the standalone editor. You can also use **Aster Settings → Taskbar & Dock**. Right-click the Aster symbol for [Start settings](launcher.md).

Choose **Appearance** to switch layouts and preview the screen edge, alignment, icon size, spacing and opacity. **Behavior** controls when the panel hides and reappears. **Items** lets you show or hide individual shortcuts, tray controls and clock details. On smaller displays, scroll the editor to reach the lower controls. **Done** closes the standalone editor.

Changes apply immediately across all workspaces in this profile. **Reset defaults** restores both layouts and their shared settings. Your pins, shortcut order and tray order stay intact.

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

## Behavior

| Visibility | What happens |
| --- | --- |
| **Always visible** | Aster reserves panel space so maximized windows fit beside it. A fullscreen app can still take the whole screen. |
| **Auto-hide** | The panel slides away when your pointer leaves. |
| **Hide when covered** | Any visible app overlapping the panel's expanded rectangle hides it. A window beside a floating Dock does not count. |
| **Hide for the active window** | Only the focused window can trigger hiding by overlap. |
| **Hide when maximized** | A maximized or fullscreen app on the active compositor workspace or the full-size Aster terminal hides the panel. |

An open menu, keyboard navigation on the panel or a pointer over the panel keeps it visible. To reveal a hidden panel, touch the narrow highlighted strip at the selected edge. A Dock's reveal target stays aligned with its footprint. **Reveal edge** adjusts target thickness from 2 to 14 px. **Hide delay** allows 0–2,000 ms. **Reveal delay** allows 0–600 ms. **Slide animation** controls movement independently of both delays.

For a floating layout that makes room for your editor, select **Dock → Center**, enable **Magnify on hover** and choose **Hide when covered**. The default delays are 450 ms to hide and 70 ms to reveal.

## Pins, tasks and tray items

In **Start**, click the pin beside an app, right-click the app, or select it and press **Ctrl+P**. A star marks a favorite in Start independently of pinning.

- **Shortcuts** include Start, built-in tools and pins. Drag one onto another visible shortcut to move it to that position. Home and each project remember their own order, pins and favorites. Pinned apps also offer **Move left** and **Move right** on right-click.
- **Tray** buttons, including the clock, reorder the same way. Their order is shared across workspaces. You cannot drag between the two groups. If a destination is offscreen, scroll the task strip or use its arrows first.
- **Restore minimized windows** appears when you minimize an Aster tool, for example with **Alt+F9** while it has focus. Use it to reopen the tool even if its usual shortcut is hidden.

In the Aster login or nested desktop, selecting a running app focuses it. Selecting the focused app minimizes it. Selecting it again restores it. **Group app windows** combines windows of the same application and adds a count. Choose an individual window by its title. Right-click provides per-window actions. Applications may ask to save work or decline a close request.

If an Aster tool, menu or terminal covers the app, the first click brings the app forward and gives it keyboard focus. Aster minimizes the tool with its form intact, dismisses open menus and hides the terminal. Use **Restore minimized windows** to resume the form or **F12** to return to the same terminal tabs.

**Items** controls Search apps, Projects, Agents, Terminal, Assistant, Widgets, Lumen files, Clipboard, Recycle bin, System & notifications, Keyboard shortcuts and Clock. The clock has separate date and 24-hour controls. Hiding a button leaves its shortcut and service active. To pause clipboard collection or silence banners, use the [tray controls](tray.md). Start and the sliders remain available.

Click the keyboard button to review shortcuts. **Ctrl+Alt+K** requests or releases shortcut capture while Aster has focus. Availability depends on the compositor. The session button toggles fullscreen in the windowed preview (**F11**) or closes the desktop in nested Aster.

## Projects and Agents

- **Projects** opens the [workspace picker](workspaces.md) with **Ctrl+Alt+W**. With labels visible, the button reads **Projects** on Home or shows the selected project's name. Hover over the folder for the full name. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle through open workspaces.
- **Agents** opens [Agent Center](agents.md) for the current workspace with **Ctrl+Alt+A**. A green dot marks running or queued tasks across all workspaces. Hover for the count. A pending [Local MCP](mcp-clients.md) request also lights the dot and takes priority in the hover label. Press **Ctrl+Alt+M** to review it.

In **Aster Settings → Project apps**, save up to 12 installed apps for this workspace. Enable **Send folder** only if you want a compatible app to receive the project path. Launch an app individually or choose **Launch all**. Switching projects never starts these apps automatically.

In nested Aster, right-click a running task and select the folder below a window title. Choose a workspace or **All workspaces**. You can also use **Project apps → Open windows → Assign here** or **Show on all**. Each assignment filters one window’s task button for this session. The window remains open and visible, and can still cover the panel.

Click **+N** to include windows assigned elsewhere. **All** returns to current and shared windows. **Switch** opens the assigned workspace. Switching projects clears the temporary view. Archiving a project releases its windows back to all workspaces.

## What the panel can observe

In `./run --nested`, the panel follows app windows on the active compositor workspace of the single nested output. Minimized windows and other compositor workspaces are excluded from coverage. Switching Aster projects changes pins and terminal tabs while leaving those app windows visible. The compositor may withhold geometry during a drag. The bar uses the new bounds once released. The built-in terminal participates in overlap detection in both modes. For example, put the bar at the top, select **Hide when covered** and open the default terminal with **F12**.

The ordinary `./run` preview is a KDE application. Its pins launch apps through the host. It only checks overlap with its own embedded terminal. It neither tracks host application windows nor moves or hides the Plasma panel.

## Calendar and information bubbles

Click the clock to open the [calendar](calendar.md) beside it. Start and tray popups follow their own buttons as the Dock moves. Each popup stays within the visible area.

Hovering a panel button briefly displays its label above open Aster popups. That label does not accept input or change keyboard focus. Clicks continue to reach the button or panel beneath it.

## Maintenance

`taskbar.json` in the [profile root](usage.md#files-and-limitations) stores layouts and shared preferences. `tray-order.json` stores tray order. Home keeps shortcuts, pins and favorites in `launcher.json` and its launch list in `project-apps.json`. Named projects use the same filenames under `projects/<id>/`.

The model and policy live in `src/panel/model.rs`. The event-driven timers are in `src/panel/visibility.rs`. The preferences UI is in `src/panel/preferences.rs`. `src/tasks/` maps application IDs to pins and live tasks. `src/windows/` owns the Wayland protocol connection. `src/nested.rs` assigns surface roles and `src/shell/layout.rs` coordinates input regions, geometry and focus.

Run `scripts/test-wayland taskbar_and_dock` for layout and appearance. Other filters cover drag order (`shortcut_drag`), decorated windows (`panel_client_area`), edge reveal (`pointer_at_edge`), apps (`task_strip`) and popup placement (`calendar_follows_clock`). Insert `--nested` before the filter to run inside the nested compositor.

Run `scripts/test-wayland --nested taskbar_application_focus` to check keyboard focus on a pinned app after switching from Settings, Start, the command palette and the overview. The fixture also verifies that the Settings query and terminal tab survive the switch.
