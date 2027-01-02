# Performance diagnostics

Use **System Monitor → Diagnostics** when you can reproduce a stutter, a slow window animation or a pause in the desktop. For an intermittent issue, [History](system-history.md) can track resource use for up to an hour.

## Run a check

1. Open **System Monitor** from the tray or search [Aster Settings](settings.md) for **performance diagnostics**.
2. Select **Diagnostics → Start check**. Switch to the affected app and repeat the slow action within **10 seconds**. You can close the monitor while the check runs.
3. Return to **Diagnostics** from either location. Both views share one check and its results. **Cancel** stops an active check. **Run again** starts a fresh one.

## Read the results

| Reading | What it means |
| --- | --- |
| **Interface delays** | Aster checks how promptly its shell responds to a timer. It counts delays of at least 50 ms beyond the expected time and shows the longest delay. An app can pause while the shell remains responsive. |
| **Slow draws** | Aster counts frames the compositor took longer to prepare and draw than one refresh cycle on the relevant display. At 240 Hz that interval is about 4.17 ms. The total combines sampled frames across displays. |
| **Adaptive Sync** | The number of sampled frames with [variable refresh](displays.md#variable-refresh-rate-and-adaptive-sync) active. Waiting between frames during variable refresh does not count as drawing time. |
| **Peak CPU by process** | The three highest sampled CPU peaks among your processes. One fully used core counts as 100%, so a process using several cores can exceed 100%. |
| **Peak resident memory** | The three largest sampled amounts of RAM used by individual processes. Shared pages may appear in several rows, so adding the rows can overstate memory use. |

When readings overlap, the report can identify the busiest process during the second with the most slow draws or, if there were none, the longest interface delay. A coincidence alone cannot establish the cause. Look up the name and process ID (PID) in [Tasks](tray.md#tasks) to check whether the process is still active. Try the same action again after changing one thing, such as pausing a background download.

**To investigate an app**, open [System Monitor → Tasks](tray.md#tasks), refresh the list and match its name and PID. The report is a snapshot. The original process may have exited and a new app can use the same PID. Save work in that app before requesting **End Task…**.

## Ask about a result

Choose **Explain Results** to open an [Assistant review](troubleshooting.md). It starts with a short summary of delays, frames, peak readings and process names, without PIDs. Edit or remove any line before **Ask Assistant**. An existing completed check can also be selected in [Report a Bug](bug-report.md). Clearing the check leaves copies you have already made in other windows.

## Missing readings and privacy

Frame timings require a dedicated Aster login with kernel mode setting (KMS) timing support. In a preview or nested desktop, the shell and process checks still work. An idle display may have no frames to sample. Try moving a window during the check. These measurements cover compositor work and cannot tell you the exact frame rate a game or monitor displayed.

Aster samples your processes roughly once a second. Very short spikes and processes that start and exit between readings can be missed. If the computer sleeps or the check is interrupted, choose **Run again** once the desktop is active.

Only the latest report stays in the shell’s memory. It includes timings, process names, PIDs and resource use. The check reads no command lines or environment variables from those processes. Select **Clear** to remove the report from both views. Restarting the shell or signing out also removes it.
