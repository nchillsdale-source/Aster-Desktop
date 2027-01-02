# Startup Manager

Open **Aster Settings → Apps & Tools → Startup Manager**. You can also search Settings for **startup**, **autostart** or **login apps**. Use [Startup Insights](#startup-insights) to compare sign-ins or inspect processes.

## Choose apps for sign-in

1. Select **Add App**. Browse or search by app name, keyword or desktop ID. The ID below the name helps distinguish similar launchers.
2. Choose **Add** beside an app you trust. It is enabled for your next normal Aster sign-in. Adding it leaves your current windows alone.
3. Clear its checkbox to pause automatic startup. Check it again to resume. Use the **−** button to remove the entry and keep the app installed.

Each change is saved immediately. The list is shared across your Aster workspaces. Aster processes it once per normal sign-in. Switching workspaces, reopening Settings or restarting the shell leaves the list alone. If the shell stops partway through startup, open any remaining apps from Start.

For apps specific to the workspace you sign in to, open [Project Apps](workspaces.md#project-apps) and review **Reopen at Sign-In**. That separate opt-in skips apps already open or enabled here. If an app should receive the project folder, leave it unchecked in Startup Manager and approve the folder there. Both lists share the same once-per-login check. If Aster cannot read the Startup Manager list, it skips both to avoid duplicates.

Safe Mode and preview sessions skip automatic launches. The windowed preview shares the normal login profile, so changes saved there apply at the next Aster login. The nested preview uses a [separate profile](workspaces.md#profiles).

Use **Tab** and **Shift+Tab** to navigate and **Space** to toggle a checkbox. In search, **Enter** moves focus to the first matching Add button so you can check the choice before confirming. **Esc** dismisses the app picker without adding anything.

## Your apps and session helpers

**Your Startup Apps** contains only apps you have chosen for Aster. **No apps added** means this list is empty. Aster leaves the shared desktop startup list to other desktops. To also start a favorite Plasma app here, add its installed launcher in Aster.

**Aster Session Helpers** lists five services separately. Choose **Refresh** to check them again. These rows show current service status. They do not change the service or launch another copy.

| Helper | Why it may run |
| --- | --- |
| Wi-Fi and wired networks | The NetworkManager applet handles network prompts. |
| Bluetooth | The Blueman applet handles pairing requests. |
| XWayland Video Bridge | Allows supported X11 apps to use screen sharing when XWayland is available. |
| Automatic Lock | Watches for inactivity and sleep. |
| Authentication prompts | Displays requests for administrator permission. |

A service may be unavailable if its package is missing, or skipped if it does not apply to this session. For example, the video bridge can be skipped when XWayland is off. For a wider view of running processes, open **System → System Monitor → Tasks**.

## Check what happened

After Aster requests startup apps, **This Sign-In** shows the number sent, the number that failed and the total time spent looking up apps and sending requests. Individual rows show the result for each app. A sent request can open a new window, activate an existing process or start a background app. Actual loading may take longer. The report stays in memory for this shell session.

- **Unavailable** means the app is missing or hidden in this desktop. Clear its checkbox or remove it if you no longer want it to open. An enabled entry can work again after the launcher returns.
- **Request failed** means the system rejected the launch request. Try opening the same app from Start to check its installation.
- If reading the list fails, Aster skips the list and preserves the file. Check the profile and choose **Try Again** to reload the list in Settings. Open any missed apps from Start. If an app prevents normal startup, choose **Aster (Safe Mode)** at login to get a temporary desktop.

## Startup Insights

Open **Settings → Apps & Tools → Startup Insights**, follow the link in Startup Manager or System Monitor’s Overview, or search Settings for **compare logins**, **PSS** or **why running**. Use **Tab** to reach the selector, then the arrow keys and **Space** to choose **Sign-ins** or **Processes**. Use **Page Up** and **Page Down** in a focused list.

### Compare sign-ins

1. On **Sign-ins**, turn on **Compare memory at sign-in**. Automatic readings are off by default. The first reading starts at your next normal Aster sign-in.
2. For a fair comparison, leave the session idle for the first 30 seconds. If you are testing a change, adjust one startup choice, then sign out and back in. Keep the same project and other settings.
3. After two recorded sign-ins, select an earlier one to compare with the latest. The two readings show memory in MiB and process count. The change column compares memory. A positive number means more memory measured on the latest sign-in.

**Change for Aster, helpers and sign-in apps** covers the desktop, its session helpers and apps identified as coming from Startup Manager or Project Apps. **Measured total** also includes other readable processes on your account. Other activity can affect either reading. A difference alone cannot identify its cause.

Aster checks the readable processes on your account 20, 25 and 30 seconds after the shell begins processing sign-in requests. It uses the group totals from the sample with the median measured total and shows the lowest and highest totals. The groups therefore add up before rounding. **Proportional memory (PSS)** divides shared memory pages among the processes using them. This differs from the resident memory in System Monitor’s task list, where several tasks can include the same page.

For a **Partial reading**, a count such as **3/5** means Aster could read PSS for three of the five processes listed. Missing values stay unavailable. If memory was unavailable for a group in any of the three passes on either sign-in, a dash replaces its change and the change for totals that include it. A protected background process can therefore leave the desktop comparison available.

Each pass is limited to 4,096 process IDs, 512 verified processes and a 1.5-second budget checked between processes. Reaching a scan limit suppresses all differences. A delayed or interrupted series is skipped. No background monitor stays active afterward.

In this example, Aster could read memory for 35 of 37 processes. The four groups covering Aster, helpers and sign-in apps had complete readings, so their combined change is visible. A dash beside **Measured total** marks the incomplete comparison.

[![Startup Insights shows a 30.5 MiB increase for the four complete groups and no comparison for the partial total](media/startup-insights.png)](media/startup-insights.png)

### Check why a process is running

Choose **Processes → Inspect Processes** for a single [read-only snapshot](media/startup-process.png), even when history is off. Filter by app, process name, PID or group. A directly launched app can show both its desktop name and its process name. For example, searching for **Lumen** can distinguish that app from another **aster-desktop** process. Use **Refresh** for another reading and **Show More** for later rows. **PSS restricted** means the system denied access. **PSS unavailable** means Aster could not obtain a valid memory reading. **Clear** or leaving this tab discards the list and filter.

- **Aster desktop** identifies the shell, compositor and supervisor by their roles in the session.
- **Session helpers** identifies processes in the named helper services listed above.
- **Startup Manager apps** and **Project Apps** require a process that matches the original sign-in launch or its direct child. An app can instead activate an existing process or delegate to another one. Aster will not infer a launch from a name.
- **Other user services** indicates membership in a service. Its trigger can be unknown.
- **Other processes** may include a readable parent or an unknown origin. A parent can be a useful clue without explaining why a process started.

Use Startup Manager or Project Apps to change the next sign-in. For a separate review of an individual task, go to **System Monitor → Tasks**.

### Control privacy and history

Automatic sampling and process inspection run only in a normal Aster session. Safe Mode and recovery pause Startup Insights. A preview can edit its profile’s preference and review saved totals without scanning the host desktop.

Turn off **Compare memory at sign-in** to stop new readings and cancel a measurement in progress. **Clear History** asks for confirmation, cancels a pending measurement and removes the readings while keeping your preference. Use **Cancel** or **Esc** to keep them.

The Aster profile stores the opt-in in `startup-insights.json` and up to five sign-in timestamps, group counts, memory totals, sampling times, ranges and coverage flags in `startup-insights-history.json`. Both files are private to the account and excluded from Settings backups. No names, process IDs, app IDs, launch details or project folders enter this history. To recognize direct launches, the running shell keeps a small, temporary record of process identities, app display names and which list requested them. Restarting the shell loses this evidence. Startup Insights never reads command lines or process environments.

## Scope and storage

The Aster login requests the named helpers and your enabled apps. It keeps Plasma’s settings and shared XDG autostart files intact. Other apps can still request background services, and services that the operating system starts for every user or graphical session may still run. If another service already starts an app, adding it here can open a second window.

When upgrading from a build that used shared desktop autostart, check the background features you depend on. For example, a calendar reminder service or phone connection may now wait until you open its app. Tray alerts from distribution tools and automatic location prompts may also be absent. Some background helpers have no visible launcher, and opening a settings app may not start the same service.

Aster keeps up to 128 installed desktop IDs and their enabled states in `startup-apps.json` in the Aster settings folder, normally `~/.config/aster-desktop/`. It resolves enabled IDs through GIO at login, honoring user launcher overrides. Aster's Settings backups exclude this list so importing a backup cannot silently authorize app launches.

## Verification

```sh
./dev cargo test --locked --bin aster-desktop startup_apps::
scripts/test-wayland startup_manager
scripts/test-wayland --nested startup_manager
scripts/test-wayland startup_insights
scripts/test-wayland --nested startup_insights
```

The graphical tests use an isolated profile and fixture applications. To exercise the sign-in path, use a disposable dedicated Aster login with enabled, disabled and missing fixture entries. Check the launch counts, restart the shell within the same login and confirm that counts stay fixed. A new normal login should request enabled entries again. Safe Mode should skip them.

In the same disposable login, set up harmless test launchers for a shared application and a Plasma-only one, plus a NetworkManager or Blueman stand-in. Confirm that the shared autostart target stays inactive in Aster and only the named helper and your enabled apps start. Compare the original startup files byte for byte. Check that Refresh updates status after a test helper exits without relaunching it.

The Startup Insights UI test uses synthetic process rows and measurements. For a separate normal-login test in the disposable account, first verify that history stays absent by default. Opt in, sign out and back in, wait 33 seconds, and check for one aggregate entry. Restart the shell and verify that the count stays fixed. Repeat with one changed startup app, inspect the columns and confirm **Clear History**. Disable readings before a third sign-in and verify that history stays absent.
