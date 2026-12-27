# Window management

Press **Ctrl+Alt+S**, search for **Window Management** and press **Enter**. You can also select **Windows** under **Desktop** in the Settings sidebar.

[![Aster arranging a floating Lumen window on a virtual display](media/window-management.png)](media/window-management.png)

## Working with windows

| How you start Aster | Where windows appear |
| --- | --- |
| `./run` inside Plasma | Aster draws tools such as Settings, Widgets, Assistant, Agent Center and Project Workspaces inside one preview window. Plasma manages Lumen and other applications separately. |
| `./run --nested` inside Plasma or an Aster login | The [Aster compositor](compositor.md) manages each tool as a separate Wayland window (`xdg_toplevel`). You can bring an app in front of Settings, resize either one and switch back using the [taskbar](taskbar.md#window-controls-in-aster) or **Super+Tab**. |

Clicking the desktop leaves tool windows open with their forms intact. Clicking outside Start, Quick Launcher or Calendar dismisses that temporary menu. The drop-down terminal remains a shell overlay even when detached from the top edge. Selecting an app through Aster’s taskbar or overview hides the drawer. **F12** brings its tabs back.

Use a tool’s title bar or press **Alt+F9** to minimize, **Alt+F10** to maximize or restore, and **Alt+F4** to close. In the single-window preview, **Restore Minimized Windows** on the panel brings back a minimized tool. [Window Overview](overview.md) lists both open and minimized tools in either mode. Save your work before switching Aster projects, which can close tool windows.

Minimizing **Agent Center** keeps the draft but clears a pending [Project Actions review](usage.md#approvals-and-recovery). Review the change again before applying it or running a command. Actions already approved and started continue.

## Remember window positions and sizes

Under **Desktop → Windows**, **Remember Window Positions and Sizes** starts on. Move a window, resize it, close it and open the app again. Aster reuses the last position and size, including across Aster logins. A snapped or maximized window reopens in that state. Restoring a maximized window brings back its previous size.

After snapping to one side, drag the inside edge to set the width. Minimize the window and bring it back, or maximize it and restore it. The outside edge stays in place and the window keeps your width. With position memory enabled, closing and reopening the app also keeps that width. Snap it again to use the preset size.

- Each ordinary app window needs a stable application ID. Settings, Assistant and other Aster tools have separate histories. Short-lived dialogs stay with their parent.
- Aster remembers up to eight recent placements per app and 128 in total. It uses the most recently closed available position first. A second window can use another position while the first is open.
- If the previous display is still available, Aster can return the window there. An explicit workspace launch takes priority. If the display is gone, Aster fits the window on the current display. Positions scale with the usable area, including the space reserved for the panel. App size limits still apply.
- An [App Rule](#remember-a-position-for-one-application) takes priority over automatic placement. Turn off remembering to stop saving and applying automatic placements. Existing positions remain available if you turn it back on. Apps can also choose their own startup size.
- The windowed preview remembers its own tools. The nested desktop uses a separate profile. Only an Aster session manages the other applications in that session.

Automatic placement stores app IDs, display connectors, geometry and window state locally. It does not save window titles, document names or contents, start apps at login or reopen files. The Aster login keeps its history in `$XDG_STATE_HOME/aster-desktop/window-positions.json` (normally `~/.local/state/aster-desktop/window-positions.json`). It stays out of portable backups.

## Desktop Effects

Open **Aster Settings → Desktop → Desktop Effects**. The sidebar shortens the name to **Effects**. You can also search Settings for **wobble** or **opacity**. Try dragging the Settings title bar, then minimize, restore and maximize the window. Changes apply as you edit and are shared by all projects in this profile.

[![Desktop Effects with the renderer under the main switch, drag opacity, spring controls and animation styles](media/desktop-effects.png)](media/desktop-effects.png)

| Setting | Default | What to try |
| --- | --- | --- |
| **Enable Desktop Effects** | On | Turn it off for instant window changes, no wobble and no added transparency. Aster remembers the individual settings. |
| **Drag Opacity** | 92% | Choose 35–100%. The window returns to its usual opacity on release. Set 100% to keep that opacity throughout the drag. |
| **Wobbly Windows** | On | The free edge trails the pointer and settles when you stop. Disable this to keep edges straight while dragging. |
| **Strength** | 38% | Raise it for a deeper bend. Range 1–100%. |
| **Damping** | 62% | Raise it to settle more quickly. Range 1–100%. |
| **Minimize** | Zoom | Choose **Off**, **Zoom**, **Fade** or **Slide** toward the panel. |
| **Maximize** | Zoom | Choose **Off**, **Zoom**, **Fade** or **Spring** for a small bounce. |
| **Duration** | 200 ms | Set 80–500 ms for both window transitions. Wobble uses its own spring settings. |

**Minimize** controls how a window disappears. **Maximize** also controls how it returns from the taskbar or Dock and how it leaves a maximized state. For example, choose **Fade** for Minimize and **Spring** for Maximize to fade out and bounce back at the previous size. Set either row to **Off** for an instant transition in that direction. With the keyboard, move focus to a style and press **Space** to choose it. **Use Defaults** resets the effects page.

**Aster Settings → Input & Access → Accessibility → Reduce Motion** pauses wobble and both transitions. Your choices stay visible and resume when you turn Reduce Motion off. Drag opacity still applies. To keep windows fully visible as you move them, choose **100%** or disable Desktop Effects.

The single-window preview uses software drawing (Cairo) for effects on its built-in tools. Nested and login sessions apply effects to managed windows, including Lumen. An accelerated Aster compositor uses the GPU to draw the window textures. These controls leave Plasma’s settings alone. See [how window effects are rendered](compositor.md#how-window-effects-are-rendered) for hardware checks.

### Which renderer is drawing my windows?

Search Settings for **Window Renderer**. Look beneath **Enable Desktop Effects** for the current session’s renderer.

| What it says | Meaning |
| --- | --- |
| **OpenGL ES** and a driver name | Aster’s nested compositor reports the driver in its own graphics context. A hardware GPU name such as NVIDIA GeForce RTX 4090 indicates accelerated drawing on that tested setup. An unfamiliar driver name alone cannot confirm acceleration. |
| **Cairo** or **Software Rendering** | The preview draws these effects on the CPU. A nested session also reports known software drivers such as llvmpipe here. |
| **Primary Graphics Device** | A login session reports its primary DRM node. A different output on a multi-GPU computer can use another device. |
| **Unavailable** | The shell could not identify the renderer. This can happen with a mismatched compositor or while graphics devices change. |

If Settings reports that a restart is needed, save your work and reopen the nested desktop or sign out of Aster and back in. Rebuild the shell and compositor from the same checkout if you updated only one.

## Put two apps side by side

Use the nested desktop or an Aster login for **Arrange**, **App Rules** and **Saved Layouts**. Open **Window Management** in Settings.

1. Open Lumen with **Super+E** and start a second application with **Super+A**.
2. Drag a title bar toward the left or right edge. Release when the outline appears. Moving away cancels the preview. The corners select quarters and the top edge maximizes.
3. To place a window without dragging, select **Arrange**. Press **Refresh** after opening, closing or minimizing a window. Choose the app, display and window number. Pick one of the nine positions and select **Move Window**. You can use the arrow keys in the grid. The selected position is also shown as text.
4. Turn off **Snap Windows at Screen Edges** to move windows freely. The explicit placement controls remain available.

**Super+Shift+Arrow** moves a managed window according to its position and available space. **Super+M** toggles maximization. Plasma may intercept shortcuts before they reach a nested session.

In the single-window preview, drag a tool to the top to maximize or to a side to take half the preview. Use **Super+Left** or **Super+Right** to place the tool on a side and **Super+Down** to restore its layout. See [keyboard shortcuts](usage.md#shortcuts).

## Remember a position for one application

Select an app and a position under **Arrange**, then choose **Save App Rule**. Aster applies that position to new ordinary windows with the same application ID. To enter the exact ID yourself, choose **App Rules**. For example, use `io.asterdesktop.Lumen`. Saving the same ID updates the existing rule. The trash button removes one rule. Each profile holds up to 24 rules.

Rules match the app ID, so multiple windows of the same app can initially overlap. Native Aster tools share `io.asterdesktop.Shell`. A rule for this ID can affect both Settings and Assistant. Use a saved layout to separate windows of the same app.

## Save and restore a layout

Choose **Saved Layouts**. Enter a short, unique name such as **Code review** and choose **Save Layout**. To use it again, open the matching apps and select **Restore**. The result reports how many windows moved. Remove a layout to free a slot, then confirm the removal.

- A profile holds eight layouts of up to 32 floating windows each. Minimized, full-screen, maximized, stacked and dialog windows are skipped. Only windows on currently visible desktops participate.
- Aster remembers the app ID, output connector, window number in opening order and fractions of the usable display. It leaves out window titles, document contents and paths. App size limits and the current panel may change the final dimensions.
- Restoration never launches apps. Reconnect the same display and open multiple windows of an app in the same order for predictable results. **Move Window** also checks the selected live window’s identity. If it has closed, refresh the list.

## Older X11 applications

Native Wayland is the default. For a trusted application that requires X11, install Fedora’s optional `xorg-x11-server-Xwayland` package and enable **Aster Settings → Apps & Tools → App Compatibility → Enable XWayland**. Restart the nested desktop or sign out and back in. The status at the top of the page describes the current session. In the plain preview the host desktop controls X11.

X11 clients share a server and may see each other’s input and windows. Keep this option off unless needed. A missing server or failure during startup leaves native Wayland available. [Safe mode](updates.md#safe-mode) always starts without XWayland.

See the [Aster compositor](compositor.md) for the build, attribution and private window interface, and [Project Workspaces](workspaces.md) for assigning apps to projects.
