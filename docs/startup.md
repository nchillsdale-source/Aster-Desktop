# Startup Manager

Open **Aster Settings → Apps & Tools → Startup Manager**. You can also search Settings for **startup**, **autostart** or **login apps**. To open a group of apps manually for one workspace, use [Project Apps](workspaces.md#project-apps).

## Choose apps for sign-in

1. Select **Add App**. Browse or search by app name, keyword or desktop ID. The ID below the name helps distinguish similar launchers.
2. Choose **Add** beside an app you trust. It is enabled for your next normal Aster sign-in. Adding it leaves your current windows alone.
3. Clear its checkbox to pause automatic startup. Check it again to resume. Use the **−** button to remove the entry and keep the app installed.

Each change is saved immediately. The list is shared across your Aster workspaces. Aster processes it once per normal sign-in. Switching workspaces, reopening Settings or restarting the shell leaves the list alone. If the shell stops partway through startup, open any remaining apps from Start.

Safe Mode and preview sessions skip automatic launches. The windowed preview shares the normal login profile, so changes saved there apply at the next Aster login. The nested preview uses a [separate profile](workspaces.md#profiles).

Use **Tab** and **Shift+Tab** to navigate and **Space** to toggle a checkbox. In search, **Enter** moves focus to the first matching Add button so you can check the choice before confirming. **Esc** dismisses the app picker without adding anything.

## Check what happened

After Aster requests startup apps, **This Sign-In** shows the number sent, the number that failed and the total time spent looking up apps and sending requests. Individual rows show the result for each app. A sent request can open a new window, activate an existing process or start a background app. Actual loading may take longer. The report stays in memory for this shell session.

- **Unavailable** means the app is missing or hidden in this desktop. Clear its checkbox or remove it if you no longer want it to open. An enabled entry can work again after the launcher returns.
- **Request failed** means the system rejected the launch request. Try opening the same app from Start to check its installation.
- If reading the list fails, Aster skips the list and preserves the file. Check the profile and choose **Try Again** to reload the list in Settings. Open any missed apps from Start. If an app prevents normal startup, choose **Aster (Safe Mode)** at login to get a temporary desktop.

## Scope and storage

Startup Manager controls the apps you explicitly add. It leaves KDE, XDG autostart files, background services and application-specific startup preferences alone. If another service already starts the same program, adding it here can open a second window.

Aster keeps up to 128 installed desktop IDs and their enabled states in `startup-apps.json` in the Aster settings folder, normally `~/.config/aster-desktop/`. It resolves enabled IDs through GIO at login, honoring user launcher overrides. Aster's Settings backups exclude this list so importing a backup cannot silently authorize app launches.

## Verification

```sh
./dev cargo test --locked --bin aster-desktop startup_apps::
scripts/test-wayland startup_manager
scripts/test-wayland --nested startup_manager
```

The graphical tests use an isolated profile and fixture applications. To exercise the sign-in path, use a disposable dedicated Aster login with enabled, disabled and missing fixture entries. Check the launch counts, restart the shell within the same login and confirm that counts stay fixed. A new normal login should request enabled entries again. Safe Mode should skip them.
