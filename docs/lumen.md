# Lumen File Browser

Lumen is Aster’s file manager for Wayland. Click **Files**, right-click empty wallpaper and choose **Lumen**, or press **Super+E** or **Ctrl+Alt+E**. These open the active project folder or, on the Home workspace, your home folder. You can also search for **Lumen** in the **Quick Launcher** or Start’s **All Apps** view, or choose **Open Lumen** in the [Command Palette](launcher.md#command-palette).

In the windowed preview, focus Aster first. If Plasma handles **Super+E**, use **Ctrl+Alt+E** or the Files button. In nested Aster, the compositor handles both shortcuts.

In an Aster login, choose **Show in folder** beside a browser download to open its folder and select the file in Lumen. This follows your [File Manager setting](default-apps.md#show-in-folder). If a request spans several pages, use **Ctrl+Tab** to switch between them. If the download is a hidden file, Lumen shows that item without changing your **Hidden Files** preference.

## Open a standalone window

From the Aster directory in a Wayland session, run any of these commands.

```sh
./lumen
./lumen "$HOME/Documents"
./run --files "Project notes"
```

Pass one folder or omit it for Home. Relative paths start in the caller’s current directory. Each invocation opens a new window without starting Aster’s shell or AI services. Windows share one process on the session bus. Closing the last one exits Lumen. Your default file manager stays unchanged.

**File operations affect your actual files**, including inside nested Aster. Use a spare folder for a first transfer and keep backups of important data.

## Browse and find files

- **Places** includes Home, personal folders, the Recycle Bin, up to 128 bookmarks, unarchived projects and mounted devices with local paths. Browsing a project leaves AI permissions unchanged.
- Double-click or press **Enter** to open an item. Middle-click a folder or place to open it in a new tab.
- Click **+** to the right of the tabs or press **Ctrl+T** to open another tab in the current folder. Scroll over the tabs to reach more of them. The **+** stays visible. Middle-click a tab to close it. Each pane supports 40 tabs with independent locations, search and navigation history.
- Press **Ctrl+L** to enter a folder such as `~/Documents`, `../data`, `/tmp` or `file:///tmp`. Press **/** to start at the filesystem root. A [server address](#connect-to-a-server) opens the connection dialog.
- Press **Ctrl+F** and type part of a name. All space-separated terms must occur in the same filename, ignoring case. Enable **Subfolders** to search below the current folder. After the scan finishes, **Enter** opens the first match. Right-click a nested file result and choose **Show in Folder**. For text inside eligible project files, use [Agent Center’s opt-in search](agent-context.md#search-project-files).
- Sort by **Name**, **Size**, **Type** or **Modified** using a column in **Details View** or the **F10** menu. Repeat the same choice to reverse the order. Folders come first.
- Right-click a folder or empty space for **Open as Aster Project** or **Open in Terminal**. The latter starts an installed terminal in that folder. **F12** controls Aster’s separate drop-down terminal.

Lumen displays 400 entries per page. **Ctrl+A selects only the current page.** Listings stop at 50,000 results. Recursive searches visit up to 100,000 entries, skip linked directories and avoid crossing mount boundaries. Use **F5** to refresh after changes deep in a search tree. The Recycle Bin supports top-level searches only.

### Advanced and saved searches

Press **Ctrl+G**, or press **Ctrl+F** and choose **Filters**. Combine a name with any of the [file type, modified date and size filters](launcher.md#advanced-file-search). You can also leave the name empty. For example, choose **PDF** and **Last 7 days**, then choose **Search** to see recent PDFs.

**Search in** starts at the current folder. You can also choose Home, a mounted local drive or a project. Selecting a new location enables **Include subfolders on this drive**. Turn it off for just the top level. Lumen reads the chosen folder directly and follows its own Hidden Files setting, independently of the palette index. Press **Esc** in the search row to clear the search. Each pane and tab has its own filters. **Back** returns to the previous location.

- To keep a search, choose **Save Search…** in Filters, give it a unique name and choose **Save**. Lumen runs it and remembers its original folder, search words, filters and subfolder choice.
- Choose **Places → Saved Searches**, or **Ctrl+G → Saved Searches**. Select a name to run it again against the current files. **Last 7 days** moves with today, while custom dates stay fixed.
- Use the pencil to rename a saved search. Choose **Remove** and confirm to forget one. The files stay in place.
- In **Aster Settings → Apps & Tools → File Search**, choose **Manage Saved Searches** or hide the Places shortcut. The saved searches remain available from Filters even when the shortcut is hidden.

Saved searches require an accessible local folder. If a folder moves, a drive disconnects, a different drive takes its place or a selected project is archived, Lumen reports the unavailable location. Reconnect the original volume at its original path or make a new search. A removable device without a filesystem UUID can only be recognized during the same mount. Opening a saved search never mounts a drive or changes workspace permissions.

Lumen keeps up to 64 named searches in the private profile file `lumen-searches.json`. It stores search criteria and location identifiers only when you save. The result list is rebuilt each time. Clearing the palette index leaves named searches intact.

[![Advanced File Search in Lumen with filters for documents in Field Notes](media/lumen-advanced-search.png)](media/lumen-advanced-search.png)

In this example, choosing **Harbor documents** in [Saved Searches](media/lumen-saved-search.png) finds [five documents](media/lumen-search-results.png) modified today in Field Notes and its subfolders. The results include a newly added file called `Harbor update.txt`.

### Folder sizes

Use [**F10 → Show Folder Sizes**](media/lumen-folder-sizes.png) in Lumen or [Aster Settings → Apps & Tools → Lumen → File Display](settings.md#set-lumen-defaults). Search Settings for **folder size** to go straight to the checkbox. It starts on. Turning it off stops background counts, clears cached totals and leaves individual file sizes visible. The choice applies to all panes and windows in this profile.

**Details** shows each folder’s total in the **Size** column. **Tiles** shows it below the name. Lumen counts visible folders in the background. Sorting by **Size** also counts folders on other pages and then orders the folders by their totals. Files remain grouped below them.

Totals include hidden files and subfolders. Lumen adds file lengths, counts hard links to the same file once per folder, and skips symbolic links, special files and the Recycle Bin. An empty folder reads as zero. Open a mounted local drive to see the sizes of folders on that drive.

Lumen reuses complete local totals across folders, tabs and windows. In an Aster session it can also reuse them after you close and reopen Lumen. It listens for changes inside counted subfolders and updates the affected totals. Opening a folder does not wait for the list of drives or free-space readings.

The cache stays in memory and holds up to 2,048 totals. A sign-out clears it. Standalone Lumen clears it on exit. Large folders that exceed the change-monitoring budget may need a fresh count. Lumen discards cached totals if it loses track of changes.

**Unknown** means Lumen couldn’t verify the full size, for example on a network share, across a mount or inside a protected directory. **Limit** means the automatic count reached its time, depth or entry limit. Press **F5** to force a recount for the current listing if a change went undetected, such as an edit through a new hard link outside a watched folder.

### Select multiple files

[See a drag selection in Details](media/lumen-multiselect.png) · [Watch it in Lumen](media/lumen-screen-capture.webm) · [Timed descriptions](media/lumen-screen-capture.vtt)

Drag from empty space across the files you want. The selection rectangle works in Details, Icons, Compact, Tiles and Gallery. If the rows fill the window in Details, start in the space to the right of an unselected filename. Release the button to finish selecting.

Use **Ctrl+click** to toggle individual files or **Shift+click** to extend a range. To transfer a group, drag from one of the selected files. To turn off rectangle selection, clear **Drag to Select Files** in [File Tools settings](settings.md#set-lumen-defaults).

### Using menus

Right-click an item for actions on the selection. Right-click the empty area of a folder to create files and folders or paste into that folder. Open **File Tools** with **F8** or use **F10** for the main menu. Use the device menu beside a mounted volume for available drive actions.

Menus open above, below or beside the target to stay inside the Lumen window. A long list scrolls when it needs more room. Use **Up** and **Down** to move between available actions, **Home** and **End** for the first and last, or **Page Up** and **Page Down** for longer lists. Press **Enter** to choose an action or **Escape** to return to the file view.

[See a menu opening above a click near the bottom edge](media/lumen-menu-bottom.png) or [find Extract beside an archive](media/lumen-menu-extract.png).

## File Tools

Press **F8** or click **File Tools** in the title bar. Available actions depend on the active pane and selection. Restore items from the Recycle Bin before working with them here. [Set Lumen defaults](settings.md#set-lumen-defaults) in **Aster Settings → Apps & Tools → Lumen → File Tools**.

### Work in two folders

Click the two panes in the title bar or press **F3** for **Split View**. You can also right-click a folder and choose **Open in Other Pane**. Drag the middle divider to resize the panes. Click in a pane or press **F6** to switch. The tab strip follows the active pane. Press **F3** again to keep that pane visible and close the other.

Open the destination in one pane, then select items in the other. Choose **F8 → Copy to Other Pane** or **Move to Other Pane…**. Review the paths before confirming a move. Both panes share the [Transfer Manager](transfers.md) with other Lumen windows.

### Collect files on the shelf

1. Select items and press **Ctrl+Shift+A** to **Add to Shelf**. Repeat in other folders or Lumen windows.
2. Open the destination and press **Ctrl+Shift+S** for **File Shelf**. All entries start selected. Adjust the selection, then choose **Copy Here** or **Move Here…**.
3. Use **Remove from Shelf** to forget a reference and keep the original. The shelf holds up to 1,000 items and clears when the last Lumen window closes.

Shelf and pane transfers leave the clipboard alone. If a file changed after you added it, refresh the source folder and add it again.

### Mark files with color tags

Select files or folders and press **Ctrl+Shift+T**. Choose one of six colors, each with a distinct symbol, or **Remove Tag**. In **F8 → Tagged Items…**, filter by color, name or folder. Choose **Show in Folder** to locate a match.

Tags are saved by path in your Aster profile. They leave the files untouched. Lumen updates tagged paths when it moves or renames items. If you move an item in another app, remove the old tag and tag its new location. A replacement at the same path inherits its tag. The profile stores up to 2,048 tagged paths or 2 MiB of tag data. Temporary network mounts cannot be tagged or saved as bookmarks.

### Rename a group

Select multiple items and press **F2** for **Batch Rename**. Keep `{name}` in **Name Pattern** to use **Find** and **Replace With**. For numbered photos, try `Trip-{n}` with **Start at** set to `001` and **Keep Extensions** checked. The preview shows `Trip-001.jpg`, `Trip-002.jpg` and so on in display order. Resolve any conflicts, then choose **Rename**.

### Browse an archive

To unpack everything, right-click a local ZIP or TAR archive and choose **Extract…**. Lumen suggests a new folder beside the archive. For example, `Photos.tar.xz` suggests `Photos`. Edit the folder name or enter a full path under an existing local folder. Once Lumen has checked the archive, choose **Extract** or press **Enter**. **Cancel** closes the prompt. If the destination already exists, choose a different name. Lumen leaves existing files and folders untouched.

To inspect the contents first, right-click the archive and choose **Browse Archive…** or use **F8 → Browse Archive…**. Open folders or search the entire archive with **Ctrl+F**. **Extract Selected** includes the contents of selected folders. **Extract All** unpacks the whole archive even when a search is active.

The reader needs Python 3 and Bubblewrap with user namespaces enabled. TAR compression support depends on the installed Python version. Limits are 20,000 items, 2 GiB for the archive and 2 GiB unpacked. Use regular files and folders without passwords, links, devices or sparse files. Extracted files are private and have no execute permission.

### Check files and disk space

These **F8** tools are read-only and work on supported local disks. Select **Cancel** to stop a scan.

| Tool | What to select | What to look for |
| --- | --- | --- |
| **Disk Usage…** | One folder, otherwise the current folder | Compare space on disk with file sizes. Open a folder to explore its largest entries or choose a file to reveal it in Lumen. |
| **Find Duplicates…** | One folder, otherwise the current folder | Review groups verified byte for byte. Choose a copy to show it in its folder. Lumen leaves every copy in place. |
| **Checksums…** | Up to 400 regular files | Copy a SHA-256 or SHA-512 value, or paste just the expected hexadecimal digits to compare. Use the arrows to review each file. |

Folder scans follow **Show Hidden Files** (**Ctrl+H**), count hard links once and skip symbolic links, the Recycle Bin and nested mounts. Scans can stop at 100,000 entries or 16 MiB of paths. Duplicate checks also limit reads to 64 GiB. If you see **Partial results**, choose a smaller folder.

### Connect to a server

Press **Ctrl+K** for **Connect to Server**. Try an SMB share such as `smb://nas/photos`, an SFTP folder such as `sftp://alex@server/projects` or secure WebDAV such as `davs://server/files`. Choose **Connect**. Leave passwords and query strings out of the address. Enter credentials only in the connection service’s prompt.

Lumen opens the folder through an optional desktop mount service. Use KIO Fuse with KIO Extras, or GVfs with FUSE and the matching protocol backend. For archive browsing, checksums and folder scans, copy the files to a local disk first.

## Choose a file view

Choose **Lumen Menu (F10) → View Options…** or open **Aster Settings → Apps & Tools → Lumen → File Views**. Wider panes also show dedicated **Details View** and **Icon View** buttons.

| Layout | Shortcut | What you see | Icon sizes in pixels |
| --- | --- | --- | --- |
| Details | **Ctrl+1** | Sortable name, size, type and modified columns | 16, **22**, 32, 48 |
| Icons | **Ctrl+2** | A grid with up to two lines for each name | 32, **48**, 64, 80 |
| Compact | **Ctrl+3** | Names beside small icons for scanning many files | 16, **22**, 32, 48 |
| Tiles | **Ctrl+4** | Type and size below the name, including enabled folder totals | 32, **48**, 64, 80 |
| Gallery | **Ctrl+5** | Larger pictures with single-line captions | 48, 64, **80**, 96 |

Bold sizes are the defaults. Select **Layout**, then pick **Icon Size** and **Spacing**. Try **Tight** for a long list or **Roomy** for a gallery. Pick **Gallery** in Pictures and **Details** in Downloads. Each folder will reopen as you left it, including in a different tab, split pane or window.

The **File Views** section in Settings sets the default for folders you haven’t customized. To restore that default in one folder, choose **F10 → View Options… → Use Default View**. Turn off **Remember Each Folder’s View** to share one layout across the profile. Turning it back on restores your individual choices. Lumen stores up to 2,048 customized folder paths as digests in its local profile. Moving or renaming a folder changes its path. Lumen writes no settings into the folder itself.

With the file list focused, **Ctrl++** or **Ctrl+=** enlarges icons, **Ctrl+−** shrinks them and **Ctrl+0** restores just the default size. **Reset View** restores both size and **Normal** spacing for the current layout.

### File Icons

Lumen first chooses a file-type icon from the name and metadata. Its 159 bundled SVG icons cover folders, source languages, manifests, lockfiles, model weights, office files, archives, images, audio and video. Unknown files get a generic icon. If librsvg is unavailable, simpler colored shapes take over. An icon alone cannot verify a file’s contents or safety.

![Lumen’s folder and file icons in the grid](media/lumen-file-icons.png)

### Show File Thumbnails

**Thumbnails are on by default in every layout.** When scrolling settles, Lumen reads eligible local files in the visible rows and replaces their icons with small previews. Pictures keep their proportions. The row height and preview divider stay in place.

To switch back to file-type icons, clear **F10 → Show File Thumbnails** in Lumen or open **Aster Settings → Apps & Tools → Lumen → File Display → Show File Thumbnails**. Both controls share one setting across the current profile. Switching it off cancels thumbnail work and clears the in-memory cache. You can still select a file and press **F4** for the [preview pane](#set-the-preview-width).

| Local file | What the icon shows | Maximum file size |
| --- | --- | --- |
| Image, including JPEG, PNG, WebP, SVG, ICO, AVIF and HEIF | One still, when supported by the installed decoder | 32 MiB |
| PDF | First page | 32 MiB |
| Video | First video frame | 8 GiB |
| Audio | Embedded cover art, if available | 512 MiB |

Thumbnails use [isolated local helpers](#what-can-be-previewed). Images, video and covers need FFmpeg. PDFs need Poppler’s `pdftoppm`. A missing codec, unavailable sandbox, damaged file or timeout leaves the file-type icon in place. No media plays automatically.

Lumen skips links, executable files, special files, empty files and items in the Recycle Bin. It also skips network, FUSE and unrecognized filesystems. Each window decodes one visible file at a time, requests at most 96 pixels on the longest edge and allows two seconds for decoder output.

To keep memory use down, Lumen keeps displayed thumbnails for the visible range and up to eight nearby entries on either side. A separate in-memory cache holds up to **32** recent decoder results per window, including failed attempts. Scroll back and older images may briefly show type icons while they reload. Press **F5** to retry missing previews after installing a codec. Lumen writes no thumbnail images to disk and sends none to AI services. These choices are independent of Agent Center’s **File Previews** permission.

## Run an AppImage

1. Select a downloaded **.AppImage** file and press **Enter**, double-click it, or right-click and choose **Run AppImage…**. Lumen also accepts **.appimages** and ignores letter case.
2. In the [Run AppImage dialog](media/lumen-appimage-review.png), check the full path and the source of the download. The program runs with your account’s permissions and can change files and use the network. Keep it in a folder you trust because it may also open files next to it. **Cancel** has keyboard focus.
3. If the file needs permission, check **Make this file executable for my account**. Choose **Run** to start it. The owner’s execute permission remains on the file, even if startup fails. Lumen asks for confirmation every time.

To inspect the file in another app, choose **Open With…**. Turn off **Settings → Lumen → File Tools → Review AppImages on Open** to make Enter and double-click show that chooser. The explicit **Run AppImage…** command remains available. This setting leaves system file associations alone.

Lumen checks for a Linux executable and the [AppImage Type 1 or Type 2 marker](https://github.com/AppImage/AppImageSpec/blob/master/draft.md). This check cannot verify the publisher. Use a private copy on a local drive that permits programs, outside the Recycle Bin. Lumen declines links, network and FUSE locations, shared write access, special privileges and files that change during review.

If an app exits immediately, check the publisher’s CPU and library requirements. Some builds [need FUSE support](https://docs.appimage.org/user-guide/troubleshooting/fuse.html). Older apps that require X11 may need [XWayland](windows.md#older-x11-applications), which is off by default in Aster. Lumen starts the reviewed file directly and leaves installation, extraction and sandbox settings alone.

## Choose an app

Right-click one file or folder and select **Open With…**. Select an application and choose **Open Once**. For a file, **Show Other Applications** also lists apps outside the recommended group. Ordinary **Open** on a folder always stays in Lumen.

To change the default, check **Set as Default** for the displayed MIME type and choose **Set Default and Open**. Lumen checks that the item is still there and asks the app to open it before saving your choice. The change applies to that type across apps using the same XDG profile. A standalone Lumen window can therefore change a preference used by Plasma. Nested Aster has a separate profile. To change it again, repeat these steps with a different app.

Lumen checks your [app preferences](default-apps.md#missing-apps-or-changes) before saving. If the file is unsafe to update or changes while the chooser is open, you can still open the item once. Reopen the chooser to review the latest preferences.

## Removable devices

**Devices** shows available space and total capacity under each mounted local drive. An unmounted drive shows **Not mounted**. If the system cannot report a size, Lumen shows **Space unavailable**. Press **F5** to refresh. To hide this information, turn off **Show Drive Space** in **Aster Settings → Apps & Tools → Lumen → File Tools**.

Under **Places → Devices**, click an available volume to mount and open it. Use the adjacent **Device Actions** button to see which actions the system allows. **Unmount** releases one filesystem. **Eject** can affect a whole drive, so unmount other partitions first. Wait for completion before unplugging. If the device is busy, finish transfers, close open files and try again. Lumen never forces removal.

Device discovery and authorization depend on the installed GIO volume backend. If a device disappears, Lumen stops affected file operations and redirects tabs on that volume to Home when available. Finished copies remain in place. Reconnect the original drives and [review interrupted copies](transfers.md#review-interrupted-copies) in Transfer Manager. Bookmarks survive reconnection.

When you open a folder through a symbolic link, Lumen keeps the address in your bookmarks and remembers the folder’s actual location for transfers. Copying a link itself still copies the link. If a device disconnects, Lumen drops its own pending Copy or Cut selection if it includes items on that device. Other clipboard contents stay in place.

## Resize the Places sidebar

[See Places, mounted drive capacity and Preview side by side](media/lumen-sidebar.png)

Drag the right edge of **Places** to give long bookmarks and device names more room. **F9** shows or hides the sidebar. To resize it with the keyboard, press **Shift+F9**, use **←** or **→**, then press **Enter** to return to the files.

Lumen remembers this width across windows and restarts, separately from Preview. Narrow windows limit the sidebar to keep files visible. Widening the window restores your preferred width. To enter a width in logical pixels, open **Aster Settings → Apps & Tools → Lumen → Places Sidebar Width**. **Reset Width** restores the default of 188.

## Set the preview width

Click the eye on the toolbar or press **F4**, select one item and drag the divider on the left edge of the preview. The default is 314 logical pixels. Lumen remembers your chosen width across selections, tabs, hiding and showing the pane, and restarts. Long CSV rows and filenames wrap or scroll inside it. If the window becomes too small, Lumen temporarily limits the width and restores it when space returns.

Below 790 logical pixels, a single folder view shows at most one side pane. Press **F4** for Preview or **F9** for Places. If both were open when you narrowed the window, Places takes priority. In Split View, each pane starts with files only. Widen the pane if Places or Preview cannot fit.

Lumen saves window preferences and bookmarks in `lumen.json`, the Places width in `lumen-sidebar.json`, layouts in `lumen-views.json` and the thumbnail switch in `lumen-thumbnails.json`. File Tools preferences and tagged paths live in `lumen-tools.json` and `lumen-tags.json` in the [current profile](usage.md#files-and-limitations), normally `~/.config/aster-desktop/`. Nested Aster has its own profile.

![A long CSV row in a user-sized preview beside the file grid](media/lumen-wide-csv.png)

### What can be previewed

| Selection | Preview and limits |
| --- | --- |
| Folder | Counts of non-hidden files and folders from the first 512 entries |
| UTF-8 text, code or CSV | Selectable, read-only excerpt up to 32 KiB or 400 lines |
| Image or PDF | A still frame or the first PDF page, up to 64 MiB per input. The longest preview edge is 640 pixels or up to 2,048 in the larger view. |
| Video or audio | Poster or waveform. Press Play for up to the first two minutes. Video starts muted. Seeking requires a known duration. |
| Symbolic links, special files or items in Trash | Information only. Restore trashed items before opening them. |

For images and PDFs, click **Open Larger Preview** on the picture. Zoom with the wheel or **+** and **−**, drag to pan, press **0** to fit and **Esc** to close. Changing the selection or hiding Preview stops playback.

Text and folder previews work without external decoders. For richer previews run `scripts/doctor` to check optional helpers. Lumen looks in `/usr/bin` for the following programs.

| Helper | Purpose |
| --- | --- |
| `bwrap` | Isolates each decoder with user namespaces, a private home, no network and a read-only handle to one file |
| `ffmpeg` | Decodes images, video and audio. The installed build needs the `fd:` input protocol and a suitable codec. FFmpeg input frames are capped at 24 megapixels. A file extension alone does not identify the codec. In the Fedora 45 release lab, VP9 in WebM played correctly. H.264 in MP4 required a working decoder that the minimal guest lacked. |
| `ffprobe` | Reads stream information for the preview pane. Automatic thumbnails work without it. |
| `pdftoppm` | Draws the first PDF page using Poppler |
| `paplay` | Plays sound through a local PulseAudio or PipeWire Pulse service |

If isolation, a codec or a helper is missing, the affected preview may show file information and a message. Opening a file explicitly can follow links and hands regular files to installed apps. [AppImages](#run-an-appimage) have a separate review step. Other executable files and `.desktop` launchers prompt for an application.

## Edit an image

[Draw a freehand arrow in the editor](media/lumen-drawing.png). The same drawing tools are available when you [review a screenshot](portals.md#take-a-screenshot).

1. Press **F4** to show Preview, select a picture and click **Open Larger Preview** on it. Choose **Edit** to load the full image.
2. Choose **Draw**, then **Freehand**, **Arrow** or **Rectangle**. Pick a color and set the width from 1 to 256 image pixels. Drag to draw. **Ctrl+Z** undoes the last mark. Choose **Done** to pan again.
3. Use the rotation and flip buttons to change orientation. For **Crop**, drag a rectangle or enter exact values in **Set Bounds…**, then choose **Apply Crop**. **Undo** steps back through edits. **Reset Edits** returns to the original.
4. Choose **Save As…** (**Ctrl+Shift+S**) to keep both versions. Enter a new filename ending in `.png`, `.jpg` or `.jpeg`. Use PNG for transparency. When **Save** (**Ctrl+S**) is available, it asks before replacing the original. If you close with unsaved edits, choose **Keep Editing** to go back.

**Motion Photos and Ultra HDR JPEGs.** When Lumen recognizes an embedded video or HDR gain map, **Edit** opens the full-resolution still. Look for **Still photo** beside the dimensions. Both **Ctrl+S** and **Ctrl+Shift+S** open **Save As…**. The new PNG or JPEG contains your edits. The motion clip, HDR data and camera metadata stay in the original.

If replacing the original could change who can read the image, Lumen asks you to use **Save As…**. This includes files with extra access permissions and folders that assign them to new files. Check the copy’s permissions before sharing it.

Lumen saves at the edited image dimensions even when the picture is zoomed out. **Saving removes metadata and recompresses JPEGs.** Use a copy if you want to keep the original camera data or quality.

Editing supports 8-bit still images in PNG and JPEG files up to 64 MiB, 24 million pixels and 16,384 pixels per side. Animated images and sequences of separate photos are unsupported. To hide the editor, turn off **Enable Image Editing** in [File Tools settings](settings.md#set-lumen-defaults).

## Copy, move and recover files

Open [**Transfer Manager**](transfers.md) with **Ctrl+J** or **F8 → Transfer Manager**. The **Files** page shows jobs from all panes and windows. Pause, resume, reorder or cancel individual jobs. Two transfers can run at once by default. Set the number of simultaneous jobs, speed limit, verification, recovery, notifications and history in **Aster Settings → Apps & Tools → Transfer Manager**.

The **Browser** page can manage [downloads from connected browsers](downloads.md), including Firefox, Brave, Brave Origin, Google Chrome and Chromium. Sharing requires your consent and the browser extension.

1. Select items, then **Copy** or **Cut**. Open the destination and press **Ctrl+V** to paste in the current folder. To target a folder without opening it, right-click it and choose **Paste into Folder**.
2. Drops from other apps can copy files. For a move, use Cut and Paste. Review the paths for a cut from another app or a move dragged between Lumen views. A changed Lumen cut item must be selected again.
3. If a name is taken, **Keep Both** adds a number, **Skip** leaves that item alone and **Cancel** stops the batch. You can repeat Keep Both or Skip for remaining conflicts. You can also choose a new name or compare regular files. **Replace and Keep Previous** requires separate confirmation and saves the previous file under the displayed backup name. Cancelling leaves completed items in place. Check **Details** for individual problems.

If a selected item or its destination changes while you work, Lumen may stop the operation. Press **F5**, check the names and select the items again. This check covers Rename, Trash, creating files and folders, Paste destinations and drags between loaded Lumen views. Other apps provide file paths, so Lumen cannot check what their original selection looked like.

Lumen accepts local file lists from KDE and GNOME, up to 16,384 entries and 4 MiB of list data. **Copy Path** copies text. Plain file URI lists without a cut marker request a copy. Recursive copies preserve links themselves and refuse special files and mounted subtrees.

If two names inside a folder differ only in capitalization, a drive that treats them as the same name may reject the folder. Rename one of the items on the source before trying again. **Keep Both** applies to a conflict at the destination, where numbering the top-level item can resolve it.

New names must fit in 255 bytes and omit slashes and control characters. Lumen keeps the original bytes of filenames outside UTF-8 for file operations. Renaming and bookmarking require UTF-8.

**Between volumes**, Lumen publishes the copy first, checks both sides and then attempts to move the original to recoverable Trash. It can report **copied only** and keep the original if something changed, metadata or hard links could not be preserved, the verification list grew too large, or Trash was unavailable. Check both locations before removing anything.

**Delete** asks to move the selection to Trash. If the volume lacks Trash support, the operation fails safely. Use **Open Bin** in the tray to open Lumen directly, or choose **Places → Recycle Bin** in Lumen. To restore a file, right-click an entry and choose **Restore**. This view covers the top level of your home Trash. Restore requires KDE’s `ktrash6`, valid original location metadata, an existing parent folder and an unused destination name. For other volumes or recovery issues, try Dolphin’s `trash:/` view.

### Empty the Recycle Bin

Open **Places → Recycle Bin** and choose **Empty Recycle Bin…** in the bottom-right corner. You can also use the **F10** menu or right-click inside the bin. The button is disabled when the bin is empty.

Check the count before you confirm. The action permanently removes everything in your home bin, including folder contents and items hidden by a search or on another page. Selecting a few rows does not limit the operation. **Cancel** leaves everything in place. To keep an item, restore it first. If a restore or another deletion is in progress, wait for it to finish. Aster stops before confirmation if the full list exceeds 50,000 top-level entries or 8 MiB of filenames. See [Empty the home bin](tray.md#empty-the-home-bin) for changes during review and partial results.

For testing, use the [private Wayland harness](../tests/README.md#graphical-checks) and a disposable bin. Never test deletion against your real Recycle Bin. An ordinary `./run --nested` session still has access to your files.

## Keyboard reference

| Task | Shortcut |
| --- | --- |
| New Tab or New Window in the current folder | **Ctrl+T** or **Ctrl+N** |
| Next or previous tab | **Ctrl+Tab** or **Ctrl+Shift+Tab** |
| Close the active tab, then its pane or window if no tabs remain | **Ctrl+W** |
| File Tools | **F8** |
| Transfer Manager | **Ctrl+J** in Lumen or **Super+Shift+J** in Aster |
| Split View or Close Other Pane, Switch Pane | **F3**, **F6** |
| Add to Shelf, File Shelf | **Ctrl+Shift+A**, **Ctrl+Shift+S** |
| Color Tag | **Ctrl+Shift+T** |
| Connect to Server | **Ctrl+K** |
| Back or Forward | **Alt+Left** or **Alt+Right**, mouse buttons 8 or 9 |
| Parent Folder or Home | **Alt+Up** or **Backspace**, **Alt+Home** for Home |
| Enter location or search by name | **Ctrl+L** or **Ctrl+F** |
| Open file filters and saved searches | **Ctrl+G** |
| Add or Remove Bookmark, Show Hidden Files | **Ctrl+D**, **Ctrl+H** |
| Details, Icons, Compact, Tiles or Gallery | **Ctrl+1** through **Ctrl+5** |
| Change layout, icon size or spacing | **F10 → View Options…** |
| Enlarge, shrink or reset icon size | **Ctrl++**, **Ctrl+−**, **Ctrl+0** |
| Toggle file thumbnails | **F10 → Show File Thumbnails** |
| Toggle folder totals | **F10 → Show Folder Sizes** |
| Previous or next page | **Ctrl+Page Up** or **Ctrl+Page Down** |
| Preview or Places | **F4** or **F9** |
| Undo in the [image editor](#edit-an-image) | **Ctrl+Z** |
| Save or Save As in the image editor | **Ctrl+S** or **Ctrl+Shift+S** |
| Resize Places | **Shift+F9**, **←** or **→**, then **Enter** |
| Create folder or empty file | **Ctrl+Shift+N** or **Ctrl+Shift+F** |
| Select current page | **Ctrl+A** |
| Copy, cut or paste | **Ctrl+C**, **Ctrl+X** or **Ctrl+V** |
| Copy Path | **Ctrl+Shift+C** |
| Rename one item or batch rename several | **F2** |
| Properties, move to Trash | **Alt+Enter**, **Delete** |
| Refresh | **F5** or **Ctrl+R** |
| Dismiss location, search, notice or selection | **Esc** |
| Shortcuts or Lumen menu | **F1** or **F10** |

While a text field or text preview has focus, selection and clipboard keys act on text. Outside nested Aster, the older **Ctrl+Alt+N** shortcut also creates a file. Nested Aster reserves it for notifications. **Ctrl+Shift+F** and **F10 → New File** work in both modes.

## Platform reference

Lumen runs media helpers with an address-space limit. On glibc systems it [limits the helper’s allocator to two arenas](https://sourceware.org/glibc/manual/latest/html_node/Memory-Allocation-Tunables.html) to leave room for codec threads. The setting applies only inside the helper process.

The chooser uses [GTK’s application chooser widget](https://docs.gtk.org/gtk3/class.AppChooserWidget.html), [GIO’s default-app API](https://docs.gtk.org/gio/method.AppInfo.set_as_default_for_type.html) and the [freedesktop.org MIME association rules](https://specifications.freedesktop.org/mime-apps/latest-single/). Device controls follow [GIO volume monitoring](https://docs.gtk.org/gio/class.VolumeMonitor.html), [mount](https://docs.gtk.org/gio/method.Volume.mount.html), [unmount](https://docs.gtk.org/gio/method.Mount.unmount_with_operation.html) and [drive eject](https://docs.gtk.org/gio/method.Drive.eject_with_operation.html).
