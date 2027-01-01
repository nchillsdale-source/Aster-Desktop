# How Aster’s window and gaming controls work

A useful test for these controls is an ultrawide desktop with a game in the middle, a browser on the left and chat on the right. You can arrange the windows, reduce interruptions and keep an eye on a download without giving up your mouse or keyboard to another app.

To try this on two screens, [choose a wallpaper for each display](wallpapers.md#choose-a-display) and put the [taskbar](taskbar.md) on your preferred [primary desktop](displays.md#change-the-layout). Set window switching to **Off** under **Desktop Effects → Switching** if you prefer an immediate, static [Alt+Tab indicator](overview.md). [Gaming Mode](gaming.md) pauses switching animations and glass blur automatically while active.

## Arrange windows

| Feature | Where the idea comes from | How to use it in Aster |
| --- | --- | --- |
| [Custom Snap Zones](windows.md#snap-zones) | Plasma lets you edit a tiling layout and hold Shift to place a window. PowerToys offers a freeform canvas. Windows uses a keyboard shortcut to bring up layouts. [KDE Plasma](https://kde.org/announcements/plasma/5/5.27.0/), [FancyZones](https://learn.microsoft.com/en-us/windows/powertoys/fancyzones), [Windows Snap](https://support.microsoft.com/en-us/windows/experience/snap-your-windows) | Press **Super+Z**. Start with **Wide Center** for a 25 / 50 / 25 split. Draw a layout or enter the exact percentages. Hold **Shift** while dragging, or use **Super+Alt+1–9**. |
| [Window Groups](windows.md#window-tools) | Windows makes it easy to return to a snapped set. Stage Manager lets you group apps deliberately. [Windows Snap groups](https://support.microsoft.com/en-us/windows/experience/snap-your-windows), [macOS Stage Manager](https://support.apple.com/guide/mac-help/mchl534ba392/mac) | In **Super+Alt+W**, group windows you want to move, minimize or restore together. You can use the browser and chat separately even if both are snapped. |
| [Window tabs](windows.md#window-tools) | COSMIC can stack windows into a tabbed frame. [System76 shortcuts](https://system76.com/support/pop-cosmic-keyboard-shortcuts) | Choose **Add as Tab** when two apps should share the same space. Use **Super+Alt+Left/Right** to switch. Separate a tab to recover its own placement. |
| [Always on Top](windows.md#window-tools) | PowerToys has a pin shortcut. KWin provides stacking and opacity controls. [PowerToys Always On Top](https://learn.microsoft.com/en-us/windows/powertoys/always-on-top), [KWin attributes](https://docs.kde.org/stable_kf6/en/kwin/kcontrol/windowspecific/attributes.html) | **Super+Ctrl+T** pins or releases the current window. Use **Window Tools** for opacity. App dialogs remain accessible. Fullscreen apps and the lock screen take priority. |
| [Desktop Undo](windows.md#window-tools) | macOS can return a tiled window to its prior size. [Apple’s tiling shortcuts](https://support.apple.com/en-euro/guide/mac-help/mchl9674d0b0/27/mac/27) | **Super+Ctrl+Z** steps through recent moves, resizes and snaps. Moving a group takes one undo. Ordinary **Ctrl+Z** still goes to your app. Closing a document stays outside this history. |

## See another window without switching to it

- **[Live Window Previews](taskbar.md#window-controls-in-aster)** use the task button as a place to see the open windows for one app, as in Plasma. [KDE Task Manager previews](https://kde.org/announcements/plasma/5/5.22.0/)
  Switch them on in **Taskbar & Dock → Behavior**. Hover or use keyboard focus. Aster shows up to three thumbnails and honors Reduce Motion. Previews start off so a private window cannot appear unexpectedly.
- **[Picture-in-Picture](portals.md#picture-in-picture)** uses the read-only approach from the PowerToys thumbnail tool. [Crop and Lock](https://learn.microsoft.com/en-us/windows/powertoys/crop-and-lock)
  In **Print Screen → PiP**, choose a window crop for a progress bar that should stay visible while its app is covered. Choose a display area to follow a fixed spot on screen. Moving a different window into that spot changes what you see. **P** pauses the focused view. Locking the desktop ends the capture.

## Play and adjust audio

- **[Gaming Mode](gaming.md#playing-without-interruptions)** borrows the option to reduce interruptions when a fullscreen app is focused. [Plasma notifications](https://docs.kde.org/stable_kf6/en/plasma-workspace/kcontrol/notifications/index.html), [Windows Do Not Disturb](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows)
  Use **Super+Shift+G** for a windowed game. Automatic mode also applies to fullscreen video. Aster pauses wallpaper animation and periodic widget updates, keeps notifications in the inbox and preserves the Do Not Disturb preference.
- **[Performance Overlay](gaming.md#reading-the-overlay)** adapts the selectable placement and compact metrics of a common gaming overlay. [MangoHud](https://github.com/flightlessmango/MangoHud)
  **Super+Shift+O** works independently of Gaming Mode. Aster measures how often the display presents frames. Other windows and cursor movement can affect that value. Use a game’s own counter to measure its internal rendering rate.
- **[App Mixer](devices.md#app-mixer)** takes the per-app sliders found in GNOME and Plasma and adds a direct route to the output selector from the tray. [GNOME volume controls](https://help.gnome.org/gnome-help/sound-volume.html), [Plasma Audio Volume](https://docs.kde.org/trunk_kf6/en/plasma-pa/kcontrol/plasma-pa/index.html), [Windows app output selection](https://support.microsoft.com/en-us/windows/hardware/audio/fix-app-audio-not-working-while-system-sounds-work-in-windows)
  Play something in each app. Open **Sound → App Mixer** to reduce the game volume, mute a browser or send current chat audio to a headset. This leaves the system output choice alone.
