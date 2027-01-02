# Lock Screen

Open **Settings → Desktop → Lock Screen** or search for **fingerprint**, **lock wallpaper** or **keyboard layout**. The page applies to every workspace in the current Aster profile.

## Pick a background

Choose a scene, **Solid Color** or **Choose Picture…**. Aster accepts a local PNG or JPEG up to 32 MiB and 48 megapixels. It stores one still copy in your private profile and leaves the original alone. **Aster Default** removes the private copy and restores the included illustration.

[![The Lock Screen page with Jellylight selected, a preview and the keyboard layout option](media/lock-screen-settings.png)](media/lock-screen-settings.png)

Your choice appears the next time you lock Aster. The desktop wallpaper stays separate. Anyone at the locked display can see this picture, so avoid sensitive material. A preview can edit this Aster profile but cannot lock the surrounding desktop. Safe Mode uses a temporary profile.

## Unlocking

Use **Super+L** to lock an installed Aster session. Unlock as usual. The work of checking your credentials begins on submission with **Enter**. When the system requests a fingerprint, look for a fingerprint and **Touch sensor** or **Swipe finger** in the center of the verification ring. Follow that instruction. On timeout or a password request the fingerprint prompt clears. Your existing system policy determines which methods are offered and in what order.

[![Touch sensor, Swipe finger, Verifying and Wrong indicators on the lock screen](media/lock-prompts.png)](media/lock-prompts.png)

These test images show two different reader prompts, a timeout and a rejected attempt. They come from simulated requests in a virtual machine. Your reader will typically ask for one gesture.

Aster neither enrolls fingers nor enables a reader. The fingerprint illustration on the Settings page shows what to look for. The actual lock displays it only during a recognized request. An unsupported prompt or the system fallback locker may show just the normal verification message. Use your normal account password when required.

**Show keyboard layout while typing** controls the layout label, including on systems with multiple layouts. It leaves the Caps Lock indication unchanged. **Lock & Sleep Settings** opens the separate page for the idle timeout, locking now and power actions.

**Screen reader users** can continue using their normal desktop shortcuts after unlocking. During authentication, Aster pauses Orca’s keyboard monitor so that sign-in keys stay private. Shortcuts that rely on that monitor are unavailable at the lock screen. Aster keeps your keyboard layout and modifier settings.

## Set the idle delay

Open **Settings → System → Lock & Sleep** to choose a delay and select **Apply**. **Never** disables automatic locking after inactivity. You can still lock manually, and the pre-sleep lock stays active. If the saved [idle timeout](../src/session.rs) is missing, unreadable or outside the supported choices, Aster uses ten minutes. After making changes, [test the lock](#verify-in-a-disposable-login) in an Aster login.

## What runs during lock

[The login supervisor](../scripts/start-aster) creates a private session directory. On shell startup and after a selection, Aster prepares a bounded, opaque PNG there. The lock service uses fixed filenames only. It never opens the original photograph, waits for removable media, loads an SVG or evaluates settings as commands. Missing artwork falls back to the included picture or a solid background. The private picture stays outside settings backups.

[The lock service](../scripts/session-lock) starts the [Aster swaylock build](../locker/README.md) or the installed Fedora swaylock fallback. Both use the existing swaylock PAM stack. A separate, nonblocking pipe carries only a display state for a recognized [fingerprint request](https://gitlab.freedesktop.org/libfprint/fprintd/-/blob/v1.94.5/pam/pam_fprintd.c#L295). The Aster shell receives no PAM conversation, reader name or password. The service requires the [Wayland lock acknowledgement](https://github.com/swaywm/swaylock/blob/v1.8.6/swaylock.1.scd) before reporting readiness. A missing acknowledgement stops Aster's explicit suspend action.

In an installed Aster login, including Safe Mode, use **Super+L**, **Lock Now** or the [Aster lock service](../packaging/session/aster-lock.service). The compositor accepts lock requests only from the current user's lock service. Starting a locker directly from a terminal cannot take over this role. Other apps cannot request a layer above the lock screen. If the locker exits unexpectedly, the compositor keeps the session locked while the service restarts.

The compositor first clears the desktop, including app cursors and overlays. It waits for every active display, including mirrors, to show a protected frame or confirm that it is off before it [acknowledges the lock](https://raw.githubusercontent.com/wayland-mirror/wayland-protocols/main/staging/ext-session-lock/ext-session-lock-v1.xml). A display can stay blank or show the previous lock picture during recovery.

The service check uses the [systemd user manager](https://www.freedesktop.org/software/systemd/man/latest/user@.service.html), its [session slice](https://www.freedesktop.org/software/systemd/man/latest/systemd.special.html#session.slice) and the kernel's [cgroup v2 membership](https://docs.kernel.org/admin-guide/cgroup-v2.html). Keep the packaged unit in `session.slice`. An unreadable or different service path prevents the lock from starting. These checks leave the normal Wayland behavior of a nested preview unchanged.

## Verify in a disposable login

1. Use the [Fedora test session](packaging.md#first-login-and-recovery). Confirm Super+L locks every output, incorrect credentials keep it locked and your normal account credentials work. Test the idle lock separately.
2. Select a scene, lock and unlock. Change the keyboard layout option, test with two layouts and confirm Caps Lock remains visible. Check a custom PNG or JPEG after moving the original, then select **Aster Default**.
3. With a reader already configured by the operating system, check the correct touch or swipe prompt, a retry, timeout, password fallback and successful unlock. On a system without a reader or a fingerprint request, check that the icon stays absent. A virtual machine without reader access cannot establish hardware behavior.
4. In a disposable session image, test the system swaylock fallback and missing artwork. Confirm that closing the Settings window or restarting the shell never releases an active lock.
5. Test a second display in extended and mirrored modes. Lock with a menu open and with a display asleep, then wake both displays. Confirm both stay protected through a lock service restart. Check that holding Enter through unlock does not activate a desktop control and that keyboard shortcuts work again after unlocking.
