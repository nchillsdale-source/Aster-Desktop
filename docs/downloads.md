# Browser downloads in Lumen

Use the **Browser** tab in [Transfer Manager](transfers.md) to follow downloads from connected browsers. Press **Super+Shift+J** on the Aster desktop or **Ctrl+J** in [Lumen](lumen.md), then press **Ctrl+2**. **Ctrl+1** returns to local file transfers. **Ctrl+Tab** switches tabs.

Sharing starts off. Aster never loads an extension for you, changes the browser's download folder or asks for your website sign-in.

## Connect a browser

1. Open **Settings → Apps & Tools → Transfer Manager**. Searching for **Brave downloads** or **Brave Origin** selects that edition. **Browser downloads** keeps your existing selection. You can also expand **Browser setup** in Transfer Manager.
2. Enable **Allow connected browsers to share downloads**.
3. Check the selected browser. Choose **Prepare extension** to create a versioned folder in your Aster profile and register a local connection. If the numbered steps are already visible, the files are ready.
4. Choose **Copy address** and paste it into the selected browser’s address bar. Follow the instructions below, then use **Copy path** in Aster and paste it into the browser’s file chooser.
5. Approve **Lumen Downloads** only if you want it to manage downloads and communicate with Aster on this computer.

| Browser | Load the local extension |
| --- | --- |
| Brave | Open `brave://extensions`, enable **Developer mode**, choose **Load unpacked** and select the prepared folder. |
| Brave Origin | Select **Brave Origin** in Aster, then follow the Brave steps using its own folder. |
| Chromium or Google Chrome | Open `chrome://extensions`, enable **Developer mode**, choose **Load unpacked** and select that browser's folder. |
| Firefox | Visit `about:debugging#/runtime/this-firefox`. Choose **Load Temporary Add-on** and select the prepared `manifest.json` file. Repeat after restarting Firefox. |

These instructions target native Linux browsers with the standard profile locations. Managed browsers and sandboxed packages can restrict unpacked extensions or native messaging. Lumen Downloads is a local development extension. It is not listed in a browser store.

Open **Browser** and check for **Connected** and the browser name. Each connected profile has its own controls. If several use one browser, Lumen numbers the connections. These numbers can change when a browser disconnects.

## Manage a download

Start the download in your browser. If it asks where to save, choose a destination there. Lumen shows the filename and bytes transferred. It adds a percentage and an estimated time when enough information is available.

| Control | Result |
| --- | --- |
| **Pause** | Ask the browser to pause an active download. |
| **Resume** | Continue a paused or interrupted item when the browser supports it. |
| **Cancel download** | Review the filename, then choose **Keep download** or **Confirm cancellation**. Escape returns to the row. The browser may delete an unfinished file on cancellation. |
| **Show in folder** | Ask the browser to locate a completed file in the file manager. |
| **Dismiss** | Hide the result in Lumen for the current connection. This keeps the file and browser history. |
| **Check in browser** | Return to the browser for its security decision. Lumen cannot bypass a warning. |

Browser downloads use the browser's network connection, rate controls, safety checks and retry policy. Lumen's file queue, speed limit, verification and recovery settings apply to **Files** only. Closing Transfer Manager leaves downloads running.

## Privacy and removal

- The browser extension uses only the downloads and native messaging permissions. It sends the basename, status, byte counts, resume availability and identifiers for current items. Aster receives no web address, referrer, full path, cookies or website content from the connector. Private downloads are excluded. Only active downloads and downloads started during this connection are included.
- The manager displays up to 64 items per connection, prioritizing active transfers. Aster's panel receives summary counts and progress without filenames. The Browser tab itself shows filenames, so close it before sharing your display.
- Browser entries stay in memory. Disconnecting clears them from Lumen. They do not enter file transfer history, backups or Desktop Time Machine. Aster stores your permission only on this device.
- To disconnect one browser, select it under **Browser setup**, choose **Remove browser connection**, then remove **Lumen Downloads** in that browser. To stop all connections, turn off **Allow connected browsers to share downloads**. This leaves files and browser downloads alone.

## If the browser does not connect

Keep the extension folder in place. Select the correct browser edition, verify that sharing is on and click **Lumen Downloads** in the browser to retry. Safe Mode disables browser sharing.

When you return to **Browser setup**, Lumen checks the connection file and both extension files before showing the steps. An unchanged Alpha 8 extension at its original location can keep working after the update. If **Prepare extension** appears again, prepare the files and load the displayed path. Firefox still requires reloading after every restart.

Lumen leaves modified files in place. If an extension is missing or changed, **Remove browser connection** can still remove the matching registration for that browser. Remove the extension in the browser as well. Turn off sharing to block all connections if Lumen cannot verify the registration.

See the browser documentation for [temporary Firefox extensions](https://extensionworkshop.com/documentation/develop/temporary-installation-in-firefox/), [Firefox native messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging) and [Chromium native messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging).
