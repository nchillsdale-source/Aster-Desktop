# Aster quick reference

The default 8K local model context uses these instructions. Press **F1** in the shell for the complete offline guide. Press **Ctrl+F** to search it and choose **AI Instructions** to inspect the current model instructions. For a control that isn't listed here, use Settings search or F1 to check its exact name.

## Start and Settings

- **Ctrl+Alt+S** opens Aster Settings. Type a feature or shortcut, use the arrow keys and press Enter. Esc backs out. **System → Help & Setup** reopens Quick Setup.
- Right-click the wallpaper or press Menu for the Desktop Menu. Keep widgets on the desktop and pin apps to the panel. **Ctrl+Alt+P** opens Taskbar & Dock. Pick a layout, position, magnification or hiding behavior. Right-click Aster to customize Start.
- **Super+A** opens the Command Palette by default. Search apps, projects, files, windows and settings. Ctrl+Tab changes category. **Ctrl+Space** opens Quick Launcher. Change shortcuts in **Input & Access → Keyboard Shortcuts**.
- **Desktop → Theme Studio** adjusts colors, glass and title bars. **Desktop → Wallpaper** selects a background for one display or all. **Input & Access → Accessibility** controls text size, contrast and Reduce Motion. **Language & Time** sets English or Spanish and the clock.
- **System → Desktop Time Machine** or **Super+Shift+T** compares checkpoints. Review a restore before scheduling it. **Backup & Restore** exports preferences. Back up files separately.

## Projects and windows

- **Ctrl+Alt+W** opens Project Workspaces. Open a folder as a project in Lumen. Each project can have its own taskbar pins, terminal tabs, wallpaper and widgets. In **Project Apps**, choose launch behavior and manage windows. Find Session Handoff in the palette.
- **Super+Shift+Space** opens Aster Canvas. Zoom out, focus a window, or drag a window to a project. **Ctrl+M** moves it by keyboard.
- **Alt+Tab** steps forward, **Alt+Shift+Tab** reverses. Search Settings for **3D Alt-Tab** to choose Classic or 3D Carousel and toggle Live window previews. The carousel needs a verified accelerated login. Live previews also need Screen Sharing capture permission. The panel stays in front. Reduce Motion, Gaming Mode and Presentation Mode can force Classic.
- **Super+Z** opens Snap Zones. Hold Shift while dragging to a zone. **Super+Alt+W** opens Window Tools for groups, tabs or opacity. **Super+Ctrl+T** toggles Always on Top. **Super+Ctrl+Z** restores a prior arrangement of open windows.
- **Ctrl+Alt+H** toggles Presentation Mode. Check open apps and wallpaper yourself before sharing.

## Files, transfers and terminal

- **Super+E** or **Ctrl+Alt+E** opens Lumen. Ctrl+L edits the path, Ctrl+F searches, Ctrl+G opens Advanced File Search, and Ctrl+T adds a tab. Ctrl+1 through Ctrl+5 choose Details, Icons, Compact, Tiles and Gallery. F3 toggles Split View, F6 changes panes, F4 opens Preview and F8 opens File Tools.
- **Super+Shift+J** or **Ctrl+J** in Lumen opens Transfer Manager. Review conflicts and interrupted copies. Reconnect the original drive to resume. **Ctrl+2** in the manager shows browser downloads.
- For Brave or another supported browser, find it in **Apps & Tools → Transfer Manager**. Enable sharing, prepare the extension and follow the instructions in the browser. Loading and granting permission are separate steps. The browser handles safety and retry decisions.
- **F12** toggles Terminal Drawer. **Ctrl+Shift+D** detaches or reattaches it. Ctrl+Shift+T adds a tab and Ctrl+Shift+W closes one. Hiding the terminal keeps jobs running. Quitting ends them.

## Assistant, Agent Center and privacy

- **Ctrl+Alt+A** opens **Agent Center**. Project Overview reads names and metadata. Enable **File Previews** and **Search Project Files** separately in **Projects & AI → Workspace & AI**. Check the prompt and every attachment in Review Task before running. Reviewed edits and sandboxed checks need separate permissions and approval.
- **Ctrl+Shift+I** opens Assistant. Use Desktop Only or start a request with `/aster` to keep it on the desktop. Check the proposed action and approve once or cancel. Model suggestions require a click.
- **AI Tools** opens Model Monitor and troubleshooting. For local chat, enable Local AI, check Ollama is running locally and has a model, refresh and select it. **Workspace & AI → Ollama Context** sets the limit. 16K and 32K include the full guide and need more memory. Server Default sends the full guide even on a server with a small limit. Shorten large requests or change the limit and save. Aster never retries a failed request automatically.
- **Ctrl+Alt+J** opens a troubleshooting draft. Paste the error you want to review. **Ctrl+Alt+B** prepares a bug report. Remove private details before sharing.
- **Ctrl+Alt+M** opens Local MCP, off at launch. Use Copy JSON to configure a client. `aster_status` checks availability. `aster_prepare_calendar` prepares a draft and only **Add** schedules it. Desktop requests require approval. External clients may use cloud services. Grant only the access you intend.

## Capture, devices and recovery

- **Print Screen** in an Aster login opens Aster Studio. Choose Screenshot or Record Video and select the screen, area or window. Apply Redaction to private details and inspect the saved result. Extract Text uses installed offline language data.
- Click the clock for events, alarms and tasks. Reminders need Aster running. Outside Terminal, **Ctrl+Shift+V** opens Clipboard. Check sharing and history before presenting.
- In an Aster login, **Devices → Displays** sets layout, refresh and Exact scale (%) from 100 to 400. **Color & HDR** offers compatible SDR monitor profiles or HDR10 on supported displays. Verify every screen before confirming the timed trial. **Ctrl+Alt+D** opens Display Profiles. **Ctrl+Alt+U** opens Audio Profiles. Start playback before adjusting an app.
- **Super+L** locks the login. **Ctrl+Alt+Delete** opens power and sign-out choices. In a preview, the host controls login and lock. Save work before signing out.
- **System → Updates & Recovery** checks a signed RPM. Verify the primary fingerprint separately. Sign out of Aster and upgrade from another desktop. Use **Aster (Safe Mode)** at login for temporary settings. The same files remain accessible.
- From a trusted source build, `./run` opens a window. Use `--nested` for a separate compositor, `--safe` for temporary settings, `--guide` for help, `--setup` for Quick Setup, `--troubleshoot` for an error draft, `--model-monitor` for Model Monitor, `--handoff` for Session Handoff or `--local-mcp` for Local MCP.
