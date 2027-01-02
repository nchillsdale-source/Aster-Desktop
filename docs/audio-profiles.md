# Audio Profiles

Press **Ctrl+Alt+U** or open **Settings → Devices → Audio Profiles**. You can also search Settings for **remember app volume** or **headphones reconnect**.

## Remember an app

1. Start playback in the app. If it is missing from **App Playback**, choose **Refresh audio profiles**.
2. Choose the app and check its current volume and output below the name.
3. Pick a **Preferred output**. Choose **Volume only** to leave routing up to the app and the sound service.
4. Adjust **App volume** between 0 and 100%. Select **Save & Apply** to use those settings now and for future streams. **Save Profile** stores them for later when automatic restore is paused, the app is closed or the output is unavailable.

You can use **Tab** and **Shift+Tab** to move between controls, the arrow keys to select an item or set the volume, **Space** to toggle automatic restore and **Enter** to activate a button. A volume change stays a draft until you save. Selecting a different app discards the draft.

## What happens during playback

Only apps you save get profiles. Aster can restore each new playback stream, including another tab in the same browser. Applying a profile sets all selected channels to one level. It leaves mute, microphones and the system default output alone.

After a restore, you can adjust the current stream in [Sound → App Mixer](devices.md#app-mixer). The change lasts until a new stream opens, the saved output reconnects or you apply the profile again. **Apply Now** applies the saved choices once, even with automatic restore paused.

If headphones disconnect, the sound service can play through another device. Aster waits for the saved output and its original port before restoring either setting. Playback can briefly start on the system output before Aster sees a new stream. **Mute or pause the app before disconnecting headphones if others should not hear it.**

## Pause, edit or remove a profile

- Clear **Restore saved profiles automatically** to pause all automatic changes. Turning it back on also applies saved profiles to active players.
- Select an app marked **Saved** to edit it, even after the app closes. You can save up to 64 profiles.
- Choose **Forget…** and then **Forget Profile** to remove one. **Cancel** is focused first. Press **Escape** to return without removing it. Forgetting a profile leaves current playback unchanged.

## Compatibility and privacy

Use a regular Aster login with a local PulseAudio or PipeWire Pulse service and a JSON-capable `pactl`. Preview and recovery sessions leave profiles inactive. Outputs that link an app’s volume to hardware volume are excluded. If a change cannot be verified, refresh and check the app, level and output before trying **Apply Now**.

Aster matches the application ID and executable name when available. Without an ID it requires the same executable and application name. Apps without a stable identity can still use the App Mixer. Output matching uses the exact device name and active port supplied by the sound service. If a device changes its identity, choose it again and save the updated profile.

The local file `~/.config/aster-desktop/audio-profiles.json` stores the automatic restore preference, selected app and device names and identifiers, and levels. Aster keeps no playback history, track titles or recordings. Closing the page stops its listener unless automatic restore is enabled for a saved app.

If the saved list is replaced, removed or becomes unreadable while Aster is running, automatic changes pause. Check the [private file permissions](releases.md#private-settings-after-an-upgrade), sign back in and review the profiles before relying on automatic restore.
