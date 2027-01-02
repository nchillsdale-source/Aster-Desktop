# Start and Quick Launcher

Press **Super+A** (Win+A) to open the full [Command Palette](#command-palette) by default. To use **Quick Launcher** for that shortcut instead, go to **Aster Settings → Input & Access → Keyboard Shortcuts → Super+A opens**. The choice applies immediately across workspaces.

For **Quick Launcher**, press **Ctrl+Space** with Aster focused, click **Search Apps** or run `./run --launcher`. Type part of an app name, then use the arrow keys and **Enter** to open it. **Escape** dismisses the panel. Other applications keep their own **Ctrl+Space** shortcuts.

Click the **Aster** button at the left of the panel to open Start and browse installed applications. Click the star on an app to add it to **Favorites**. Click the pin beside the star to add a shortcut to the taskbar or Dock. Both choices keep the widget board free of icons.

Beside Start’s search field, **Aster User Guide** opens [offline help](aster-guide.md), **Window Overview** opens the [window switcher](overview.md) and **Command Palette** searches more than installed apps. Choose **Aster Settings** for all desktop preferences or the sliders beside it to customize Start.

In an Aster login, choose [**Start → Power**](media/start-power.png) or press **Ctrl+Alt+Delete**. **Lock Now** locks immediately. **Suspend**, **Sign Out**, **Restart** and **Shut Down** each ask for confirmation. Press **Esc** to dismiss the menu. In a preview these actions stay disabled so your host desktop keeps control.

### Browse apps

Choose a view in Start or use its shortcut. This choice lasts until you close Start. To choose the view that opens every time, go to **Aster Settings → Desktop → Start Menu → Open To** in the current workspace.

| View | Shortcut | What you see |
| --- | --- | --- |
| **All Apps** | **Ctrl+1** | All visible applications in alphabetical order. |
| **Favorites** | **Ctrl+2** | Apps you starred in this workspace. |
| **Categories** | **Ctrl+3** | Folders by app type. The number on each folder counts its apps. **Other** includes apps without a recognized type. |
| **A–Z** | **Ctrl+4** | Initial letters from the names on this system. **#** includes names starting with numbers or symbols. |

| Categories | A–Z |
| --- | --- |
| [![Start with app folders including Development, Games and Office](media/start-categories.png)](media/start-categories.png) | [![Start with app initials including É and Ñ and an arrow to the next page](media/start-initials.png)](media/start-initials.png) |

Open a folder or letter by clicking it or using the arrows and **Enter**. The selected List or Grid layout applies inside. **Back**, **Alt+↑** or **Backspace** with an empty search returns to the same folder or letter, even on a later page. Opening a folder leaves installed launchers, stars and pins untouched.

At the top level of **Categories** and **A–Z**, typing searches all apps. Inside a folder, a letter or **Favorites**, search stays within that selection. Clear the text to browse again. To look for an app outside the current selection while keeping your query, press **Ctrl+1**.

In Quick Launcher or a global Start search, type `guide` or `help` to open the **Aster User Guide**, `setup` or `welcome` for [Quick Setup](settings.md#help-and-quick-setup), or `files` for [Lumen](lumen.md) in the current workspace.

## Command Palette

Press **Super+A** to start typing in the full palette. If Plasma takes the shortcut first or you changed its destination, press **Ctrl+Shift+P** with Aster focused, click **Command Palette** in Start or Quick Launcher, or run `./run --palette`. In nested Aster and an Aster login, **Super+Shift+P** always opens the palette from managed apps. Editors keep **Ctrl+Shift+P** for their own commands.

Type a few words. **Ctrl+Tab** and **Ctrl+Shift+Tab** cycle through **All**, **Actions**, **Apps**, **Files**, **Settings**, **Projects** and **Windows**. With the search field focused, use **↑** or **↓** to select a result, **Page Up** or **Page Down** to move a page and **Enter** to open the selection. **Esc** closes the palette.

| Try typing | What to choose |
| --- | --- |
| `wobble` or `gallery` | **Desktop Effects** or **Lumen** under **Settings** |
| `widget` or `setup` | **Add or Edit Widgets** or **Quick Setup** |
| `debug` | **Troubleshoot Terminal** opens a [Debugger draft](agents.md#troubleshoot-an-error) where you can paste an error from any app. |
| `model` or `handoff` | [Model Monitor](usage.md#model-monitor) or [Session Handoff](workspaces.md#session-handoff) |
| A project name or window title | Switch to the project or activate a window managed by Aster. |

In **All**, typing `Lumen` opens the file browser when you press **Enter**. To find its settings, type `Lumen thumbnails` or search for `Lumen` in **Settings**.

To make a task from your words, choose **Draft Task** or press **Ctrl+Enter** with a nonempty query. This copies the query to [Agent Center](agents.md) for review. You need an empty draft and an enabled destination in **Workspace & AI**. Check the destination before sending. Drafting alone sends nothing.

### Find files and drives

Open the palette with **Win+A**. In **All**, file matches appear after three non-space characters, alongside apps and commands. Press **Ctrl+F** in the search field or choose [**Files**](media/palette-files.png) to search just files, folders and mounted drives, even with a single letter.

| Try typing | What it finds |
| --- | --- |
| `harbor` | Files, folders and mounted drive names containing “harbor” |
| `.pdf` | Names containing that extension |
| `trips map` | Names with both words, or a map within a path containing “trips” |
| `~/Documents/Trips/` | Indexed items directly inside that folder |

**Enter** opens a document in its usual app, or a folder or drive in Lumen. **Shift+Enter** shows the selected item in Lumen. Executables, desktop launchers and AppImages are always shown in their folder. If the list reaches 120 matches, add another word to narrow it down.

The first file query starts a low-priority scan. You can search while it runs. Aster keeps a private index of names and paths on this computer. It never reads document contents to index them. Each local volume has its own index, so connecting a USB drive can leave the others in place. Mount an external drive in Lumen before searching it. Unmounted volumes drop out of results.

The next search refreshes an index more than six hours old. For recently moved or renamed items, press **F5** in the search field or choose **Refresh Index** in Settings. Aster also checks for recent changes directly inside common folders such as Downloads and at the top level of a drive.

Under **Aster Settings → Apps & Tools → File Search**, turn off **Include System Folders and Mounted Drives** to limit results to Home. **Include Hidden Files and Folders** is off by default. Results require read access. Network shares, symbolic links, virtual device trees and the Recycle Bin are excluded. **Show Files in All** controls the mixed list. **Clear Index** removes the saved names and paths and leaves your files alone. Disabling File Search clears the index and prevents new scans.

### Advanced file search

With the palette’s search field focused, press **Ctrl+G** or choose **Files → Filters**. Try leaving **Name** empty, choosing a project under **Search in**, setting **File type** to **Images**, **Modified** to **Last 7 days** and **Minimum size** to `1 MB`. Press **Enter** in a field or choose **Search**. Every result must match all the conditions.

| Filter | How it works |
| --- | --- |
| **Search in** | Choose all indexed locations, Home, a mounted local drive or an unarchived project. A single location stays on its own volume. File Search settings still apply. Selecting a project leaves the active workspace and AI permissions unchanged. |
| **File type** | Choose files, folders, or a group such as PDF, documents, images, audio, video, archives or source code. Groups use filename extensions, ignoring case. |
| **Modified** | Today, Yesterday, This week, This month and the last 7 or 30 days use local calendar days. Multi-day periods include today. **This week** follows the first day chosen in Settings. For **Custom dates**, enter either or both dates in `YYYY-MM-DD` format. Both dates count. |
| **Minimum size** and **Maximum size** | Enter whole bytes or a number with a unit, such as `100 KB`, `2 MiB` or `1 GB`. Both limits count. Size applies to files only. |

**Filters** shows how many conditions are active. Return to **Filters** to review them. **Esc** cancels an edit. **Reset Filters → Search** keeps your typed name and clears the conditions. The filters apply to the Files tab for this visit. Closing the palette discards them.

If a drive disconnects or a project moves, press **Ctrl+G** to choose another location. The previous selection appears as **Unavailable**. Even if a new drive uses the same path, Aster waits for you to select it.

The index still stores only names and paths. Aster checks size and modification times on demand, so a broad date or size search may take longer. Choose a location or type a few letters to narrow it. To reuse a search, [save it in Lumen](lumen.md#advanced-and-saved-searches).

## Project workspaces

Each project has its own favorites, ordered pins and Start preferences. For example, you can pin a notebook and profiler in a training project and keep a browser and editor in a web project. **Home** keeps your existing menu and pins. A new project starts with the default menu and empty favorites and pins.

Switching projects immediately updates the taskbar or Dock. Installed applications remain searchable in every project, and switching leaves running applications open. **Reset Defaults** affects only the current project’s menu settings.

## Personalize Start

Right-click **Aster**, click **Customize Start Menu** or choose **Aster Settings → Desktop → Start Menu**. The miniature menu previews the number of rows and columns, search position and accent as you make changes. **Done** returns to Start from the standalone editor.

| Control | Choices |
| --- | --- |
| Layout | A single list or a grid of tiles |
| Spacing | Roomy gives six rows or twelve tiles per page. Compact gives eight rows or twenty tiles. |
| Search Field | Place it at the top or near the panel at the bottom. |
| Open To | All Apps, Favorites, Categories or A–Z. |
| After Launch | Dismiss Start or keep it open to choose more applications. |
| Accent | Apricot, Sky, Mint or Lilac. The accent also applies to Quick Launcher. |
| Show Power Button | Show or hide **Power** in this workspace’s Start menu. The tray button and **Ctrl+Alt+Delete** work independently. |

For a compact favorites menu, star a few apps, then choose **Grid**, **Compact**, and **Favorites**. **Reset Defaults** keeps your stars and pins. Settings save as you change them, including when you leave with Escape. If a write fails, Aster shows an error and retries on the next edit or project switch.

Quick Launcher always searches all apps, shows up to five results per page, and closes after a successful launch. In Start, the search follows your selected tab. Switch to **All Apps** to broaden a search from Favorites, a category or a letter.

## Taskbar and Dock

Right-click an installed app in Start to see **Pin to Taskbar** and **Add to Favorites**. You can also use the pin and star buttons directly. Pinning works independently of Favorites. Built-in actions such as opening Lumen have no star or pin. If your installation also lists Lumen as an app, clear the search and find its entry under **All Apps** to pin it. Switching between the horizontal taskbar and floating Dock preserves the same shortcuts and order.

- Click a pinned app to launch it. Middle-click to ask the application to launch again. A single-instance application can choose to reuse a window.
- Drag a pin onto another pin to move it there. The highlighted target shows the destination. You can also right-click a pin and choose **Move Left**, **Move Right**, or **Unpin from Taskbar**.
- Scroll over the strip with a wheel or touchpad to reach additional tasks. Arrow buttons appear when the bar has room for them.
- If a pinned app becomes unavailable, its shortcut stays in place. Right-click to remove it, or reinstall the app to restore the shortcut.

The [Plasma preview](taskbar.md#apps-in-the-plasma-preview) shows apps launched through Aster. A dot follows a running process or service. A recent shortcut without a dot can remain after a request goes to an existing browser. Click to request another launch, or switch windows in Plasma. In the Aster login or nested desktop the strip also shows real applications on the current workspace. A short line marks an open app, an apricot line marks the active app, and a dim mark indicates minimized windows. Click a single running app to activate it, minimize it when active, or restore it. Right-click to manage it. The **×** beside a window requests that it close.

With grouping enabled, multiple windows for one app share a button with a count. Click the button to choose a window by title. Each title has its own close action. With grouping disabled, the first window occupies its pin and the remaining windows have separate buttons. Apps without an identifiable desktop entry still support window controls. Adding a pin requires a matching installed app.

## Search and keyboard controls

An app can match by its localized name, generic description, desktop ID suffix, or supplied keywords. A search for `terminal` can find Konsole when its desktop entry lists that description. Every term must match. Exact names come first, followed by prefixes, other name matches and keyword matches.

With the search field focused, use the following controls.

| Control | Action |
| --- | --- |
| **↑** or **↓** | Move one row |
| **←** or **→** | Move between grid tiles when the field is empty |
| **Alt+←** or **Alt+→** | Move between grid tiles while editing a query |
| **Page Up** or **Page Down** | Move to the previous or next page |
| **Ctrl+1** through **Ctrl+4** | Choose All Apps, Favorites, Categories or A–Z in Start |
| **Enter** | Open the highlighted app, folder or initial |
| **Alt+↑** or **Backspace** with an empty search | Return to folders or letters |
| **Ctrl+D** | Add or remove the highlighted app from Favorites in Start |
| **Ctrl+P** | Pin or unpin the highlighted app in Start |
| **Shift+F10** or **Menu** | Open actions for the highlighted app in Start |

Use **Tab** and **Shift+Tab** to visit buttons. **Ctrl+F** returns to search and selects the query. You can also page with the mouse wheel or the arrow buttons. Search text stays in the open panel. The launcher stores no search history or usage log.

## Maintenance

Home uses `launcher.json` in the [Aster configuration directory](widgets.md#reuse-and-share), usually `~/.config/aster-desktop/`. Each other project uses `projects/<id>/launcher.json` within that directory. The numeric ID comes from `workspaces.json`. Resetting the menu preserves your favorites, pins and shortcut order. A fresh profile uses these defaults.

```json
{
  "grid": false,
  "compact": false,
  "accent": "apricot",
  "search_bottom": false,
  "open_favorites": false,
  "keep_open": false,
  "favorites": [],
  "pins": [],
  "shortcuts": []
}
```

- `src/launcher.rs` owns the shared settings and switches between Start and its preferences. Stable desktop IDs identify favorites across locale changes and reinstalls.
- `src/launcher/catalog.rs` asks GIO for applications visible in the current session. It caches one sorted index on first use. A change notification invalidates that index for the next opening, leaving any open menu stable under the pointer. When you activate a result, Aster resolves its exact desktop ID again. A hidden or removed app stays closed. If its command changed, GIO uses the current entry with the display context. Search input never runs as a shell command.
- `src/launcher/folders.rs` groups each visible app once according to the first recognized [freedesktop main category](https://specifications.freedesktop.org/menu/latest/category-registry.html) in its desktop entry. Science and Education share Learning. Audio and Video share Media. Unknown categories go to Other. A–Z uses the first letter of the normalized display name and keeps non-Latin scripts. Only populated groups appear.
- The optional `group_by` field stores `category` or `initial`. Older profiles retain their `open_favorites` choice. A menu backup includes the opening view and omits app names, stars and pins.
- `src/launcher/browser.rs` renders just one page of buttons and icons. Its cursor indexes the filtered results. The page stays the same height while typing so the centered search field stays still.
- `src/launcher/pins.rs` stores the order of desktop IDs and sends changes to open views. Weak subscriptions allow closed menus to be freed. `src/launcher/actions.rs` provides contextual menus for Start and running tasks.
- `src/launcher/index.rs` builds one lookup table per catalog on first use. It keeps exact desktop IDs separate from the aliases used to identify windows. If two apps have the same strongest match, Aster leaves the window unassociated.
- `src/tasks/model.rs` groups windows using the shared catalog. Only an unambiguous match permits launching or pinning an installed app. `src/tasks.rs` manages sizing, scroll controls, and menu visibility. It preserves buttons across focus, title and minimize updates, including changes while the pointer is down. `src/tasks/button.rs` owns window actions. `src/tasks/order.rs` binds the local drag gesture in both compositor modes. The shared hit test in `src/ui/reorder.rs` excludes offscreen buttons.
- `src/launcher/settings.rs` builds the preference controls. `assets/launcher.css` provides the accent styles. Changes to the list of accents should update both files and the `Accent` enum.
- `src/shell/palette.rs` combines the action list, Settings catalog, saved projects, applications and managed windows. `src/shell/desktop.rs` defines the separate [wallpaper menu](usage.md#first-launch-and-help).

## Verification

Run the model tests without a display.

```sh
./dev cargo test --bin aster-desktop launcher::
./dev cargo test --bin aster-desktop file_search::
./dev cargo test --bin aster-desktop lumen::search::
./dev cargo test --bin aster-desktop tasks::
```

Run the GTK checks on a private Wayland desktop. Add `--nested` before the filter to include the nested compositor.

```sh
scripts/test-wayland launcher_on_wayland
scripts/test-wayland command_palette
scripts/test-wayland palette_advanced_search
scripts/test-wayland palette_advanced_scaled
scripts/test-wayland lumen_advanced_search
scripts/test-wayland lumen_advanced_scaled
scripts/test-wayland keyboard_panel_and_start
scripts/test-wayland live_settings_previews
scripts/test-wayland tasks::tests::launches
scripts/test-wayland task_overflow
```

The launcher test uses an offscreen GTK window, a private XDG app database and harmless marker files to verify GIO launches. It checks category membership, uncategorized apps, Unicode letter pages, search scope, keyboard and pointer navigation, pin notifications, favorites and settings across project switches, including failed writes and late button presses from old menus. The other checks cover keyboard focus, menu actions, live previews and compact window sizing. Check the **Super+A** binding separately in the full shell.

The launcher also checks that **Ctrl+Shift+P** and **Ctrl+Alt+P** leave pins unchanged. A delayed press on an old search result cannot launch that app, change its favorite status or change its pin.

Verify pin controls and the task strip inside disposable compositor sessions. These tests create a private application database, use a virtual pointer to hover, launch, drag and right-click, and check popup placement on both edges. They also assert that dragging never executes the launcher. The nested Aster test adds two real GTK windows and checks grouping, activation, minimization, restoration and closing. It changes an application title during a click to verify the button remains usable.

```sh
scripts/test-wayland task_strip
scripts/test-wayland --nested task_strip
```
