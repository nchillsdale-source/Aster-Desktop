# Aster Desktop verification

[Try the preview](../README.md#try-it-on-plasma) · [See the demo](preview.md) · [Reproduce the checks](development.md#verification) · [Report a problem](#report-a-problem)

## Alpha 3

The [Alpha 3 release](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.3) targets Fedora 45 x86-64. Match the [package and source supplements](packaging.md#release-files) by release tag and checksum. The signed-update verifier rejects the unsigned trial RPM.

### Release checks

| Area | Alpha 3 result |
| --- | --- |
| Shell | Formatting, Clippy with warnings treated as errors, 623 regular shell tests and five integration tests passed. |
| Desktop interface | All 246 selected cases passed in isolated Fedora virtual machines. The runs captured 487 screenshots and logged no GTK, GDK or Pango warnings. The suite includes 62 Lumen cases and 15 widget cases. |
| Packaged session | The guest verified all 40 installed files at 3440 × 1440. Calculator history and memory survived a shell restart. Mouse clicks reached a test window after locking, disconnecting and reconnecting the virtual display, then unlocking. |
| Lock helper | Simulated touch, swipe, timeout and rejection messages left the guest locked. This tests the [prompt](lock-screen.md) and failure path. A successful scan still needs a physical fingerprint reader and an appropriate system authentication policy. |
| Installation | An offline Fedora guest upgraded the Alpha 2 package to Alpha 3 and rolled back. The package count stayed constant and RPM verification passed after each transaction. |
| Offline sources | All 103 Rust dependency archives matched the lockfile. A clean offline rebuild of the shell and locker with the tested compositor reproduced all 40 package files. The 11 Fedora compositor inputs passed digest and signature checks. Applying the patch without offsets or fuzz reproduced the tested compositor sources. |

These checks exclude external Gemini, installed-client discovery and live Ollama. The virtual displays also leave [hardware-specific checks](#what-still-needs-hardware-testing) open.

The unsigned Fedora 45 x86-64 RPM has SHA-256 `00b22f0d66002e64cd10b796735e1975f3c696af25dc3fc0573bb2d9f0fd367d`.

## Development checks for Alpha 3

These measurements come from earlier builds of the features in Alpha 3. They describe specific workloads on the listed systems. See [hardware testing](#what-still-needs-hardware-testing) for the remaining limits.

### Widgets, Start, Lock Screen and Lumen

In the December 27 development build, 623 regular shell tests and five integration tests passed. The interface review covered 246 graphical cases in disposable Fedora guests. These checks used separate profiles and virtual displays. The optional installed-client, external Gemini and live Ollama checks were outside this run.

| Area | Observed result |
| --- | --- |
| [Calculator](widgets.md#calculator) | Both keypads worked with keyboard entry, memory, history and copying. Chaining one third times three returned one. Recalling the sine of 30 degrees returned 0.5. Repeated cube presses showed `(2³)³` and returned 512. An extra-long expression left its answer visible on the narrow card with Spanish labels and 125% text. Memory and history survived restarting the test shell. |
| [Widget layout](media/widget-tools.png) | The calculator, checklist, focus timer and unit converter fit beside the existing widgets on a 3440 × 1440 display. Separate tests covered workspace changes, editing, high contrast, reduced motion and a 443-pixel usable height. |
| [Start](launcher.md#browse-apps) | Tested List and Grid, searching within an app folder, returning to the same page, keyboard shortcuts, saving the opening view and indexing accented initials. |
| [Lock Screen](lock-screen.md) | The test desktop applied a separate still image and accepted a password after a virtual monitor reconnect. [Simulated fingerprint messages](media/lock-prompts.png) switched between touch and swipe. The icon cleared on timeout, and a rejected attempt left the session locked. Physical fingerprint authentication remains untested. |
| [Lumen](lumen.md#folder-sizes) | With a simulated 31-second drive-service delay, the location field was editable in 0.22 seconds and a second folder opened in 0.23 seconds. Independent watches saw two folder trees open initially, zero on relaunch and one after a nested edit. F5 refreshed both. Layout choices survived a new process. These are guest measurements and will vary on physical storage. |
| [Font selection](media/panel-font-picker.png) | The panel and terminal pickers constrain the list height, filter while typing and support keyboard selection. Tested taskbar and Dock layouts, clock spacing, tray content, popup edges and keyboard focus. |

An offline Fedora transaction test installed the previous local package into a disposable root, upgraded it and rolled it back. RPM checks passed after each step. The updated payload matched all 40 expected files. The test used unsigned local packages and did not exercise release signing.

### Screen Capture, Lumen and display controls

On December 27, 2026 the development build passed 558 shell tests, five integration tests and 31 compositor tests. Formatting, shell Clippy with warnings denied and the offline build checks also passed. The desktop and capture update passed 77 graphical scenarios. The follow-up covering Lumen, capture, Settings and Displays passed 67 scenarios in disposable Fedora guests with separate files, session buses and virtual displays. Both packaged executables matched the tested builds by digest.

| Area | Observed result |
| --- | --- |
| [Screen Capture](media/screen-capture.png) | A 3440 × 1440 [annotated screenshot](media/screenshot-markup.png) appeared on disk only after Save. The clipboard stayed empty. Separate tests checked Copy, undo, cancellation, area selection, pointer visibility and all eight output transforms. |
| [Recording](media/lumen-screen-capture.webm) | The packaged desktop produced silent VP8 WebM clips for a 3440 × 1440 display, a 1440 × 900 area and a 1240 × 794 window. Locking the test session finalized the window clip. Unlocking left recording stopped. |
| [Places and Devices](media/lumen-sidebar.png) | A dragged width of 354 logical pixels survived closing the entire app and reopening it. Drive space changed after a write. Unmounted drives had no stale free-space figure. |
| [Selecting files](media/lumen-multiselect.png) | A drag from empty space selected several files in each of the five layouts. Dragging selected files still transferred the group. |
| [Image editor](media/lumen-drawing.png) | Save As wrote a 688 × 288 PNG with a freehand annotation, preserving the original file byte for byte. Tests also combined zoom, pan, crop, rotation, shapes and undo. |
| [Motion Photos and Ultra HDR](lumen.md#edit-an-image) | The editor opened a 2256 × 4000 still with an auxiliary JPEG, refused the original filename and exported a rotated 4000 × 2256 PNG. The original stayed byte-for-byte identical. Separate untagged JPEGs joined together were rejected. |
| Hidden panel | Both positions of the Taskbar and Dock left a transparent edge when hidden. Moving the pointer there still revealed the panel. |
| [Lumen menus](lumen.md#using-menus) | In a floating window on a 3440 × 1440 desktop, [a bottom-edge click](media/lumen-menu-bottom.png) opened the whole menu above the pointer without scrolling. Tests covered both views after scrolling, the second page of a folder, keyboard focus, large text, high contrast and Spanish. |
| File actions | [Extract](media/lumen-menu-extract.png) unpacked a ZIP into a new folder and kept the original. A test Type 2 AppImage ran with FUSE after confirmation. Cancelling left permissions unchanged. Granting permission added only the owner's execute bit. The next launch required another confirmation. |
| [Startup Manager](startup.md) | The enabled test app launched once. Disabled and unavailable entries stayed closed. Restarting the shell left the launch count unchanged. Safe Mode skipped the list. |
| [History](media/monitor-history.png) and [Diagnostics](media/monitor-diagnostics.png) | A controlled workload raised the guest CPU reading to 75% and memory usage from 17% to 24%. A separate 263 ms shell pause registered as 264 ms. The busiest overlapping process appeared in the report. AT-SPI exposed keyboard focus, the selected graph reading and its time. |
| [Displays](displays.md) | The guest changed from 3440 × 1440 to 1920 × 1080 at 60 Hz and automatically restored the original mode after 15 seconds. Pointer clicks still worked after a disconnect, reconnect and unlock. Policy selection and rollback used simulated VRR capabilities. A physical variable-refresh signal still needs a hardware check. |
| [Adaptive Sync](displays.md#variable-refresh-rate-and-adaptive-sync) | Tests checked cursor timing against a 40 Hz minimum at 240 Hz and 144 Hz, missing ranges, rejected Automatic requests, leaving fullscreen and rollback. The cause of continuous static with **On** remains unconfirmed. |
| [Frame synchronization](compositor.md) | An offscreen RTX 4090 check used native EGL fences with the compositor’s buffer guard. All 240 test frames released after completion. A separate 3440 × 1440 guest at 75 Hz checked scrolling and video in Brave before, during and after fullscreen. Each build passed 72 samples. The guest did not reproduce the reported flicker and could not test physical 240 Hz output. |
| Tray | Test indicators for Bluetooth, ChatGPT and Steam displayed the new artwork and retained their activation behavior. These tests used fixture applications. |

The tests used virtual displays. Hardware planes and physical GPU synchronization still need testing on a physical monitor.

## Published 1.0 Alpha 2

**Aster Desktop 1.0 Alpha 2** was tested on Fedora 45 x86-64 on December 26, 2026. The [release](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.2) pairs `aster-desktop 1.0.0-alpha.2` with `aster-comp 1.12.0-aster.1`. The [first Alpha](#published-10-alpha) uses the same compositor version string with an older patch. Check the RPM digest to distinguish the builds.

### Fedora login and recovery

| Test | Result |
| --- | --- |
| Release payload | The shell rebuilt from the bundled Rust dependencies and the compositor rebuilt from the 11 pinned Fedora inputs with network access disabled. Each matched the executable in the RPM byte for byte. |
| Disposable Fedora login | Installed the RPM in a Fedora 45 KVM guest. Tested normal sign-in, Quick Setup, Lumen, Settings, offline help, locking, unlocking, sign-out, Safe Mode and removal. The temporary recovery profile left the normal settings intact. |
| Alongside KDE | Installed on a Fedora 45 KDE system running Plasma 6.8.4. RPM verification and `doctor --session` passed. Both pre-existing Plasma session entries and the Plasma Login Manager service file retained their checksums. Dolphin remained the account’s default folder handler. The removal preview with `--no-autoremove` selected only Aster. |
| Hardware boundary | The physical installation was checked from Plasma. Standalone login on that GPU, direct monitor output, wake, hotplug and greeter selection still need a hands-on check. The virtual test used SDDM. |
| Project workflow | Searched a sample project, inspected an excerpt, reviewed a simulated local reply, applied a test file, ran an offline word count on read-only copies and restored the original folder with Undo. A local stdio client opened AI Tools after desktop approval. |

The generic `desktop-file-validate` utility flags the session-specific `DesktopNames` field on both Aster session files and Fedora’s Plasma entry. The SDDM test listed and started both Aster choices. The [screenshot](media/login-choices.png) shows that virtual login screen.

The unsigned Alpha 2 RPM had SHA-256 `eb35c711887b83724cb934166e632ab2b32414ed574108daa24a570808241606`. The tests below also cover work completed during development of this build.

### Window effects

On Fedora 45 x86-64, [Aster’s compositor](compositor.md#checking-the-accelerated-path) reported **NVIDIA GeForce RTX 4090** with **OpenGL ES 3.2** and driver **620.85.02** on an isolated Wayland output. The [Settings readout](media/desktop-effects.png) agreed with the compositor log. A drag test checked that the window edge curved in motion, straightened after release and changed opacity over a known background. It also exercised maximize, restore, minimize, reactivation and close. [Watch the Lumen example](media/aster-effects.mp4).

The CPU computes the animation. An accelerated compositor uses the GPU to draw the existing window textures. Separate software runs identified llvmpipe in the nested compositor and Cairo for the single-window preview. The [wallpaper controls](wallpapers.md#check-rendering-and-performance) have their own renderer.

In four paired drag trials, the compositor used a median **2.31% of one CPU core with default effects** and **1.69% with effects disabled**. Each eight-second trial moved a Konsole window through 480 pointer positions on a 1600 × 1000 virtual output. The timed interval excluded screen capture. These values are observations on one machine. They exclude the application, host compositor and GPU workload.

The 3440 × 1440 wallpaper check used a 60 Hz virtual output. With the wallpaper set to 12 fps, smoothing delivered 60 updates per second and strict mode delivered 12. These are [wallpaper measurements](development.md#wallpaper-frame-pacing). Physical display timing and window animation rates require separate measurements.

### Workflow and accessibility checks

- Formatting and Clippy with warnings denied passed. Rust ran 422 shell tests and 5 tests in the Ollama integration target. Eight local MCP tests covered the stdio bridge without connecting to a live model.
- The private Wayland suite passed 151 scenarios in a single window on KWin and the same 151 with Aster nested. The GTK cases run in separate processes. The nested runs also check for EGL surface errors. In an earlier run a GVfs helper held a logging pipe open. Separate per-case logs removed that stall and the entire suite passed on the rerun. On the RTX 4090, separate runs covered Overview, project switching, window effects and wallpaper timing.
- Eleven optimized runs covered Quick Setup, profile recovery, XWayland opt-in, shortcuts, notifications, Lumen, Konsole controls and resizing over static and animated backgrounds. Separate checks exercised the build scripts, 44 startup checks, packaging, upgrades and rollback in disposable environments.
- The renderer label remained visible with Reduce Motion, high contrast and 125% text at 1024 × 768. English and Spanish checks covered both preview modes, keyboard focus and the AT-SPI accessibility tree.
- In the Command Palette, **GPU** opens Graphics and **Window Renderer** finds Desktop Effects. **Files** still opens Lumen and **Clock** finds Calendar.
- The tests used isolated profiles, local fixtures and virtual outputs. They did not exercise physical monitor timing, a multi-GPU login, live model accounts or external chat clients. The [hardware checklist](#what-still-needs-hardware-testing) still applies.

### Tour and gallery

The [desktop tour](preview.md#desktop-walkthrough) includes 17 chapters and 134 timed descriptions. The original download and the smaller copy in the source tree both decoded through all 17,060 frames at 1440 × 984 and 30 fps. We checked the chapter times against the MP4 and text track, opened the gallery locally, selected a screenshot from search with Enter, tested Escape with no matches, used arrow navigation and jumped to the Local MCP chapter. The gallery fit widths of 320, 360, 640 and 1024 CSS pixels without horizontal scrolling. This check covered keyboard use and layout. Testing with screen reader users remains open.

## Published 1.0 Alpha

This section records Alpha 1 for comparison. The [Alpha 2](#published-10-alpha-2) and [Alpha 3](#alpha-3) results are above.

**Tested on December 26, 2026** with `aster-desktop 1.0.0-alpha.1` and `aster-comp 1.12.0-aster.1` on Fedora 45 x86-64. Use a windowed preview first. Keep another working login on a test machine.

### What passed

| Area | Checks |
| --- | --- |
| Rust and scripts | 381 default Rust application tests and 4 tests in the Ollama integration target. Formatting, Clippy with warnings denied, and ShellCheck at warning severity passed. Some transport assertions compile into both targets. |
| Wayland | 122 selected scenarios on private KWin and the same 122 with Aster’s own compositor nested inside KWin. Coverage includes shortcuts, window controls, focus, resizing, the panel, high contrast, projects, Lumen and agent permissions. |
| Accessibility | 34 checks of the optimized application through AT-SPI on a private KWin seat. Inspected names, roles, checked states, focus and title changes in Settings and Lumen. [Repeat the keyboard checks](development.md#keyboard-and-accessibility). Spoken feedback still needs user testing. |
| Optimized applications | 11 release runs covering the launchers, Lumen, startup and recovery, optional XWayland, notifications, Konsole controls and repainting over still and animated wallpapers. |
| Local AI | A live `lfm2:24b-a2b` check on local Ollama 0.40.15 recalled **Ctrl+Alt+A**. The full Home guide, available actions and test question used 5,026 input tokens. Separate workflow tests use deterministic replies. |
| Client access | Eight packaged MCP checks plus private Wayland approval tests. Local discovery and compatibility probes used Codex CLI, Claude Code and a Gemini CLI bundle. External handoffs used test clients, without paid inference. [Versions and limitations](client-integrations.md) |
| Build and packaging | Two independent offline shell rebuilds matched the optimized executable byte for byte. The compositor rebuilt from 11 pinned, signature-checked Fedora inputs. The package payload matched the staged files. |
| Updates | Build, distribution, preflight, Layer Shell and compositor checks. A separate signing fixture exercised approval, rejection, installation, upgrade and rollback using temporary keys and an isolated RPM database. |

The ordinary Cargo run skips cases that require the Wayland harness, installed clients or a model. The figures above separate those runs. See [test files and arguments](../tests/README.md).

### Changes from release review

- Restored keyboard input after a launcher closes, including an empty desktop and an already focused full-screen app. Aster refreshes focus after destroying a focused layer. **Ctrl+Space** still requires Aster focus. **Super+A** is the global launcher in the Aster session.
- Fixed size limits for clients that constrain only one axis. Rechecked repainting and the terminal settings popover on private displays.
- Preserved pending work when only the [Ollama context](usage.md#local-model-context) changes. Real permission changes still clear prepared data. Aster asks Ollama to keep the complete input and stops incomplete proposals before review.
- Exercised the workspace controls by keyboard in English and Spanish, including high contrast, a compact window and 125% text. Adjusted the context control so its memory guidance stays visible on focus.
- Kept Tab and Shift+Tab inside a framed tool. Settings returns focus to search after keyboard history navigation. Lumen keeps focus in the file area when a folder opens, a tab changes or a search closes. It leaves the address field alone if you move there during a scan.
- Added accessible names to Lumen’s file prompts, path, tabs, preview and file views. The name field also exposes its current validation error. Quick note uses the widget title as its accessible name.

### Fedora login trial

The test used a disposable, offline KVM guest with four virtual CPUs, 4 GiB of memory, VirtIO graphics and a 1440 × 900 display. It used a prepared Fedora 45 filesystem and an RPM inventory assembled from verified Fedora packages. The guest had the required dependencies in advance. It did not have the stock `cosmic-comp` package.

DNF5 installed the actual local Alpha RPM as the only new package. Its local-package policy allowed unsigned packages and reported the missing signature. **This build is unsigned.** Aster’s signed-update verifier rejects it. Follow the [package guide](packaging.md) to build and inspect your own copy. Keep any signature requirements on your system enabled.

The package passed `rpm -V aster-desktop` and `scripts/doctor --session`. Both automatic and interactive SDDM sign-ins opened a Wayland session. Lumen and Settings launched, password unlock resumed the same session, and both sign-outs returned to SDDM.

DNF removed only Aster. The test confirmed that all 51 package paths were gone, all 12 profile files retained their checksums, the original package inventory matched and `dnf5 check` passed. This guest used software graphics. The [login and recovery checklist](packaging.md#first-login-and-recovery) covers the checks to repeat on another machine.

### Idle resource use

The two observations below cover all 34 processes of the newly signed-in desktop user, before launching additional apps or loading an AI model. A separate observer read Linux `/proc` twice, ten seconds apart. Proportional set size (PSS) apportions shared memory among the processes using it. CPU percentages use a single core as 100%.

| Process group | First PSS | Second PSS | CPU over 10 seconds |
| --- | ---: | ---: | ---: |
| Aster shell | 40.2 MiB | 39.9 MiB | 0.10% |
| Aster compositor | 164.0 MiB | 164.2 MiB | 0.10% |
| 32 other user processes | 240.7 MiB | 240.7 MiB | 0 ticks |
| **Whole desktop user session** | **444.9 MiB** | **444.9 MiB** | **0.20%** |

Other processes included a portal backend, the Bluetooth applet and user services. The measurement excludes the kernel, system services, the display manager, virtual machine overhead and dedicated video memory. A zero tick count means no CPU time registered at the sample’s 100 Hz resolution. This short observation is specific to the guest. Real displays, drivers, active applications, animated backgrounds and model weights change the result.

### Wallpaper motion

The hardware-rendering checks used an NVIDIA GeForce RTX 4090 with driver 620.85.02 on a virtual Wayland output. Both OpenGL 3.2 and OpenGL ES 3.2 rendered the 3440 × 1440 test. A separate llvmpipe probe chose the Cairo fallback. The graphics harness also exercised a 3840 × 2160 Tidelight preview.

| Playback on the 60 Hz test output | Median animation step | Median interval between draw calls, OpenGL |
| --- | ---: | ---: |
| Synchronized | 16.67 ms | 17.31 ms |
| 12 fps with smoothing | 16.67 ms | 17.33 ms |
| Strict 12 fps | 83.33 ms | 82.79 ms |

These samples measure the application’s clock and redraws. They cannot establish the physical display’s scanout timing. The [wallpaper reel](preview.md#animated-wallpapers) is a separate 60 fps render. Use [Wallpaper and motion](wallpapers.md) for rendering controls and diagnostics.

## What still needs hardware testing

- Physical display hot-plug, mixed refresh rates, adaptive sync, fractional scaling and multi-GPU systems, especially other drivers and Intel or AMD hardware.
- Suspend, resume, brightness, batteries, external audio, Bluetooth peripherals and Wi-Fi on real devices. Several device tests use simulated services.
- Screen sharing with individual portal backends, conferencing clients and capture hardware. Try the [portal checks](portals.md) in your actual session.
- Screen readers, additional input methods, translation coverage and long-running workloads. A single successful local model response cannot guarantee the next answer.

## Report a problem

Record the Aster version, launch mode, display resolution and scale, graphics driver, affected app and exact steps. Include whether it also happens in [safe mode](updates.md) and whether it follows a particular project. Share a small reproducible example. Remove personal paths, clipboard contents, task text, credentials and private files from logs or screenshots.
