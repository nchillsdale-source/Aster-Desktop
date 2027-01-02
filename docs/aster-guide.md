# Using Aster Desktop

Press **F1** on the desktop to open this offline guide. **Ctrl+F** searches it. **AI Instructions** shows what Aster sends to the local assistant. **Esc** backs out or closes a popup. Keep widgets on the desktop and pin apps to the taskbar or Dock.

## Quick Setup and Desktop Menu

- A new profile offers **Quick Setup**. Pick Taskbar or Dock, screen edge, 12- or 24-hour clock, wallpaper and Reduce Motion. **Finish** applies changes. **Skip** keeps current settings. Reopen setup or this guide under **Aster Settings → System → Help & Setup**.
- Right-click empty wallpaper or press **Menu** or **Shift+F10** on the desktop. Use arrows and Enter for Lumen, Terminal, Project Workspaces, Widgets, Wallpaper, Desktop Effects, Aster Settings or help.

## Aster Settings

Press **Ctrl+Alt+S** for Settings. **Ctrl+F** searches in English and Spanish. Try “wifi” and press Enter. **Alt+Left/Right** goes back or forward. **Alt+Home** lists categories and pages from A to Z. Check each page for when changes take effect.

- **Apps & Tools** has App Compatibility, Clipboard & Trash, Default Apps, File Search, Lumen, Startup Insights, Startup Manager, Terminal and Transfer Manager.
- **Connections** has Bluetooth, Network & Wi-Fi and Screen Sharing.
- **Desktop** has Aster Canvas, Desktop Effects, Lock Screen, Snap Zones, Start Menu, Taskbar & Dock, Theme Studio, Wallpaper, Widgets, Window Management and Window Tools.
- **Devices** has Audio Profiles, Display Profiles, Displays, Graphics, Power & Battery and Sound.
- **Input & Access** has Accessibility, Keyboard Layouts, Keyboard Shortcuts, Language & Time and Mouse. Choose text size, high contrast, Reduce Motion, English or Español, clock, dates and first weekday. Reopen menus to refresh. Some labels remain English.
- **Projects & AI** has Agent Activity, AI Tools, Local MCP, Project Apps and Workspace & AI.
- **System** has Backup & Restore, Desktop Time Machine, Gaming, Help & Setup, Lock & Sleep, Presentation Mode, Reports & Troubleshooting, System Monitor and Updates & Recovery.

Press **Super+Shift+T** for **Desktop Time Machine**. Save a checkpoint or opt into automatic checkpoints. Compare an earlier point with your saved settings, select what to restore and choose **Restore on Next Start**. Use **Cancel Restore** before restarting or **Backup & Restore → Review Undo** afterwards. If you included window positions, **Restore Windows Now** moves matching open windows in that workspace. Press **Super+Ctrl+Z** to undo the move.

Press **Ctrl+Alt+H** to toggle **Presentation Mode**. Check for **End presentation** on the panel before sharing. Aster covers private tools and hides widgets, banners and clipboard previews. Your wallpaper, open apps and their own pop-ups remain visible. Stop sharing before you press the shortcut again.

Press **Ctrl+Alt+U** for **Audio Profiles**. Start playback, choose an app, adjust its volume and preferred output and save the profile. Enable automatic restoration to reuse that choice when the app plays or the output reconnects. Use **Sound** for the current mix.

Press **Ctrl+Alt+D** for **Display Profiles**. Adjust and confirm your screens in **Displays**, then save the setup under a name. Reconnect the same screens, review the differences and choose **Try Profile**. Confirm with **Keep Changes** within 15 seconds or let Aster restore the previous setup.

In **Startup Manager → Add App**, find an installed app, check its desktop ID and choose **Add** for the next Aster login. Uncheck it to pause or use **−** to remove it. **This Sign-In** reports launch requests. Aster keeps its own list and leaves Plasma’s startup choices alone. **Aster Session Helpers** shows the status of network, Bluetooth, X11 sharing, lock and authentication services. Previews and Safe Mode skip personal startup apps.

In **Apps & Tools → Startup Insights**, choose **Processes → Inspect Processes** to see what started your apps. Aster labels uncertain origins. On **Sign-ins**, turn on **Compare memory at sign-in** to compare proportional memory after two normal logins. Aster saves up to five local readings with group totals. A dash marks changes that could not be measured. **Clear History** removes the readings. Inspecting processes does not add history.

**Mouse** sets speed, acceleration, smoothing (initially 0%), primary button, wheel direction and scroll speed for current and future mice in an Aster login. To undo a swap, focus **Swap Left and Right Buttons** and press **Space**. **Use Defaults** resets all mouse settings.

- **Aster Canvas** opens a map of project desktops with **Super+Shift+Space**. Zoom with **Ctrl++** or **Ctrl+-**. Drag a window to a project or focus it and press **Ctrl+M** to choose a destination.
- Choose **Classic** or **3D Carousel** under **Desktop Effects → Alt+Tab switcher**. The carousel fills the active display behind the taskbar or Dock. Press **Esc** to dismiss it and keep the chosen window active. Aster uses Classic when it cannot confirm hardware acceleration.
- Search Settings for **Alt+Tab previews**. **Live window previews** starts on for the 3D carousel. Turn it off for app icons. Previews require capture permission in **Connections → Screen Sharing** and stay hidden while locked or presenting. Taskbar previews have their own setting.
- Press **Super+Shift+J** or **Ctrl+J** in Lumen to open **Transfer Manager**. Manage copies and moves in **Files**. The **Browser** tab needs an opt-in extension for Firefox, Brave, Brave Origin, Chromium or Google Chrome. Under **Settings → Apps & Tools → Transfer Manager**, allow sharing, prepare the extension and follow the browser's instructions. The browser retains control of downloads and safety checks.

## Theme Studio

- Under **Desktop → Theme Studio → Themes**, preview a preset or change the base and accent. **Save** keeps a named copy. **Apply** changes Aster and Lumen across workspaces. **Revert** discards the draft. Import opens a preview. Export writes a new theme file.
- **Glass** sets transparency, blur, reflection and shadow. Blur needs the Aster compositor. Gaming Mode pauses blur. High Contrast overrides colors and glass. While dragging, the whole Aster window changes opacity, including its title bar.
- **Windows** sets title bar height, button side and style, and corner radius. Apps can draw their own frames. Qt apps like Dolphin may keep a saved palette or theme. Aster’s temporary dark default leaves Plasma settings alone.

## Start, Launchers and Taskbar

- Click **Aster** for Start. Ctrl+1 shows All Apps, Ctrl+2 Favorites, Ctrl+3 Categories by app type and Ctrl+4 the A–Z index. Open a folder or letter with Enter. Search inside it or choose **Back** (Alt+↑) to browse all groups. Ctrl+D stars an app and Ctrl+P pins it.
- Right-click **Aster** or use **Desktop → Start Menu → Open To** for this workspace’s opening view. Choose list or grid, spacing, search position and accent. Drag pins or tray buttons to reorder each group.
- **Super+A** (Win+A) opens the full **Command Palette** by default. Search commands, settings, projects, windows, apps or files. Ctrl+Tab changes category. Ctrl+Enter drafts an agent task. **Ctrl+Shift+P** in Aster and **Super+Shift+P** in managed apps always open the palette.
- In the palette, press **Ctrl+F** for **Files**. Search by name, extension or path on local and mounted external drives. **All** includes files after three characters. **Enter** opens the result and **Shift+Enter** shows it in Lumen. Press **F5** to refresh. Under **Apps & Tools → File Search**, you can limit results to Home, include hidden names or clear the local index.
- Press **Ctrl+G** in Files or Lumen for **Advanced File Search**. Combine modification date, file type, size, drive and project filters. In Lumen, save a search to run it again. **Apps & Tools → File Search** manages saved searches and their visibility in Places. This local search is separate from Agent Center’s permission to read project content.
- **Ctrl+Space** in Aster opens **Quick Launcher** for apps. To use it for Win+A too, choose **Aster Settings → Input & Access → Keyboard Shortcuts → Super+A opens**.
- Right-click the panel or press **Ctrl+Alt+P** for Taskbar & Dock. Choose **Appearance → Dock → Magnify on Hover → Wave** to lift icons beyond the Dock. Adjust **Wave Size** to taste. Under **Behavior → Hide and Reveal**, choose Slide, Fade, Slide and Fade or Instant separately for the Taskbar and Dock. Both layouts share the screen edge, hiding rule and delays. Touch the edge to reveal. Windowed previews detect only terminal overlap. In **Items**, hide **App Tray Icons** without quitting apps.
- In an Aster login, turn on **Taskbar & Dock → Behavior → Live Window Previews**. Hover or focus a task for up to three thumbnails. Moving away discards them. Reduce Motion shows a still. Click for the full list.
- In the windowed preview, **Items → Show Launched Apps** lists Lumen and apps launched here. A dot means a running process or service. Browsers reusing a process may have no dot. Click to relaunch. Right-click to pin or dismiss. Switch host windows in Plasma.

## Windows and Desktop Effects

- **Desktop Effects → Switching** sets **Workspace** and **Alt+Tab** separately. Choose Slide, Zoom, Fade or Off for workspaces and the Classic indicator. The duration also sets how long a 3D turn takes. **Ctrl+Alt+Left/Right** switches projects. **Alt+Tab** cycles windows, **Alt+Shift+Tab** goes back. Focus changes immediately. Reduce Motion and Gaming Mode pause both animations.

- Keep several tools open. Click one to raise it or drag its header to move it. Desktop clicks dismiss menus and leave tools open. **Super+Tab** opens Window Overview. Search by title, app, project or “minimized” and choose a card to restore it.
- In the windowed preview, Alt+F9 minimizes, Alt+F10 maximizes and Alt+F4 closes a tool. In nested Aster or an Aster login, tools share the app stack. **Super+M** toggles maximize. Drag to a side, corner or top to snap or maximize. See **Window Management**.
- Open **Snap Zones** with **Super+Z**. Pick a layout or draw one and save it under a new name. Enable custom zones, then hold **Shift** while dragging a window or press **Super+Alt+1** through **9**. **Super+Alt+Z** switches layouts. A project starts with Home’s zones. Editing or cycling layouts keeps a separate copy. **Window Management → Saved Layouts** saves and restores matching open windows in this workspace. App Rules apply across workspaces.
- Press **Super+Alt+W** for **Window Tools**. Link two windows on one screen to move, minimize and restore together, or combine them as tabs. **Super+Alt+Left/Right** switches tabs. Adjust opacity here. **Super+Ctrl+T** toggles Always on Top.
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
- **Project Apps** holds up to 12 apps. Use **Launch All** or play one. Send Folder passes the path to compatible apps. To reopen the reviewed list after a normal Aster sign-in, choose **Review Apps** and **Enable Reopening**. Switching workspaces never launches the list.
- In a managed Aster session, assign windows in **Project Apps** or press **Super+Tab** for **Window Overview**. Drag a window to a workspace or press **Ctrl+M** and select the destination. Shared windows stay available across projects. Switching back restores the previous focus when possible. A window you minimized yourself stays minimized.
- Under **Project Apps → Open Windows**, turn off **Hide windows from other projects** to see your windows together. **Share All Windows** clears assignments for every project. Open apps continue running.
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

- Press **Ctrl+Alt+B** to **Report a Bug**. Describe the problem and choose sources such as recent app errors, compositor events, displays or hardware readings. **Review Draft**, remove private details and check any image before copying. GitHub opens a blank issue for you to fill in. **Draft for Codex** requires External AI and opens an unsent task for review. Changing workspace permissions clears unsent reports. Save any edits you need first.
- Under **Settings → System**, select **Reports** in the sidebar. In **Reports & Troubleshooting**, choose **Troubleshoot with Assistant**. Choose the evidence, review it, then use **Review in Assistant**. You can also choose **Explain Results** after a System Monitor check. Check the final text and local model before **Ask Assistant**. This requires Local AI. The reply stays separate from chat and cannot run actions.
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
- Chat includes a reference, mode, permissions and up to eight exchanges. Aster never automatically sends clipboard data, terminal output, notes or screenshots. Service logging depends on Ollama.
- **Workspace & AI → Ollama Context** sets local chat and task capacity. The 8K default uses a quick reference. Choose 16K, 32K or Server Default for this full guide, then Save Changes. Inspect the reference in F1 → AI Instructions. Larger contexts need more memory.

## Other AI Clients and Local MCP

- Assistant’s **Agent Task** moves draft text to Agent Center. Enable **External AI Clients**, save and remove attachments. Select a client, **Check Client → Review Task → Send to…**. A fresh session gets reviewed text and this public guide. Providers may retain data and charge fees. Stop cannot retract sent data.
- Direct handoffs need Bubblewrap, startup API keys and Codex CLI, Claude Code or a supported Gemini CLI bundle. Aster cannot drive existing chats or use subscription sign-ins. For Antigravity use **Review Copy → Copy Prompt** and paste manually. Clipboard managers may retain it.
- **Ctrl+Alt+M** opens **Local MCP**, off each launch. Use Copy Path or Copy JSON for local stdio. Add `--nested` only for nested Aster. Check `aster_status` and discover options with `tools/list`. Enabling MCP shares status with same-user processes. Workspace names need separate permission. No network port opens. Clients may use cloud models.
- **Allow Desktop Requests** permits proposals to open views including Settings, Lumen and Recycle Bin, switch shared workspaces, change the panel, wallpaper, clock or Do Not Disturb, add widgets or start 1–6 terminal tabs. **Decline** or **Approve Once** in Local MCP within 30 seconds. Disconnect revokes access. MCP cannot read paths, files, calendars, clipboard, chats, notes or terminal output, send commands or grant permissions.
- `aster_prepare_task` opens an Agent Center draft for separate review. `aster_prepare_calendar` opens an event, alarm or task draft. Use local YYYY-MM-DD and 24-hour HH:MM. Set both event times or omit both for inclusive all-day dates. Only **Add** schedules it.

## Lumen File Browser

- **Super+E** or **Ctrl+Alt+E** opens the active project or Home. **Ctrl+L** edits the path, **Ctrl+F** searches and **Ctrl+T** adds a tab. F2 renames, Alt+Enter shows properties and Delete moves to Trash. F1 opens Keyboard Shortcuts.
- For **Show in folder** in Brave, set **Apps & Tools → Default Apps → File Manager** to Lumen in your Aster login. If another file manager still handles requests, quit it or sign out and back in.
- **Ctrl+1** through **Ctrl+5** select Details, Icons, Compact, Tiles and Gallery in order. **F10 → View Options** saves your layout, icon size and spacing for this folder. Choose **Use Default View** to undo that choice. **Apps & Tools → Lumen** sets the default and lets you turn off **Remember Each Folder’s View**. Ctrl++ and Ctrl+− zoom, Ctrl+0 resets size.
- **Show File Thumbnails** uses installed decoders for visible local images, videos, album covers and PDFs, falling back to type icons.
- **F9** toggles Places. The eye button or **F4** toggles Preview. Drag either divider to set its width. Lumen remembers both widths when you reopen it. To resize Places with the keyboard, press **Shift+F9**, use the arrow keys and press Enter. Narrow windows show one side pane.
- **Devices** shows free and total space for mounted local drives. In **Apps & Tools → Lumen**, use **Places Sidebar Width** to set an exact width or **Show Drive Space** to hide the drive details.
- **F10 → Show Folder Sizes** or **Apps & Tools → Lumen → File Display → Show Folder Sizes** controls totals in Details and Tiles. Turn it off to stop background counts and clear cached totals. File sizes stay visible.
- Drag from empty space to select files. In Details, start right of an unselected filename. Drag a selection to transfer it. **Ctrl+A** selects this page only. If files changed, press **F5** and select them again.
- To draw on a PNG or JPEG, press **F4**, select the image and choose **Open Larger Preview → Edit → Draw**. Pick a color and brush width. **Ctrl+Z** undoes a stroke and **Done** returns to pan. You can also rotate, flip and crop.
- **Ctrl+Shift+S** saves a new copy. **Ctrl+S** confirms replacement for an ordinary PNG or JPEG. Use **Save As…** for special permissions. Saving drops metadata and can change JPEG quality. Use PNG for transparency.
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
- In **Desktop → Widgets → Widget Placement**, turn on **Snap to Grid**. Choose 8, 16, 24, 32, 48 or 64 px under **Grid Spacing**. Drag a title or clock face, or use **Tab** to focus it and move with the arrow keys. The grid applies to new and moved widgets in this workspace. Switching it on leaves your layout in place.
- In **Desktop → Widgets**, add a Checklist, Focus Timer, Unit Converter or Calculator. In Calculator, type an expression and press Enter. Choose **ƒx** for scientific functions, **2nd** for inverse functions or **DEG** and **RAD** to switch angle units. **Clear History** also clears the last answer. Use **MC** to clear memory.
- **Agent Queue** shows counts. With Project Overview enabled, **File Changes** tracks names in the root and selected source folders. **Live Git** reads limited metadata for branch, commit and operation, excluding uncommitted changes.
- **Wallpaper for** selects the workspace default or one display. **Use default** removes a display override. In **Dynamic Wallpapers**, Daybreak and Breakwater follow local time or a fixed light. Weather is simulated offline.
- The ultrawide collection includes **Jellylight**, **Cindergrove** and **Prismflow** under **Animated SVG**, plus **Sunspoke**, **Overtone** and **Umbra** under **Still Backgrounds**. Search Settings for a scene name.
- Right-click wallpaper and choose **Wallpaper**. Pick a scene or **Choose SVG… → Use Wallpaper** for a self-contained UTF-8 SVG up to 2 MiB. Reimport edits. Animate top-level transforms or opacity with SMIL or CSS keyframes. Avoid scripts and external assets. Try **Sync** with smoothing or save power at 12 or 20 fps with smoothing off.
- **Graphics → Use Hardware Acceleration When Available** tries OpenGL for animated wallpaper by default, with CPU fallback. Stills are cached. **Current Wallpaper** reports playback. **Check Graphics Support** probes capability. Apps, compositor and AI use separate graphics paths.

## Gaming Mode and Performance Overlay

- In **Settings → System → Gaming**, turn on **Gaming Mode** or press **Super+Shift+G**. This pauses animated wallpaper and periodic desktop widget updates, silences notification banners and mutes calendar sounds. Your messages still reach the inbox. Press the shortcut again to restore your preferences, including your own Do Not Disturb choice.
- **Turn on for fullscreen apps** follows the focused fullscreen window, including video players. Switching to a windowed app releases the automatic mode. Turning Gaming Mode off with the shortcut overrides it until the fullscreen app loses focus.
- Press **Super+Shift+O** to show or hide the **Performance Overlay** independently. Pick a corner, or choose **Frame timing only** to skip hardware queries. The overlay lets clicks through, hides during Aster capture and sharing tests, and turns off when you lock or sign out. Other screen recorders may include it.
- **Display FPS** counts frames Aster presents on the display with the panel. A game’s internal FPS can differ. The overlay also shows average and longest frame times, CPU and GPU load, temperatures and used versus total video memory. A dash means a reading is unavailable. Display timing needs an Aster login.

## Screenshots and Screen Recording

- Press **Print Screen** in an Aster login. Choose **Screenshot** or **Record Video**, then **Screen**, **Area** or **Window**. For an area, drag a rectangle and press Enter. **Esc** goes back.
- In **Aster Studio**, choose **Draw** or **Highlight** to call attention to an area. To hide private details, choose **Redact**, select the full area and choose **Apply Redaction**. Check the result. **Ctrl+Z** undoes a mark. **Ctrl+C** copies the flattened result and **Ctrl+S** saves a new file.
- Choose **Extract Text**, select the area, check **Text Language** and choose **Read Text**. Correct any mistakes before **Copy Text**. Recognition runs offline using installed Tesseract language data.
- In **Record Video**, choose **Smaller file**, **Balanced** or **High detail**. For small text, use **High detail** at **100%**. To reduce the video dimensions, choose **75%** or **50%**. **Frame rate** sets a limit of 15, 24, 30 or 60 fps. Actual rates depend on motion and system load.
- **Audio & Replay** offers microphone, desktop audio and hardware encoding. Audio starts off. Desktop audio includes other apps even for a single window. Press **Print Screen** again or use the panel to stop. Recordings go to **Videos → Screencasts** as WebM or MKV. FFmpeg with VP8 is required.
- **Instant Replay** starts only when you confirm. Select 10, 30 or 60 seconds. Stop to save or discard the recent clip. The 64 MiB memory limit can shorten the replay. If saving fails, free up space or check the folder, then choose **Retry Save**. Choose **Discard** before locking to be sure the replay is gone.
- Choose **Trim or Export GIF**, open a recording, set Start and End and choose **Export Copy**. WebM clips can keep audio and last up to 15 minutes. Silent GIFs can last up to 30 seconds. Look in **Videos → Clips**.
- For **Picture-in-Picture**, use **Print Screen → PiP** or **Connections → Screen Sharing → Picture-in-Picture**. Choose **Window** for one app or part of it. **Area** shows whatever appears in that part of the screen. Leave room beside the selection for the floating view.
- Drag the floating view or use the arrow keys. Use **+** or **−** to resize, **P** to pause or resume, and **Esc** or **Print Screen** to close. The view is read-only. No image or video is saved.
- Choices in **Print Screen** apply only to that capture. Set defaults for screenshots, text recognition, recording, audio and replay in **Settings → Connections → Screen Sharing**. **Test Sharing** checks the portal without recording. Previews leave capture to the host.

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

- Device changes can affect the computer even in previews. In **Network & Wi-Fi**, **Scan**, verify and **Connect** or **Join Once**. Use system password prompts only. For Bluetooth, enable pairing, scan, verify the code and pair. **Hide Nearby** clears results.
- In an Aster login, open **Devices → Displays**. Select a screen, arrange it, choose resolution, rotation and refresh rate, then set **Scale**. For fractional scaling, type a percentage from 100 to 400 in **Exact scale (%)**, such as 137.5. Keep screens touching.
- Under **Color & HDR**, adjust image brightness. For SDR, use the built-in colors, select sRGB where available or choose an ICC or ICM monitor profile with an RGB matrix and tone curves.
- On a compatible display, turn on HDR10 in place of the SDR profile. Set **HDR peak brightness** to the display’s peak in nits. Adjust **SDR white** for standard apps. Move Settings to that display to see the [calibration strip](displays.md#calibrate-hdr).
- Choose **Apply** and check every screen. Choose **Keep Changes** within 15 seconds to save. Press **Esc** to revert or wait for automatic rollback.
- Under **Desktop**, **Primary Desktop** moves the panel. The **X11 scaling** setting applies to legacy apps on every screen when Xwayland is available.
- Choose up to four **Keyboard Layouts** and **Apply Layouts**. Keep a familiar layout for unlocking.
- On supported displays, **Adaptive Sync (VRR)** allows variable refresh. Choose **Off** for fixed refresh, **Automatic** for full-screen apps where available or **On** for the whole desktop.
- If **On** causes flicker or static, press **Esc** in the preview or wait 15 seconds for Aster to revert. Try **Automatic** for full-screen apps, or **Off** to keep your selected refresh rate fixed.

## Lock Screen and Sign Out

- **Desktop → Lock Screen** changes the lock wallpaper independently of your desktop. Choose a still background or your own PNG or JPEG. Anyone at the locked screen can see it. The fingerprint icon appears when the system requests a touch or swipe. This page does not enroll fingerprints.
- **Super+L** locks the login. Set idle delay in **Lock & Sleep** and **Apply**.
- Open **Start → Power** or press **Ctrl+Alt+Delete** for **Lock Now**, **Suspend**, **Sign Out**, **Restart** and **Shut Down**. Locking is immediate. The other actions ask for confirmation. Save work before signing out. Previews leave these actions to your current desktop.
- To hide or restore **Power** in this workspace, go to **Desktop → Start Menu → Show Power Button**.

## Launch and Recovery

- On Fedora 45 x86-64 run `scripts/doctor --dev`, install listed dependencies and run `scripts/build` as a regular user. Rebuild after updates. `./run` opens a Wayland window. Apps open on the host. **F11** toggles fullscreen. **Ctrl+Alt+K** toggles shortcut capture where allowed.
- `./run --nested` starts a private aster-comp desktop. `--cosmic` is an alias. Host shortcuts may intercept keys. Closing the outer window ends nested apps.
- Startup options include `--setup`, `--guide`, `--settings`, `--taskbar`, `--launcher`, `--palette`, `--overview`, `--terminal`, `--widgets`, `--files [FOLDER]`, `--workspaces`, `--project PATH`, `--assistant`, `--agents`, `--troubleshoot`, `--model-monitor`, `--handoff` and `--local-mcp`.
- **Updates & Recovery → Use Safe Mode Once** or `./run --safe` uses a temporary profile, still wallpaper and no XWayland.

## Installing and upgrading Beta 1

- **Beta 1 RC 1** is a signed Fedora 45 x86-64 test build. Before your first beta, confirm the full prerelease fingerprint with the maintainer separately from the download. Check the signed `SHA256SUMS` and RPM as described in `docs/updates.md`.
- In **Settings → System → Updates & Recovery**, choose the RPM. In an already trusted beta, select **Use Aster Beta Key**. In an older Aster release, choose `aster.asc` and enter the fingerprint yourself. Select **Verify Package**. **Copy Preview** gives you a terminal command that only checks dependencies.
- Keep your previous RPM. Back up your settings, save your work and sign out of Aster before upgrading from another desktop. A signed rollback needs a signed older build. For earlier unsigned alphas, see `docs/updates.md`.
- **Alongside Plasma** on Fedora 45, the optional session RPM adds **Aster** and **Aster (Safe Mode)** to the login screen. Follow `docs/packaging.md` for installation. Save your work and sign out of Plasma completely. Choose **Aster** before signing in. Switching users or locking Plasma leaves the old session running.
- Press **Ctrl+Alt+Delete → Sign Out** and choose **Plasma** to return. If preferences cause trouble, try **Aster (Safe Mode)**. Its temporary profile still shares files, the Recycle Bin, default apps and system services with your account.
- **Backup & Restore** exports selected preferences. **Review Backup → Restore on Next Start** excludes files and history. Back up the unencrypted profile separately with Aster closed. Windowed and login profiles use `~/.config/aster-desktop/`. Nested uses its `nested/aster-desktop/` subfolder. `XDG_CONFIG_HOME` replaces `~/.config`.
