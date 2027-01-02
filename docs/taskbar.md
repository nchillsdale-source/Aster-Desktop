# Taskbar and Dock

Press **Ctrl+Alt+P**, right-click unused panel space or run `./run --taskbar` to open the standalone editor. You can also use **Aster Settings → Desktop → Taskbar & Dock**. Right-click the Aster symbol for [Start settings](launcher.md).

Choose **Appearance** to switch layouts, resize the bar and change the font. **Behavior** controls when the panel hides and reappears. **Items** lets you show or hide shortcuts, tray icons and clock details. On smaller displays, scroll the editor to reach the lower controls. **Done** closes the standalone editor.

Changes apply immediately across all workspaces in this profile. **Reset Defaults** restores both layouts and their shared settings. It keeps your pins, shortcut order, tray order and individual app icon choices.

## Two starting layouts

| Setting | Traditional taskbar | Floating Dock |
| --- | --- | --- |
| Shape | Full width | Rounded, content-sized |
| Starting alignment | Left | Center |
| Starting bar height | 57 px | 65 px |
| Starting icon size | 19 px | 31 px |
| Labels | Shown | Hidden |
| Hover magnification | Off | Single Icon |
| Opacity | 100% | 92% |
| Screen gap | Flush | 12 px |

The two layouts remember separate alignment, height, fonts, icon size, spacing, opacity, labels, magnification and hide animation. Screen edge, visibility, timing and visible items are shared. Choose **Bottom** or **Top**. On a traditional bar, alignment moves the Start and task buttons in the space left by the tray. On a Dock, it moves the entire Dock. The Dock's gap adjusts the distance from the screen edge.

Under **Appearance → Size and Appearance**, set **Bar Height** from 40 to 112 logical pixels. Large icons, magnification and larger text can raise the minimum height to keep everything visible. To make the bar slimmer, you can also reduce **Icon Size** or turn off **Magnify on Hover**.

Under **Appearance → Labels and Clock**, choose an installed [**Font Family**](media/panel-font-picker.png), adjust **Font Size** from 11 to 22 px and choose a **Weight**. The clock follows these settings even when **Show Labels** is off. Accessibility text scaling still applies. Type to filter the font list. Use **↓** to browse, **Enter** to choose and **Escape** to cancel. Select **Aster Default** to return to the built-in font family.

Icons can range from 16 to 40 logical pixels. Spacing ranges from 0 to 12 px, opacity from 35% to 100%, and the Dock gap from 0 to 30 px. The tray uses smaller icons. Compact windows can temporarily suppress labels and magnification and limit icon size or spacing to keep controls reachable. Your full-size preferences remain saved.

**Which opacity control should I use?** Adjust **Taskbar & Dock → Appearance → Opacity** for the panel. Use [Theme Studio → Glass](appearance.md) for the appearance of Aster windows and [Desktop Effects](windows.md#desktop-effects) for temporary transparency while dragging. A hidden panel has an invisible activation edge. Move the pointer to that edge to reveal it.

## Dock magnification

Choose **Appearance → Dock → Magnify on Hover**. **Single Icon** enlarges the icon under the pointer within the Dock. **Wave** lifts that icon and its neighbors beyond the Dock’s edge. The wave follows the pointer across the row and recedes when it leaves. A top Dock lifts icons down toward the desktop. Choose **Off** to keep icons still.

With **Wave** selected, adjust **Wave Size** from 140% to 220% in 5% steps. It starts at 185%. Try a smaller wave to leave more room for windows. Short screens can limit the effect. **Reduce Motion** pauses magnification and keeps your selection.

[Watch Dock Wave (6 seconds)](media/dock-wave.mp4) · [Timed descriptions](media/dock-wave.vtt)

## Behavior

| Visibility | What happens |
| --- | --- |
| **Always Visible** | Aster reserves panel space so maximized windows fit beside it. A fullscreen app can still take the whole screen. |
| **Auto-Hide** | The panel hides when your pointer leaves. |
| **Hide When Covered** | Any visible app overlapping the panel's expanded rectangle hides it. A window beside a floating Dock does not count. |
| **Hide for the Active Window** | Only the focused window can trigger hiding by overlap. |
| **Hide When Maximized** | A maximized or fullscreen app on the active compositor workspace or the full-size Aster terminal hides the panel. |

An open menu, keyboard navigation on the panel or a pointer over the panel keeps it visible. When the panel hides, the screen edge stays clear. Move the pointer to the selected edge to reveal the taskbar. For a Dock, use the part of the edge where the Dock normally sits. **Reveal Edge** adjusts the depth of this invisible target from 2 to 14 px. **Hide Delay** allows 0–2,000 ms. **Reveal Delay** allows 0–600 ms.

For a floating layout that makes room for your editor, select **Dock → Center**, choose **Magnify on Hover → Wave** and choose **Hide When Covered**. The default delays are 450 ms to hide and 70 ms to reveal.

Under **Behavior → Hide and Reveal**, set **Taskbar Animation** and **Dock Animation** independently. **Slide** moves the panel through the screen edge. **Fade** changes opacity in place. **Slide and Fade** combines both. **Instant** skips motion. Use **Preview** to watch a sample without hiding the editor. **Reduce Motion** uses instant transitions until you turn it off. The hide and reveal delays still apply.

[Compare the hide and reveal animations (10 seconds)](media/hide-and-reveal.mp4) · [Timed descriptions](media/hide-and-reveal.vtt)

To slide a window toward the panel when you minimize it, choose **Minimize → Slide** in [Desktop Effects](windows.md#desktop-effects). **Drag Opacity** on that page affects moving windows independently of the panel’s own opacity.

## Switch windows and follow transfers

The taskbar or Dock stays in front of the [3D Alt+Tab carousel](carousel.md). If you use auto-hide, the panel appears for the switch on that display. Click a panel button to use it straight away.

Active [Lumen transfers](transfers.md) and [connected browser downloads](downloads.md) share a progress button. Select it to open Transfer Manager. Hover over it to see the percentage when the total is known, the number paused and any pending decisions. An exclamation mark flags work that needs your attention. Presentation Mode hides the button. The panel receives counts and byte totals without filenames or web addresses. When only browser downloads are active it opens the Browser tab.

## Pins, tasks and tray items

In **Start**, click the pin beside an app, right-click the app, or select it and press **Ctrl+P**. A star marks a favorite in Start independently of pinning.

- **Shortcuts** include Start, built-in tools and pins. Drag one onto another visible shortcut to move it to that position. Home and each project remember their own order, pins and favorites. Pinned apps also offer **Move Left** and **Move Right** on right-click.
- **Tray** buttons, including the clock, reorder the same way. Their order is shared across workspaces. You cannot drag between the two groups. If a destination is offscreen, scroll the task strip or use its arrows first.
- In the single-window preview, **Restore Minimized Windows** appears when you minimize an Aster tool, for example with **Alt+F9** while it has focus. In nested Aster or an Aster login, use the tool’s running task or **Super+Tab** instead.

On a smaller screen, Aster shortens the built-in row first so app names have room. A new or activated task scrolls into view. The arrows and wheel let you reach the other entries. A changing browser tab title leaves your scroll position alone. Leave Start first to keep it visible as you scroll, or drag it into the scrolling row. Only a press highlights a shortcut with the mouse. Keyboard navigation keeps a visible focus ring.

### Apps in the Plasma preview

In `./run`, open an app through Start, Quick Launcher, the command palette, Project Apps or Lumen. Its shortcut appears in the Taskbar or Dock. If the app is already pinned, look for the indicator under that pin. Lumen follows its own running service, whether you open it separately, from Files or from the Recycle Bin.

- A **dot** means Aster can still see a process it launched or a running app service. The dot clears when the last tracked instance exits. An unpinned task normally disappears with it.
- A **recent shortcut** has no running dot. This can happen when Brave passes a request to an existing browser and the launcher exits immediately. Aster keeps up to three such shortcuts in memory for this session when a launch ends within a second or its lifetime is unavailable. Right-click an installed app to **Pin to Taskbar**. An unpinned launch shortcut also offers **Dismiss Shortcut**, which leaves the application running. Lumen’s own activity stays visible until its service exits.
- Clicking an app shortcut sends another launch request. The app decides whether to reuse a window or open another. Use Plasma to switch and minimize host windows. Aster does not import Plasma’s window list.
- **Aster Settings → Desktop → Taskbar & Dock → Items → Show Launched Apps** is on by default in the preview. Turning it off removes the temporary entries and stops watching their activity. Pins and the apps themselves stay in place.

### Window controls in Aster

Start `./run --nested` to try real window controls inside Plasma. Open the apps from that session. A browser that reuses an existing profile can send a window to the desktop already using that profile. Only windows on Aster’s own display provide window controls.

In the Aster login or nested desktop, each application window and each Aster tool window has a running task. Select a single window’s task to bring it forward, select it again while focused to minimize it, and select it once more to restore it. Right-click for individual window actions. Applications may ask to save work or decline a close request.

**Behavior → Group App Windows** combines windows of the same application and shows a count. Settings, Assistant and other Aster tools can share an **Aster Desktop** button. Select the group and choose the window by title, or use [Window Overview](overview.md) to search for it.

**Behavior → Live Window Previews** is off by default. In an Aster login, turn it on to see a thumbnail when you pause over a running task or focus it with the keyboard. Grouped apps show up to three windows, with a count for any others. The preview leaves focus and clicks on the task itself. Minimized windows, Aster shell tools and unavailable sources show an icon and title. **Reduce Motion** shows one still image per hover or focus.

Aster holds the thumbnails locally in memory while the preview is visible. Moving away, locking, opening Print Screen or disabling [Aster capture tools](portals.md#settings-and-privacy) clears them. Other screen-sharing software can see whatever appears on your desktop.

When a tool, menu or terminal covers an app, the first click on the app’s task brings it forward with keyboard focus. The tool stays open behind it with its form intact. Temporary menus close and the drop-down terminal hides. Press **F12** to return to the same terminal tabs.

### Choosing tray icons

Aster has built-in tray artwork for Blueman, ChatGPT and Steam. A dot on the Bluetooth symbol indicates a connection. A dash indicates Bluetooth is off. Apps still provide their own menus, actions and alerts. Icons appear when the app registers a tray item.

![Enlarged tray icons for Bluetooth, ChatGPT and Steam, from left to right](media/tray-indicators.png)

Open **Taskbar & Dock → Items**. These choices apply to both layouts.

- **System Tray** lets you hide **System Monitor** and **Notifications** separately. The monitor opens system information and tasks. The bell or **Ctrl+Alt+N** opens Notifications. You can also hide the settings, keyboard, clipboard and Recycle Bin icons. In an Aster login you can hide **Session & Power** and still reach it with **Ctrl+Alt+Delete**.
- **App Tray Icons** lists icons registered by apps. Uncheck an app to hide its icon while the app keeps running. Aster saves choices for apps that provide a stable StatusNotifierItem ID. An icon marked **this session** has no stable ID, so its choice lasts only until the app unregisters it or the session ends. Turn off **Show App Icons** to hide the whole group and keep your individual choices.
- **Clock** controls the clock, date and 24-hour format. **Apps & Tools** controls Search Apps, Projects, Agents, Terminal, Assistant, Widgets and Lumen Files.

Hiding a button leaves its shortcut and service active. To pause clipboard collection or silence banners, use the [tray controls](tray.md). If you hide the settings icon, press **Ctrl+Alt+S** to open Settings or **Ctrl+Alt+P** to return directly to this editor.

Click the keyboard button to review shortcuts. **Ctrl+Alt+K** requests or releases shortcut capture while Aster has focus. Availability depends on the compositor. The session button toggles fullscreen in the windowed preview (**F11**) or closes the desktop in nested Aster.

## Projects and Agents

- **Projects** opens the [workspace picker](workspaces.md) with **Ctrl+Alt+W**. With labels visible, the button reads **Projects** on Home or shows the selected project's name. Hover over the folder for the full name. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle through open workspaces.
- **Agents** opens [Agent Center](agents.md) for the current workspace with **Ctrl+Alt+A**. A green dot marks running or queued tasks across all workspaces. Hover for the count. A pending [Local MCP](mcp-clients.md) request also lights the dot and takes priority in the hover label. Press **Ctrl+Alt+M** to review it.

In **Aster Settings → Projects & AI → Project Apps**, save up to 12 installed apps for this workspace. Enable **Send Folder** only if you want a compatible app to receive the project path. Launch an app individually or choose **Launch All**. You can also [review a list to reopen at sign-in](workspaces.md#reopen-apps-at-sign-in). Switching projects never starts these apps automatically.

In nested Aster or an Aster login, right-click a running application task and select the folder below a window title. Choose a workspace or **All Workspaces**. You can also drag a card in [Overview](overview.md) or use **Project Apps → Open Windows → Assign Here** or **Show on All**. Assignments last for the current session. Switching projects hides assigned windows from other projects while keeping those apps running.

Click **+N** to include tasks assigned elsewhere. **All** returns to current and shared tasks. Selecting a window in another project switches to that project. **Switch** opens the assigned workspace. Switching projects clears the temporary view. Archiving a project releases its windows back to all workspaces. [Project Apps](workspaces.md#assign-open-windows-in-aster) also lets you show all windows without changing the taskbar filter.

## What the panel can observe

In a nested or login session, the panel checks app and tool windows on its display and active compositor workspace. Minimized windows, project-hidden windows and other compositor workspaces are excluded from coverage. The compositor may withhold geometry during a drag. The bar uses the new bounds once released. The built-in terminal also participates in overlap detection.

The ordinary `./run` preview checks overlap only with its own embedded terminal. It leaves Plasma’s panel and host window list alone. The [launch indicator](#apps-in-the-plasma-preview) uses [GIO launch notifications](https://docs.gtk.org/gio/signal.AppLaunchContext.launched.html), [process descriptors](https://man7.org/linux/man-pages/man2/pidfd_open.2.html) and D-Bus service ownership. Aster never scans the process list to build these shortcuts. No host window titles, process IDs or launch history are saved by this feature.

## Calendar and information bubbles

Click the clock to open the [calendar](calendar.md) beside it. Start and tray popups follow their own buttons as the Dock moves. Each popup stays within the visible area.

Hovering a panel button briefly displays its label above open Aster popups. That label does not accept input or change keyboard focus. Clicks continue to reach the button or panel beneath it.

## Maintenance

`taskbar.json` in the [profile root](usage.md#files-and-limitations) stores layouts and shared preferences. `tray-order.json` stores tray order. `hidden-indicators.json` stores hidden app IDs. Settings backups include panel height, font size, weight and the built-in visibility choices. Installed font families and individual app IDs stay local. Home keeps shortcuts, pins and favorites in `launcher.json` and its launch list in `project-apps.json`. Named projects use the same filenames under `projects/<id>/`.

The model and policy live in `src/panel/model.rs`. The event-driven timers are in `src/panel/visibility.rs`. The preferences UI is in `src/panel/preferences.rs`. `src/tasks/` maps application IDs to pins and live tasks. `src/windows/` owns the Wayland protocol connection. `src/nested.rs` assigns surface roles and `src/shell/layout.rs` coordinates input regions, geometry and focus.

Run `scripts/test-wayland taskbar_and_dock` for layout and appearance. Other filters cover drag order (`shortcut_drag`), decorated windows (`panel_client_area`), edge reveal (`pointer_at_edge`), apps (`task_strip`, `task_overflow`, `tasks::tests::launches`) and popup placement (`calendar_follows_clock`). Insert `--nested` before the filter to run inside the nested compositor.

Run `scripts/test-wayland --nested taskbar_application_focus` to check keyboard focus on a pinned app after switching from Settings, Start, the command palette and the overview. The fixture also verifies that the Settings query and terminal tab survive the switch.
