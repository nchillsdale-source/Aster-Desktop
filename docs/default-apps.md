# Default apps

Open **Aster Settings** with **Ctrl+Alt+S**, then select **Apps & Tools → Default Apps**. These settings affect other apps sharing your XDG profile. A window on Plasma and an Aster login normally share your account’s preferences. The nested Aster preview uses its own profile in `aster-desktop/nested`.

1. Click **Choose** next to a role. **Varies by format** means some types have different defaults. The next view shows each type separately.
2. Check the app name, desktop ID and supported formats. Click **Review**. Only types that would change appear.
3. Check the types to change. HTTP and HTTPS start checked when available. Clear either to keep its current browser. Single-type roles start checked. For media, explicitly select each format.
4. Click **Set Default** or **Cancel**. Aster verifies each save and shows the current defaults. To switch back, choose the previous app again.

For example, to open PNGs in a different viewer while keeping your current JPEG viewer, choose **Image Viewer**, review an app and check only **PNG**. Settings never launches a sample or opens your files. For one file, use [Lumen’s Open with → Open once](lumen.md#choose-an-app).

## Exact scope

| Role | Types offered for review |
| --- | --- |
| Web browser | `x-scheme-handler/http`, `x-scheme-handler/https` |
| Email | `x-scheme-handler/mailto` |
| File manager | `inode/directory` |
| Text editor | `text/plain` |
| PDF viewer | `application/pdf` |
| Image viewer | `image/jpeg`, `image/png`, `image/webp` |
| Audio player | `audio/mpeg`, `audio/flac`, `audio/x-wav` |
| Video player | `video/mp4`, `video/webm`, `video/x-matroska` |

Choosing a browser leaves saved HTML associations alone. Changing folders affects external requests to open a directory. Opening a folder inside Lumen still navigates within that window.

## Show in folder

When Lumen is the default **File Manager** in an Aster login, **Show in folder** in Brave and other apps opens the containing folder and selects the download. You can use the same command with Lumen closed. To change the handler, look for **Show in folder** in Settings and review **File Manager**.

Try it with a completed download. In Brave, open Downloads with **Ctrl+J**, then choose **Show in folder**. Aster opens the containing directory and highlights the item. If the requested file is hidden, Lumen can select it without revealing unrelated hidden files.

Apps send this request through a shared service called `org.freedesktop.FileManager1`. Aster releases it when another file manager becomes the default or you sign out. If another file manager already holds the service, it can keep handling requests until it exits. Running the Aster preview or opening Lumen on another desktop leaves that desktop’s service alone.

## Missing apps or changes

- Click **Refresh** after installing an app or changing preferences elsewhere. Aster uses [GIO’s recommended handlers](https://docs.gtk.org/gio/type_func.AppInfo.get_recommended_for_type.html) and checks for a visible, installed desktop entry that declares the type and accepts the correct file or URI argument. Hidden entries and arbitrary commands are excluded. An installed `io.asterdesktop.Lumen.desktop` is also eligible before the MIME cache refreshes.
- Aster checks the app registration, selected defaults and profile again on confirmation. If one changed, review again. To protect existing settings it declines to update a symlink, an unreadable or read-only file, a file over 1 MiB, or an invalid or unrecognized nonempty `$XDG_CONFIG_HOME/mimeapps.list` (usually `~/.config/mimeapps.list`).
- [GIO sets one type at a time](https://docs.gtk.org/gio/method.AppInfo.set_as_default_for_type.html). If a save or verification fails, earlier changes can remain. Check the result and use **Refresh**. Aster reads back [file defaults](https://docs.gtk.org/gio/type_func.AppInfo.get_default_for_type.html) and [URI defaults](https://docs.gtk.org/gio/type_func.AppInfo.get_default_for_uri_scheme.html). Desktop-specific preferences may take priority under the [freedesktop search order](https://specifications.freedesktop.org/mime-apps/latest/file.html).

## Private verification

Run `./dev cargo test --locked --bin aster-desktop default_apps::catalog` for local validation. `scripts/test-wayland default_apps_` and `scripts/test-wayland --nested default_apps_` use disposable XDG profiles with synthetic apps, real GIO reads and writes, and a marker that detects accidental launches. They exercise all roles, compact sizing, mixed defaults, cancellation, unavailable apps, stale reviews and preservation of unrelated entries.
