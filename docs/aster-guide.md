# Using Aster Desktop

Aster runs inside Wayland. Its canvas holds widgets only. Pin apps to the bar or Dock. **Escape** closes the current popup. **F1** displays this guide even when offline. Use the back arrow to resume a task or chat.

## Project workspaces

- Click **Projects** or press **Ctrl+Alt+W**. Open a folder or select **Home** for your original desktop. Cycle with **Ctrl+Alt+Left** and **Ctrl+Alt+Right**.
- In **Open folder**, paste a path or use **Browse…**. The browser replaces the form. Check the path below the list, press **Choose folder**, optionally name it, then **Open workspace**. **Cancel** or **Escape** returns to the draft. The SVG browser also returns to settings on cancel.
- Each project has its own wallpaper, widgets, notes, Start settings, favorites, pins, terminal tabs, Assistant draft and chat, and agent tasks. Taskbar appearance and terminal settings are shared. Apps stay open and visible across projects. Workspaces do not isolate files.
- Use the workspace gear to rename a project or set access. The archive button is beside the gear. Close the project's terminal tabs and stop active tasks before archiving. The folder stays intact. Use **Show archived → Restore** or reopen the folder.
- New projects enable **Project overview** and **Local AI**. **File previews** and **Save AI history** start off. Home has no project folder and cannot read project files.

## Agent Center

- Click **Agents** or press **Ctrl+Alt+A**. Run **Project overview** to infer languages, build files and entry points from names and metadata alone. Scans cover up to 64 folders, 512 entries each, 4,096 total and five path components. If the scan is partial, open a smaller subfolder.
- Choose **Planner** for steps, **Reviewer** for feedback or **Debugger** for failures. Describe your goal, constraints, expected behavior and relevant errors.
- Enable **Project overview** and **File previews** in the workspace gear. Choose **Add context**, select a file, check the preview for secrets and click **Attach file**. Filters can miss secrets. Attach up to three items including the overview, 16 KiB per file and 32 KiB combined.
- The picker offers up to 128 files. It skips hidden paths, links, likely credentials and common build and dependency folders. Previews need regular UTF-8 text, Linux `openat2` and `/proc/self/fd`. Refresh after moving files.
- Choose **Review task**, check the prompt and attachments, then **Run task**. Up to six tasks can be active. One local task runs at a time. Aster never automatically edits project files or executes generated commands.
- **Stop task** cancels a running or queued request. **Reuse task** copies the prompt without files. History is session-only by default. Saving it keeps up to 12 finished tasks and eight chat exchanges in unencrypted local files. Replies can quote attachments. Turning saving off clears the stored copies.

## Local AI and Assistant

- Install Ollama and `/usr/bin/curl`. If needed, start `ollama serve` in another terminal. Check `ollama list`. If empty, run `ollama pull MODEL` with your chosen local model name.
- Press **Ctrl+Shift+I** for Assistant. Refresh and select a model. Type up to 32 KiB, then **Enter** to send or **Shift+Enter** for a newline. **Stop** cancels. **Clear** forgets the chat. Drag the left or bottom edge to resize, or click the square to expand. **Copy code** copies a block. The reply’s copy button copies Markdown.
- If models are missing, check **Local AI** and Ollama at `127.0.0.1:11434`. Aster sends this guide with chat or a reviewed task. Chat retains up to eight exchanges. Aster never automatically includes clipboard data, terminal output, notes or screenshots. Service logging depends on Ollama. The desktop works without AI.

## Local MCP

- Open **Agent Center → Local MCP** or press **Ctrl+Alt+M**. Access starts off at every launch. Enable it to share desktop status with same-user local processes. Share workspace names separately. Folder paths, chat, clipboard, files and terminal contents are unavailable through this connection.
- Configure a local stdio client with the absolute path to `aster-mcp`. Use no arguments for Plasma or add `--nested` for COSMIC. Use **Copy path** or merge the **Copy JSON** entry into an existing client configuration. Check `aster_status`. No URL or network port is needed. A connected client can still use a cloud model.
- If a client omits `XDG_RUNTIME_DIR`, Aster checks `/run/user/<uid>`. For custom locations use **Copy JSON**.
- **Allow desktop requests** lets clients propose opening Aster controls, adjusting the panel, switching workspaces if names are shared or preparing a task draft. Review with **Ctrl+Alt+M** and choose **Decline** or **Approve once** within 30 seconds. Run drafts separately. Turning MCP off revokes access. Aster cannot drive a client through this connection.

## Start, Quick Launch and panel

- Click the **Aster** symbol for Start. **Ctrl+1** selects All apps and **Ctrl+2** Favorites. Star an app with **Ctrl+D** or pin it with **Ctrl+P**. Drag pins to reorder. Right-click a pin to move or remove it.
- Right-click **Aster** to set list or grid, spacing, search position, opening tab, accent and whether Start stays open after launch. Changes save immediately. **Reset defaults** keeps pins and favorites.
- Press **Super+A** (Windows key plus A) or **Ctrl+Space** for Quick Launch. It searches all apps. Type to filter, use arrows or Page Up/Down and press **Enter**.
- Right-click empty panel space, click the sliders or press **Ctrl+Alt+P** for **Taskbar & Dock**. Under **Appearance**, choose Taskbar or Dock, edge, alignment, icon size, spacing, labels, opacity and hover magnification. Each layout remembers its look.
- In **Behavior**, group app windows, set delays and choose visibility. Try **Auto-hide**, **Hide when covered**, active-window overlap or maximization. Touch the highlighted edge to reveal. **Items** controls Projects, Agents, tray buttons and clock. Shortcuts stay active.
- In COSMIC, click a task to focus, minimize or restore. Select grouped windows by title. Right-click for actions. Scroll for more tasks. In Plasma, only the built-in terminal triggers overlap hiding.

## Terminal drawer

- **F12** or **Ctrl + backtick** opens or hides the drawer. New shells start in the project folder. Home uses your home directory. Hiding or switching keeps jobs running. Reopen with F12 on return. Quitting ends sessions and never replays commands.
- **Ctrl+Shift+T** opens a tab. Drag tabs to reorder. **Ctrl+Tab** goes forward, **Ctrl+Shift+Tab** back and **Alt+1** through **Alt+9** select tabs. In the terminal, **Ctrl+Shift+W** closes a tab, **Ctrl+Shift+C** copies and **Ctrl+Shift+V** pastes.
- The gear sets font, point size, opacity and layout. Horizontal and Vertical use the space left after sizing. Try 50% width, 40% height and both positions at 100% for bottom right. **Reset** restores defaults.

## Widgets and wallpaper

- Right-click blank wallpaper or press **Ctrl+Shift+W** outside the terminal. Add Clock, System monitor or Quick note. Type in notes to autosave. Drag the title or clock face to move. Right-click to edit. **Lock positions** stops dragging. Use **On this desktop** to recover a covered card.
- Choose **Create widget**. Enter a name and text like `CPU {cpu} · RAM {ram}`. Pick size and tint. Check **Save a reusable template** to share it across projects. Click **Add widget**. Also try `{disk}`, `{time}`, `{date}` and `{day}`. Fields are case-sensitive. Text runs no commands.
- Choose **Widgets → Change wallpaper**. Pick Dusk, Night, Plain or animated Northlight. For a local UTF-8 SVG up to 2 MiB, select **Choose SVG… → Use wallpaper**. Reimport edits because Aster saves a copy. Cover crops, Contain adds bars and Stretch fills both axes.
- If motion stutters, try **Sync** and **Smooth motion between frames**. Check GPU or CPU fps in this panel. Save power by pausing or setting 12, 20, 30 or 60 fps with smoothing off. Animate top-level group transforms or opacity with SMIL or CSS keyframes. Avoid scripts, external assets, embedded images and filters.

## Tray

- **Ctrl+Shift+V** outside the terminal opens Clipboard. Search and press **Enter** to copy the first match. Use **Pause** before copying secrets. Hiding the icon leaves collection active. Up to 24 text, file-list or PNG entries stay in memory. Wayland can limit what Aster receives. **Plasma history** opens Klipper. Clearing Aster leaves Klipper and the system clipboard alone.
- Click the clock for Calendar. Open Recycle bin for recent home-volume items. Click the curved arrow, verify the destination and choose **Restore**. Use **Open bin** for other drives or conflicts. KDE helpers come from `kde-cli-tools` and `kf6-kio-core`.

## Install, launch and troubleshoot

- On Fedora 45 KDE x86_64, run `sudo dnf install rust cargo gcc pkgconf-pkg-config gtk3-devel vte291 wayland-devel librsvg2 libepoxy`. From the source folder containing `Cargo.toml`, run `scripts/build` then `./run` as your regular user. Rebuild after updates. Run `scripts/launchers` for clickable shortcuts.
- The normal Plasma window launches apps in KDE. **F11** toggles fullscreen. Use `./run` with `--launcher`, `--terminal`, `--widgets`, `--assistant`, `--taskbar`, `--agents`, `--workspaces`, `--local-mcp`, `--guide`, `--fullscreen` or `--project "PATH"`.
- For a nested desktop, run `sudo dnf install cosmic-comp gtk-layer-shell glib2 dbus-daemon dbus-tools` then use `./run --cosmic`. Maximize the outer window. One virtual display supports native Wayland apps only. Save work before using the power button or closing the outer window. Nested apps and terminals will exit.
- Focus Aster for shortcuts. Inside nested apps, Super+A, F12 and Ctrl+Alt with W, A, M, Left or Right also work unless Plasma intercepts them. Try the alternate keys or panel buttons. In the Plasma preview **Ctrl+Alt+K** toggles capture of compositor shortcuts while focused, if allowed.
- Back up `~/.config/aster-desktop/`. COSMIC uses a separate profile in its `nested/aster-desktop/` subfolder. `XDG_CONFIG_HOME` replaces `~/.config`. Settings, notes and saved AI history are unencrypted.
