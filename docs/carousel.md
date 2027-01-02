# Switch windows with Alt+Tab

Press **Alt+Tab** to bring the next recent window forward. **Alt+Shift+Tab** goes back. Each press changes focus immediately, even while the carousel is turning. Releasing Alt requires no extra confirmation.

Keep pressing to step through windows in the current project and any shared windows. After a pause of 750 ms, the indicator closes. Your next press starts from the updated focus history.

## Choose a switcher

Open **Settings → Desktop → Effects → Alt+Tab switcher** or search Settings for **3D Alt-Tab**. Choose with the mouse, or move focus to the option and press **Space**.

- **Classic** shows the selected title and its position. Under **Switching → Alt+Tab**, choose **Zoom**, **Fade**, **Slide** or **Off** for a still indicator.
- **3D Carousel** arranges live window previews in a ring over your wallpaper. The selected window comes to the front, with its title and position underneath. Numbers on repeated apps help distinguish their windows. With many windows, the ring shows up to 11 at once. Keep stepping to reach every window.

**Switching → Duration** controls the turn time and [project transitions](workspaces.md) together. Choose 80 to 500 ms. The default is 200 ms. Switching back to Classic keeps your animation choice.

## Choose what the carousel shows

Search Settings for **Alt+Tab previews**, or open **Desktop → Effects → Alt+Tab switcher**. **Live window previews** is on by default. Turn it off to show app icons instead of window contents. You can change this preference even while Classic is active. **Use Defaults** on the Effects page turns previews back on.

Each card updates as its window changes. The selected window refreshes most often. Aster shows an icon while a preview loads, for minimized windows and Aster shell tools, or when capture is unavailable. To allow live previews, check **Settings → Connections → [Screen Sharing](portals.md) → Allow Aster capture tools this session**. The carousel preference cannot grant capture permission. Locking the session or entering [Presentation Mode](presentation-mode.md) hides previews.

People watching your shared display may see other windows when you press **Alt+Tab**. Use Presentation Mode to hide both previews and titles. [Taskbar and Dock previews](taskbar.md) have their own switch under **Taskbar & Dock → Behavior** and start off.

## Keep working on the desktop

The **taskbar or Dock stays in front**. An auto-hidden panel on the same display appears while you switch, then returns to its usual behavior. Click a panel button to use it immediately. **Esc** or a click on the scene dismisses the visualization and keeps the chosen window active.

On multiple displays, the carousel stays where you began switching, even when the selected window is on another display. A window spanning displays uses the largest visible portion. Your panel stays on its configured display. Other monitors remain usable.

## Why Classic is showing

Aster uses the carousel by default when it can verify hardware acceleration for both the desktop and the switcher in an Aster login. The setting shows which view is active and explains any limit. Software rendering, an unverified graphics device, Safe Mode and nested previews use Classic. In the single-window preview the host desktop handles Alt+Tab.

**Reduce Motion**, **Gaming Mode**, [Presentation Mode](presentation-mode.md), turning off **Desktop Effects** or choosing **Off** under **Switching → Alt+Tab** pauses 3D. Your preference returns when 3D is available. Choose **Classic** even while 3D is paused to keep using Classic. Aster also uses the compact indicator for a single window or when there is too little space for the ring.

For a searchable list, press **Super+Tab** to open [Window Overview](overview.md). Choose **Aster Canvas** there or press **Super+Shift+Space** to see [all project desktops](canvas.md).
