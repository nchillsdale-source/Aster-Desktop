# Using Aster Desktop

Aster is a Rust Wayland desktop with a widget-only canvas. Pin apps to the taskbar or Dock. Use **F1** for the offline Aster User Guide, **Ctrl+F** to search and **AI Instructions** to inspect the local AI prompt. **Esc** backs out or closes the active popup.

## Quick Setup and Desktop Menu

- A new profile offers **Quick Setup**. Pick Taskbar or Dock, screen edge, 12- or 24-hour clock, wallpaper and Reduce Motion. **Finish** applies changes. **Skip** keeps current settings. Reopen setup or this guide under **Aster Settings → System → Help & Setup**.
- Right-click empty wallpaper or press **Menu** or **Shift+F10** on the desktop. Use arrows and Enter for Lumen, Terminal, Project Workspaces, Widgets, Wallpaper, Desktop Effects, Aster Settings or help.

## Aster Settings

Press **Ctrl+Alt+S**, click the sliders or search Start. **Ctrl+F** searches in English and Spanish. Try “wifi”, then Enter. **Alt+Left/Right** navigates history. **Alt+Home** shows all settings. Check each page’s scope and save instructions.

- **Desktop** has Taskbar & Dock, Start Menu, Wallpaper, Lock Screen, Widgets, Window Management, Snap Zones, Window Tools and Desktop Effects.
- **Devices** has Displays, Sound, Power & Battery and Graphics.
- **Connections** has Network & Wi-Fi, Bluetooth and Screen Sharing.
- **Input & Access** has Mouse, Keyboard Layouts, Keyboard Shortcuts, Accessibility and Language & Time. Choose text size, high contrast, Reduce Motion, English or Español, clock, dates and first weekday. Reopen menus to refresh. Some labels remain English.
- **Apps & Tools** has Default Apps, Startup Manager, Lumen, Terminal, Clipboard & Trash and App Compatibility.
- **Projects & AI** has Project Apps, Workspace & AI, AI Tools, Local MCP and Agent Activity.
- **System** has Help & Setup, System Monitor, Gaming, Lock & Sleep, Backup & Restore and Updates & Recovery.

In **Startup Manager → Add App**, find an installed app, check its desktop ID and choose **Add** for the next Aster login. Uncheck it to pause or use **−** to remove it. **This Sign-In** reports launch requests. Previews and Safe Mode skip automatic launches.

In **Mouse**, change pointer speed, acceleration, smoothing, primary button, wheel direction and scroll speed. In an Aster login the settings apply to connected mice and to mice you plug in later. Smoothing starts at 0%. To reverse a button swap, focus **Swap Left and Right Buttons** and press **Space**. **Use Defaults** resets the mouse. Previews leave the host mouse alone.

## Start, Launchers and Taskbar

- Click **Aster** for Start. Ctrl+1 shows All Apps, Ctrl+2 Favorites, Ctrl+3 Categories by app type and Ctrl+4 the A–Z index. Open a folder or letter with Enter. Search inside it or choose **Back** (Alt+↑) to browse all groups. Ctrl+D stars an app and Ctrl+P pins it.
- Right-click **Aster** or go to **Desktop → Start Menu → Open To** to choose the opening view for this workspace. You can also change list or grid, spacing, search position, accent and behavior. Drag pins or tray buttons within their groups to reorder.
- **Super+A** (Windows+A) or **Ctrl+Space** opens Quick Launcher. Type, use arrows and press Enter. **Ctrl+Shift+P** opens Command Palette. From managed apps use **Super+Shift+P**. Search commands, settings, projects, windows or apps. Ctrl+Tab changes category. Ctrl+Enter drafts an agent task.
- Right-click the panel or press **Ctrl+Alt+P** for Taskbar & Dock. Choose layout, edge, alignment, height, font family, size, weight, labels, opacity and magnification. Each layout remembers its appearance. **Behavior** covers grouping, delays, Auto-Hide, Hide When Covered, active-window overlap and maximization. Touch the edge to reveal. The windowed preview sees only terminal overlap. **Items** controls visible buttons. Under **App Tray Icons**, hide individual icons while the apps keep running.
- In an Aster login, enable **Taskbar & Dock → Behavior → Live Window Previews** to see a thumbnail when you hover over a task or focus it with the keyboard. Aster discards it when you move away. **Reduce Motion** shows a still image. Groups show up to three windows. Click the task to see the full list.
- In the windowed preview, **Items → Show Launched Apps** lists Lumen and apps launched here. A dot means a running process or service. Browsers reusing a process may have no dot. Click to relaunch. Right-click to pin or dismiss. Switch host windows in Plasma.

## Windows and Desktop Effects

- Keep several tools open. Click one to raise it or drag its header to move it. Desktop clicks dismiss menus and leave tools open. **Super+Tab** opens Window Overview. Search by title, app, project or “minimized” and choose a card to restore it.
- The windowed preview stacks tools internally. Alt+F9 minimizes, Alt+F10 maximizes and Alt+F4 closes the active tool. In nested Aster or an Aster login, aster-comp stacks tools alongside apps. **Alt+Tab** and **Alt+Shift+Tab** cycle recent windows. **Super+M** toggles maximize. Drag to a side, corner or top to snap or maximize. See **Window Management**.
- Open **Snap Zones** with **Super+Z**. Pick a layout or draw one and save it under a new name. Enable custom zones, then hold **Shift** while dragging a window or press **Super+Alt+1** through **9**. **Super+Alt+Z** switches layouts.
- Open **Window Tools** with **Super+Alt+W**. Choose two windows on the same screen. Link them to move, minimize and restore together, or combine them as tabs in one frame. Use **Super+Alt+Left** or **Super+Alt+Right** to switch window tabs. You can also pin a window above others and adjust its opacity. **Super+Ctrl+T** toggles Always on Top for the focused window.
- Press **Super+Ctrl+Z** for **Desktop Undo**. It restores a previous window arrangement in this session. It skips closed windows and leaves application files and text edits alone.
- **Remember Window Positions and Sizes** is on by default. Close a window and open the app again to reuse its placement. A snapped window keeps the width you set by dragging its inside edge. App Rules take priority. Aster keeps recent positions for separate windows of the same app and fits them to the available display. This does not launch applications on login.
- **Enable Desktop Effects** affects Aster tools in the windowed preview and windows managed by aster-comp. Set Drag Opacity to 100% for solid windows. Under Wobbly Windows, Strength controls bending and Damping controls settling. Minimize and Maximize offer Off, Zoom and Fade. Minimize also offers Slide and Maximize offers Spring. Minimize controls hiding a window. Maximize also controls bringing it back from the taskbar or Dock and returning it to its previous size. Duration applies to both.
- **Desktop Effects → Window Renderer** reports the current session. The single-window preview uses Cairo on the CPU. In nested Aster, the CPU calculates motion and OpenGL ES draws the windows. A hardware driver can use the GPU. Software drivers such as llvmpipe use the CPU. At login, Aster shows its primary graphics device when available. **Devices → Graphics** reports wallpaper rendering separately.
- **Accessibility → Reduce Motion** pauses animated wallpaper, wobble and transitions and disables Dock magnification. Drag opacity stays available.
- For trusted X11 games and apps, go to **Settings → Apps & Tools → App Compatibility → Enable XWayland**. Sign out and back in, then check for **XWayland is running**. X11 clients share a server and may see each other’s input. Safe Mode keeps XWayland off.
- **XWayland Video Bridge** is an optional KDE helper for screen sharing in X11 apps. Games can launch without it. Aster skips the helper when XWayland is off or fails to start. To share through the bridge, select its source in the X11 app, then choose the window or display in the permission dialog.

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
- **Ctrl+1** through **Ctrl+5** select Details, Icons, Compact, Tiles and Gallery in order. **F10 → View Options** saves your layout, icon size and spacing for this folder. Choose **Use Default View** to undo that choice. **Apps & Tools → Lumen** sets the default and lets you turn off **Remember Each Folder’s View**. Ctrl++ and Ctrl+− zoom, Ctrl+0 resets size.
- **Show File Thumbnails** uses installed decoders for visible local images, videos, album covers and PDFs, falling back to type icons.
- **F9** toggles Places. The eye button or **F4** toggles Preview. Drag either divider to set its width. Lumen remembers both widths when you reopen it. To resize Places with the keyboard, press **Shift+F9**, use the arrow keys and press Enter. Narrow windows show one side pane.
- **Devices** shows free and total space for mounted local drives. In **Apps & Tools → Lumen**, use **Places Sidebar Width** to set an exact width or **Show Drive Space** to hide the drive details.
- **Show Folder Sizes** in **Apps & Tools → Lumen** adds totals to Details and Tiles. Lumen counts hidden files and subfolders in the background and reuses totals while it can track changes. Drive details can arrive after the files.
- Drag from empty space to select several files. In Details, start to the right of an unselected filename. Drag a selected file to transfer the whole group.
- To draw on a PNG or JPEG, press **F4**, select the image and choose **Open Larger Preview → Edit → Draw**. Pick a color and brush width. **Ctrl+Z** undoes a stroke and **Done** returns to pan. You can also rotate, flip and crop.
- In the image editor, **Ctrl+Shift+S** saves a new copy. **Ctrl+S** asks before replacing an ordinary PNG or JPEG. Saving removes metadata and JPEG quality may change. Use PNG for transparency.
- For recognized Motion Photos and Ultra HDR JPEGs, **Still photo** appears next to the full image dimensions. **Ctrl+S** opens **Save As…** to export a still copy. The original keeps its video, HDR data and metadata.
- **F8** opens File Tools. Press **F3** for Split View and **F6** to switch panes. Select files and choose **Copy to Other Pane** or **Move to Other Pane…**. F3 keeps the active pane.
- **Ctrl+Shift+A** adds selected items to the File Shelf. In the destination, press **Ctrl+Shift+S** and choose **Copy Here** or **Move Here…**. The shelf leaves the clipboard alone and clears when all Lumen windows close.
- **Ctrl+Shift+T** adds or removes a Color Tag. Find tagged paths in **F8 → Tagged Items…**. For Batch Rename, select multiple items and press **F2**. Review the preview before renaming.
- Right-click a local ZIP or TAR file and choose **Extract…**. Confirm a new folder and choose **Extract**. Use **Browse Archive…** to inspect or extract selected files. Both require Python 3 and Bubblewrap. **Apps & Tools → Lumen** controls Start in Split View, Browse Archives on Open and Show Color Tags.
- Open a trusted **AppImage**, check its full path and confirm before running it. Turning off **Lumen → File Tools → Review AppImages on Open** uses **Open With**. Right-click **Run AppImage…** to review and run one either way.
- **Disk Usage…** and **Find Duplicates…** scan the selected or current local folder without deleting files. **Checksums…** compares selected files with expected SHA-256 or SHA-512 values.
- **Ctrl+K** opens Connect to Server for SMB, SFTP or secure WebDAV. Enter passwords only when the connection service prompts. Requires KIO Fuse and KIO Extras or GVfs with FUSE and the matching protocol.
- Use **Devices → Device Actions** to unmount or eject after transfers. For one file use **Open With → Open Once**. For future openings use **Default Apps → Choose → Review → Set Default**. This affects other apps sharing the account.

## Terminal Drawer

- **F12** or Ctrl + backtick toggles the drawer. Drag empty title-bar space down to detach or back to the top to reattach. **Ctrl+Shift+D** toggles attachment. Tabs sit below the attached drawer and above the detached one. Click the sliders or press **Ctrl+Shift+,** for font, size, opacity, width, height and position. **Apps & Tools → Terminal** adds a draggable preview.
- Ctrl+Shift+T adds a tab in the project or home. Ctrl+Tab cycles, Alt+1 through Alt+9 select. Drag to reorder. Ctrl+Shift+C/V copies or pastes. Ctrl+Shift+W closes a tab. Hiding keeps jobs running. Quitting ends them.

## Widgets, Wallpaper and Graphics

- **Ctrl+Shift+W** outside the drawer opens Widgets. Drag titles or clock faces, right-click to edit or choose Lock Positions. **Create Widget** accepts `CPU {cpu} · RAM {ram}` plus {disk}, {time}, {date} and {day}. Choose size and tint, optionally save a template and select **Add Widget**. Text runs no commands.
- In **Desktop → Widgets**, add a Checklist, Focus Timer, Unit Converter or Calculator. In Calculator, type an expression and press Enter. Choose **ƒx** for scientific functions, **2nd** for inverse functions or **DEG** and **RAD** to switch angle units. **Clear History** also clears the last answer. Use **MC** to clear memory.
- **Agent Queue** shows counts. With Project Overview enabled, **File Changes** tracks names in the root and selected source folders. **Live Git** reads limited metadata for branch, commit and operation, excluding uncommitted changes.
- The ultrawide collection includes **Jellylight**, **Cindergrove** and **Prismflow** under **Animated SVG**, plus **Sunspoke**, **Overtone** and **Umbra** under **Still Backgrounds**. Search Settings for a scene name.
- Right-click wallpaper and choose **Wallpaper**. Pick a scene or **Choose SVG… → Use Wallpaper** for a self-contained UTF-8 SVG up to 2 MiB. Reimport edits. Animate top-level transforms or opacity with SMIL or CSS keyframes. Avoid scripts and external assets. Try **Sync** with smoothing or save power at 12 or 20 fps with smoothing off.
- **Graphics → Use Hardware Acceleration When Available** tries OpenGL for animated wallpaper by default, with CPU fallback. Stills are cached. **Current Wallpaper** reports playback. **Check Graphics Support** probes capability. Apps, compositor and AI use separate graphics paths.

## Gaming Mode and Performance Overlay

- In **Settings → System → Gaming**, turn on **Gaming Mode** or press **Super+Shift+G**. This pauses animated wallpaper and periodic desktop widget updates, silences notification banners and mutes calendar sounds. Your messages still reach the inbox. Press the shortcut again to restore your preferences, including your own Do Not Disturb choice.
- **Turn on for fullscreen apps** follows the focused fullscreen window, including video players. Switching to a windowed app releases the automatic mode. Turning Gaming Mode off with the shortcut overrides it until the fullscreen app loses focus.
- Press **Super+Shift+O** to show or hide the **Performance Overlay** independently. Pick a corner, or choose **Frame timing only** to skip hardware queries. The overlay lets clicks through, hides during Aster capture and sharing tests, and turns off when you lock or sign out. Other screen recorders may include it.
- **Display FPS** counts frames Aster presents on the display with the panel. A game’s internal FPS can differ. The overlay also shows average and longest frame times, CPU and GPU load, temperatures and used versus total video memory. A dash means a reading is unavailable. Display timing needs an Aster login.

## Tray and Calendar

- Click the clock, a date and **+ Event**. Enter a name, dot color, start and end dates and times. **Language & Time → Clock** sets 12/24-hour time for calendar and taskbar. **All Day** includes both dates, e.g. February 1 through 28. Editing a repeat changes its series.
- **+ Alarm** can repeat. **+ Task** creates a checklist item. Clear **No Due Time** for a timed task. Use **Remind Me** for timed events and tasks. Choose **Snooze 5 min** or **Dismiss**. Reminders require Aster running and cannot wake a sleeping computer.
- Click the **System Monitor** icon for device shortcuts and an overview. Select **Refresh** for current CPU, GPU, video memory and temperature readings where supported. **Tasks** lets you search by name or process ID and sort by CPU or memory. In a full Aster login, select your task and choose **End Task…**. Check its name and process ID before confirming. Unsaved changes can be lost. **Escape** cancels.
- **System Monitor → History** graphs up to an hour in memory. Tab to a graph and use the arrow keys to inspect readings. Closing the last view stops sampling unless you enable **Keep recording when History is closed**.
- In **System Monitor → Diagnostics**, choose **Start check** and reproduce the stutter within 10 seconds. Compare shell delays, available frame timings and peak CPU and memory use by process.
- The bell and **Ctrl+Alt+N** open **Notifications**. **Do Not Disturb** silences banners and reminder sounds. Opening System Monitor leaves unread messages alone.
- **Ctrl+Shift+V** outside the terminal opens Clipboard. Type and press Enter to copy the first match. **Pause** before copying secrets. Hiding the icon leaves collection active. Up to 24 entries stay in memory. Wayland may limit access. Clearing Aster leaves the system clipboard and other managers alone.
- Right-click Recycle Bin to restore or **Open Bin** in Lumen. **Empty Recycle Bin…** in the tray or bin footer permanently removes all home bin items including hidden files and folders. Check the count before confirming.

## Devices and Dedicated Login

- Play audio and open **Devices → Sound → App Mixer**, or use **App Mixer** in the tray’s System Monitor. Adjust the app slider and press **Set**, or use **Mute**. Select **Output** and press **Move** to route the app’s current streams without changing the default output.

- Device changes can affect the computer even in previews. In **Network & Wi-Fi**, **Scan**, verify and **Connect** or **Join Once**. Use system password prompts only. For Bluetooth enable pairing, scan, verify the code and pair. **Hide Nearby** clears results. Check Sound inputs and outputs, battery and brightness. Use **Set** on sliders.
- In an Aster login use **Displays** to arrange, scale, rotate or set refresh. Keep screens touching. Choose **Apply** and check the mode in the confirmation dialog. Choose **Keep Changes** within 15 seconds to save it. Press **Esc** to revert or wait for automatic rollback. **Primary Desktop** moves the panel. Choose up to four **Keyboard Layouts** and **Apply Layouts**. Keep a familiar layout for unlocking.
- On supported displays, **Adaptive Sync (VRR)** allows variable refresh. Choose **Off** for fixed refresh, **Automatic** for full-screen apps where available or **On** for the whole desktop.
- If **On** causes flicker or static, press **Esc** in the preview or wait 15 seconds for Aster to revert. Try **Automatic** for full-screen apps, or **Off** to keep your selected refresh rate fixed.
- Press **Print Screen** in an Aster login. Choose **Screenshot** or **Record Video**, then **Screen**, **Area** or **Window**. For an area, drag a rectangle and press Enter. **Esc** goes back.
- Review a screenshot before saving. **Draw** has a pen, arrow and rectangle. Choose the color and width, then drag on the image. **Ctrl+Z** undoes a mark. **Ctrl+C** copies the result and **Ctrl+S** saves a new file in your chosen folder.
- **Start Recording** creates a silent WebM video. Use the stop button in the taskbar or dock, or press **Print Screen** again. Find the clip in **Videos → Screencasts**. Recording needs FFmpeg with VP8 support.
- For **Picture-in-Picture**, use **Print Screen → PiP** or **Connections → Screen Sharing → Picture-in-Picture**. Choose **Window** for one app or part of it. **Area** shows whatever appears in that part of the screen. Leave room beside the selection for the floating view.
- Drag the floating view or use the arrow keys. Use **+** or **−** to resize, **P** to pause or resume, and **Esc** or **Print Screen** to close. The view is read-only. No image or video is saved.
- **Connections → Screen Sharing** sets the default delay, frame rate and pointer visibility. **Test Sharing** checks the portal without recording. Previews leave capture to the host.
- **Desktop → Lock Screen** changes the lock wallpaper independently of your desktop. Choose a still background or your own PNG or JPEG. Anyone at the locked screen can see it. The fingerprint icon appears when the system requests a touch or swipe. This page does not enroll fingerprints.
- **Super+L** locks the login. Set idle delay in **Lock & Sleep** and **Apply**. **Ctrl+Alt+Delete** opens session and power actions. Save work before signing out. Previews leave displays, locking and sleep to the host.

## Launch and Recovery

- On Fedora 45 x86-64 run `scripts/doctor --dev`, install listed dependencies and run `scripts/build` as a regular user. Rebuild after updates. `./run` opens a Wayland window. Apps open on the host. **F11** toggles fullscreen. **Ctrl+Alt+K** toggles shortcut capture where allowed.
- `./run --nested` starts a private aster-comp desktop. `--cosmic` is an alias. Host shortcuts may intercept keys. Closing the outer window ends nested apps.
- Startup options include `--setup`, `--guide`, `--settings`, `--taskbar`, `--launcher`, `--palette`, `--overview`, `--terminal`, `--widgets`, `--files [FOLDER]`, `--workspaces`, `--project PATH`, `--assistant`, `--agents`, `--troubleshoot`, `--model-monitor`, `--handoff` and `--local-mcp`.
- **Updates & Recovery → Use Safe Mode Once** or `./run --safe` starts a temporary profile with still wallpaper and XWayland off. Changes are discarded on exit. **Verify Package** checks a signed Aster RPM with its public key and independently confirmed fingerprint. Verification installs nothing.
- **Alongside Plasma** on Fedora 45, the optional session RPM adds **Aster** and **Aster (Safe Mode)** to the login screen. Follow `docs/packaging.md` for installation. Save your work and sign out of Plasma completely. Choose **Aster** before signing in. Switching users or locking Plasma leaves the old session running.
- **Return to Plasma** with **Ctrl+Alt+Delete → Sign Out**. Choose **Plasma** at the login screen. A login manager may remember the last session. If Aster settings cause a problem, try **Aster (Safe Mode)** for a temporary profile. Files, the Recycle Bin, default apps and system services still belong to the same account.
- **Backup & Restore** exports selected preferences. **Review Backup → Restore on Next Start** excludes files and history. Back up the unencrypted profile separately with Aster closed. Windowed and login profiles use `~/.config/aster-desktop/`. Nested uses its `nested/aster-desktop/` subfolder. `XDG_CONFIG_HOME` replaces `~/.config`.
