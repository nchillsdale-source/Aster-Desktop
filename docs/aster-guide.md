# Using Aster Desktop

Aster is a Rust Wayland desktop with a widget-only canvas. Pin apps to the taskbar or Dock. Use **F1** for the offline Aster User Guide, **Ctrl+F** to search and **AI Instructions** to inspect the local AI prompt. **Esc** backs out or closes the active popup.

## Quick Setup and Desktop Menu

- A new profile offers **Quick Setup**. Pick Taskbar or Dock, screen edge, 12- or 24-hour clock, wallpaper and Reduce Motion. **Finish** applies changes. **Skip** keeps current settings. Reopen setup or this guide under **Aster Settings → System → Help & Setup**.
- Right-click empty wallpaper or press **Menu** or **Shift+F10** on the desktop. Use arrows and Enter for Lumen, Terminal, Project Workspaces, Widgets, Wallpaper, Desktop Effects, Aster Settings or help.

## Aster Settings

Press **Ctrl+Alt+S**, click the sliders or search Start. **Ctrl+F** searches in English and Spanish. Try “wifi”, then Enter. **Alt+Left/Right** navigates history. **Alt+Home** shows all settings. Check each page’s scope and save instructions.

- **Desktop** has Taskbar & Dock, Start Menu, Wallpaper, Widgets, Window Management and Desktop Effects.
- **Devices** has Displays, Sound, Power & Battery and Graphics.
- **Connections** has Network & Wi-Fi, Bluetooth and Screen Sharing.
- **Input & Access** has Mouse, Keyboard Layouts, Keyboard Shortcuts, Accessibility and Language & Time. Choose text size, high contrast, Reduce Motion, English or Español, clock, dates and first weekday. Reopen menus to refresh. Some labels remain English.
- **Apps & Tools** has Default Apps, Lumen, Terminal, Clipboard & Trash and App Compatibility.
- **Projects & AI** has Project Apps, Workspace & AI, AI Tools, Local MCP and Agent Activity.
- **System** has Help & Setup, System Monitor for processor and GPU use, memory, temperatures, disk and running tasks, Lock & Sleep, Backup & Restore and Updates & Recovery.

In **Mouse**, change pointer speed, acceleration, smoothing, primary button, wheel direction and scroll speed. In an Aster login the settings apply to connected mice and to mice you plug in later. Smoothing starts at 0%. To reverse a button swap, focus **Swap Left and Right Buttons** and press **Space**. **Use Defaults** resets the mouse. Previews leave the host mouse alone.

## Start, Launchers and Taskbar

- Click **Aster** for Start. Ctrl+1 shows All Apps, Ctrl+2 Favorites. Ctrl+D stars an app and Ctrl+P pins it. Right-click Aster for list or grid, spacing, search position, accent and behavior. Drag pins or tray buttons within their groups to reorder.
- **Super+A** (Windows+A) or **Ctrl+Space** opens Quick Launcher. Type, use arrows and press Enter. **Ctrl+Shift+P** opens Command Palette. From managed apps use **Super+Shift+P**. Search commands, settings, projects, windows or apps. Ctrl+Tab changes category. Ctrl+Enter drafts an agent task.
- Right-click the panel or press **Ctrl+Alt+P** for Taskbar & Dock. Choose layout, edge, alignment, height, font family, size, weight, labels, opacity and magnification. Each layout remembers its appearance. **Behavior** covers grouping, delays, Auto-Hide, Hide When Covered, active-window overlap and maximization. Touch the edge to reveal. The windowed preview sees only terminal overlap. **Items** controls visible buttons. Under **App Tray Icons**, hide individual icons while the apps keep running.
- In the windowed preview, **Items → Show Launched Apps** lists Lumen and apps launched here. A dot means a running process or service. Browsers reusing a process may have no dot. Click to relaunch. Right-click to pin or dismiss. Switch host windows in Plasma.

## Windows and Desktop Effects

- Keep several tools open. Click one to raise it or drag its header to move it. Desktop clicks dismiss menus and leave tools open. **Super+Tab** opens Window Overview. Search by title, app, project or “minimized” and choose a card to restore it.
- The windowed preview stacks tools internally. Alt+F9 minimizes, Alt+F10 maximizes and Alt+F4 closes the active tool. In nested Aster or an Aster login, aster-comp stacks tools alongside apps. **Alt+Tab** and **Alt+Shift+Tab** cycle recent windows. **Super+M** toggles maximize. Drag to a side, corner or top to snap or maximize. See **Window Management**.
- **Remember Window Positions and Sizes** is on by default. Close a window and open the app again to reuse its placement. A snapped window keeps the width you set by dragging its inside edge. App Rules take priority. Aster keeps recent positions for separate windows of the same app and fits them to the available display. This does not launch applications on login.
- **Enable Desktop Effects** affects Aster tools in the windowed preview and windows managed by aster-comp. Set Drag Opacity to 100% for solid windows. Under Wobbly Windows, Strength controls bending and Damping controls settling. Minimize and Maximize offer Off, Zoom and Fade. Minimize also offers Slide and Maximize offers Spring. Minimize controls hiding a window. Maximize also controls bringing it back from the taskbar or Dock and returning it to its previous size. Duration applies to both.
- **Desktop Effects → Window Renderer** reports the current session. The single-window preview uses Cairo on the CPU. In nested Aster, the CPU calculates motion and OpenGL ES draws the windows. A hardware driver can use the GPU. Software drivers such as llvmpipe use the CPU. At login, Aster shows its primary graphics device when available. **Devices → Graphics** reports wallpaper rendering separately.
- **Accessibility → Reduce Motion** pauses animated wallpaper, wobble and transitions and disables Dock magnification. Drag opacity stays available. For trusted legacy apps, **App Compatibility → Enable XWayland** requires restarting Aster. X11 clients share a server and may see each other’s input.

## Project Workspaces and Session Handoff

- Press **Ctrl+Alt+W** or click **Projects**. In **Open Folder**, paste a path or use Browse. **Open Workspace** creates or restores its profile. **Home** has no project folder. **Ctrl+Alt+Left/Right** cycles workspaces.
- Wallpaper, widgets, notes, Start, favorites, pins, tabs, chat and tasks follow the project. Panel appearance, terminal preferences, calendar, clipboard and filesystem access are shared. Save before switching. Tools close. Apps, shells and tasks can keep running.
- **Project Apps** holds up to 12 apps. Use **Launch All** or play one. Send Folder passes the path to compatible apps. Switching never launches them. Right-click a managed task or use **Open Windows → Assign Here** to filter this session’s buttons by project. Windows stay visible. **+N** includes other projects.
- Use the gear to rename or set permissions. Close terminal tabs and stop tasks before archiving. The folder stays intact. **Show Archived → Restore** brings it back.
- Find **Session Handoff** in the palette or **AI Tools → Open Handoff**. Refresh the list of unfinished work. **Save Note** or **Ctrl+S** saves up to 2,048 characters of **Next Steps** as local plain text outside AI history. Erase the text and click **Delete Note** to remove it. Closing discards unsaved edits.
- In **AI Tools**, enable **Show When I Return to This Project** to see the handoff on startup or return. Turning it off keeps the note. Handoff sends nothing.

## Agent Center and Project Search

- **Ctrl+Alt+A** opens Agent Center. Only Project Overview and Local AI start enabled in new projects. Finish requests before **Workspace & AI → Save Changes**. Permission changes clear attachments and prepared edits.
- **Project Overview** checks names and metadata offline, up to 64 folders, 512 entries each, 4,096 total and five path components. Rescan after changes. Try a smaller folder if partial.
- Enable **File Previews** and **Search Project Files** in Workspace & AI and save. In **Project Overview → Search Files**, enter up to 128 characters of literal text, optionally select Match Case and press Enter. Local search works without AI. Cancel stops it.
- Search and selection cover up to 128 UTF-8 files of 16 KiB each, skipping hidden paths, links, likely credentials and build folders. Choose one of up to 40 matching lines for a numbered preview with up to two lines on each side. **Attach Excerpt** rechecks the file and adds only reviewed lines to an Ollama draft. Search again if changed.
- Choose **Planner**, **Reviewer** or **Debugger**. For whole files enable File Previews, choose **Add Context**, check for secrets and **Attach File**. Reattach changed files. Local tasks allow three attachments including overview, 32 KiB total.
- **Review Task** shows prompt and attachments. **Run Task** queues local work. One model task runs at a time across projects. Up to six tasks can be active. Stop Task cancels. Reuse Task copies only the prompt.
- **Save AI History** stores up to 12 finished tasks and eight exchanges locally without encryption. Replies can quote files. Disable via **Save Changes → Save and Clear**. Retry failed cleanup. Backups can retain copies.

## Troubleshooting and Model Monitor

- Copy an error from any app. Press **Ctrl+Alt+J** in Aster or use **AI Tools → Troubleshoot an Error**. Paste into the Debugger draft. This action never captures the other app. Enable Local AI and finish or clear existing drafts first.
- In the drawer, select output and press **Ctrl+Shift+J** or right-click → **Troubleshoot Terminal**. With no selection, paste manually or opt into the last 24 rows in AI Tools. The drawer copies at most the last 6 KiB. Remove secrets before **Review Task → Run Task**. Fixes never run automatically.
- **AI Tools → Open Model Monitor** requires Local AI. Refresh manually or every 10 seconds while active. Ollama reports loaded size and GPU memory. Outside VRAM estimates the remainder. Actual RAM use and GPU activity vary. Tokens/s measures generation on the last completed Aster reply per model in this workspace. Refresh sends no prompts.

## Project Actions and Activity

- Enable File Previews plus **Reviewed File Edits** or **Sandboxed Commands**. Approve each operation in **Agent Center → Project Actions**. Model replies cannot edit files or run commands.
- In **Edit File**, enter a relative path. Load File or enter a full replacement. Each version must fit 16 KiB. Review the diff before **Apply Once**. **Activity → Review Undo → Undo Once** restores a retained copy if unchanged.
- In **Run Checks**, list 1–12 files, one per line. Choose word counts, JSON validation, Rust formatting or Python unit tests. **Review** shows complete inputs. **Run Once** checks read-only copies under Bubblewrap without network or checkout access. Python runs selected code. Test only trusted files. **Stop Check** cancels.
- **Agent Center → Activity** shows approvals, work and undo. In **Projects & AI → Agent Activity**, Remember Approvals and Keep Undo Copies retain up to 32 records and four copies in memory until cleared or Aster closes.

## Assistant and Desktop Actions

- **Ctrl+Shift+I** opens Assistant. **Desktop Only** works offline. See **Actions** or try “Open Wi-Fi settings”, “Open three terminal tabs in this project” or “Change my taskbar to a centered Dock”. Review and approve once or cancel. Shells use normal startup files.
- With a model selected, prefix a desktop request with `/aster` to keep it offline even if unrecognized. Try `/aster help`. Model suggestions require a click. Opening settings grants no permissions.
- For local chat install Ollama and curl. Check `ollama list`, start `ollama serve` if needed and download a model with `ollama pull MODEL`. Check **Local AI** and `127.0.0.1:11434`. Refresh and select a model. **Enter** sends up to 32 KiB, **Shift+Enter** adds a line. **Stop** cancels, **Clear** forgets chat. Resize from the edge. **Copy Code** copies a block.
- Chat includes this guide, mode, permissions and up to eight exchanges. Aster never automatically sends clipboard data, terminal output, notes or screenshots. Service logging depends on Ollama.
- **Workspace & AI → Ollama Context** sets local chat and task capacity. Start at 8K tokens. Shorten large requests or select 16K, 32K or Server Default, then Save Changes. Larger contexts need more memory.

## Other AI Clients and Local MCP

- Assistant’s **Agent Task** moves draft text to Agent Center. Enable **External AI Clients**, save and remove attachments. Select a client, **Check Client → Review Task → Send to…**. A fresh session gets reviewed text and this public guide. Providers may retain data and charge fees. Stop cannot retract sent data.
- Direct handoffs need Bubblewrap, startup API keys and Codex CLI, Claude Code or a supported Gemini CLI bundle. Aster cannot drive existing chats or use subscription sign-ins. For Antigravity use **Review Copy → Copy Prompt** and paste manually. Clipboard managers may retain it.
- **Ctrl+Alt+M** opens **Local MCP**, off each launch. Use Copy Path or Copy JSON for local stdio. Add `--nested` only for nested Aster. Check `aster_status` and discover options with `tools/list`. Enabling MCP shares status with same-user processes. Workspace names need separate permission. No network port opens. Clients may use cloud models.
- **Allow Desktop Requests** permits proposals to open views including Settings, Lumen and Recycle Bin, switch shared workspaces, change the panel, wallpaper, clock or Do Not Disturb, add widgets or start 1–6 terminal tabs. **Decline** or **Approve Once** in Local MCP within 30 seconds. Disconnect revokes access. MCP cannot read paths, files, calendars, clipboard, chats, notes or terminal output, send commands or grant permissions.
- `aster_prepare_task` opens an Agent Center draft for separate review. `aster_prepare_calendar` opens an event, alarm or task draft. Use local YYYY-MM-DD and 24-hour HH:MM. Set both event times or omit both for inclusive all-day dates. Only **Add** schedules it.

## Lumen File Browser

- **Super+E** or **Ctrl+Alt+E** opens the project or home. Ctrl+L edits the path. Ctrl+F searches by name, optionally in Subfolders. **+** or Ctrl+T adds a tab. F2 renames, Alt+Enter shows properties and Delete moves to Trash. F1 opens Lumen help.
- **Ctrl+1** through **Ctrl+5** select Details, Icons, Compact, Tiles and Gallery in order. **F10 → View Options** or **Apps & Tools → Lumen** saves icon size and spacing per view across windows. Ctrl++ and Ctrl+− zoom, Ctrl+0 resets size.
- **Show File Thumbnails** uses installed decoders for visible local images, videos, album covers and PDFs, falling back to type icons. **F4** toggles Preview. Drag the divider to set a persistent width. **F9** toggles Places. Narrow windows show one side pane.
- Use **Devices → Device Actions** to unmount or eject after transfers. For one file use **Open With → Open Once**. For future openings use **Default Apps → Choose → Review → Set Default**. This affects other apps sharing the account.

## Terminal Drawer

- **F12** or Ctrl + backtick toggles the drawer. Drag empty title-bar space down to detach or back to the top to reattach. **Ctrl+Shift+D** toggles attachment. Tabs sit below the attached drawer and above the detached one. Click the sliders or press **Ctrl+Shift+,** for font, size, opacity, width, height and position. **Apps & Tools → Terminal** adds a draggable preview.
- Ctrl+Shift+T adds a tab in the project or home. Ctrl+Tab cycles, Alt+1 through Alt+9 select. Drag to reorder. Ctrl+Shift+C/V copies or pastes. Ctrl+Shift+W closes a tab. Hiding keeps jobs running. Quitting ends them.

## Widgets, Wallpaper and Graphics

- **Ctrl+Shift+W** outside the drawer opens Widgets. Drag titles or clock faces, right-click to edit or choose Lock Positions. **Create Widget** accepts `CPU {cpu} · RAM {ram}` plus {disk}, {time}, {date} and {day}. Choose size and tint, optionally save a template and select **Add Widget**. Text runs no commands.
- **Agent Queue** shows counts. With Project Overview enabled, **File Changes** tracks names in the root and selected source folders. **Live Git** reads limited metadata for branch, commit and operation, excluding uncommitted changes.
- The ultrawide collection includes **Jellylight**, **Cindergrove** and **Prismflow** under **Animated SVG**, plus **Sunspoke**, **Overtone** and **Umbra** under **Still Backgrounds**. Search Settings for a scene name.
- Right-click wallpaper and choose **Wallpaper**. Pick a scene or **Choose SVG… → Use Wallpaper** for a self-contained UTF-8 SVG up to 2 MiB. Reimport edits. Animate top-level transforms or opacity with SMIL or CSS keyframes. Avoid scripts and external assets. Try **Sync** with smoothing or save power at 12 or 20 fps with smoothing off.
- **Graphics → Use Hardware Acceleration When Available** tries OpenGL for animated wallpaper by default, with CPU fallback. Stills are cached. **Current Wallpaper** reports playback. **Check Graphics Support** probes capability. Apps, compositor and AI use separate graphics paths.

## Tray and Calendar

- Click the clock, a date and **+ Event**. Enter a name, dot color, start and end dates and times. **Language & Time → Clock** sets 12/24-hour time for calendar and taskbar. **All Day** includes both dates, e.g. February 1 through 28. Editing a repeat changes its series.
- **+ Alarm** can repeat. **+ Task** creates a checklist item. Clear **No Due Time** for a timed task. Use **Remind Me** for timed events and tasks. Choose **Snooze 5 min** or **Dismiss**. Reminders require Aster running and cannot wake a sleeping computer.
- Click the **System Monitor** icon for device shortcuts and an overview. Select **Refresh** for current CPU, GPU, video memory and temperature readings where supported. **Tasks** lets you search by name or process ID and sort by CPU or memory. In a full Aster login, select your task and choose **End Task…**. Check its name and process ID before confirming. Unsaved changes can be lost. **Escape** cancels.
- The bell and **Ctrl+Alt+N** open **Notifications**. **Do Not Disturb** silences banners and reminder sounds. Opening System Monitor leaves unread messages alone.
- **Ctrl+Shift+V** outside the terminal opens Clipboard. Type and press Enter to copy the first match. **Pause** before copying secrets. Hiding the icon leaves collection active. Up to 24 entries stay in memory. Wayland may limit access. Clearing Aster leaves the system clipboard and other managers alone.
- Right-click Recycle Bin to restore or **Open Bin** in Lumen. **Empty Recycle Bin…** in the tray or bin footer permanently removes all home bin items including hidden files and folders. Check the count before confirming.

## Devices and Dedicated Login

- Device changes can affect the computer even in previews. In **Network & Wi-Fi**, **Scan**, verify and **Connect** or **Join Once**. Use system password prompts only. For Bluetooth enable pairing, scan, verify the code and pair. **Hide Nearby** clears results. Check Sound inputs and outputs, battery and brightness. Use **Set** on sliders.
- In an Aster login use **Displays** to arrange, scale, rotate or set refresh. Keep screens touching. Choose **Apply** and check the mode in the confirmation dialog. Choose **Keep Changes** within 15 seconds to save it. Press **Esc** to revert or wait for automatic rollback. **Primary Desktop** moves the panel. Choose up to four **Keyboard Layouts** and **Apply Layouts**. Keep a familiar layout for unlocking.
- **Print** requests an interactive screenshot. **Screen Sharing → Test Sharing** checks the portal without recording. Choose a source or cancel. **Stop Test** closes it. Previews leave capture to the host.
- **Super+L** locks the login. Set idle delay in **Lock & Sleep** and **Apply**. **Ctrl+Alt+Delete** opens session and power actions. Save work before signing out. Previews leave displays, locking and sleep to the host.

## Launch and Recovery

- On Fedora 45 x86-64 run `scripts/doctor --dev`, install listed dependencies and run `scripts/build` as a regular user. Rebuild after updates. `./run` opens a Wayland window. Apps open on the host. **F11** toggles fullscreen. **Ctrl+Alt+K** toggles shortcut capture where allowed.
- `./run --nested` starts a private aster-comp desktop. `--cosmic` is an alias. Host shortcuts may intercept keys. Closing the outer window ends nested apps.
- Startup options include `--setup`, `--guide`, `--settings`, `--taskbar`, `--launcher`, `--palette`, `--overview`, `--terminal`, `--widgets`, `--files [FOLDER]`, `--workspaces`, `--project PATH`, `--assistant`, `--agents`, `--troubleshoot`, `--model-monitor`, `--handoff` and `--local-mcp`.
- **Updates & Recovery → Use Safe Mode Once** or `./run --safe` starts a temporary profile with still wallpaper and XWayland off. Changes are discarded on exit. **Verify Package** checks a signed Aster RPM with its public key and independently confirmed fingerprint. Verification installs nothing.
- **Alongside Plasma** on Fedora 45, the optional session RPM adds **Aster** and **Aster (Safe Mode)** to the login screen. Follow `docs/packaging.md` for installation. Save your work and sign out of Plasma completely. Choose **Aster** before signing in. Switching users or locking Plasma leaves the old session running.
- **Return to Plasma** with **Ctrl+Alt+Delete → Sign Out**. Choose **Plasma** at the login screen. A login manager may remember the last session. If Aster settings cause a problem, try **Aster (Safe Mode)** for a temporary profile. Files, the Recycle Bin, default apps and system services still belong to the same account.
- **Backup & Restore** exports selected preferences. **Review Backup → Restore on Next Start** excludes files and history. Back up the unencrypted profile separately with Aster closed. Windowed and login profiles use `~/.config/aster-desktop/`. Nested uses its `nested/aster-desktop/` subfolder. `XDG_CONFIG_HOME` replaces `~/.config`.
