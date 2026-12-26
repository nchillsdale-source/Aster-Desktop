# Lumen File Browser

Lumen is Aster’s local file manager for Wayland. Click **Files**, right-click empty wallpaper and choose **Lumen**, or press **Super+E** or **Ctrl+Alt+E**. These open the active project folder or, on the Home workspace, your home folder. You can also search for **Lumen** in the **Quick Launcher** or Start’s **All Apps** view, or choose **Open Lumen** in the [Command Palette](launcher.md#command-palette).

In the windowed preview, focus Aster first. If Plasma handles **Super+E**, use **Ctrl+Alt+E** or the Files button. In nested Aster, the compositor handles both shortcuts.

## Open a standalone window

From the Aster directory in a Wayland session, run any of these commands.

```sh
./lumen
./lumen "$HOME/Documents"
./run --files "Project notes"
```

Pass one folder or omit it for Home. Relative paths start in the caller’s current directory. Each invocation opens a new window without starting Aster’s shell or AI services. Windows share one process on the session bus. Closing the last one exits Lumen. Your default file manager stays unchanged.

**Lumen ships with Aster Desktop 1.0 Alpha 2.** Switch among five layouts and choose the icon size and spacing for each. File operations affect your actual files, including inside nested Aster. Use a spare folder for a first transfer and keep backups of important data.

## Browse and find files

- **Places** includes Home, personal folders, the Recycle Bin, up to 128 bookmarks, unarchived projects and mounted devices with local paths. Browsing a project leaves AI permissions unchanged.
- Double-click or press **Enter** to open an item. Middle-click a folder or place to open it in a new tab.
- Click **+** to the right of the tabs or press **Ctrl+T** to open another tab in the current folder. Scroll over the tabs to reach more of them. The **+** stays visible. Middle-click a tab to close it. Each window supports 40 tabs with independent locations, search and navigation history.
- Press **Ctrl+L** to enter a folder such as `~/Documents`, `../data`, `/tmp` or `file:///tmp`. Remote URLs are unsupported. Press **/** to start at the filesystem root.
- Press **Ctrl+F** and type part of a name. All space-separated terms must occur in the same filename, ignoring case. Enable **Subfolders** to search below the current folder. After the scan finishes, **Enter** opens the first match. Right-click a nested file result and choose **Show in Folder**. For text inside eligible project files, use [Agent Center’s opt-in search](agent-context.md#search-project-files).
- Sort by **Name**, **Size**, **Type** or **Modified** using a column in **Details View** or the **F10** menu. Repeat the same choice to reverse the order. Folders come first.
- Right-click a folder or empty space for **Open as Aster Project** or **Open in Terminal**. The latter starts an installed terminal in that folder. **F12** controls Aster’s separate drop-down terminal.

Lumen displays 400 entries per page. **Ctrl+A selects only the current page.** Listings stop at 50,000 results. Recursive searches visit up to 100,000 entries, skip linked directories and avoid crossing mount boundaries. Use **F5** to refresh after changes deep in a search tree. The Recycle Bin supports top-level searches only.

## Choose a file view

Select **View Options…** on the toolbar beside Preview, choose **F10 → View Options…** or open **Aster Settings → Apps & Tools → Lumen → File Views**. Wider windows also show dedicated **Details View** and **Icon View** buttons. **View Options…** stays available when the toolbar narrows.

| Layout | Shortcut | What you see | Icon sizes in pixels |
| --- | --- | --- | --- |
| Details | **Ctrl+1** | Sortable name, size, type and modified columns | 16, **22**, 32, 48 |
| Icons | **Ctrl+2** | A grid with up to two lines for each name | 32, **48**, 64, 80 |
| Compact | **Ctrl+3** | Names beside small icons for scanning many files | 16, **22**, 32, 48 |
| Tiles | **Ctrl+4** | File type and size below the name, or type alone for folders and links | 32, **48**, 64, 80 |
| Gallery | **Ctrl+5** | Larger pictures with single-line captions | 48, 64, **80**, 96 |

Bold sizes are the defaults. Select **Layout**, then pick **Icon Size** and **Spacing**. Try **Tight** for a long list or **Roomy** for a gallery. All open Lumen windows in this profile follow the chosen layout. Each layout remembers its own settings across switches and restarts.

With the file list focused, **Ctrl++** or **Ctrl+=** enlarges icons, **Ctrl+−** shrinks them and **Ctrl+0** restores just the default size. **Reset View** restores both size and **Normal** spacing for the current layout.

### File Icons

Lumen first chooses a file-type icon from the name and metadata. Its 159 bundled SVG icons cover folders, source languages, manifests, lockfiles, model weights, office files, archives, images, audio and video. Unknown files get a generic icon. If librsvg is unavailable, simpler colored shapes take over. An icon alone cannot verify a file’s contents or safety.

![Lumen’s folder and file icons in the grid](media/lumen-file-icons.png)

### Show File Thumbnails

**Thumbnails are on by default in every layout.** When scrolling settles, Lumen reads eligible local files in the visible rows and replaces their icons with small previews. Pictures keep their proportions. The row height and preview divider stay in place.

To switch back to file-type icons, clear **F10 → Show File Thumbnails** in Lumen or open **Aster Settings → Apps & Tools → Lumen → Show File Thumbnails**. Both controls share one setting across the current profile. Switching it off cancels thumbnail work and clears the in-memory cache. You can still select a file and press **F4** for the [preview pane](#set-the-preview-width).

| Local file | What the icon shows | Maximum file size |
| --- | --- | --- |
| Image, including JPEG, PNG, WebP, SVG, ICO, AVIF and HEIF | One still, when supported by the installed decoder | 32 MiB |
| PDF | First page | 32 MiB |
| Video | First video frame | 8 GiB |
| Audio | Embedded cover art, if available | 512 MiB |

Thumbnails use [isolated local helpers](#what-can-be-previewed). Images, video and covers need FFmpeg. PDFs need Poppler’s `pdftoppm`. A missing codec, unavailable sandbox, damaged file or timeout leaves the file-type icon in place. No media plays automatically.

Lumen skips links, executable files, special files, empty files and items in the Recycle Bin. It also skips network, FUSE and unrecognized filesystems. Each window decodes one visible file at a time, requests at most 96 pixels on the longest edge and allows two seconds for decoder output.

To keep memory use down, Lumen keeps displayed thumbnails for the visible range and up to eight nearby entries on either side. A separate in-memory cache holds up to **32** recent decoder results per window, including failed attempts. Scroll back and older images may briefly show type icons while they reload. Press **F5** to retry missing previews after installing a codec. Lumen writes no thumbnail images to disk and sends none to AI services. These choices are independent of Agent Center’s **File Previews** permission.

## Choose an app

Right-click one file or folder and select **Open With…**. Select an application and choose **Open Once**. For a file, **Show Other Applications** also lists apps outside the recommended group. Ordinary **Open** on a folder always stays in Lumen.

To change the default, check **Set as Default** for the displayed MIME type and choose **Set Default and Open**. Lumen checks that the item is still there and asks the app to open it before saving your choice. The change applies to that type across apps using the same XDG profile. A standalone Lumen window can therefore change a preference used by Plasma. Nested Aster has a separate profile. To change it again, repeat these steps with a different app.

Lumen checks your [app preferences](default-apps.md#missing-apps-or-changes) before saving. If the file is unsafe to update or changes while the chooser is open, you can still open the item once. Reopen the chooser to review the latest preferences.

## Removable devices

Under **Places → Devices**, click an available volume to mount and open it. Use the adjacent **Device Actions** button to see which actions the system allows. **Unmount** releases one filesystem. **Eject** can affect a whole drive, so unmount other partitions first. Wait for completion before unplugging. If the device is busy, finish transfers, close open files and try again. Lumen never forces removal.

Device discovery and authorization depend on the installed GIO volume backend. If a device disappears, Lumen cancels affected file operations and redirects tabs on that volume to Home when available. Finished copies remain in place. Bookmarks survive reconnection.

When you open a folder through a symbolic link, Lumen keeps the address in your bookmarks and remembers the folder’s actual location for transfers. Copying a link itself still copies the link. If a device disconnects, Lumen drops its own pending Copy or Cut selection if it includes items on that device. Other clipboard contents stay in place.

## Set the preview width

Press **F4**, select one item and drag the divider on the left edge of the preview. The default is 314 logical pixels. Lumen remembers your chosen width across selections, tabs, hiding and showing the pane, and restarts. Long CSV rows and filenames wrap or scroll inside it. If the window becomes too small, Lumen temporarily limits the width and restores it when space returns.

Below 790 logical pixels, the window shows at most one side pane. Press **F4** for Preview or **F9** for Places. If both were open when you narrowed the window, Places takes priority. Use **F10** or keyboard shortcuts when toolbar buttons disappear.

Lumen saves preview width, window preferences and bookmarks in `lumen.json`, the active layout and per-view choices in `lumen-views.json` and the thumbnail switch in `lumen-thumbnails.json`. These files live in the [current profile](usage.md#files-and-limitations), normally `~/.config/aster-desktop/`. Nested Aster has its own profile.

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

If isolation, a codec or a helper is missing, the affected preview may show file information and a message. Opening a file explicitly can follow links and hands regular files to installed apps. Executable files and `.desktop` launchers prompt for an application.

## Copy, move and recover files

1. Select items, then **Copy** or **Cut**. Open the destination and press **Ctrl+V** to paste in the current folder. To target a folder without opening it, right-click it and choose **Paste into Folder**.
2. Drops from other apps can copy files. For a move, use Cut and Paste. Review the paths for a cut from another app or a move dragged between Lumen views. A changed Lumen cut item must be selected again.
3. If a name is taken, **Keep Both** adds a number, **Skip** leaves that item alone and **Cancel** stops the batch. You can apply a choice to remaining conflicts. Each window runs one batch at a time. Cancelling leaves completed items in place. Check **Details** for individual problems.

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
| Close Tab or close the last window | **Ctrl+W** |
| Back or Forward | **Alt+Left** or **Alt+Right**, mouse buttons 8 or 9 |
| Parent Folder or Home | **Alt+Up** or **Backspace**, **Alt+Home** for Home |
| Enter location or search by name | **Ctrl+L** or **Ctrl+F** |
| Add or Remove Bookmark, Show Hidden Files | **Ctrl+D**, **Ctrl+H** |
| Details, Icons, Compact, Tiles or Gallery | **Ctrl+1** through **Ctrl+5** |
| Change layout, icon size or spacing | **F10 → View Options…** |
| Enlarge, shrink or reset icon size | **Ctrl++**, **Ctrl+−**, **Ctrl+0** |
| Toggle file thumbnails | **F10 → Show File Thumbnails** |
| Previous or next page | **Ctrl+Page Up** or **Ctrl+Page Down** |
| Preview or Places | **F4** or **F9** |
| Create folder or empty file | **Ctrl+Shift+N** or **Ctrl+Shift+F** |
| Select current page | **Ctrl+A** |
| Copy, cut or paste | **Ctrl+C**, **Ctrl+X** or **Ctrl+V** |
| Copy Path | **Ctrl+Shift+C** |
| Rename, properties, move to Trash | **F2**, **Alt+Enter**, **Delete** |
| Refresh | **F5** or **Ctrl+R** |
| Dismiss location, search, notice or selection | **Esc** |
| Shortcuts or Lumen menu | **F1** or **F10** |

While a text field or text preview has focus, selection and clipboard keys act on text. Outside nested Aster, the older **Ctrl+Alt+N** shortcut also creates a file. Nested Aster reserves it for notifications. **Ctrl+Shift+F** and **F10 → New File** work in both modes.

## Platform reference

Lumen runs media helpers with an address-space limit. On glibc systems it [limits the helper’s allocator to two arenas](https://sourceware.org/glibc/manual/latest/html_node/Memory-Allocation-Tunables.html) to leave room for codec threads. The setting applies only inside the helper process.

The chooser uses [GTK’s application chooser widget](https://docs.gtk.org/gtk3/class.AppChooserWidget.html), [GIO’s default-app API](https://docs.gtk.org/gio/method.AppInfo.set_as_default_for_type.html) and the [freedesktop.org MIME association rules](https://specifications.freedesktop.org/mime-apps/latest-single/). Device controls follow [GIO volume monitoring](https://docs.gtk.org/gio/class.VolumeMonitor.html), [mount](https://docs.gtk.org/gio/method.Volume.mount.html), [unmount](https://docs.gtk.org/gio/method.Mount.unmount_with_operation.html) and [drive eject](https://docs.gtk.org/gio/method.Drive.eject_with_operation.html).
