# Displays

Press **Ctrl+Alt+S** and open **Devices → Displays**. Select a screen before making changes. For a specific control, press **Ctrl+F** in Settings and search for **fractional scale**, **ICC**, **HDR**, **SDR white**, **VRR** or **X11 scaling**.

Use [Display Profiles](display-profiles.md) to save a confirmed setup and switch between named combinations of layout, refresh rate, scaling, brightness, color and HDR. Press **Ctrl+Alt+D** or select **Display Profiles** under **Desktop**.

[Layout and scale](#change-the-layout) · [Color profiles](#color-and-brightness) · [HDR10](#calibrate-hdr) · [X11 scaling](#desktop-and-legacy-app-scaling) · [Adaptive Sync and tearing](#variable-refresh-rate-and-adaptive-sync) · [Recovery](#recovery-and-limits)

| Where Aster runs | What you can adjust |
| --- | --- |
| Plasma preview with `./run` | View logical dimensions, position, reported refresh rate and GTK's integer scale. Change the host layout in KDE System Settings. |
| Private window with `./run --nested` | Change the inner display's scale. Resize the outer window to change its resolution. The virtual refresh rate describes the nested window. The host display stays unchanged. |
| Dedicated Aster login | Arrange and configure each screen. Adjust brightness, color, HDR and motion where supported. Choose the primary desktop and the scaling policy for legacy apps. |

The connector name identifies each display even if two monitors have the same model. **Color & HDR**, **Motion** and **Desktop** jump to sections of the same form. Available controls depend on the selected display, mode and connection. Enable an inactive screen and confirm its mode before adjusting its picture.

## Change the layout

1. Select a numbered screen in the diagram or use the **Display** list. The list includes disabled connectors. Use **Enabled** to bring one back.
2. Choose a resolution and a refresh rate offered by that screen. Aster distinguishes rates such as 59.94 Hz and 60 Hz. Choose a **Scale** preset or type a value such as `137.5` in **Exact scale (%)**. Each screen accepts fractional scaling from 100% to 400% in tenths of a percent. **Rotation** supports quarter turns.
3. Drag a screen to meet a neighbour. Edges snap together. With the diagram focused, use an arrow key to place the selected display at that edge of the desktop. Hold **Shift** and press an arrow to adjust the alignment by eight logical pixels. **Row** and **Column** arrange all active screens. Leave a path for the pointer between screens, with no overlaps, gaps or corner-only connections. Keep at least one display at 700 × 480 logical pixels or larger.
4. Review **Unsaved Changes**. The summary includes neighbouring screens moved by a change in scale, resolution or rotation. **Reset** discards your draft. Choose **Apply** to try it. A [confirmation dialog](media/display-trial.png) shows the active mode and time remaining. Check every screen, then select **Keep Changes** within 15 seconds. **Revert** has keyboard focus first. Use **Tab** to reach **Keep Changes** or **Esc** to restore the previous layout. If the picture disappears, wait for automatic rollback.
5. Once the layout is settled, **Primary Desktop** moves Aster's desktop and panel immediately. Aster remembers the connector, such as DP-1. If that screen disconnects, Aster follows an available screen until the chosen one returns. **Automatic** clears the preference. This choice leaves Xwayland's primary output alone.

Increasing the scale makes controls larger and reduces the space available for windows. For example, the [simulated 2560 × 1080 display at 125%](media/display-scale.png) has room for 2048 × 864 logical pixels.

The taskbar shows windows from the current project and windows [shared across workspaces](workspaces.md#assign-open-windows-in-aster). A fullscreen window on another display won't hide the panel. For a window that spans two displays, Aster checks its [position on the panel's own display](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/wayland/protocols/toplevel_info.rs#L601-L638).

In an Aster login, disconnecting a display moves its open windows to a remaining screen. [Project assignments](workspaces.md#assign-open-windows-in-aster) stay intact. Switch back to a project to see its windows. Restore a window you minimized yourself from the taskbar.

### Give each display a background

Use **Desktop → Wallpaper → Wallpaper for** to select a connector and pick a scene. You can put [Daybreak on one display and a still image on another](wallpapers.md#choose-a-display). Changing **Primary Desktop** moves the panel and leaves these choices attached to their connectors. If you move a monitor to a different port, check the selector in each workspace. **Use default** removes that connector’s override.

## Color and brightness

**Brightness** dims the rendered image in software. Move the slider or enter a percentage from 10 to 100. The physical backlight stays at its current level. Look in **Power & Battery** for a supported backlight control.

With HDR off, choose a **Color profile** for the selected display.

| Choice | What it does |
| --- | --- |
| **Built-in** | Uses the display's native colors without correction. |
| **sRGB** | Uses the display's reported primaries to reproduce standard colors. Offered when Aster can determine the primaries. |
| **Choose ICC…** | Imports a calibration made for your monitor. Select a regular local `.icc` or `.icm` file up to 8 MiB. Aster supports RGB monitor profiles in ICC v2 or v4 with a matrix and tone curves. |

Aster reads the calibration and keeps a compact RGB transform. You can move the original file after importing it. Printer profiles, profiles requiring a lookup table and unsupported tone curves cannot be used. If a file fails validation, your previous selection stays in place. Choosing another profile or switching to HDR replaces the active calibration when you keep the trial. Keep the source file if you plan to import it again.

**sRGB color intensity** is available with the sRGB profile or with HDR. Leave it at 0% to preserve standard colors. Increasing the value expands them toward the display's native gamut in SDR or toward BT.2020 in HDR. **Prefer color accuracy** uses dithering to smooth gradients and can increase GPU work.

## Calibrate HDR

In a normal Aster login, a compatible GPU, driver, connection and monitor can deliver **10-bit HDR10** using BT.2020 color and the PQ brightness curve. Apps that supply supported Wayland color information can present HDR content. Standard apps keep their normal brightness range, with the level of white controlled by **SDR white**. Turning on HDR replaces the active SDR color profile.

| SDR monitor profile | HDR10 calibration |
| --- | --- |
| [![Color and HDR settings with an imported RGB monitor profile on a simulated display](media/display-icc.png)](media/display-icc.png) | [![A simulated HDR display with peak brightness set to 800 nits and SDR white to 300 nits](media/display-hdr.png)](media/display-hdr.png) |

The screenshots show test settings. Use your monitor’s specifications for the values below. The [sample confirmation dialog in Spanish](media/display-trial.png) shows the countdown and labels. The screenshot cannot reproduce the HDR patches. Compare them on the display during the live trial.

1. Select the display, move Settings to it and open **Color & HDR**. If **High dynamic range (HDR)** is available, switch it on to use HDR10 output. For the clearest comparison set **Brightness** to 100% if comfortable.
2. Set **HDR peak brightness** to the monitor's peak luminance in nits. Aster starts with the monitor's reported peak when available. Otherwise it starts at 1,000 nits. Check the manufacturer's specifications before keeping a new value. The range is 200 to 10,000 nits. Aster remembers each confirmed calibration for the next time you turn HDR on.
3. Set **SDR white** to a comfortable brightness for standard apps in HDR. Start with 203 nits. The range is 80 to 500 nits and the value must be at or below the peak.
4. Choose **Apply** and check the white steps on this screen. With the PQ reference available, **SDR** and **PQ** show the same target white through two different paths. The remaining patches show 80%, 90%, 100% and 110% of the selected peak, limited to 10,000 nits. The last two should look alike. If the dialog says **SDR white steps only**, use the strip to judge desktop brightness only.
5. Choose **Keep Changes** if the picture looks right. Press **Esc** to undo the trial, or wait for the 15-second timer. The strip is a visual comparison. It cannot measure the panel's actual luminance.

The screen may briefly go black while switching to or from HDR. Wait for the confirmation dialog. If the picture stays black, let the timer restore your previous settings. If the desktop returns with HDR unchecked, read the message beside **Apply** before making another change. It stays visible while you scroll.

### If HDR is unavailable

Check that you are in a normal Aster login and that the intended display is enabled. Aster checks the [current mode, connection and rendering capabilities](compositor.md#display-output-and-recovery). A display that supports HDR in one mode may lack the required 10-bit output in another. If your monitor has an HDR setting, check it, then choose **Refresh** in Displays. If the setting remains unavailable, keep the SDR profile.

## Desktop and legacy app scaling

**Desktop → X11 scaling** applies to every display when XWayland offers the choice. **Apps scale themselves** leaves scaling to legacy apps that understand it. **Aster scales apps** can make older interfaces easier to read, with some loss of sharpness. Native Wayland apps keep their own scale.

If X11 scaling is unavailable, check **Apps & Tools → App Compatibility**. Enabling XWayland there takes effect the next time you sign in. X11 apps share a server, so use XWayland only with apps you trust.

## Variable refresh rate and Adaptive Sync

In an Aster login, search Settings for **VRR** or **Adaptive Sync**. Select a display and look for **Adaptive Sync (VRR)** under [**Motion**](media/display-motion.png). **Refresh Rate** selects a display mode such as 240 Hz. Variable refresh lets a compatible monitor adjust when it refreshes to match incoming frames. The page shows the selected policy. The actual refresh rate can vary while you use the desktop.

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

**Allow fullscreen tearing** is a separate opt-in for compatible fullscreen apps and hardware. It lets an app request a frame update before the next scheduled refresh, which can reduce latency and cause visible horizontal tears. **Adaptive Sync → On** takes priority. If the driver rejects an early frame, Aster can return to synchronized updates. Leave tearing off if you prefer a stable picture.

## Recovery and limits

On older builds, the pointer may move while apps and the panel ignore clicks after a monitor reconnects. In an unlocked Aster login, press **Ctrl+Alt+Delete**, wait for **Session & Power** to appear, then press **Esc**. This dismisses the menu and restores normal click handling without signing out.

Closing the confirmation dialog, leaving Displays or minimizing Settings during confirmation cancels the preview. A short-lived helper checks the timer even if the interface stalls. It attempts to restore the old layout when the shell disconnects. In an Aster login with picture controls, the matching compositor saves the trial only after **Keep Changes**. If the helper itself closes unexpectedly, the compositor attempts to reload the saved layout. Select **Refresh** to reconnect.

Connecting or disconnecting a monitor refreshes the page and invalidates the draft. During a preview Aster can restore only outputs that are still connected and still support the old mode. It preserves later changes from other clients and never deliberately switches off the last screen. If combining the old settings with a replacement display would cause overlap or leave a screen unreachable, Aster leaves the current layout in place and asks you to review it. A stopped compositor or a failed driver can prevent live recovery.

The dedicated login stores [the compositor's display state](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/config/mod.rs#L329-L343) under `$XDG_STATE_HOME/aster-desktop/compositor/`. The default base is `~/.local/state`. The nested compositor uses temporary state that disappears when you close the preview. Both leave a separate COSMIC desktop's output settings alone.

Aster preserves reflection. Layouts with active mirroring are read-only. Controls also stay read-only if the session or protocol cannot be verified or the existing modes cannot be restored. Use **Refresh** to discard a stale draft and reconnect.

## Implementation and tests

Aster uses the [WLR output management protocol](https://docs.rs/crate/wayland-protocols-wlr/0.3.11/source/wlr-protocols/unstable/wlr-output-management-unstable-v1.xml) for atomic snapshots and real mode objects. The [COSMIC extension](https://github.com/pop-os/cosmic-protocols/blob/882e24ff7a9c188d666b78a2e0abeba6520ea100/unstable/cosmic-output-management-unstable-v1.xml) supplies mirror state and scale in thousandths. The [nested backend](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/winit.rs#L106-L176) advertises a single virtual output.

Aster validates drafts and saved profiles locally and waits for **Apply** or **Try Profile** before requesting any configuration change. The preview helper rechecks each profile against the connected hardware. The [downstream compositor](compositor.md#display-output-and-recovery) keeps test requests separate from changes to the live layout and saved state. **Keep Changes** requires a successful response and a fresh snapshot matching the submitted choices.

The [COSMIC extension from version 2](../src/displays/protocols/cosmic-output-management-unstable-v1.xml) distinguishes all three Adaptive Sync policies and reports per-connector availability. Aster omits unchanged policies and sends scale and policy edits through a single configuration head. The [Aster compositor patch](../compositor/aster-comp.patch) checks explicit VRR switches with the DRM backend and updates the reported policy after queuing the change for rendering. Automatic switching follows the compositor's [full-screen check](https://github.com/pop-os/cosmic-comp/blob/0681eaf68324d2afd8cac175d1e10a22b7d34cdf/src/backend/kms/surface/mod.rs#L1058-L1064).

The shell-only [Aster companion protocol](../compositor/src/aster-output-management-v1.xml) sends the current [picture state](../compositor/src/picture.rs), capability bits and reported peak for each output within the same WLR snapshot. Edits use the same configuration head and commit as the mode. The shell passes only the bounded [RGB calibration](../compositor/src/icc.rs) by value. It never asks the compositor to open a client-supplied path. An older compositor without this companion can still configure modes.

The [HDR reference strip](../src/displays/calibration.rs) uses the inverse PQ transfer function from [ITU-R BT.2100-3, Table 4](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2100-3-202502-I%21%21PDF-E.pdf#page=6). A [Wayland subsurface](../src/displays/calibration/client.rs) carries the BT.2020 and ST 2084 tags. If the dialog is on another connector or the compositor cannot supply this path, the dialog labels and draws only the SDR steps.

Some drivers announce the same output layout more than once during a mode switch. If only the protocol serial changes, Aster preserves a pending draft or keeps the original prompt and deadline. Changes to output identity, supported modes, picture state, capabilities or the active layout still invalidate the prompt.

Run the following checks in a source checkout. The GUI tests use private compositors and temporary profiles. Multi-screen geometry, picture controls and Adaptive Sync use simulated connectors. A separate [physical display check](verification.md#physical-display-check) verified HDR signaling on one system. Color accuracy, luminance, VRR, asynchronous presentation, other drivers and physical cable changes need further testing.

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
