# Aster Desktop verification

[Try the preview](../README.md#try-it-on-plasma) · [See the demo](preview.md) · [Reproduce the checks](development.md#verification) · [Report a problem](#report-a-problem)

## Current source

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

The trial RPM is unsigned. Its SHA-256 is `eb35c711887b83724cb934166e632ab2b32414ed574108daa24a570808241606`. Use the [install and removal guide](packaging.md) and retain a working login. The tests below also cover work completed during development of this build.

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

This section records Alpha 1 for comparison. The Alpha 2 results are [above](#current-source).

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
