# Displays

Press **Ctrl+Alt+S** and open **Devices → Displays**. The page follows the compositor that owns the Aster desktop.

| Where Aster runs | What you can adjust |
| --- | --- |
| Plasma preview with `./run` | View logical dimensions, position, reported refresh rate and GTK's integer scale. Change the host layout in KDE System Settings. |
| Private window with `./run --nested` | Change the inner display's scale. Resize the outer window to change its resolution. The virtual refresh rate describes the nested window. The host display stays unchanged. |
| Dedicated Aster login | Arrange, enable, scale or rotate screens. Choose a resolution, refresh rate and Adaptive Sync policy per display, and choose the primary desktop. |

## Change the layout

1. Select a numbered screen in the diagram or use the **Display** list. The list includes disabled connectors. Use **Enabled** to bring one back.
2. Choose a resolution and a refresh rate offered by that screen. Aster distinguishes rates such as 59.94 Hz and 60 Hz. **Scale** has fractional presets between 100% and 400%. **Rotation** supports quarter turns.
3. Drag a screen to meet a neighbour. Edges snap together. **Row** and **Column** arrange all active screens. Leave a path for the pointer between screens, with no overlaps, gaps or corner-only connections. Keep at least one display at 700 × 480 logical pixels or larger.
4. Review **Unsaved Changes**. The summary includes neighbouring screens moved by a change in scale, resolution or rotation. **Reset** discards your draft. Choose **Apply** to try it. A small dialog shows the active mode and time remaining. Check every screen, then select **Keep Changes** within 15 seconds. **Revert** has keyboard focus first. Use **Tab** to reach **Keep Changes** or **Esc** to restore the previous layout. If the picture disappears, wait for automatic rollback.
5. Once the layout is settled, **Primary Desktop** moves Aster's desktop and panel immediately. Aster remembers the connector, such as DP-1. If that screen disconnects, Aster follows an available screen until the chosen one returns. **Automatic** clears the preference. This choice leaves Xwayland's primary output alone.

The taskbar lists windows from every visible workspace. A fullscreen window on another display won't hide the panel. For a window that spans two displays, Aster checks its [position on the panel's own display](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/wayland/protocols/toplevel_info.rs#L601-L638).

### Give each display a background

Use **Desktop → Wallpaper → Wallpaper for** to select a connector and pick a scene. You can put [Daybreak on one display and a still image on another](wallpapers.md#choose-a-display). Changing **Primary Desktop** moves the panel and leaves these choices attached to their connectors. If you move a monitor to a different port, check the selector in each workspace. **Use default** removes that connector’s override.

## Variable refresh rate and Adaptive Sync

In an Aster login, search Settings for **VRR** or **Adaptive Sync**. Select a display and look for **Adaptive Sync (VRR)** below **Scale**. **Refresh Rate** selects a display mode such as 240 Hz. Variable refresh lets a compatible monitor adjust when it refreshes to match incoming frames. The page shows the selected policy. The actual refresh rate can vary while you use the desktop.

| Setting | Behavior |
| --- | --- |
| **Off** | Use fixed refresh. |
| **Automatic** | Request variable refresh while an app is full screen. Return to fixed refresh when it leaves full screen. |
| **On** | Request variable refresh across the desktop, including windowed apps. |

Some connections require a mode change each time variable refresh switches. Aster offers only **Off** and **On** for these. If the display is disabled, enable it and confirm the layout first. Where the driver reports no support or Aster cannot verify the available choices and current policy, the page explains why the control is unavailable. You can still adjust the display's other supported settings.

Use **Apply**, check the picture, then choose **Keep Changes** within 15 seconds only if the picture is stable. If you see flicker or static, press **Esc** in the confirmation window, choose **Revert** or let the timer expire. Aster keeps a separate policy for each display.

If **On** causes desktop-wide distortion, try **Automatic** to keep windowed apps at fixed refresh. **Off** keeps the selected refresh rate even in full screen. Choosing **Off** leaves a 240 Hz mode at 240 Hz. A driver can accept a VRR request even when the picture looks unstable. The [Linux KMS guide](https://docs.kernel.org/gpu/drm-kms.html#variable-refresh-properties) explains how frequent changes in the time between refreshes can affect panel brightness.

When only a page or video flickers with **Off** selected, check whether the browser controls and other windows stay steady. Include that distinction, the app, display mode and approximate time in a bug report. There is no need to repeat an unstable mode change.

When an output starts or resumes, Aster checks a saved **On** setting against the current display mode. If the driver rejects it, Aster falls back to **Off**. To check recent frame activity, open [System Monitor → Diagnostics](system-diagnostics.md) and start a check.

## Recovery and limits

On older builds, the pointer may move while apps and the panel ignore clicks after a monitor reconnects. In an unlocked Aster login, press **Ctrl+Alt+Delete**, wait for **Session & Power** to appear, then press **Esc**. This dismisses the menu and restores normal click handling without signing out.

Closing the confirmation dialog, leaving Displays or minimizing Settings during confirmation cancels the preview. A short-lived helper checks the timer even if the interface stalls. It attempts to restore the old layout when the shell disconnects. It has a private socket to the shell and exits when the page closes. It has no background service or network listener.

Connecting or disconnecting a monitor refreshes the page and invalidates the draft. During a preview Aster can restore only outputs that are still connected and still support the old mode. It preserves later changes from other clients and never deliberately switches off the last screen. If combining the old settings with a replacement display would cause overlap or leave a screen unreachable, Aster leaves the current layout in place and asks you to review it. A stopped compositor, a failed driver or termination of the helper can prevent recovery.

The dedicated login stores [the compositor's display state](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/config/mod.rs#L329-L343) under `$XDG_STATE_HOME/aster-desktop/compositor/`. The default base is `~/.local/state`. The nested compositor uses temporary state that disappears when you close the preview. Both leave a separate COSMIC desktop's output settings alone.

Aster preserves reflection. Layouts with active mirroring are read-only. Controls also stay read-only if the session or protocol cannot be verified or the existing modes cannot be restored. Use **Refresh** to discard a stale draft and reconnect.

## Implementation and tests

Aster uses the [WLR output management protocol](https://docs.rs/crate/wayland-protocols-wlr/0.3.11/source/wlr-protocols/unstable/wlr-output-management-unstable-v1.xml) for atomic snapshots and real mode objects. The [COSMIC extension](https://github.com/pop-os/cosmic-protocols/blob/882e24ff7a9c188d666b78a2e0abeba6520ea100/unstable/cosmic-output-management-unstable-v1.xml) supplies mirror state and scale in thousandths. The [nested backend](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/winit.rs#L106-L176) advertises a single virtual output.

Aster validates drafts locally. In the pinned upstream revision, even a successful protocol test can [change output state](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/state.rs#L514-L606) and [write the configuration](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/wayland/handlers/output_configuration.rs#L153-L230). Aster therefore waits for **Apply** before any output configuration request. **Keep Changes** requires a successful response and a fresh snapshot matching the submitted choices.

The [COSMIC extension from version 2](../src/displays/protocols/cosmic-output-management-unstable-v1.xml) distinguishes all three Adaptive Sync policies and reports per-connector availability. Aster omits unchanged policies and sends scale and policy edits through a single configuration head. The [Aster compositor patch](../compositor/aster-comp.patch) checks explicit VRR switches with the DRM backend and updates the reported policy after queuing the change for rendering. Automatic switching follows the compositor's [full-screen check](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/kms/surface/mod.rs#L1058-L1064).

Some drivers announce the same output layout more than once during a mode switch. If only the protocol serial changes, Aster preserves a pending draft or keeps the original prompt and deadline. Changes to output identity, supported modes, VRR capability or the active layout still invalidate the prompt.

Run the following checks in a source checkout. The GUI tests use private compositors and temporary profiles. Multi-screen geometry and Adaptive Sync use simulated connectors. Physical VRR, driver behavior and cable hotplug still need hardware testing.

```sh
./dev cargo test --locked --bin aster-desktop displays::
scripts/test-wayland display_controls_
scripts/test-wayland --nested display_controls_
scripts/test-wayland --nested overlay_input_after_rebind
```

## Protocol notices

The build generates Rust bindings from the unmodified [WLR XML](../src/displays/protocols/wlr-output-management-unstable-v1.xml) shipped with wayland-protocols-wlr 0.3.11 and [COSMIC XML](../src/displays/protocols/cosmic-output-management-unstable-v1.xml) from cosmic-protocols 0.2.0. Both files retain their original notices.

```text
Copyright © 2019 Purism SPC

Permission to use, copy, modify, distribute, and sell this
software and its documentation for any purpose is hereby granted
without fee, provided that the above copyright notice appear in
all copies and that both that copyright notice and this permission
notice appear in supporting documentation, and that the name of
the copyright holders not be used in advertising or publicity
pertaining to distribution of the software without specific,
written prior permission.  The copyright holders make no
representations about the suitability of this software for any
purpose.  It is provided "as is" without express or implied
warranty.

THE COPYRIGHT HOLDERS DISCLAIM ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS, IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE LIABLE FOR ANY
SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```

```text
Copyright © 2024 Victoria Brekenfeld

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```
