# Using Aster Desktop

Aster is a Rust Wayland desktop with widgets, project workspaces and optional AI. The canvas holds widgets only. Pin apps to the taskbar or Dock. **Escape** backs out of a picker or closes a popup. **F1** opens this offline guide from the shell. The back arrow returns to the task or conversation.

## Aster Settings

Press **Ctrl+Alt+S**, click the sliders or search Start for **Aster Settings**. **Ctrl+F** searches in English and Spanish. Try “opacity” or “wifi” and press **Enter** for the first match. **Alt+Left** and **Alt+Right** step through visited pages. **Alt+Home** returns to all settings. On a small window use Home to change sections. Check the scope and save instructions beside the page title.

- **Desktop** groups Taskbar & Dock, Start menu, Wallpaper, Widgets and Window management.
- **Devices** has Displays, Sound, Power & battery and Graphics.
- **Connections** has Network & Wi-Fi, Bluetooth and Screen sharing.
- **Input & access** has Keyboard layouts, Keyboard shortcuts, Accessibility and Language & time. Set Aster and Lumen text size or high contrast. Reduce motion pauses animated backgrounds without losing playback preferences. Select English or Español, clock, dates and first weekday. Reopen menus to refresh. Some labels remain English.
- **Apps & tools** has Default apps, Terminal, Clipboard & trash and App compatibility.
- **Projects & AI** has Project apps, Workspace & AI, Local MCP and Agent activity.
- **System** has System monitor for CPU, disk and memory by app, Lock & sleep, Backup & restore and Updates & recovery.

## Start, search and windows

- Click **Aster** for Start. **Ctrl+1** shows All apps, **Ctrl+2** Favorites. **Ctrl+D** stars an app and **Ctrl+P** pins it. Drag pins or tray buttons within their group to reorder. Right-click Aster to choose list or grid, search position, spacing, accent and opening behavior.
- **Super+A** (Windows key plus A) or **Ctrl+Space** opens Quick Launch. Type to narrow apps, use arrows and press **Enter**. **Ctrl+Shift+P** opens the command palette. From an app managed by aster-comp use **Super+Shift+P**. Search commands, settings, workspaces, windows or apps. **Ctrl+Enter** sends search text to an Agent Center draft.
- **Super+Tab** opens Window overview. Search by title, app, project or “minimized”. Select a card to restore it. The standalone window lists minimized Aster tools. Drag a tool header to move it. Save edits before switching projects.
- In the Aster login or nested desktop, **Alt+Tab** and **Alt+Shift+Tab** switch recent windows. See **Window management** for snapping. Drag an app to a side for half the screen, a corner for a quarter or the top to maximize. For trusted older X11 apps choose **App compatibility → Enable XWayland** and restart Aster. X11 apps share one X server and may see each other’s input.
- Right-click empty panel space or press **Ctrl+Alt+P**. In **Taskbar & Dock** choose layout, edge, alignment, size, labels, opacity and magnification. Each layout remembers its appearance. **Behavior** covers grouping, delays, Auto-hide, Hide when covered, active-window overlap and maximization. Touch the edge to reveal. The Plasma preview only sees terminal overlap. **Items** controls visible buttons.

## Project Workspaces

- Press **Ctrl+Alt+W** or click **Projects**. In **Open folder** paste a path or **Browse… → Choose folder**. Optionally name it and press **Open workspace**. Reopening a known folder restores it. **Home** has no project folder. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle workspaces.
- Wallpaper, widgets, notes, Start settings, favorites, pins, terminal tabs, chat and tasks follow each project. Taskbar appearance, terminal preferences, calendar and clipboard are shared. Workspaces share filesystem access. Switching leaves apps, shells and active tasks running.
- In **Project apps**, add up to 12 apps and choose **Launch all** or play one. **Send folder** passes the project path to compatible apps. Switching never launches the list. For apps managed by aster-comp, right-click a task to assign an open window to a project, or use **Open windows → Assign here**. This filters taskbar buttons for this session. Windows stay visible. **+N** includes other projects.
- Use the gear to rename or set permissions. Close terminal tabs and stop tasks before archiving. The folder stays intact. Choose **Show archived → Restore** to return.
- Open **Workspace & AI** to review access. New folders enable **Project overview** and **Local AI**. File access, edits, checks, external clients and history start off. Finish active requests before **Save changes**. Changing permissions clears prepared attachments and edits.

## Agent Center

- Press **Ctrl+Alt+A** or click **Agents**. **Project overview** scans names and metadata for languages, build files and entry points without AI. It checks up to 64 folders, 512 entries each, 4,096 total and five path components. Choose a smaller subfolder if partial.
- Choose **Planner** for steps, **Reviewer** for feedback or **Debugger** for failures. State the goal, constraints and relevant errors. For local Ollama enable **Project overview** and **File previews** before **Add context**. Select a file, check for secrets and press **Attach file**. Up to three attachments including overview, 16 KiB per file and 32 KiB combined.
- The picker lists up to 128 candidates. It skips hidden paths, links, likely credentials and common build folders. Filters can miss secrets. Use ordinary UTF-8 text on a local Linux filesystem. Reattach changed files to replace their snapshots.
- **Review task** shows the prompt and attachments. **Run task** queues a local request. One Agent Center task runs across all projects at a time, up to six active. **Stop task** cancels. **Reuse task** copies the prompt without files.
- **Agent Center → Activity** shows approvals, running work and undo options. The palette command is **Review agent activity**. **Settings → Projects & AI → Agent activity** controls **Remember approvals** and **Keep undo copies** for this workspace. Up to 32 approval records and four undo copies stay in memory until cleared or Aster closes.
- **Save AI history** stores up to 12 finished tasks and eight chat exchanges locally without encryption. Replies can quote files. To disable it, choose **Save changes → Save and clear**. Retry if cleanup fails. Existing backups can retain copies.

## Project actions

- Enable **File previews** and separately **Reviewed file edits** or **Sandboxed commands**. In **Agent Center → Project actions**, the user prepares and approves each operation. Model replies never edit files or run commands.
- Choose **Edit file** and an eligible relative path. **Load file** before editing or enter the full replacement. Both versions must fit 16 KiB. Review the diff and destination before **Apply once**. **Activity → Review undo → Undo once** can restore a retained copy if the edited file is unchanged.
- In **Run checks**, list 1–12 files, one per line. Select word counts, JSON validation, Rust formatting or Python unit tests. **Review** shows complete inputs. **Run once** checks read-only copies under Bubblewrap without network or checkout access. Python runs the selected code. Only test trusted files. **Stop check** cancels.

## Assistant and desktop actions

- **Ctrl+Shift+I** opens Assistant. **Actions** shows examples. **Desktop only** works offline. Use one direct request such as “Open Wi-Fi settings”, “Open three terminal tabs in this project”, “Switch my wallpaper to Northlight”, “Change my taskbar to a centered Dock”, “Add a Git overview widget” or “Show me which agents are currently working”. Review the scope and approve once or cancel. New shells use their normal startup files.
- With a model selected, prefix a desktop request with `/aster` to keep it offline even if unrecognized. Try `/aster help`. A model may offer a button. Only a user click activates it. Opening a settings page never grants permission to change anything.
- For local chat install Ollama and curl. Check `ollama list`, start `ollama serve` if needed and use `ollama pull MODEL` to download a chosen local model. Check **Local AI** and Ollama at `127.0.0.1:11434`. Refresh models and select one. **Enter** sends up to 32 KiB, **Shift+Enter** adds a line. **Stop** cancels, **Clear** forgets chat. Resize from the edge. **Copy code** copies a block.
- Chat includes this guide, mode, permissions and up to eight exchanges. Aster never automatically sends clipboard data, terminal output, notes or screenshots. Service logging depends on Ollama.
- **Workspace & AI → Ollama context** sets the input and reply space for local chat and Agent Center. Start at **8K tokens**. If the request is too large, shorten it or choose **16K tokens**, **32K tokens** or **Server default**, then **Save changes**. Larger contexts use more memory. Aster asks Ollama to reject oversized requests before generating an answer.

## Other AI clients and Local MCP

- Choose **Agent task** in Assistant to move just the draft to Agent Center. Enable **External AI clients** and save. Remove attachments. Choose the client, **Check client** locally, then **Review task**. **Send to…** starts a fresh session with the reviewed text and public guide. The provider can store requests and charge for usage. Stop cannot withdraw sent data. Keep credentials out of prompts.
- Direct handoffs use Bubblewrap, separate API keys supplied at startup and an installed Codex CLI, Claude Code or supported Gemini CLI bundle. Aster cannot drive open GUI chats or use subscription sign-ins. For Antigravity or manual handoff, choose **Review copy → Copy prompt** and paste it yourself. Clipboard managers may retain it.
- **Ctrl+Alt+M** opens **Local MCP**. Access starts off each launch. Use **Copy path** or **Copy JSON** for local stdio. Add `--nested` only for the nested desktop. Check `aster_status` and discover exact options with `tools/list`. Enabling MCP shares status with same-user processes. Workspace names need separate permission. There is no network port. Clients may use cloud models.
- **Allow desktop requests** permits proposals to open Settings pages, Lumen, Recycle Bin, Agent activity and other views, switch shared workspaces, change the panel, wallpaper, clock or Do Not Disturb, add widgets or start 1–6 terminal tabs. Review in **Ctrl+Alt+M** and choose **Decline** or **Approve once** within 30 seconds. Disconnect revokes access. MCP cannot read paths, files, calendar entries, clipboard, chats or terminal output, send commands or grant permissions.
- `aster_prepare_task` opens an Agent Center draft for separate review. `aster_prepare_calendar` opens an event, alarm or task draft. Use local YYYY-MM-DD and 24-hour HH:MM values. Set both event times or omit both for inclusive all-day dates. Only **Add** schedules it.

## Lumen and the terminal

- **Super+E** or **Ctrl+Alt+E** opens Lumen at the current project or home. **Ctrl+L** edits the path, **Ctrl+F** searches and **Subfolders** includes deeper results. **Ctrl+T** creates a tab. **F2** renames, **Alt+Enter** shows properties and **Delete** moves to Trash. **F10** opens the menu.
- **F4** toggles Preview. Select one file or folder and drag the divider. Lumen keeps the chosen width across files and restarts. **F9** shows Places. Narrow windows show one side pane. Use **Devices → Device actions** to unmount or eject after transfers finish. Wait before unplugging.
- For one file choose **Open with → Open once**. To change future openings use **Default apps → Choose → Review**, check specific types and select **Set default**. This affects other apps sharing the account profile.
- **F12** or **Ctrl + backtick** toggles the terminal. New tabs start in the active project or home. Use the sliders or **Ctrl+Shift+,** to adjust position, size, opacity and font. **Ctrl+Shift+T** adds a tab, **Ctrl+Tab** cycles and **Alt+1** to **Alt+9** selects. Drag to reorder. **Ctrl+Shift+C/V** copies or pastes. **Ctrl+Shift+W** closes the tab. Hiding keeps jobs running. Quitting ends them.

## Widgets and wallpaper

- **Ctrl+Shift+W** outside the terminal opens Widgets. Add a clock, monitor or note. Drag the title or clock face to move. Right-click to edit. **Lock positions** stops dragging. **Create widget** accepts text like `CPU {cpu} · RAM {ram}` plus {disk}, {time}, {date} and {day}. Pick size and tint, optionally save a reusable template and choose **Add widget**. Text runs no commands.
- **Agent queue** shows task counts. With Project overview enabled, **File changes** tracks recent names in the root and selected direct source folders. **Live Git** reads limited Git metadata. The Git overview shows branch, commit and operation, omitting uncommitted changes.
- Right-click the canvas and choose **Change wallpaper**. Pick Dusk, Night, Plain, Northlight, Emberfall, Tidelight or Starveil. Import a self-contained UTF-8 SVG up to 2 MiB with **Choose SVG… → Use wallpaper**. Aster saves a copy. Reimport edits. Animate top-level transforms or opacity with SMIL or CSS keyframes. Avoid scripts and external assets.
- For smooth motion try **Sync** and smoothing. To save power try 12 or 20 fps with smoothing off. Check **Reduce motion** if paused. **Graphics → Current wallpaper** reports actual playback. **Check graphics support** probes acceleration separately.

## Tray and calendar

- Click the clock or find Calendar in the palette. Pick a date and **+ Event**, name it, choose a dot color and enter start and end dates with local times. Events, tasks, alarms and the taskbar use **Settings → Input & access → Language & time → Clock**. Choose AM or PM in 12-hour mode. For a full vacation enable **All day** and choose February 1 through February 28 inclusive. Editing a repeat changes its series.
- **+ Alarm** can repeat. **+ Task** makes a checklist item. Clear **No due time** for a timed task. Use **Remind me** for timed events and tasks. Choose **Snooze 5 min** or **Dismiss** in Calendar. Reminders require Aster to be running and cannot wake a sleeping computer.
- **Ctrl+Alt+N** opens System and notifications. Switch tabs for quick controls or the inbox. **Do Not Disturb** silences banners and reminder sounds. The application tray supports compatible status indicators.
- **Ctrl+Shift+V** outside the terminal opens Clipboard. Type and press **Enter** to copy the first match. **Pause** before copying secrets. Hiding the icon leaves collection active. Up to 24 entries stay in memory. Wayland may limit access. Clearing Aster leaves the system clipboard and other managers alone. In Recycle bin, use the restore arrow and check the destination or choose **Open bin** to browse the home volume’s deleted items in Lumen.

## Devices and dedicated login

- Device and default app changes can affect the whole computer even in previews. In **Network & Wi-Fi**, select **Scan**, verify the network, then **Connect** or **Join once**. Use system password prompts only. In Bluetooth, put a device in pairing mode, scan, verify the code and pair. **Hide nearby** clears scan results. Check Sound inputs and outputs, battery and brightness. Use **Set** on slider drafts.
- In a dedicated Aster login use **Displays** to arrange, scale, rotate or set refresh. Leave screens touching. **Apply**, then **Keep changes** within 15 seconds or **Revert**. **Primary desktop** moves the panel. Choose up to four **Keyboard layouts**, a switch shortcut and **Apply layouts**. Keep a familiar layout for unlocking.
- **Print** requests an interactive screenshot. **Screen sharing → Test sharing** checks a portal connection without recording. Choose a source in the system picker or cancel. **Stop test** closes it. Aster capture permission affects its own tools only. Previews leave capture to the host.
- **Super+L** locks the login. In **Lock & sleep** choose the idle delay and **Apply**. **Ctrl+Alt+Delete** opens session and power actions. Save work before signing out. The previews do not manage host locking or sleep.

## Launch and recovery

- On Fedora 45 x86-64 run `scripts/doctor --dev` in the source tree, install the listed dependencies and use `scripts/build` as a regular user. Rebuild after updates. `./run` opens a Wayland window. Apps open on the host. **F11** toggles fullscreen. **Ctrl+Alt+K** toggles shortcut capture while focused where allowed.
- Use `./run --nested` for a private aster-comp desktop. The previous `--cosmic` flag is an alias. Host shortcuts can intercept keys. Use the panel instead. Closing the outer window ends nested apps. Options include `--launcher`, `--palette`, `--overview`, `--terminal`, `--widgets`, `--assistant`, `--settings`, `--taskbar`, `--agents`, `--project PATH`, `--workspaces`, `--local-mcp` and `--guide`.
- **Updates & recovery → Use safe mode once** starts a temporary profile with a still wallpaper and XWayland off. Changes there are discarded when you exit. For manual updates use **Verify package** with a signed Aster RPM, its public key and an independently confirmed fingerprint. Verification installs nothing.
- The optional Aster login requires the separate session package. Follow `docs/packaging.md` and keep an alternate login. Use **Backup & restore** to export selected preferences or **Review backup → Restore on next start**. This excludes personal files and history. Back up the unencrypted profile separately while Aster is closed. The window and login use `~/.config/aster-desktop/`, nested uses its `nested/aster-desktop/` subfolder. `XDG_CONFIG_HOME` replaces `~/.config`.
