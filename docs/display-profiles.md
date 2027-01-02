# Display Profiles

Press **Ctrl+Alt+D** in an Aster login to open **Settings → Devices → Display Profiles**. You can also search Settings for **display profiles** or open the link in the **Desktop** section of [Displays](displays.md).

A profile saves one complete monitor setup under a name you choose. You might keep a wide desktop with a portrait second screen for *Productivity*, a high refresh rate with Adaptive Sync for *Gaming* and dimmer HDR settings for *Movie Night*.

## Save a setup

1. Choose **Edit Displays** to [arrange and adjust your screens](displays.md#change-the-layout). Select **Apply**, check each display and choose **Keep Changes**.
2. Open **Display Profiles**. Check **Current setup** and choose **Save As…**.
3. Enter a unique name of up to 48 characters. Review the numbered diagram and the settings for each connector. Press **Enter** or select **Save**. Use **Esc** to cancel.

Aster saves the settings currently in use. Finish or reset pending edits in Displays first. You can keep up to 24 profiles, each with up to 16 connected monitors.

## Compare and switch

Choose a name under **Saved profiles**. Use the arrow keys to browse the list and **Tab** to move between controls. With the scroll area focused, press **Page Up** or **Page Down** to read a long comparison or review. The summary, diagram and **What will change** section update as you browse. Your monitors stay as they are until you choose **Try Profile**.

Check every screen during the preview. **Revert** has keyboard focus first. Press **Tab** to reach **Keep Changes** and confirm within 15 seconds. Press **Esc**, close the dialog or let the timer expire to return to the previous setup. If the screen goes black, wait for the timer. A separate helper handles [recovery](displays.md#recovery-and-limits) even if Settings stops responding.

If the setup already matches, Aster says so and disables **Try Profile**. Profiles never switch automatically at sign-in or when a display connects.

## Organize saved setups

- **Rename…** changes only the name.
- **Update…** shows the saved setup and your current settings. Choose **Update Profile** to replace the saved values and keep the name.
- **Delete…** asks you to confirm removal. Your current display settings stay in place.

Press **Esc** to back out of any of these reviews. **Refresh** reads the monitors and saved profiles again.

Presentation Mode hides this page and cancels any live trial. If you were typing a name, return to the same page after presenting. Choose **Save As…** or **Rename…** on the same profile to resume typing. Check the refreshed setup before saving. The draft name stays in memory only for that page.

## What each profile remembers

| Setting | Saved values |
| --- | --- |
| Layout | Connected displays, enabled state, position, rotation, resolution, exact refresh rate and fractional scale |
| Picture | Software brightness, SDR color profile, imported ICC calibration, HDR10, SDR white, peak brightness, color intensity and color accuracy where supported |
| Motion | Adaptive Sync and tearing preferences where supported |
| Legacy apps | X11 scaling policy where available |

Disabled displays retain their place in the list. Their inactive modes and picture settings are omitted. Primary Desktop, per-screen wallpapers, window placement and hardware backlight brightness remain separate preferences.

The selection follows the connector, make and model reported by the compositor. Reconnect the same screens to the same ports. Identical monitors can look the same to Aster, especially when the make or model is missing. Check the comparison and the live trial after a cable change. Aster does not store monitor serial numbers.

If a display is missing, an extra screen is attached or a required mode or picture setting is unavailable, **Try Profile** stays disabled. A disabled monitor may need to be enabled and confirmed in **Displays** first. If a newly enabled screen reports a different Adaptive Sync policy during the trial, Aster attempts to restore the previous setup. Recheck the setup before updating a profile. Disconnecting a display during a preview, a driver failure or a later change by another application can limit recovery.

## Storage and previews

Profiles are local to your Aster configuration. The default file is `~/.config/aster-desktop/display-profiles.json` under the standard XDG configuration directory. It holds the compact [ICC transform](displays.md#color-and-brightness) and its label. The original file and its path are unnecessary for replay. Keep the source if you want to import it again.

The Plasma and nested previews show a read-only explanation. Use a dedicated Aster login for saving and trying setups. If the saved list is unreadable after a manual copy, check the [private file permissions](releases.md#private-settings-after-an-upgrade) before reopening the page.
