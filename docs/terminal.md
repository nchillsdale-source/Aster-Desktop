# Terminal drawer

Press **F12** inside the Aster desktop to show the drawer. In the Plasma window, focus Aster first. **Ctrl + backtick** also toggles it with Aster focused. Press **F12** again or use the minus button to hide the drawer. Programs keep running in hidden tabs. Aster starts the first shell only when you open the drawer.

## Everyday controls

| Action | Control |
| --- | --- |
| New tab | **+** or **Ctrl+Shift+T** |
| Close the selected tab | **×**, **Ctrl+Shift+W**, or exit the shell |
| Next tab | **Ctrl+Tab** or **Ctrl+Page Down** |
| Previous tab | **Ctrl+Shift+Tab** or **Ctrl+Page Up** |
| Jump to a tab | **Alt+1** through **Alt+9** in current display order |
| Reorder | Drag a tab in the tab strip |
| Copy selected text | **Ctrl+Shift+C** or right-click → **Copy** |
| Paste the clipboard | **Ctrl+Shift+V** or right-click → **Paste** |
| Prepare a [Debugger draft](#troubleshoot-terminal) | **Ctrl+Shift+J**, the troubleshooting button or right-click → **Troubleshoot Terminal** |
| Attach or detach | **Ctrl+Shift+D** or **Attach to Top** in Terminal Settings |
| Change font, size, opacity or layout | **Ctrl+Shift+,** with the terminal focused, the sliders beside the hide button or **Aster Settings → Apps & Tools → Terminal** |

## Position and appearance

When attached at the top, the drawer puts the tabs and controls along its bottom edge. Drag the title bar or empty tab strip down to detach it. The tabs move to the top. Release the drawer where you want it, or drag back to the top edge to reattach. Dragging a tab itself changes the tab order. **Ctrl+Shift+D** switches between attached and floating positions.

In **Aster Settings → Apps & Tools → Terminal**, use the sample text to check the font, size and opacity. Drag the miniature drawer, click a position in the preview or use the sliders. You can set up the terminal before opening a shell. Leaving the page saves your choices.

Open **Font** and type part of an installed fixed-width font name. Use **Down** to enter the list, the arrow keys to browse and **Enter** to choose. **Ctrl+F** returns to the search field. **Escape** dismisses the list and keeps the current font.

From the drawer, open **Terminal Settings** with the sliders beside the hide button. Use **Tab** and **Shift+Tab** to move between controls and the arrow keys to adjust sliders. Choose **Done**, press **Escape** or click outside the panel to save. In the shell, **Tab** and **Shift+Tab** still go to the running program.

Both editors update all open tabs and future tabs across workspaces. **Reset** in the drawer and **Reset Defaults** in Aster Settings restore the original appearance and centered, top-docked layout.

| Setting | What it changes | Default |
| --- | --- | --- |
| Font | Choose an installed fixed-width family. Monospace uses the system default. | Monospace |
| Font size | Set the text size from 6 to 36 points. Larger text leaves fewer columns and rows. | 11 pt |
| Opacity | Change the background from transparent at 0% to solid at 100%. Text, tabs and buttons stay opaque. | 100% |
| Attach to Top | Set Vertical to 0% and place the tabs below the shell. | On |
| Width and Height | Set the fraction of the available workspace covered by the drawer. | 78% × 50% |
| Horizontal and Vertical | Position the drawer inside the workspace. | 50% and 0% |

Try **85% opacity** for a hint of the workspace behind the text. Programs that explicitly color their own cells, such as some terminal editors, can still paint a solid background. If a saved font is missing, the picker marks it as a fallback until you choose another.

Position is a percentage of the space left after sizing. Horizontal at 0% means left, 50% centers the drawer, and 100% puts it against the right edge. Vertical follows the same rule from top to bottom. A full-width drawer has no horizontal travel. For a bottom-right terminal, try width 50%, height 40%, horizontal 100% and vertical 100%.

Keyboard handling stays inside Aster. **Escape**, **Ctrl+C** and **Ctrl+D** reach the active terminal program. In a nested session, the drawer stays inside the Aster window. If Plasma or another program already owns **F12**, use Aster's terminal button or its optional shortcut capture while Aster has focus. Capture can temporarily intercept other desktop shortcuts too. It leaves the saved Plasma bindings unchanged.

Terminal shortcuts require the indicated modifiers. Holding **Super** with **Ctrl+Shift+V** or **Ctrl+Shift+W** prevents Aster from pasting into a tab or closing it. **Shift+right-click** bypasses the drawer's menu.

## Troubleshoot Terminal

1. Enable **Local AI** for this [workspace](workspaces.md#access-and-history). Finish or clear any Agent Center draft.
2. In the active drawer tab, select just the error and press **Ctrl+Shift+J** or right-click and choose **Troubleshoot Terminal**. Aster takes a one-time copy of the selected text for an editable **Debugger** draft in Agent Center.
3. In **Paste or Edit the Error**, remove secrets and private paths. Add what you expected, check the selected Ollama model and choose **Review Task → Run Task** only when ready. Aster never types a suggested fix into your shell.

Without a selection, the draft normally leaves space to paste. To use recent output instead, enable **Aster Settings → Projects & AI → AI Tools → Include the last 24 terminal rows when nothing is selected**. This applies across workspaces only when you request troubleshooting inside the drawer. Wrapped rows count, and the excerpt ends at the cursor. A selection always takes priority.

Aster keeps up to the last **6 KiB** of the selected or recent text, marking a shortened excerpt with an ellipsis. It filters control and directional formatting characters and preserves line breaks and tabs. The error becomes part of the prompt, so **Save AI History** can retain it. The drawer reads no other tabs or shell history files. For an error from another application, use [Ctrl+Alt+J and paste](agents.md#troubleshoot-an-error).

## Project workspaces

Each workspace has its own set of terminal tabs. Switching workspaces hides the drawer. Press **F12** to reopen it in the selected workspace. Visiting a project starts no processes by itself.

- In **Home**, each new shell starts in your home directory.
- In a project, each new shell starts in the project's folder. If you use `cd` in one tab, the other tabs keep their own working directories.
- On return, you get the same running programs, selected tab, tab order and scrollback. A job that finishes while another workspace is active updates its own tab. Exiting a hidden shell removes that tab.
- Font, opacity, drawer size and position apply to all workspaces. Shell state lasts only for the current Aster session. Opening Aster again never replays commands or recreates running jobs.

If the project folder has disappeared, become inaccessible or been replaced by a symlink, the drawer shows a diagnostic. Check the project folder and open a **new tab** once it is available again. Existing tabs keep their running processes. Aster checks the folder when opening each tab and passes its path directly to VTE.

Before archiving a workspace, close the shell tabs in that workspace. Even a shell sitting at an idle prompt keeps that workspace busy. The quit prompt checks all workspaces, including the ones you cannot currently see.

## Sessions and data

Each tab runs the executable named by `$SHELL`. A missing or nonabsolute shell path falls back to `/bin/sh`. Terminal commands execute as your Linux user. Normal shell startup files and history settings still apply. Workspace separation organizes tabs and starting folders. It provides no filesystem sandbox. Shells have separate environments and independent scrollback limited to 5,000 lines each.

Closing an individual tab checks the foreground process group on the PTY. If a foreground job is detected, Aster asks first. This cannot detect every process, including background tasks and a program launched with `exec` in place of the shell. Hide the drawer to preserve running work. Closing the last tab hides the terminal. A future **F12** opens a fresh shell.

If the shell exits while the confirmation is open, Aster dismisses the question and returns focus to the surviving tab. A hidden tab's close button cannot interrupt the running shell.

Aster keeps appearance, layout and troubleshooting preferences in the [desktop profile](workspaces.md#profiles). Existing layouts continue to work without conversion. These preferences contain no terminal text, commands or shell sessions. `terminal-recent-lines.json` stores only the optional recent-output switch, which defaults to off.

**`terminal-appearance.json`** stores the font family, point size and background opacity percentage. A missing file uses these defaults.

```json
{
  "font_family": "Monospace",
  "font_size": 11,
  "opacity": 100
}
```

**`terminal.json`** keeps the four layout percentages. A missing file uses these defaults.

```json
{
  "width": 78,
  "height": 50,
  "horizontal": 50,
  "vertical": 0
}
```

Width ranges from 25 to 100 and height from 20 to 100. Position values range from 0 to 100. The drawer reserves at least 360 × 160 logical pixels where available and stays inside its host on smaller displays.

## Maintenance

- `src/terminal.rs` controls the notebook, keyboard routing, positioning, focus and lifetime of each page. A page widget identifies a tab, so reordering cannot redirect a close action to another shell.
- `src/terminal/workspaces.rs` moves pages and tab labels between a single notebook and an in-memory map keyed by workspace ID. The map stores only nonempty inactive workspaces. A deferred exit identifies both its workspace and page, so it cannot remove a newer tab at the same index. The existing PTY keeps draining output while the page is detached.
- `src/terminal/geometry.rs` validates percentages and computes the rectangle inside the current workspace. `src/terminal/drag.rs` handles title-bar movement, tab placement and the final drop position.
- `src/terminal/settings.rs` builds the drawer popover and the embedded editor. Both query Pango for installed fixed-width fonts when opened and save changed sections on dismissal. `src/terminal/settings/preview.rs` draws the sample text and converts drag positions to percentages using the drawer’s geometry.
- `src/terminal/appearance.rs` builds Pango font descriptions and updates existing VTE views. One local CSS provider paints the entire notebook background, including the margins. [VTE's background setting](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.set_clear_background.html) lets that fill show through the text area. Changing opacity does not resize the PTY.
- `src/terminal/vte.rs` is the native boundary. It uses GTK 3 VTE from `libvte-2.91.so.0`, packaged as `vte291` on Fedora. The [VTE asynchronous spawn API](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.spawn_async.html) handles PTY creation, shell launch and child monitoring. The adapter must run on GTK's main thread.
- `src/terminal/troubleshoot.rs` wires the active tab to the Debugger draft. The VTE adapter requests [selected text](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.get_text_selected.html) or, with the preference enabled, [a range of rendered rows](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.get_text_range_format.html). This path uses no shell hooks, PTY recording or clipboard transfer.
- `assets/terminal.css` scopes the appearance of the drawer and popovers. Keep the terminal background consistent with the VTE palette if changing colors.

### Checks

Run the geometry, appearance and working-directory tests without opening a display.

```sh
./dev cargo test --bin aster-desktop terminal::
```

Run the PTY test with the project's [isolated Wayland harness](tray.md). It launches real `/bin/sh` processes in a temporary home. It checks shell output, tab isolation, shortcuts, live layout, font changes, persistence, reset and safe tab cleanup. The test renders the drawer over clear and solid surfaces to verify background opacity and foreground contrast at 0%, 35% and 100%.

The workspace checks switch projects during launch and a foreground job. They verify working directories, command state, stale close buttons, reordered tabs, missing and redirected folders, and 30,000 lines of output while hidden. The test reads the working directories of its own disposable child processes through Linux `/proc`.

```sh
scripts/test-wayland terminal
scripts/test-wayland --nested terminal
```

For a quick offscreen check in a graphical development session, GTK can also draw to a hidden window with a temporary home.

```sh
./dev cargo test --bin aster-desktop terminal::tests::live_tabs -- --ignored --test-threads=1
```

