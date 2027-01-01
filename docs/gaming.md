# Gaming Mode and Performance Overlay

Find both controls in **Settings → System → Gaming**. Search for “Gaming Mode”, “FPS HUD” or “Performance Overlay”. The keyboard shortcuts are global in an Aster session. A host desktop can reserve these keys in the windowed preview.

| Action | Shortcut | What changes |
| --- | --- | --- |
| Toggle Gaming Mode | **Super+Shift+G** | Pauses animated wallpaper, clocks and system readings. Visible [focus timers](widgets.md#focus-timer) keep running. Notification banners and calendar sounds stay quiet. |
| Toggle Performance Overlay | **Super+Shift+O** | Shows or hides a compact readout on the panel display. Your app keeps keyboard and mouse input. |

## Playing without interruptions

Turn on Gaming Mode manually for windowed or borderless games. The optional **Turn on for fullscreen apps** setting activates it while any fullscreen app has focus, including a video player. Focus a regular window or close the game to release the automatic session. Turning it off by shortcut overrides the current fullscreen trigger until focus changes. A manually enabled session stays on until you turn it off or sign out.

New notifications remain in the inbox. **Do Not Disturb** is independently editable throughout a game. Any changes to that preference still apply afterwards. Aster also keeps the wallpaper’s own pause preference and **Reduce Motion** setting. Project writes, reminders, lock timers and user tasks keep running. Gaming Mode leaves XWayland, graphics drivers and refresh settings alone.

### When the desktop looks different

Gaming Mode temporarily suspends [background blur](appearance.md#how-the-controls-interact), pauses automatic [wallpaper lighting and weather](wallpapers.md#follow-the-day) and skips workspace and Alt+Tab transitions. Turn it off to see your saved effects again. If motion stays off, check **Settings → Input & Access → Accessibility → Reduce Motion**. Turn off just the [switching effects](windows.md#desktop-effects) to keep a static indicator during regular use.

## Reading the overlay

Choose a corner in **Gaming**. Use **Frame timing only** to shrink the readout and skip the CPU and GPU sensor worker. Timing updates about once a second. Resource readings update about every two seconds. The overlay stores no history and can run alongside a [System Monitor check](system-diagnostics.md).

- **Display FPS** counts submitted frames that reached presentation on the output carrying the Aster panel. The idle desktop may present very few frames. Changes in other windows, the pointer or the overlay can also cause a presentation. This number may differ from FPS reported by a game.
- **Avg frame** and **Longest frame** show the average and longest measured gaps between consecutive presentations. A gap that starts during the previous sample is counted when the next frame appears. An occasional long gap can reveal uneven pacing.
- **CPU** and **GPU** show load and available temperature readings. **VRAM** shows used and total dedicated video memory in GiB. On machines with multiple GPUs, the overlay identifies the busiest reporting device and keeps readings for that card together.
- A dash indicates a missing or warming-up reading. Display timing requires Aster on a physical output with presentation feedback. A nested preview can still show resource usage.

Manual switches reset on sign-out. Aster hides the overlay during its own screen capture and sharing tests and turns it off at lock. External screen sharing or recording software may see the overlay, so use the shortcut to hide it before sharing if needed.

## Design references

The fullscreen trigger follows [KDE Plasma’s notification settings](https://docs.kde.org/stable_kf6/en/plasma-workspace/kcontrol/notifications/index.html) and [Windows automatic Do Not Disturb conditions](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows). Compact and detailed views, selectable corners and the independent shortcut draw on [MangoHud’s controls](https://github.com/flightlessmango/MangoHud). Aster measures display presentation in the compositor and needs no per-game setup for this overlay.
