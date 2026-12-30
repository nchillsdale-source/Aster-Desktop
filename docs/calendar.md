# Calendar

Click the **clock** in the taskbar or Dock. If you have hidden the clock, open the command palette with **Ctrl+Shift+P** and type **Calendar**. In a nested app, use **Super+Shift+P**. The calendar opens next to the clock when it is visible.

[![Aster in February with a month-long vacation, a tour and lunch on the selected day](media/calendar-colors.png)](media/calendar-colors.png)

## Choose 12-hour or 24-hour time

Open **Aster Settings → Input & Access → [Language & time](language.md) → Clock**. This is the same setting as **Taskbar & Dock → Items → 24-Hour Clock**. The calendar uses the selected format for event starts and ends, tasks, alarms, the agenda and notification times. Changing it preserves your schedule.

In 12-hour mode enter a time such as `6:45`, then select **PM**. You can also press **A** or **P** while typing the time, or paste a complete time such as `6:45 PM`. **12:00 AM** is midnight and **12:00 PM** is noon. In 24-hour mode enter `18:45`. All-day events and tasks with **No Due Time** stay untimed.

| Starting late and ending after midnight | The same event in 24-hour time |
| --- | --- |
| [![Event from 11:45 PM to 12:15 AM the next day](media/calendar-12h.png)](media/calendar-12h.png) | [![The same event from 23:45 to 00:15 the next day](media/calendar-24h.png)](media/calendar-24h.png) |

## Plan a trip

1. Choose the month heading, set the year and choose **February**. Click **1**, then **+ Event**.
2. Give the event a name and a color. Turn on **All Day** and choose **February 28** in **Ends**. The editor shows **28 days**. Both dates count.
3. For a trip with specific times, leave **All Day** off. For example, enter `2027-02-01` at `9:15 AM` and `2027-02-28` at `6:45 PM` (or `09:15` and `18:45`). Use each calendar icon to choose a date or type it directly.
4. Leave **Repeat** on **Once**. Add an optional note. Choose **Add**. Select a day along the trip to see when the event starts, continues or ends.

| Set the dates | Set the times and color |
| --- | --- |
| [![Vacation from February 1 through February 28](media/calendar-vacation.png)](media/calendar-vacation.png) | [![Event editor with seven color choices, a custom color and duration presets](media/calendar-swatches.png)](media/calendar-swatches.png) |

A timed event ends at the instant you enter. A trip ending at `00:00` on March 1 occupies February through its last day. For short appointments choose **30 min**, **1 Hour**, **2 Hours** or **24 Hours**. A preset follows the start time until you edit the end directly. The duration shows elapsed time, which can change when the clocks move. Aster flags a local time that does not exist. If a preset lands in a repeated hour that cannot be displayed unambiguously, enter the end time manually.

## Read the dots

Choose **Sky**, **Iris**, **Rose**, **Coral**, **Sun**, **Leaf** or **Lagoon**. For a custom color enter a six-digit value such as `#68B5ED`. The small sample previews the color. Click any existing event, change **Color** and **Save** to recolor its entire range or repeating series. Older events open in Sky.

Each date displays up to four distinct event colors. Events with the same color share a dot. A **+** means more colors are present. Hover for a count and color names, or click the date for titles and matching markers. The agenda shows four entries at a time with arrows for more. Alarms and incomplete tasks have their own peach and mint indicators.

Choose **Sunday** or **Monday** under [Language & time](language.md) to move the first column. Weekly appointments keep their weekday. A Friday night shift that ends at 02:00 on Saturday has a dot on both dates in either layout.

## Alarms, tasks and reminders

- Choose **+ Alarm**, enter a name, date and local time, then choose **Once**, **Every Day**, **Weekdays** or **Every Week**. Use **Enabled** and **Play Alarm Sound** independently. The bell in the agenda turns an alarm on or off. Give an expired one-time alarm a future time before enabling it again.
- Choose **+ Task** to make a checklist entry for a date. Clear **No Due Time** to add a time and an optional reminder. Click the checkbox to complete or reopen a task. Completing a task clears its pending reminder or snooze. The checkbox stays beside the bell during a snooze.
- For a timed event or task, **Remind Me** offers a reminder at the start or 5, 10, 15, 60 or 1,440 minutes earlier. A multi-day event has one reminder for its start. To ring each morning of a trip, create a separate alarm and turn off its repetition at the end of the trip.
- Click an entry to edit it. **Delete** asks for confirmation and removes the whole series for repeating entries. **All Items** lists saved events, alarms and tasks even when their dots are hidden.

### When a reminder is due

Open the clock to **Snooze 5 min** or **Dismiss**. Use the alarm icon beside a snoozed entry to cancel the snooze. Messages also appear in Aster's [notification center](tray.md), reached through **Ctrl+Alt+N**. Do Not Disturb mutes the banner and tone. An open Aster tool can suppress a banner. The pending reminder stays in the calendar.

Aster checks reminders while it is running. There is no background service to wake the machine or ring after you quit. On the next check, Aster groups overdue occurrences of a series into one alert. A reminder five minutes or more late is silent. Optional sound uses the system alarm tone through `canberra-gtk-play`, with a display beep if the player cannot start. Audible output depends on the sound theme and desktop environment.

When the system time zone changes, Aster recalculates future reminder times at the next clock check. A daily 09:00 alarm follows local time. A dismissed occurrence stays dismissed if you travel west. Snoozing sets a deadline five minutes from the click, even if you change time zones.

## Navigation and data

**Tab** stops once on the selected day. Press it again to leave the month grid. Use the arrow keys to move by day or week, **Page Up** and **Page Down** to change months, or hold **Ctrl** with those keys to change years. **Home** returns to today. In a date picker, press **Enter** to choose the selected day. **Esc** returns from the picker to the draft, then from the draft to the month without saving.

The calendar is shared by all project workspaces in the same Aster profile. It uses local dates and the system time zone. It supports up to 4,096 saved entries in `$XDG_CONFIG_HOME/aster-desktop/calendar.json`, normally `~/.config/aster-desktop/calendar.json`. The file is private to the user and unencrypted. Close Aster before restoring a backup. If the file cannot be read, Aster protects it from replacement. A failed save leaves the draft open for a retry.

The calendar has no cloud sync. Event titles can appear in the local inbox. Notes stay out of notification messages. Neither the AI guide nor the local MCP bridge receives calendar contents automatically.
