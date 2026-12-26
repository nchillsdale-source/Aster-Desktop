# Lumen file browser

Lumen is Aster’s local file manager for Wayland. Click **Files** or press **Super+E** or **Ctrl+Alt+E** to open the active project folder. On the Home workspace, these open your home folder. You can also search for **Lumen** in Quick Launch or Start’s **All apps** view, or choose **Open Lumen** in the command palette.

In the windowed preview, focus Aster first. If Plasma handles **Super+E**, use **Ctrl+Alt+E** or the Files button. In nested Aster, the compositor handles both shortcuts.

## Open a standalone window

From the Aster directory in a Wayland session, run any of these commands.

```sh
./lumen
./lumen "$HOME/Documents"
./run --files "Project notes"
```

Pass one folder or omit it for Home. Relative paths start in the caller’s current directory. Each invocation opens a new window without starting Aster’s shell or AI services. Windows share one process on the session bus. Closing the last one exits Lumen. Your default file manager stays unchanged.

**Lumen ships with Aster Desktop 1.0 Alpha.** File operations affect your actual files, including inside nested Aster. Use a spare folder for a first transfer and keep backups of important data.

## Browse and find files

- **Places** includes Home, personal folders, the Recycle bin, up to 128 bookmarks, unarchived projects and mounted devices with local paths. Browsing a project leaves AI permissions unchanged.
- Double-click or press **Enter** to open an item. Middle-click a folder or place to open a tab. Middle-click a tab to close it. Each window supports 40 tabs with independent locations, search and navigation history.
- Press **Ctrl+L** to enter a folder such as `~/Documents`, `../data`, `/tmp` or `file:///tmp`. Remote URLs are unsupported. Press **/** to start at the filesystem root.
- Press **Ctrl+F** and type part of a name. All space-separated terms must occur in the same filename, ignoring case. Enable **Subfolders** to search below the current folder. After the scan finishes, **Enter** opens the first match. Right-click a nested file result and choose **Show in folder**.
- Sort by **Name**, **Size**, **Type** or **Modified** using a Details column or **F10**. Repeat the same choice to reverse the order. Folders come first.
- Right-click a folder or empty space for **Open as Aster project** or **Open in terminal**. The latter starts an installed terminal in that folder. **F12** controls Aster’s separate drop-down terminal.

Lumen displays 400 entries per page. **Ctrl+A selects only the current page.** Listings stop at 50,000 results. Recursive searches visit up to 100,000 entries, skip linked directories and avoid crossing mount boundaries. Use **F5** to refresh after changes deep in a search tree. The Recycle bin supports top-level searches only.

### File icons

Lumen bundles 159 original SVG icons for folders, source languages, manifests, lockfiles, model weights, office files, archives, images, audio and video. It chooses icons from metadata and names without reading document contents. Unknown files get a generic icon. If librsvg is unavailable, simpler colored shapes take over. An icon alone cannot verify a file’s contents or safety.

![Lumen’s folder and file icons in the grid](media/lumen-file-icons.png)

## Choose an app

Right-click one file or folder and select **Open with…**. Select an application and choose **Open once**. For a file, **Show other applications** also lists apps outside the recommended group. Ordinary **Open** on a folder always stays in Lumen.

To change the default, check **Set as default** for the displayed MIME type and choose **Set default and open**. Lumen checks that the item is still there and asks the app to open it before saving your choice. The change applies to that type across apps using the same XDG profile. A standalone Lumen window can therefore change a preference used by Plasma. Nested Aster has a separate profile. To change it again, repeat these steps with a different app.

Lumen checks your [app preferences](default-apps.md#missing-apps-or-changes) before saving. If the file is unsafe to update or changes while the chooser is open, you can still open the item once. Reopen the chooser to review the latest preferences.

## Removable devices

Under **Places → Devices**, click an available volume to mount and open it. Use the adjacent **Device actions** button to see which actions the system allows. **Unmount** releases one filesystem. **Eject** can affect a whole drive, so unmount other partitions first. Wait for completion before unplugging. If the device is busy, finish transfers, close open files and try again. Lumen never forces removal.

Device discovery and authorization depend on the installed GIO volume backend. If a device disappears, Lumen cancels affected file operations and redirects tabs on that volume to Home when available. Finished copies remain in place. Bookmarks survive reconnection.

When you open a folder through a symbolic link, Lumen keeps the address in your bookmarks and remembers the folder’s actual location for transfers. Copying a link itself still copies the link. If a device disconnects, Lumen drops its own pending Copy or Cut selection if it includes items on that device. Other clipboard contents stay in place.

## Set the preview width

Press **F4**, select one item and drag the divider on the left edge of the preview. The default is 314 logical pixels. Lumen remembers your chosen width across selections, tabs, hiding and showing the pane, and restarts. Long CSV rows and filenames wrap or scroll inside it. If the window becomes too small, Lumen temporarily limits the width and restores it when space returns.

Below 790 logical pixels, the window shows at most one side pane. Press **F4** for Preview or **F9** for Places. If both were open when you narrowed the window, Places takes priority. Use **F10** or keyboard shortcuts when toolbar buttons disappear.

Lumen saves view preferences, preview width and bookmarks in `$XDG_CONFIG_HOME/aster-desktop/lumen.json`. The default is `~/.config/aster-desktop/lumen.json`. Nested Aster uses its own profile.

![A long CSV row in a user-sized preview beside the file grid](media/lumen-wide-csv.png)

### What can be previewed

| Selection | Preview and limits |
| --- | --- |
| Folder | Counts of non-hidden files and folders from the first 512 entries |
| UTF-8 text, code or CSV | Selectable, read-only excerpt up to 32 KiB or 400 lines |
| Image or PDF | A still frame or the first PDF page, up to 64 MiB per input. The longest preview edge is 640 pixels or up to 2,048 in the larger view. |
| Video or audio | Poster or waveform. Press Play for up to the first two minutes. Video starts muted. Seeking requires a known duration. |
| Symbolic links, special files or items in Trash | Information only. Restore trashed items before opening them. |

For images and PDFs, click **Open larger preview** on the picture. Zoom with the wheel or **+** and **−**, drag to pan, press **0** to fit and **Esc** to close. Changing the selection or hiding Preview stops playback.

Text and folder previews work without external decoders. For richer previews run `scripts/doctor` to check optional helpers. Lumen looks in `/usr/bin` for the following programs.

| Helper | Purpose |
| --- | --- |
| `bwrap` | Isolates decoders with user namespaces, a private home, no network and a read-only handle to the selected file |
| `ffmpeg` and `ffprobe` | Image, video and audio support. The installed build needs the `fd:` input protocol and a suitable codec. FFmpeg input frames are capped at 24 megapixels. |
| `pdftoppm` | Draws the first PDF page using Poppler |
| `paplay` | Plays sound through a local PulseAudio or PipeWire Pulse service |

If isolation, a codec or a helper is missing, the affected preview may show file information and a message. Opening a file explicitly can follow links and hands regular files to installed apps. Executable files and `.desktop` launchers prompt for an application.

## Copy, move and recover files

1. Select items, then **Copy** or **Cut**. Open the destination and press **Ctrl+V** to paste in the current folder. To target a folder without opening it, right-click it and choose **Paste into folder**.
2. Drops from other apps can copy files. For a move, use Cut and Paste. Review the paths for a cut from another app or a move dragged between Lumen views. A changed Lumen cut item must be selected again.
3. If a name is taken, **Keep both** adds a number, **Skip** leaves that item alone and **Cancel** stops the batch. You can apply a choice to remaining conflicts. Each window runs one batch at a time. Cancelling leaves completed items in place. Check **Details** for individual problems.

Lumen accepts local file lists from KDE and GNOME, up to 16,384 entries and 4 MiB of list data. **Copy path** copies text. Plain file URI lists without a cut marker request a copy. Recursive copies preserve links themselves and refuse special files and mounted subtrees.

If two names inside a folder differ only in capitalization, a drive that treats them as the same name may reject the folder. Rename one of the items on the source before trying again. **Keep both** applies to a conflict at the destination, where numbering the top-level item can resolve it.

New names must fit in 255 bytes and omit slashes and control characters. Lumen keeps the original bytes of filenames outside UTF-8 for file operations. Renaming and bookmarking require UTF-8.

**Between volumes**, Lumen publishes the copy first, checks both sides and then attempts to move the original to recoverable Trash. It can report **copied only** and keep the original if something changed, metadata or hard links could not be preserved, the verification list grew too large, or Trash was unavailable. Check both locations before removing anything.

**Delete** asks to move the selection to Trash. If the volume lacks Trash support, the operation fails safely. Use **Open bin** in the tray to open Lumen directly, or choose **Places → Recycle bin** in Lumen. To restore a file, right-click an entry and choose **Restore**. This view covers the top level of your home Trash. Restore requires KDE’s `ktrash6`, valid original location metadata, an existing parent folder and an unused destination name. For other volumes or recovery issues, try Dolphin’s `trash:/` view.

## Keyboard reference

| Task | Shortcut |
| --- | --- |
| New tab or window in the current folder | **Ctrl+T** or **Ctrl+N** |
| Next or previous tab | **Ctrl+Tab** or **Ctrl+Shift+Tab** |
| Close tab or last window | **Ctrl+W** |
| Back or forward | **Alt+Left** or **Alt+Right**, mouse buttons 8 or 9 |
| Parent folder or Home | **Alt+Up** or **Backspace**, **Alt+Home** for Home |
| Enter location or search by name | **Ctrl+L** or **Ctrl+F** |
| Add or remove bookmark, show hidden files | **Ctrl+D**, **Ctrl+H** |
| Details or icons | **Ctrl+1** or **Ctrl+2** |
| Previous or next page | **Ctrl+Page Up** or **Ctrl+Page Down** |
| Preview or Places | **F4** or **F9** |
| Create folder or empty file | **Ctrl+Shift+N** or **Ctrl+Shift+F** |
| Select current page | **Ctrl+A** |
| Copy, cut or paste | **Ctrl+C**, **Ctrl+X** or **Ctrl+V** |
| Copy path | **Ctrl+Shift+C** |
| Rename, properties, move to Trash | **F2**, **Alt+Enter**, **Delete** |
| Refresh | **F5** or **Ctrl+R** |
| Dismiss location, search, notice or selection | **Esc** |
| Shortcuts or Lumen menu | **F1** or **F10** |

While a text field or text preview has focus, selection and clipboard keys act on text. Outside nested Aster, the older **Ctrl+Alt+N** shortcut also creates a file. Nested Aster reserves it for notifications. **Ctrl+Shift+F** and **F10 → New file** work in both modes.

## Platform reference

The chooser uses [GTK’s application chooser widget](https://docs.gtk.org/gtk3/class.AppChooserWidget.html), [GIO’s default-app API](https://docs.gtk.org/gio/method.AppInfo.set_as_default_for_type.html) and the [freedesktop.org MIME association rules](https://specifications.freedesktop.org/mime-apps/latest-single/). Device controls follow [GIO volume monitoring](https://docs.gtk.org/gio/class.VolumeMonitor.html), [mount](https://docs.gtk.org/gio/method.Volume.mount.html), [unmount](https://docs.gtk.org/gio/method.Mount.unmount_with_operation.html) and [drive eject](https://docs.gtk.org/gio/method.Drive.eject_with_operation.html).
