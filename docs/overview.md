# Window overview

Press **Super+Tab**, click **Window Overview** next to the search field in Start or start Aster with `./run --overview`. Search by window title, app, workspace name or **minimized**. Press **Enter** to bring the selected window forward. **Esc** dismisses the overview.

| Key | Effect |
| --- | --- |
| Arrow keys | Move around the grid. During a search, Up and Down visit results one at a time and Left and Right move the caret. |
| Home or End | Go to the first or last window when the search box is empty. |
| Page Up or Page Down | Go back or forward a page. |
| Ctrl+M | Move the selected application window. Choose a workspace with Left or Right and press Enter or Space. Down returns to search. |
| Tab or Shift+Tab | Reach individual buttons, including Minimize and Close. |

In a nested desktop or an Aster login, each app and Aster tool has its own window card, even when the [taskbar groups several windows](taskbar.md#window-controls-in-aster). Read the title to distinguish Settings from Assistant. **Minimize** keeps the window available in the grid. **Close** sends a normal request so the application can ask you to save.

Opening the overview leaves the current tool open with its form intact. Select its card to bring it forward, even if you previously minimized it. Choosing an application hides the drop-down terminal. **F12** brings its tabs back.

Look for the [project workspace](workspaces.md) on the card. A shared window is available in every project. Choosing a window assigned to another project switches projects first. Save your work before switching projects, which can close Aster tools.

Select **Aster Canvas** or press **Super+Shift+Space** to see [a map of the project desktops](canvas.md). You can zoom and move windows between projects there too.

### Move a window between projects

Drag the top of an application card onto a workspace in the **Move to** row. Choose **All Workspaces** to share it. You can also click the folder on a card, or select the window in search and press **Ctrl+M**. A check mark shows its current assignment. Press **Home** to reach **All Workspaces**, or use the arrow keys to reach other projects.

Moving a card leaves Overview open in your current workspace. Dialogs, linked windows and tabs in one frame move together. Other windows of the same app can stay behind. Aster tools follow the shell’s own workspace changes. Closing a window assigned elsewhere switches projects first so you can respond to any save prompt.

[![Moving a window to the Travel Plans workspace in Overview](media/project-overview.png)](media/project-overview.png)

### Switch between windows

In a nested or standalone Aster session, **Alt+Tab** switches to a recent application or tool window in the current project or a shared one. **Alt+Shift+Tab** steps in reverse. Each press changes focus immediately. Rapid presses keep the same order until you pause for 750 milliseconds. The next press starts from the updated focus history.

Choose **Settings → Desktop → Effects → Alt+Tab switcher**. On a confirmed hardware renderer, [3D Carousel](carousel.md) fills the display where you started switching. Turn off **Live window previews** to show app icons. The taskbar or Dock stays clickable in front. **Esc** or a click on the scene closes the carousel and keeps the selected window active.

**Classic** shows a compact title and position indicator. It works without 3D acceleration. Use **Switching → Alt+Tab** to animate it with **Zoom**, **Fade** or **Slide**. A brief outline marks the selected window when it’s on the panel display and the compositor reports its bounds. Fullscreen windows skip the outline. **Off** keeps the title and position visible without movement.

The **Duration** slider in **Switching** sets the motion time for Alt+Tab and [project workspace changes](workspaces.md) together. It defaults to 200 ms. **Reduce Motion** and **Gaming Mode** pause both effects and keep your choices.

In the single-window `./run` preview, the grid lists open and minimized Aster tools. Select a card to return to the tool and use its [title bar](windows.md#working-with-windows) to minimize or close it. Plasma controls Lumen and other host applications and may reserve system shortcuts. Nested Aster can receive shortcuts only when they reach its window. The overview uses icons and text without taking screenshots.

## How it works

Aster shares the taskbar’s Wayland connection and tracks the most recent 512 focused IDs in memory. Older windows are still listed. Only windows on the visible compositor workspace are eligible. Search and project assignments use the same live windows as the taskbar. A closed window disappears from the list even if another client has the same title.

COSMIC’s [default shortcuts](https://github.com/pop-os/cosmic-comp/blob/master/data/keybindings.ron) use [commands for window switching](https://github.com/pop-os/cosmic-comp/blob/master/src/input/actions.rs). Aster handles each press through its own session shortcuts. It reads [toplevel states](https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-toplevel-info-unstable-v1.xml) and requests [activation, minimization and close](https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-toplevel-management-unstable-v1.xml). The compositor determines the result.
