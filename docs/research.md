# Aster Desktop maintainer references

Use this guide to trace a change from Aster’s implementation to its upstream specification and choose a regression check. The [development guide](development.md) covers the build and private Wayland test environment.

## Session startup and shutdown

[`start-aster`](../scripts/start-aster) verifies the active local login and the compositor’s display before starting [`aster-session.target`](../packaging/session/aster-session.target). The target follows [systemd’s graphical session lifecycle](https://www.freedesktop.org/software/systemd/man/latest/systemd.special.html#graphical-session.target). A shell restart should leave the compositor, applications and idle watcher running.

Check a second login after signing out, especially after changing XWayland preferences. A lingering user manager can retain an old display address. [D-Bus activation](https://dbus.freedesktop.org/doc/dbus-update-activation-environment.1.html) can replace a value with an empty string. The supervisor separately unsets the variable in systemd.

## Locking and privileged actions

[`power.rs`](../src/session/power.rs) queries [logind](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html) before power actions. If suspend needs authentication, Aster stops before locking. When sleep is permitted, [the lock service](../scripts/session-lock) must receive [swaylock’s readiness signal](https://github.com/swaywm/swaylock/blob/master/swaylock.1.scd) before Aster requests sleep. For externally initiated sleep, [the idle watcher](../scripts/session-idle) has only the time allowed by [logind’s delay inhibitor](https://systemd.io/INHIBITOR_LOCKS/).

Keep authorization with [polkit](https://polkit.pages.freedesktop.org/polkit/polkit.8.html) and credential prompts with the appropriate [device agents](devices.md#authorization-and-privacy). Test lock, unlock and suspend in a [disposable login](packaging.md#first-login-and-recovery). A nested preview cannot verify PAM or resume behavior.

## Wayland windows and X11 compatibility

In [`xdg_toplevel.set_max_size`](https://docs.rs/wayland-protocols/0.32.13/wayland_protocols/xdg/shell/client/xdg_toplevel/enum.Request.html#variant.SetMaxSize), a zero leaves that dimension unrestricted. When changing the [compositor patch](../compositor/aster-comp.patch), run `scripts/test-wayland --nested repaint`. The [test](../tests/wayland/repaint.py) checks width-only and height-only limits against configure events and visible client pixels. A separate drag checks the exposed wallpaper for stale pixels.

[XWayland clients can share an X server](https://wayland.freedesktop.org/docs/book/Xwayland.html). Keep [X11 compatibility](windows.md#older-x11-applications) opt-in and verify native startup, safe mode and optional X11 startup with `scripts/test-wayland --nested startup`.

## Capture and portals

Follow the [ScreenCast sequence](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) in [`portals/protocol.rs`](../src/portals/protocol.rs). Aster’s sharing test opens a [portal-managed PipeWire connection](https://docs.pipewire.org/page_portal.html) and stops before reading frames. Check cancellation and late replies with the [portal fixtures](portals.md#troubleshooting-and-verification). Use a receiving app in a separate login to verify the picker and actual video.

## Packaging and updates

A [Fedora 45 x86-64 package](packaging.md) built from source starts unsigned. The [Beta 1 RC 1 release](updates.md#verify-the-beta-1-candidate) includes a signed RPM and a signed checksum list. [`update-session`](../scripts/update-session) uses [`rpmkeys`](https://rpm.org/docs/latest/man/rpmkeys.8) with a temporary keyring and an independently trusted fingerprint. Verification alone installs nothing. Before applying a change, the helper checks the installed version, verifies the requested action and runs an [RPM test transaction](https://rpm.org/docs/latest/man/rpm.8). Run the [signed fixture tests](updates.md#regression-checks) after changing these checks.

## Graphics and performance

For [HDR10 and monitor profiles](compositor.md#display-output-and-recovery), record the display mode, the compositor’s reported color space and the driver’s connector status. The [reference strip](displays.md#calibrate-hdr) compares standard white with a PQ-tagged surface. A screenshot can document the settings, but measuring light output requires calibrated hardware. See the [physical display check](verification.md#physical-display-check) for the scope of the Alpha 5 test.

| Question | Evidence to collect |
| --- | --- |
| Is wallpaper rendering accelerated? | Check the [SVG player’s](../src/svg/player.rs) active renderer under **Settings → Devices → Graphics**. A successful GL context can still use [Mesa’s CPU renderer](https://docs.mesa3d.org/drivers/llvmpipe.html). |
| Can the compositor drive a display? | A [DRM render node](https://docs.kernel.org/gpu/drm-uapi.html#render-nodes) excludes modesetting. Test [display changes](displays.md) in a physical login using [kernel modesetting](https://docs.kernel.org/gpu/drm-kms.html). |
| Is motion smooth? | Use the [pacing test](../src/shell/tests/pacing.rs) to compare [GDK frame clock](https://docs.gtk.org/gdk3/class.FrameClock.html) intervals with animation steps. Record the renderer, resolution and scene separately from offscreen throughput. |
| How much memory does Aster use? | [The performance fixture](../tests/wayland/performance.py) samples the shell and nested compositor separately. Compare [proportional set size](https://www.kernel.org/doc/html/latest/filesystems/proc.html) across equivalent runs. Summing resident sizes can double-count shared pages. |

## Settings and accessibility

Add new controls to the [Settings catalog](../src/shell/settings/catalog.rs) with a stable ID and search terms. Choose the [preference scope](settings.md#find-and-change-a-setting) before saving. [`config.rs`](../src/config.rs) separates profile settings from numeric workspace directories. Keep temporary sockets under the private runtime directory defined by the [XDG Base Directory specification](https://specifications.freedesktop.org/basedir/latest/).

Use [GTK accessible objects](https://docs.gtk.org/gtk3/method.Widget.get_accessible.html) to name icon buttons. Follow the [GNOME accessibility checklist](https://developer.gnome.org/hig/guidelines/accessibility.html) for keyboard navigation, contrast and screen reader testing. Run `scripts/test-wayland reading_and_motion` and check the new page at 125% text size. [Reduce motion](../src/accessibility.rs) should preserve the user’s wallpaper preferences.

[GTK focus traversal](https://docs.gtk.org/gtk3/method.Widget.child_focus.html) drives keyboard navigation within [framed tools](../src/shell/layout.rs). The [accessible name](https://docs.gtk.org/atk/method.Object.set_name.html) stays available after typing replaces a placeholder. For Lumen, check the [GTK 3 icon view implementation](https://gitlab.gnome.org/GNOME/gtk/-/blob/gtk-3-24/gtk/gtkiconview.c) when changing how the cursor follows asynchronous listings. Exercise both the keyboard and the [AT-SPI view of the application](development.md#keyboard-and-accessibility).

## Local AI connections

[Ollama model discovery](https://docs.ollama.com/api/tags) and [chat](https://docs.ollama.com/api/chat) use [loopback HTTP](../src/assistant/ollama.rs). Verify the model’s routing for offline use because [Ollama can serve cloud models through its local API](https://docs.ollama.com/cloud).

Aster asks Ollama to keep the full prompt using the [chat request’s truncation and context shift options](https://github.com/ollama/ollama/blob/v0.40.15/api/types.go) and lets the user choose the [context length](https://docs.ollama.com/context-length). The [server’s chat handler](https://github.com/ollama/ollama/blob/v0.40.15/server/routes.go) checks these flags when preparing the prompt and generating a reply. Aster leaves `num_ctx` unset for **Server Default**. Check the installed version if you use an older or compatible server.

[Model Monitor](../src/assistant/monitor.rs) reads Ollama’s [running models endpoint](https://docs.ollama.com/api/ps) for loaded size and video memory. Check missing fields and inconsistent `size` and `size_vram` before reporting a difference. Aster calculates tokens per second from [chat response timing](https://docs.ollama.com/api/chat) as `eval_count × 1,000,000,000 / eval_duration`. Only a completed reply for the same model and workspace supplies a speed sample. Refreshing the list sends no benchmark prompt.

The [terminal troubleshooting adapter](../src/terminal/vte.rs) uses the GTK 3 VTE [selection](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.get_text_selected.html) and [range](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.get_text_range_format.html) APIs. Test the explicit selection, optional cursor-relative rows and empty draft paths independently. The [project search](../src/agents/context/search.rs) and [session handoff](../src/shell/handoff.rs) paths work with AI disabled. Check that changing workspaces never carries results or notes into another project.

For [local MCP](mcp-clients.md), the client launches a helper over [stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio). Aster uses a separate [same-user Unix socket](../src/mcp/transport.rs) for desktop requests. After changing [version negotiation](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning), exercise legacy initialization and modern discovery with `python3 tests/wayland/mcp.py` after building. Check desktop approval and disconnect behavior with `scripts/test-wayland local_mcp::approvals`.
