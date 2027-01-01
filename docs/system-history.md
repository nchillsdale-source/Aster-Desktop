# System Monitor history

Open **System Monitor → History** from the tray or Aster Settings. Both views share the same readings. Choosing another tab in one view leaves the other view running.

- **Range** shows the last minute, five minutes, fifteen minutes or hour ending at the latest recorded sample.
- **Pause** freezes all History views. **Resume** starts a new segment. Blank spaces indicate periods with no readings.
- By default, leaving the last open History view stops sampling. Select **Keep recording when History is closed** to sample in the background for this Aster session. This can use additional power, especially when a graphics driver needs to wake a device. Clear the checkbox to return to on-demand sampling.
- **Clear** asks before removing the readings across all ranges and devices. Sampling continues unless paused. Nothing is written to disk. Restarting the shell or signing out clears the readings and resets background recording.

**Checking performance while playing?** The [Performance Overlay](gaming.md#reading-the-overlay) reads sensors independently. Showing the overlay leaves History paused if you paused it. To review a graph after a game, start History and turn on **Keep recording when History is closed** before you close the monitor.

Move the pointer across a graph to inspect a measurement and its local time. With the keyboard, press **Tab** to focus the graph and use **Left** or **Right** to move between readings. **Home** selects the oldest visible point. **End** returns to the latest. Each graph also gives the average and peak of the readings available in its selected range.

Aster measures CPU activity and RAM use about every two seconds. CPU usage represents all logical processors together, excluding time waiting for I/O. RAM is the share of total memory currently used, based on the kernel’s available-memory estimate.

Device readings update about every six seconds. Choose a GPU if there are multiple cards. Aster only shows memory use that the graphics driver reports as dedicated video memory. CPU temperatures identify the sensor when available. A Tctl reading may include a fan-control offset. Missing sensors and disconnected devices leave gaps, and isolated dots indicate single observations. The graph records resource levels only. It collects no file names, app names, command lines or screenshots.
