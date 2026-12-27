# Screenshots and screen sharing

Open **Aster Settings → Connections → Screen Sharing** or select the monitor icon in the tray and choose **Sharing** in an independent Aster login. Both the Plasma window and the nested Aster preview leave capture to your existing desktop. They never request access to its screens.

**Allow Aster capture tools this session** starts enabled at login. Turn it off to cancel a pending Aster request, end an active sharing test and disable Aster’s screenshot shortcut. This switch affects Aster only. Your browser, meeting app and recorder manage separate permissions.

## Take a screenshot

Press **Print** or choose **Take Screenshot**. In the system picker, choose the area or window and the destination. Cancel there to dismiss the request. Aster requires version 2 or later of the [Screenshot portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) and always requests interactive mode. The backend controls the actual picker and output.

The [COSMIC screenshot backend](https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/src/screenshot.rs) can also copy the image to the clipboard when saving a file. Pause [clipboard history](tray.md#clipboard) before capturing sensitive material. Aster leaves the returned URI unopened. The capture controls never send images, filenames or sharing data to an AI model or MCP.

## Test a screen or window

1. Select **Test Sharing**. The page shows which source types the portal advertises. Choose one screen or window in the picker, or cancel.
2. When **Sharing test active** appears, Aster has received a stream description and opened its private PipeWire connection. Aster never subscribes to media, reads frames or records a file. This checks the connection. It cannot verify image quality or the receiving app.
3. Select **Stop Test** or leave the page to close it. Starting from the keyboard moves focus to **Cancel**, which becomes **Stop Test** while active. The test ends automatically after about 30 seconds. Aster requests no saved access and stores no restore token. The [ScreenCast portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) defines source selection and session persistence.

For a real call or presentation, use **Share** in the receiving app and check the source in its picker. **End sharing in that app**. Aster cannot enumerate or revoke another client’s sessions. Remove any remembered permission in the app that owns it. The test never requests keyboard or pointer control.

After the compositor confirms a screen lock, Aster’s lock service asks the shell to cancel its pending chooser or end its sharing test. This is a best-effort message on the user bus. The lock remains effective even if the message fails. Shell shutdown also closes Aster’s own requests. Neither action deletes a completed screenshot, clears the clipboard, changes the session switch or stops other apps’ streams.

## Troubleshooting and verification

- On each new portal connection Aster first registers `io.asterdesktop.Shell` with the [host Registry](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.host.portal.Registry.html). The [COSMIC chooser](https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/src/screencast_dialog.rs#L49-L84) looks up the display name from that desktop entry. Registration supplies a label and grants no access. If the portal rejects it, Aster stops before asking for capture. Check that `/usr/share/applications/io.asterdesktop.Shell.desktop` is installed, then refresh.
- Older portals without the Registry may show **Unknown Application**. Aster warns in Settings and still requests an interactive picker. Cancel any prompt you did not initiate or cannot identify.
- **Refresh** reads interface versions and available sources. It starts no capture. Aster permits one capture request at a time and cancels a chooser after 90 seconds. Closing the [request](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html) dismisses a pending interaction. Closing the [session](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Session.html) releases the test’s access.
- If tools are missing, check the session’s D-Bus service, `xdg-desktop-portal`, `xdg-desktop-portal-cosmic` and the PipeWire user service. The [Aster portal profile](../packaging/session/aster-portals.conf) selects COSMIC for Access, Screenshot and ScreenCast and disables RemoteDesktop. A user-specific [portal configuration](https://flatpak.github.io/xdg-desktop-portal/docs/portals.conf.html) can override the packaged defaults.
- After a portal restart or transport failure, refresh and start a new request. Aster never reconnects an old stream automatically.

```sh
./dev cargo test --locked --bin aster-desktop portals::protocol::tests
scripts/test-wayland portal_controls
scripts/test-wayland --nested portal_controls
```

The private Wayland tests exercise the real GTK controls on a disposable D-Bus daemon with a simulated portal and a socket pair. They check per-connection registration, rejection and legacy fallback, cancellation, mismatched and late replies, timeouts, disconnects, compact layout and closing the transport. Verifying a real chooser and hardware capture requires an independent Aster login.
