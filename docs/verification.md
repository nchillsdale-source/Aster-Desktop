# 1.0 Alpha verification

[Try the preview](../README.md#try-it-on-plasma) · [See the demo](preview.md) · [Reproduce the checks](development.md#verification) · [Report a problem](#report-a-problem)

**Tested on December 26, 2026** with `aster-desktop 1.0.0-alpha.1` and `aster-comp 1.12.0-aster.1` on Fedora 45 x86-64. Use a windowed preview first. Keep another working login on a test machine.

## What passed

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

## Changes from release review

- Restored keyboard input after a launcher closes, including an empty desktop and an already focused full-screen app. Aster refreshes focus after destroying a focused layer. **Ctrl+Space** still requires Aster focus. **Super+A** is the global launcher in the Aster session.
- Fixed size limits for clients that constrain only one axis. Rechecked repainting and the terminal settings popover on private displays.
- Preserved pending work when only the [Ollama context](usage.md#local-model-context) changes. Real permission changes still clear prepared data. Aster asks Ollama to keep the complete input and stops incomplete proposals before review.
- Exercised the workspace controls by keyboard in English and Spanish, including high contrast, a compact window and 125% text. Adjusted the context control so its memory guidance stays visible on focus.
- Kept Tab and Shift+Tab inside a framed tool. Settings returns focus to search after keyboard history navigation. Lumen keeps focus in the file area when a folder opens, a tab changes or a search closes. It leaves the address field alone if you move there during a scan.
- Added accessible names to Lumen’s file prompts, path, tabs, preview and file views. The name field also exposes its current validation error. Quick note uses the widget title as its accessible name.

## Fedora login trial

The test used a disposable, offline KVM guest with four virtual CPUs, 4 GiB of memory, VirtIO graphics and a 1440 × 900 display. It used a prepared Fedora 45 filesystem and an RPM inventory assembled from verified Fedora packages. The guest had the required dependencies in advance. It did not have the stock `cosmic-comp` package.

DNF5 installed the actual local Alpha RPM as the only new package. Its local-package policy allowed unsigned packages and reported the missing signature. **This build is unsigned.** Aster’s signed-update verifier rejects it. Follow the [package guide](packaging.md) to build and inspect your own copy. Keep any signature requirements on your system enabled.

The package passed `rpm -V aster-desktop` and `scripts/doctor --session`. Both automatic and interactive SDDM sign-ins opened a Wayland session. Lumen and Settings launched, password unlock resumed the same session, and both sign-outs returned to SDDM.

DNF removed only Aster. The test confirmed that all 51 package paths were gone, all 12 profile files retained their checksums, the original package inventory matched and `dnf5 check` passed. This guest used software graphics. The [login and recovery checklist](packaging.md#first-login-and-recovery) covers the checks to repeat on another machine.

## Idle resource use

The two observations below cover all 34 processes of the newly signed-in desktop user, before launching additional apps or loading an AI model. A separate observer read Linux `/proc` twice, ten seconds apart. Proportional set size (PSS) apportions shared memory among the processes using it. CPU percentages use a single core as 100%.

| Process group | First PSS | Second PSS | CPU over 10 seconds |
| --- | ---: | ---: | ---: |
| Aster shell | 40.2 MiB | 39.9 MiB | 0.10% |
| Aster compositor | 164.0 MiB | 164.2 MiB | 0.10% |
| 32 other user processes | 240.7 MiB | 240.7 MiB | 0 ticks |
| **Whole desktop user session** | **444.9 MiB** | **444.9 MiB** | **0.20%** |

Other processes included a portal backend, the Bluetooth applet and user services. The measurement excludes the kernel, system services, the display manager, virtual machine overhead and dedicated video memory. A zero tick count means no CPU time registered at the sample’s 100 Hz resolution. This short observation is specific to the guest. Real displays, drivers, active applications, animated backgrounds and model weights change the result.

## Wallpaper motion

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
