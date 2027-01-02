# Screenshots, recording and screen sharing

Press **Print Screen** in an Aster login to open **Aster Studio**. You can also open **Settings → Connections → Screen Sharing** and choose **Screenshot**, **Record Video** or **Picture-in-Picture**. The Plasma window and nested preview leave capture to your existing desktop.

## Choose what to capture

![Screen Capture offers Screenshot, Record Video and PiP. Screenshot is selected with Screen, Area and Window options.](media/screen-capture.png)

1. Choose **Screenshot** or **Record Video**. Opening the chooser lists available screens and windows. Capture starts only after you confirm a source.
2. Select **Screen** for one display, **Area** for a rectangle on a display, or **Window** for one app window. Check the name below the buttons, especially if several displays are connected. Use **Refresh Sources** if a window just opened.
3. Set **Include pointer** and the delay for this capture. For **Screen** or **Window**, choose **Take Screenshot** or **Start Recording**. The chooser disappears before capture.
4. For **Area**, choose **Select Area**. Drag across the frozen image in either direction. Use the arrow keys to move the selection, **Shift+arrows** to resize it, or **Ctrl+A** to select the whole display. **Enter** accepts the rectangle and **Esc** goes back. **Review** uses the selected pixels from the frozen image. **Start Recording** records live activity inside that rectangle.

## Take a screenshot

Use [Highlight, Redact and Extract Text](studio-images.md) in the review. Apply redactions before copying, saving or reading text. A highlight leaves the words readable. A redaction replaces the covered pixels in the copy.
[See a screenshot with a white arrow and an orange rectangle](media/screenshot-markup.png)

Aster opens the image for review in memory. **Nothing is saved or copied until you choose an action.** To annotate, choose **Draw** and select **Freehand**, **Arrow** or **Rectangle**. Pick a preset or enter a hex color, set a line width and drag on the image. **Ctrl+Z** undoes the last change. You can also [crop, rotate or flip](lumen.md#edit-an-image) the picture.

- **Copy** (**Ctrl+C**) puts the edited image on the clipboard as PNG. Pause [clipboard history](tray.md#clipboard) first if the image contains private information.
- **Save As…** (**Ctrl+S**) suggests a timestamped PNG in **Pictures → Screenshots**. Choose a different folder or give the file a new name. Use PNG for sharp text or a JPEG extension for an opaque image. Changing the zoom never changes the saved pixel dimensions.
- Close the review to discard the image. Confirm if you have unsaved changes.

## Record a video

[Watch a 20-second recording of Lumen](media/lumen-screen-capture.webm) · [Timed descriptions](media/lumen-screen-capture.vtt)

Press **Print Screen → Record Video** to adjust the next clip. Set your usual choices under **Settings → Connections → Screen Sharing**. Searching Settings for **recording quality** takes you there.

![The Record Video tab shows Balanced quality, 100% scale and 30 fps. The predicted output size appears above Start Recording.](media/recording-quality.png)

| Control | How to choose |
| --- | --- |
| **Quality** | Start with **Balanced**. Choose **High detail** for small text and fine lines or **Smaller file** to save space. |
| **Scale** | **100%** keeps the original dimensions. On a 3440 × 1440 display, **75%** saves 2580 × 1080 and **50%** saves 1720 × 720. For an area or window the scale applies to the selected pixels. |
| **Frame rate** | **30 fps** is the default. Try **60 fps** for fast scrolling or choose **24** or **15 fps** for slower activity. This is a limit. The recorder skips unchanged frames, and busy systems may capture fewer frames. |

For a full screen, check the output dimensions above **Start Recording**. For an area, drag the rectangle to see the selected size and the scaled size. Changing scale leaves your display resolution alone.

The Taskbar or Dock shows a timer and a stop button while recording. If the panel is hidden, move to its edge or press **Print Screen** again to stop. Wait for the saved message before logging out. The default is a silent **WebM** in **Videos → Screencasts**. The default encoder uses FFmpeg with VP8. Open [Audio & Replay](studio-recording.md) for the microphone, desktop sound, hardware encoders and instant replay. Desktop audio includes other apps even when you select one window. Hardware H.264 recordings use **MKV**. A replay stays in memory until you choose **Save Replay** or **Discard**.

To cut a recording down to one action, open [Trim or Export GIF](studio-clips.md), set the start and end, then export a copy to **Videos → Clips**.

A recording follows the selected source. If a window closes or the captured dimensions change, Aster tries to finish an ordinary recording and discards a replay.

Locking Aster ends live capture sessions, including existing window, screen and cursor streams. Unlock the desktop and explicitly start a new share or view to use it again.

## Picture-in-Picture

Press **Print Screen → PiP** to keep a small, read-only view above your other windows. Choose the source carefully.

- **Window** follows one app even when another window covers it. Select an app and choose **Float Window**. To see just part of it, check **Select part of this window**, choose **Select Area**, draw the rectangle and choose **Float Area**. If the window changes size, choose a new crop.
- **Area** follows a fixed part of a display. Anything that appears there, including notifications, can appear in the floating view. Choose **Select Area**, drag a rectangle and choose **Float Area**. Leave room for the view beside the selection to avoid a repeating image. For a large source with little room beside it, use **Window** instead.

Drag the view to move it. When focused, use the arrow keys to move it, **Ctrl+arrows** for larger steps, **+** or **−** to resize, **P** to pause or resume, and **Esc** to close. If the view stops at the edge of a selected display area, press the arrow again to move across it when there’s room. **Print Screen** closes it from any app. No file or clipboard entry is created. Closing the view, locking the desktop or disabling capture ends the session.

## Settings and privacy

Under **Screen Sharing**, set **Capture Delay** to none, 3, 5 or 10 seconds. Pointer defaults are separate for screenshots (off) and video (on). Your saved [recording settings](#record-a-video) apply when you next open Screen Capture. Changes in the chooser apply to that capture only. Choose a frame rate limit of 15, 24, 30 or 60 fps.

**Allow Aster capture tools this session** starts enabled at login. Turn it off to cancel a pending capture, close the screenshot review, stop a recording, close Picture-in-Picture, clear live window previews or end a sharing test. You can still [trim a saved clip or export a GIF](studio-clips.md) with capture off. The switch affects Aster only. Your browser and meeting apps manage their own permissions. Aster's capture controls never send images, filenames or sharing data to an AI model or MCP.

When capture is allowed, [3D Carousel](carousel.md#choose-what-the-carousel-shows) shows live windows by default. Turn off **Desktop → Effects → Alt+Tab switcher → Live window previews** to use app icons. [Taskbar previews](taskbar.md) start off and have a separate switch under **Taskbar & Dock → Behavior**.

**System Screenshot Picker → Open Picker** uses the interactive [Screenshot portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html), version 2 or later. This separate option skips the Aster editor. The [COSMIC picker](https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/src/screenshot.rs) can save a file and copy to the clipboard immediately. Aster leaves the returned URI unopened.

## Test a screen or window

1. Select **Test Sharing**. The page shows which source types the portal advertises. Choose one screen or window in the picker, or cancel.
2. When **Sharing test active** appears, Aster has received a stream description and opened its private PipeWire connection. The sharing test never subscribes to media, reads frames or records a file. This checks the connection. It cannot verify image quality or the receiving app.
3. Select **Stop Test** or leave the page to close it. Starting from the keyboard moves focus to **Cancel**, which becomes **Stop Test** while active. The test ends automatically after about 30 seconds. Aster requests no saved access and stores no restore token. The [ScreenCast portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) defines source selection and session persistence.

For a real call or presentation, use **Share** in the receiving app and check the source in its picker. **End sharing in that app**. Aster cannot enumerate or revoke another client’s sessions. Remove any remembered permission in the app that owns it. The test never requests keyboard or pointer control.

After the compositor confirms a screen lock, Aster’s lock service asks the shell to close its chooser and unsaved review, stop recording, discard replay, close the clip editor and end the sharing test. The shell also watches for a lock notification from the system login manager for this session. Both notifications are best effort. The lock remains effective if a message fails. Discard a sensitive replay before locking to make sure it is gone. Shell shutdown also closes Aster’s own requests. Neither action deletes a saved screenshot or video, clears the clipboard, changes the session switch or stops other apps’ streams.

## Troubleshooting and verification

- On each new portal connection Aster first registers `io.asterdesktop.Shell` with the [host Registry](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.host.portal.Registry.html). The [COSMIC chooser](https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/src/screencast_dialog.rs#L49-L84) looks up the display name from that desktop entry. Registration supplies a label and grants no access. If the portal rejects it, Aster stops before asking for capture. Check that `/usr/share/applications/io.asterdesktop.Shell.desktop` is installed, then refresh.
- Older portals without the Registry may show **Unknown Application**. Aster warns in Settings and still requests an interactive picker. Cancel any prompt you did not initiate or cannot identify.
- **Refresh** reads interface versions and available sources. It starts no capture. Aster permits one capture request at a time and cancels a pending portal picker after 90 seconds. Closing the [request](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html) dismisses a pending interaction. Closing the [session](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Session.html) releases the test’s access.
- If the system picker or sharing test is missing, check the session’s D-Bus service, `xdg-desktop-portal`, `xdg-desktop-portal-cosmic` and the PipeWire user service. The [Aster portal profile](../packaging/session/aster-portals.conf) selects COSMIC for Access, Screenshot and ScreenCast and disables RemoteDesktop. A user-specific [portal configuration](https://flatpak.github.io/xdg-desktop-portal/docs/portals.conf.html) can override the packaged defaults.
- After a portal restart or transport failure, refresh and start a new request. Aster never reconnects an old stream automatically.

```sh
./dev cargo test --locked --bin aster-desktop portals::protocol::tests
scripts/test-wayland portal_controls
scripts/test-wayland --nested portal_controls
```

The private Wayland tests exercise the real GTK controls on a disposable D-Bus daemon with a simulated portal and a socket pair. They check per-connection registration, rejection and legacy fallback, cancellation, mismatched and late replies, timeouts, disconnects, compact layout and closing the transport. The native recorder and markup checks use a [separate Aster session](verification.md#screen-capture-lumen-and-display-controls).
