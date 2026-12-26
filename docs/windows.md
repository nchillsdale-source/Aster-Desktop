# Window management

Open **Aster Settings → Desktop → Window management** or press **Ctrl+Alt+S**, type **windows** and press **Enter**. Use `./run --nested` from Plasma to practice on a separate desktop, or sign in to Aster. In the plain `./run` preview you can arrange Aster’s own tool windows. Plasma keeps control of applications it opens.

[![Aster arranging a floating Lumen window on a virtual display](media/window-management.png)](media/window-management.png)

## Put two apps side by side

1. Open Lumen with **Super+E** and start a second application with **Super+A**.
2. Drag a title bar toward the left or right edge. Release when the outline appears. Moving away cancels the preview. The corners select quarters and the top edge maximizes.
3. To place a window without dragging, select **Arrange**. Press **Refresh** after opening, closing or minimizing a window. Choose the app, display and window number. Pick one of the nine positions and select **Move window**. You can use the arrow keys in the grid. The selected position is also shown as text.
4. Turn off **Snap windows at screen edges** to move windows freely. The explicit placement controls remain available.

**Super+Shift+Arrow** moves application windows in the compositor. The result depends on the current position and available space. Inside a movable Aster tool, use **Super+Left** or **Super+Right** to place it on a side, **Super+Up** to maximize and **Super+Down** to restore. See [keyboard shortcuts](usage.md#shortcuts) and [Window overview](overview.md).

## Remember a position for one application

Select an app and a position under **Arrange**, then choose **Save app rule**. Aster applies that position to new ordinary windows with the same application ID. To enter the exact ID yourself, choose **App rules**. For example, use `io.asterdesktop.Lumen`. Saving the same ID updates the existing rule. The trash button removes one rule. Each profile holds up to 24 rules.

Rules do not identify a document. Multiple windows of the same application can initially overlap. Use a saved layout to separate them again.

## Save and restore a layout

Choose **Saved layouts**. Enter a short, unique name such as **Code review** and choose **Save layout**. To use it again, open the matching apps and select **Restore**. The result reports how many windows moved. Remove a layout to free a slot, then confirm the removal.

- A profile holds eight layouts of up to 32 floating windows each. Minimized, full-screen, maximized, stacked and dialog windows are skipped. Only windows on currently visible desktops participate.
- Aster remembers the app ID, output connector, window number in opening order and fractions of the usable display. It leaves out window titles, document contents and paths. App size limits and the current panel may change the final dimensions.
- Restoration never launches apps. Reconnect the same display and open multiple windows of an app in the same order for predictable results. **Move window** also checks the selected live window’s identity. If it has closed, refresh the list.

## Older X11 applications

Native Wayland is the default. For a trusted application that requires X11, install Fedora’s optional `xorg-x11-server-Xwayland` package and enable **Aster Settings → Apps & tools → App compatibility → Enable XWayland**. Restart the nested desktop or sign out and back in. The status at the top of the page describes the current session. In the plain preview the host desktop controls X11.

X11 clients share a server and may see each other’s input and windows. Keep this option off unless needed. A missing server or failure during startup leaves native Wayland available. [Safe mode](updates.md#safe-mode) always starts without XWayland.

See the [Aster compositor](compositor.md) for the build, attribution and private window interface, and [Project Workspaces](workspaces.md) for assigning apps to projects.
