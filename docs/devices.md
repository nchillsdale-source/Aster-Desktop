# Device controls

Press **Ctrl+Alt+S** to open Aster Settings. Choose **Connections → Network & Wi-Fi** or **Bluetooth**, or open **Devices → Sound** or **Power & Battery**. Each page checks its own devices on opening. **Refresh** updates the reading and the time it was checked. The App Mixer updates while Sound is open. Radio scans require a click. Expand **more options** on a long list to see the remaining choices.

For quick access, click the **System Monitor** icon in the tray. Use **Left** or **Right** on the tabs to switch between **Overview**, **Tasks**, [History](system-history.md) and [Diagnostics](system-diagnostics.md). The bell and **Ctrl+Alt+N** open the separate notification inbox. In **Overview**, press **Tab** to reach the five device shortcuts. Use arrow keys, **Home** or **End** to move between them, then press **Enter** to open a page. **Sharing** opens [Screen sharing](portals.md). Opening a shortcut never changes a setting.

Check marks identify connected devices, default audio endpoints and the active power profile. When an action requires review, read the target and current state. **Cancel** starts focused. Press **Escape** to return to the device, or **Tab** to the named action to continue. Arrow keys change a slider draft. Tab to **Set** to apply it.

**Network, Bluetooth, sound and power controls affect your computer even in a preview.** Changes can affect other applications, active network transfers and your keyboard or pointer. Read the confirmation before continuing. Closing a page cancels outstanding local work. The system service may already have accepted a change. The [Mouse](#mouse) page changes pointer behavior only in an Aster login.

After a Wi-Fi or Bluetooth scan, choose **Hide Nearby**. Aster clears the list immediately while it refreshes connected networks or paired devices. Saved networks and pairings stay intact. A denied scan also hides cached nearby names. Choose **Scan** again to redisplay nearby results.

## Mouse

Press **Ctrl+Alt+S**, open **Input & Access → Mouse** or search for **mouse smoothing**. In an Aster login you can try changes immediately. Your choices apply to all connected mice and to mice you connect later. Touchpads, pointing sticks, tablets and touchscreens use their own settings. In a preview the host desktop still controls the pointer.

| Control | Default | What changes |
| --- | --- | --- |
| Pointer Speed | 0 | Move left for slower movement or right for faster movement. The range is −100 to 100. |
| Pointer Acceleration | On | Faster hand movement covers more distance. Turn it off to use a constant speed factor on supported mice. |
| Mouse Smoothing | 0% | Raise this gradually to soften small, uneven movements. Higher values add some lag. Set it to 0% for immediate motion. |
| Swap Left and Right Buttons | Off | Use the right button for primary clicks. To change back with the keyboard, focus this switch and press **Space**. |
| Reverse Scrolling | Off | Move the content in the same direction as the wheel. |
| Scroll Speed | 100% | Change horizontal and vertical scrolling from 25% to 300%. |

Use **Tab** or **Shift+Tab** to move between controls, the arrow keys to adjust a slider and **Space** to toggle a checkbox. **Use Defaults** resets only mouse settings. If a mouse lacks a capability, Aster applies the other supported choices. Games that lock the pointer continue to receive their original relative motion.

## Network & Wi-Fi

- Check the adapter name and current connection. **Turn On** and **Turn Off** affect all Wi-Fi adapters. A hardware or airplane-mode block can prevent activation.
- Select **Scan** beside Wi-Fi to request nearby networks. Compare the name, signal and advertised security. A familiar name alone cannot establish trust. Aster reports completion only when NetworkManager supplies a newer scan timestamp. If it shows the current list instead, wait a moment and select **Refresh**. [NetworkManager wireless API](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.Device.Wireless.html)
- **Connect** asks NetworkManager to choose a compatible profile for the selected access point or wired interface. **Join Once** requests a temporary profile limited to the signed-in account, with automatic reconnection off. NetworkManager removes it on disconnect. [Connection permissions](https://networkmanager.dev/docs/api/latest/settings-connection.html) Your desktop handles any password prompt and its own storage policy. Hidden networks, new enterprise credentials and unusual IP settings may need setup in the distribution’s connection editor. [NetworkManager activation options](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.html)
- **Disconnect** drops the link and suppresses automatic reconnection on that interface until manual activation. Keep a fallback connection if working remotely. [NetworkManager device API](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.Device.html)

An accepted request can still be waiting for credentials or network setup. Aster checks the activation state for a short time. If it still says connecting, complete any system prompt and refresh to verify the link. Aster makes no internet connectivity probe. Each snapshot considers the first 32 interfaces, shows up to six Ethernet or Wi-Fi adapters and offers up to 12 networks per adapter from its first 48 access points.

## Bluetooth

**Scan** starts five seconds of discovery on the chosen adapter. BlueZ can retain previously discovered devices for a while. Aster shows up to four adapters with 24 named devices each, prioritizing connected and paired devices. It releases its own discovery session when finished. Leaving the page hides nearby unpaired devices until the next scan. [BlueZ adapter API](https://bluez.readthedocs.io/en/latest/adapter-api/)

Put the device in pairing mode, choose **Pair**, and check any code in the desktop’s pairing prompt. Only accept a device you recognize. Pairing can persist after logout. Select **Connect** if the device remains disconnected. **Disconnect** leaves the pairing intact. Aster never marks a device trusted or accepts a PIN on your behalf. [BlueZ device API](https://bluez.readthedocs.io/en/latest/device-api/)

## Sound

### App Mixer

Play audio in an app, then open **Devices → Sound** or choose **App Mixer** in the tray’s System Monitor. The list updates every two seconds while the page is visible. Apps appear while they have playback streams. A paused app can stay listed if it keeps its stream open.

- Use the slider and **Set** to apply a level from 0 to 100% to that app. **Mute** and **Unmute** take effect immediately and keep the level.
- Choose an **Output**, then **Move** to route that app to headphones, speakers or another available output. The desktop default stays the same.
- Aster groups related streams, for example several tabs in one browser. The row shows the highest channel level. **Set** applies one level to all channels in the group. **Multiple outputs** means the app is using more than one device.
- If another tool boosted an app above 100%, the mixer shows that reading separately. **Set** always applies the value beside the slider. Numbers before duplicate app or device names distinguish the current streams and outputs.

The mixer uses the local PulseAudio or PipeWire Pulse service and a JSON-capable `pactl`. It shows up to 32 apps with up to 32 identifiable streams per app. Aster checks the stream and device identities again before applying changes. If an app restarts or a device disconnects partway through, check the reported levels and outputs before trying again. The mixer controls current streams. To remember volume and output for future playback, open [Audio Profiles](audio-profiles.md) with **Ctrl+Alt+U** in a regular Aster login.

### Default devices

- Under **Output** or **Microphone**, choose **Use** to change the desktop default. Existing streams can retain their original routing.
- The device row shows the current level. Move the slider to create a **Draft**, then use the undo arrow to reset it or **Set** to apply 0–100% to every channel on the default device. The displayed PulseAudio level averages channels. A reading above 100% stays visible, with a draft limited to 100%. Refreshing, leaving the page or applying another action discards unapplied levels.
- **Mute** affects the default endpoint. **Unmute** for a microphone requires confirmation. Check other inputs and recording applications separately. Aster reads mixer state and never opens a recording stream.
- Selection requires a local PulseAudio-compatible service, including PipeWire’s Pulse server, and a JSON-capable `pactl`. Aster uses numeric IDs and excludes recognized output monitors from microphone choices. It lists up to 12 endpoints of each type. [PulseAudio control commands](https://github.com/pulseaudio/pulseaudio/blob/master/man/pactl.1.xml.in)
- With only WirePlumber and `wpctl`, Aster can operate the default input and output when it can verify the device ID, name, audio class and [PipeWire object serial](https://docs.pipewire.org/group__pw__keys.html). Aster rechecks the device and mixer settings before applying a change to its numeric ID. If a headset disconnects or the default changes, refresh and review the new device. Aster never retries a failed write through a different provider. [WirePlumber control reference](https://pipewire.pages.freedesktop.org/wireplumber/man/wpctl.html)

## Power & battery

Opening this page can start installed power services through [D-Bus activation](https://docs.gtk.org/gio/flags.DBusCallFlags.html). Aster does not poll them in the background.

**Battery** shows the charge gauge for the system battery or UPS and any available time estimate. Missing readings leave the gauge hidden. When UPower is unavailable, check **System** for basic power information. [UPower display device](https://upower.freedesktop.org/docs/UPower.html)

**Display Brightness** reads the kernel’s backlight range. Move the slider and select **Set**. Aster asks logind to set 5–100%, rounded to a nonzero hardware step. This requires an active local session. External displays without a kernel backlight use their own controls. To dim the picture in software, open **Devices → Displays → [Color & HDR](displays.md#color-and-brightness)** in an Aster login. The physical backlight stays at its existing level. [Linux backlight interface](https://www.kernel.org/doc/html/latest/gpu/backlight.html) and [logind session controls](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html)

**Power Profile** offers the choices reported by power-profiles-daemon or a compatible provider. Select **Use** and confirm. A manual switch can cancel temporary performance or energy-saving requests from other apps. Hardware or thermal limits can still reduce performance. [Power Profiles API](https://upower.pages.freedesktop.org/power-profiles-daemon/gdbus-org.freedesktop.UPower.PowerProfiles.html)

## Authorization and privacy

In Plasma, check the surrounding desktop for prompts. A standalone login needs its distribution’s graphical session agents for actions requiring authentication. That includes a [polkit authentication agent](https://polkit.pages.freedesktop.org/polkit/polkit.8.html), a [NetworkManager secret agent](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.SecretAgent.html) for new credentials and a [default BlueZ pairing agent](https://bluez.readthedocs.io/en/latest/agent-api/) for pairing. Aster never substitutes its own password dialog. If a service is unavailable or denies permission, use the existing desktop controls or ask the system administrator to check the session.

The pages use bounded worker requests to the local system bus or same-user audio sockets. Audio tools receive a minimal environment and fixed argument forms. Names are plain text. Device lists, scan results and raw service errors stay out of Aster configuration and logs. Your operating system and its services manage their own state. Device settings are independent of project workspaces.

## Verification

```sh
./dev cargo test --locked --bin aster-desktop devices::
scripts/test-wayland device_controls_
scripts/test-wayland --nested device_controls_
scripts/test-wayland tray_system_status
scripts/test-wayland --nested tray_system_status
```

The test build substitutes simulated D-Bus replies, mixer responses and backlight data. Private Wayland runs exercise keyboard navigation, compact confirmations, delayed and denied requests, unavailable services and stale buttons. These tests do not validate real radio reception, authentication agents, mixer routing or panel drivers.
