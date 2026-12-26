# Window overview

Press **Super+Tab**, click **Window overview** next to the search field in Start or start Aster with `./run --overview`. Search by window title, app, workspace name or **minimized**. Press **Enter** to bring the selected window forward. **Esc** dismisses the overview.

| Key | Effect |
| --- | --- |
| Arrow keys | Move around the grid. During a search, Up and Down visit results one at a time and Left and Right move the caret. |
| Home or End | Go to the first or last window when the search box is empty. |
| Page Up or Page Down | Go back or forward a page. |
| Tab or Shift+Tab | Reach individual buttons, including Minimize and Close. |

Each card shows the app icon, window title and Aster workspace. A shared window is available in every project. Selecting a window assigned to another project opens that project first. **Minimize** leaves the window available in the grid. **Close** sends a normal request so the application can ask you to save.

Opening the overview from an Aster tool minimizes the tool and preserves its form. Select the tool to restore it. Choosing an application window hides the drop-down terminal. **F12** brings its tabs back. Save any edits before switching projects, which clears minimized tools.

In a nested or standalone Aster session, **Alt+Tab** switches immediately to a recent application window in the current project or a shared one. **Alt+Shift+Tab** steps in reverse. Rapid presses keep the same order while the small title indicator is visible. It disappears after 750 milliseconds and the next press starts from the updated focus history. The indicator accepts no input.

Inside a regular Plasma window, the overview shows minimized Aster tools. Plasma controls its own application windows and may reserve system shortcuts. Nested Aster can receive shortcuts only when they reach its window. No client screenshots are requested or stored.

## How it works

Aster shares the taskbar’s Wayland connection and tracks the most recent 512 focused IDs in memory. Older windows are still listed. Only windows on the visible compositor workspace are eligible. Search and project assignments use the same live windows as the taskbar. A closed window disappears from the list even if another client has the same title.

COSMIC’s [default shortcuts](https://github.com/pop-os/cosmic-comp/blob/master/data/keybindings.ron) use [commands for window switching](https://github.com/pop-os/cosmic-comp/blob/master/src/input/actions.rs). Aster handles each press through its own session shortcuts. It reads [toplevel states](https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-toplevel-info-unstable-v1.xml) and requests [activation, minimization and close](https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-toplevel-management-unstable-v1.xml). The compositor determines the result.
