# Project workspaces

Choose **Projects** on the panel or press **Ctrl+Alt+W**. Select **Open Folder** and paste a local path such as `~/Projects/training` or select **Browse…**. From the Aster directory, `./run --project "$HOME/Projects/training"` opens a folder in the Plasma preview.

Browse opens inside the panel. Select a folder and check the path below the list. **Choose Folder** fills in the form. **Cancel** or **Escape** returns to your draft and keeps the name and path you typed. Enter an optional display name and select **Open Workspace**. An empty folder is fine. Reopening a known folder restores its existing workspace.

![Aster's project browser with the embedding lab folder selected](media/project-folder.png)

Filter by project name or folder path and press **Enter** to select the first match. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle through open workspaces. **Home** keeps your original desktop. **Ctrl+Alt+A** opens Agent Center for the current workspace.

Choose **Settings → Desktop → Effects → Switching → Workspace** for **Slide**, **Fade**, **Zoom** or **Off**. Slide follows the shortcut direction even when you go from the last project back to Home. Each display transitions its own wallpaper. The new widgets are available immediately. Aster keeps only the outgoing artwork in memory for the transition and never captures your windows or notes.

The **Duration** slider in **Switching** applies to workspaces and [Alt+Tab](overview.md) together, from 80 to 500 ms. If you switch again mid-animation, the current picture fades into the new wallpaper in up to 140 ms once the wallpaper is ready. The next regular switch uses your saved style and duration. **Gaming Mode** and **Reduce Motion** pause both effects.

Each project keeps its own [widgets, notes and wallpaper](widgets.md), [Start menu, pins and favorites](launcher.md), launch list, [terminal tabs](terminal.md#project-workspaces), chat and agent tasks. Switching hides the terminal drawer and keeps approved work running. Press **F12** for the current workspace’s tabs. **Super+E** or **Ctrl+Alt+E** opens Lumen at the project folder, or your home directory in Home.

All workspaces in one profile share the taskbar appearance, terminal preferences, reusable widget templates, calendar and session clipboard. Application windows stay open. Every workspace uses the same Linux account and filesystem permissions.

![Project picker with a current workspace, other projects and archived folders](media/workspaces.png)

## See projects together

Press **Super+Shift+Space** to open [Aster Canvas](canvas.md). Zoom in to see where your windows sit, or zoom out to compare projects. Drag a window to a project or focus it and press **Ctrl+M** to choose a destination. **Esc** closes the map.

## Session Handoff

To leave yourself a reminder, open a project and choose **Session Handoff** in the command palette, **Aster Settings → Projects & AI → AI Tools → Open Handoff** or `./run --handoff`. In Home, choose **Project Workspaces** first. Handoff works with AI, history and folder access turned off.

- **Refresh Unfinished Work** updates a snapshot of this project's work already in memory. It can show an unsent draft, queued, running, stopped or failed tasks by number and role, a running project action, a terminal session or a busy Assistant. Choose **Agent Center** to inspect the tasks. The summary neither reads the checkout nor copies prompts, replies or terminal text. It cannot restart programs or recover unsaved drafts after quitting.
- Under **Next Steps**, enter up to **2,048 characters**. Choose **Save Note** or press **Ctrl+S** in the editor. **Revert Edits** restores the saved text. To delete the note, erase all text and choose **Delete Note**. Save before closing the window or switching projects.
- To see the handoff automatically, use **Handoff Settings** and enable **Show When I Return to This Project** in **AI Tools**. This starts off per project. Aster can open it on startup or when switching to the project if no other Aster tool or terminal drawer takes precedence. Turning it off keeps your note.

The note lives in `projects/<id>/handoff-note.json` in your [profile](#profiles). It is plain text, separate from AI history. Avoid storing secrets. Aster saves the automatic opening preference separately in `session-handoff.json`. Neither choice sends content to an AI client.

## Project apps

Press **Ctrl+Alt+S** and select **Projects & AI → Project Apps**, or search for it in the **Ctrl+Shift+P** command palette.

### Save a launch list

1. Search for an installed app and choose **Add**. Each workspace, including Home, can save up to 12 apps. Changes save immediately.
2. For a compatible app, select **Send Folder** to pass it the project folder when launched from this list. This starts off. The receiving app decides how to handle the folder and uses its own access permissions.
3. Click the play button beside one app or choose **Launch All**. Switching projects never starts the list. Removing an entry leaves its windows open.

If an app becomes available, disappears or changes its launch command while this page is open, Aster refreshes the affected list before opening any of the selected apps. Review **Send Folder** for each recipient and click the launch button again.

### Reopen apps at sign-in

Under **Project Apps → Reopen at Sign-In**, choose [**Review Apps…**](media/project-reopen.png). Check each app name and desktop ID. If you use **Send Folder**, check the path and the recipients marked **Receives this folder**. Choose **Enable Reopening** to approve this list. Use **Disable Reopening** to cancel it.

Reopening starts off. It runs once at a normal Aster sign-in, only for the workspace you sign in to. Aster skips matching open apps and apps enabled in [Startup Manager](startup.md). It skips the entire list if the folder, an app or a launch command no longer matches your review. Replacing a shared folder at the same path also pauses reopening. You can still edit files inside the folder. Editing the list or changing **Send Folder** turns reopening off. Review again to enable it.

Safe Mode, recovery, shell restarts, nested desktops and the Plasma preview skip this automatic launch. Aster saves your choices and a fingerprint of the reviewed launch details in the workspace’s `project-apps.json`. Apps decide whether to restore documents. Aster keeps no list of the windows you had open at sign-out.

### Assign open windows in Aster

In the dedicated login or nested Aster desktop, right-click a task and choose the folder row beneath a window title. Pick a workspace or **All Workspaces**. Two independent windows of the same app can belong to different projects. Dialogs, tabs in one frame and linked windows follow one another.

Most new windows start shared. For a launch from **Project Apps**, Aster assigns the first new native Wayland window it can match to the newly started process within ten seconds. An app that reuses a process or opens through another launcher can still need manual assignment. Existing windows keep their assignments.

- Under **Project Apps → Open Windows**, choose **Assign Here**, **Show on All** or **Switch**.
- In [Window Overview](overview.md), drag a card to a workspace or press **Ctrl+M** to move the selected window with the keyboard.
- The taskbar shows shared windows and those assigned to the current workspace. Click **+N** to include the others and **All** to return to the filtered view. Switching workspaces resets this filter.
- In the command palette, choose **Windows** and select a title to switch to its assigned workspace and focus it.

On a project switch, assigned windows leave the desktop and return with their placement when you switch back. Shared windows stay available. Aster restores the previous focus when the window is still available. Windows you minimized yourself stay minimized. Applications keep running and retain their usual access.

Compare the same session in [Field Notes](media/project-field.png) and [Travel Plans](media/project-travel.png). The shared reference window stays visible as the assigned windows change.

**Project Apps → Open Windows** has two settings for all workspaces. Turn off **Hide windows from other projects** to keep all windows on screen while retaining the taskbar filter. Turn off **Return to the last focused window** to let the compositor choose focus. To clear all live assignments and recover hidden windows, choose **Share All Windows**. Closing a window ends its assignment. Archiving a project shares its windows. A shell disconnect also releases the assignments and returns hidden windows.

If you [disconnect a display](displays.md#change-the-layout) in an Aster login, the windows you were using move to a remaining screen. Other projects stay hidden until you switch back. **Super+Tab** opens Overview so you can find a window behind another app.

The Plasma preview supports launch lists and leaves host window management to KDE. A compositor without Aster’s project protocol supports taskbar filtering only.

## Access and history

Open **Aster Settings → Projects & AI → Workspace & AI** for the current workspace or use the gear beside any project. Check the name and folder above the permissions. Finish or stop its AI requests and project actions before changing permissions.

Each changed permission says **On after saving** or **Off after saving**. The footer shows the saved workspace name and draft status as you scroll. Moving to another Settings page keeps the draft until you close Settings. **Cancel** returns to the last saved values. **Save Changes** commits the draft. Changing permissions clears pending reviews, attachments, project action drafts and undo data.

| Setting | New project | What it allows |
| --- | --- | --- |
| Project Overview | On | Inspect names, sizes and file types. The optional [Git overview](widgets.md#git-overview) card can read limited repository metadata. |
| File Previews | Off | Read a selected text file for review. Requires Project Overview. See [Project context](agent-context.md). |
| Search Project Files | Off | [Find matching lines](agent-context.md#search-project-files) in eligible text files on demand. Requires File Previews. |
| Reviewed File Edits | Off | [Create or replace one text file](agent-context.md#reviewed-file-edits) after reviewing a diff. Requires File Previews. |
| Sandboxed Commands | Off | [Run one of four checks](agent-context.md#sandboxed-checks) on selected read-only copies. Requires File Previews. |
| Local AI | On | Use local Ollama for chat and reviewed agent requests, prepare a [Debugger draft](agents.md#troubleshoot-an-error) or see loaded models in [Model Monitor](usage.md#model-monitor). |
| Ollama Context | 8K tokens | Set the [context size for local models](usage.md#local-model-context). Changing only this setting preserves your access permissions and draft attachments. |
| External AI Clients | Off | Allow reviewed [text-only client handoffs](client-integrations.md) and manual prompt copying. Separate from MCP and Local AI. |
| Save AI History | Off | Keep up to 8 chat exchanges and 12 tasks in private, unencrypted JSON. |

Home has no project folder, so the five **Folder Access** options are unavailable. Disabling **Project Overview** turns off **File Previews**, which also disables search, edits and checks. These controls govern Aster’s project tools. Your terminal, Lumen and other apps retain their normal access.

**Save AI History** includes recent results already in memory when you enable it. Chat goes to `assistant-history.json`. Ordinary local and external task records in `agent-history.json` include prompts, results and attachment counts. Error text in a submitted Debugger prompt can be saved, and replies can quote files or excerpts. Raw attachments, search result lists, action proposals, check output and undo data stay out of these files.

To stop saving history, turn off **Save AI History**, choose **Save Changes**, then **Save and Clear**. In Spanish the final action is **Guardar y borrar**. **Cancel** at the confirmation returns to your draft. Editing the draft also cancels confirmation.

Aster saves the opt-out before it clears either history file. If saving the setting fails, the old preference and saved history stay in place. If clearing a file fails afterward, history saving stays off. Check that the profile is writable and choose **Retry Cleanup** in the workspace settings. Aster also retries on startup and when switching workspaces. Saving can only be re-enabled after cleanup finishes.

The open session keeps its messages and results. Use **Clear This Chat** in Assistant or **Remove This Result** in Agent Center to remove entries.

If Aster reported an unreadable history file, look beside it for a recovery copy such as `agent-history.invalid-<pid>` or `assistant-history.invalid-<pid>`. Clearing history leaves recovery copies in place. Other apps and providers may also retain their own copies.

![Workspace access settings for a sample project](media/workspace-settings.png)

## Archive and restore

The highlighted **Current** row shows your selection. An **Active** row or task count means work is still running. Close that project’s terminal tabs and finish or stop its AI requests and project actions to enable the archive button beside the gear.

Archiving ends the workspace session and releases its window assignments back to **All Workspaces**. Unsaved drafts, chats and results are lost. The folder, notes, wallpaper, launch list and saved settings remain. Archiving the current workspace returns you to Home. Select **Show Archived → Restore** or reopen the folder to return.

## Profiles

The Plasma window and the dedicated Aster login use `~/.config/aster-desktop/`. Nested Aster uses `~/.config/aster-desktop/nested/aster-desktop/`. If set, the outer session’s `XDG_CONFIG_HOME` replaces `~/.config`. The Plasma window and nested Aster can run side by side.

Aster uses an advisory lock so only one desktop writes each profile. Commands on the same session bus reuse that shell. Each `./run --nested` starts a separate session bus. If the nested profile is already open, close its desktop before retrying. The lock releases on exit. Standalone Lumen and the [MCP helper](mcp-clients.md) skip this lock.

`workspaces.json` holds folder paths, names and access settings. Home stores preferences directly in the profile. Other projects use `projects/<id>/`, including `project-apps.json` for launch lists. The profile’s `project-windows.json` stores the two window visibility and focus preferences. Window assignments and focus history stay in memory.

Renaming a workspace leaves its folder unchanged. If a drive is unavailable at startup, Aster opens Home. Reconnect the drive at its original path before switching back.

Aster checks the saved index before switching, archiving or changing permissions. If another program changed the index, restart Aster to load the new settings. Aster leaves an unreadable index or one with unsupported fields untouched. Keep a copy before attempting recovery.

You can use a symbolic link for `XDG_CONFIG_HOME`. Within the profile, use real directories for `projects/` and its numbered folders, and regular files for JSON settings and saved wallpaper artwork. Aster skips links in these locations to keep one project's data from appearing in another. If the selected project's storage is unavailable at startup, Aster opens Home and keeps the project in the index.
