# Application indicators

Aster can show app-owned icons beside its built-in tray controls. Launch `./run --nested` or use a dedicated Aster login session, then open a tray-capable app **inside** that desktop. Enable its tray option if needed. The regular Plasma window leaves application indicators with Plasma. Apps already running on a different session bus keep using that bus.

Open **Aster Settings → Desktop → Taskbar & Dock → Items → App Tray Icons**. Hide individual icons, or turn off **Show App Icons** to hide the entire group and keep your selections. Apps continue running. Stable app IDs keep their choices across restarts. You can restore a hidden app marked **closed**. A **this session** choice lasts only for the current icon registration.

Aster shows up to three active icons directly. **More Application Indicators** lists the rest. A highlighted icon means an app needs attention. Idle items marked *Passive* stay hidden. When the last visible item disappears the strip takes no space.

| Interaction | Result |
| --- | --- |
| Hover | Show the app’s title and optional description |
| Click | Activate the app, or open its menu if the app declares a menu-only icon |
| Middle-click | Ask for the app’s secondary action |
| Right-click or keyboard menu key | Open the app menu |
| Mouse wheel over a directly visible icon | Send a scroll step to the app |
| Choose a submenu, then **Back** | Browse nested actions in the same popup |
| **Up** or **Down** | Move between available actions |
| **Home** or **End** | Focus the first or last available action |
| **Esc** or click outside | Dismiss the popup |

Aster sizes an app menu to its rows and the space beside the panel. A vertical scrollbar appears only when the menu would otherwise run off the screen. Submenus reuse the same popup. Apps that draw their own context menus control their own layout.

Apps decide which actions they support. Aster renders standard DBusMenu entries, separators, checkboxes, radio state and submenus. If an app exposes only a native context menu, Aster asks it to display one. Wayland provides no global cursor location for this call, so positioning depends on the application.

## If an icon is missing

Check that the app is on Aster’s session bus and exposes a KDE StatusNotifierItem. XEmbed-only icons and custom tray protocols are outside this implementation. Aster resolves installed theme names and accepts raw ARGB pixmaps. It ignores custom theme directories, filesystem paths, remote artwork and tooltip markup. Missing artwork gets a generic application icon.

Aster keeps at most 32 registered or pending items. Each item reply is limited to 4 MiB and 64 properties. The icon reader considers up to 32 resolutions with dimensions from 1 to 512 pixels per side. A menu request loads one level at a time, up to eight levels deep, with at most 128 rows and 512 KiB per reply. A malformed, oversized or unresponsive app can lose its icon or menu. The rest of the panel remains usable.

## Session boundaries and protocol

The strip uses the same session guard as Aster’s notification service. Before requesting a D-Bus name, it checks that the shell on that bus belongs to this process and that KWin is absent. It registers a host, joins an existing watcher if present and offers its own watcher otherwise. It never replaces a watcher, waits in its name queue or starts an app to resolve a missing service. Closing the panel releases its private connection.

The implementation follows the [freedesktop.org Status Notifier Item design and pixmap format](https://specifications.freedesktop.org/status-notifier-item/latest-single/) and KDE’s [watcher registration conventions](https://github.com/KDE/plasma-workspace/blob/master/statusnotifierwatcher/statusnotifierwatcher.cpp) and [item interface](https://github.com/KDE/kstatusnotifieritem/blob/master/src/org.kde.StatusNotifierItem.xml). KDE can [export an item on a separate connection](https://github.com/KDE/kstatusnotifieritem/blob/master/src/kstatusnotifieritemdbus_p.cpp). Aster’s watcher accepts that form after comparing process IDs. It binds actions to the verified unique owner and removes the icon when ownership changes.

Menu reads and user actions use KDE’s [DBusMenu interface](https://github.com/KDE/plasma-workspace/blob/master/libdbusmenuqt/com.canonical.dbusmenu.xml). See also the [D-Bus name ownership rules](https://dbus.freedesktop.org/doc/dbus-specification.html#bus-messages-request-name).

The isolated checks run against a temporary D-Bus daemon and fixture apps.

```sh
./dev cargo test --locked --bin aster-desktop indicators::
scripts/test-wayland app_indicators_
scripts/test-wayland --nested app_indicators_
```
