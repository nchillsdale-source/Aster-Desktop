# Desktop Time Machine

Press **Super+Shift+T** or open **Settings → System → Desktop Time Machine**. Search Settings for **automatic checkpoints**, **compare changes** or **restore one setting**. A checkpoint records saved desktop preferences. You can include the positions of open windows when you save a checkpoint yourself.

## Keep a point you can return to

1. Finish applying any changes you want to keep. Give your checkpoint an optional name of up to 48 characters, such as *Before rearranging my desk*.
2. To remember floating windows in this workspace, select **Include window positions in this workspace** in a session with Aster window management.
3. Choose **Save Checkpoint** or press **Enter** in the name field. Aster keeps up to 12 manual checkpoints. Delete one to make room when the list is full.

**Automatic checkpoints** starts off. Enabling it saves the current settings if they differ from the latest point. After a burst of changes, Aster waits about a second and a half before checking what was saved. It keeps the 24 most recent automatic checkpoints, separately from the manual ones. Automatic checkpoints omit window positions and pause in Safe Mode. Use **Refresh** to see new entries. Turning off automatic checkpoints keeps existing history.

## Compare and restore settings

Choose a point on the timeline. The change count on each row compares that point with the preceding, older point. Expand **Changes since the previous checkpoint** to see those differences. **Saved settings** compares your current saved values with the point you opened. The arrow runs from the current value to the value you can restore.

- **Restore one setting.** Select one checkbox, for example the accent color. Leave other settings unchecked. Use **Select All Changes** only if you want every listed change. Press **Restore on Next Start**.
- **Cancel.** Choose **Cancel Restore** before reopening Aster. Desktop Time Machine and [Backup & Restore](backups.md) share one restore plan. Finish or cancel a pending plan before scheduling another.
- **Apply.** In a full login, save your work, sign out and sign back in. In a preview, close and reopen the same profile. Aster keeps the latest values of unselected settings, including later changes to the same theme or Lumen view.
- **Undo.** Open **System → Backup & Restore → Review Undo**. Check the affected groups and confirm. The next start reverses only the settings restored in the chosen groups. A later successful restore replaces that undo point.

Use **Tab** or **Shift+Tab** to move between controls, **Space** to select an option and **Esc** to go back from the comparison or cancel a deletion. If a selected value changes while you review it, go back and compare again.

You can restore the [Canvas](canvas.md) starting zoom while keeping the current window title setting, or choose the [Alt+Tab switcher](carousel.md) while keeping the current animation speed. Aster checks hardware support again before using **3D Carousel**. Checkpoints exclude the **Live window previews** setting and all window contents. To remove a file copy speed limit, choose a checkpoint that shows **Unlimited speed** under [Transfer Manager](transfers.md).

## Restore window positions now

In the original workspace, open the apps and reconnect the displays you used. Review each diagram and the text beside it. **Restore Windows Now** moves matching open windows immediately, independently of the settings checkboxes. Press **Super+Ctrl+Z** to undo the move.

Aster can remember up to 32 floating windows with their app IDs, display IDs, order, size and position. Two windows belonging to the same app can change order when reopened. Check the result before continuing. Aster leaves unmatched windows alone and does not start apps or open documents.

## Manage your history

The timeline belongs to the current Aster profile and can be seen from its other workspaces. Names you type and optional window positions can reveal which apps you use. Choose names that are safe to display. [Presentation Mode](presentation-mode.md) covers this page while it is active.

Checkpoints use the [15 portable preference groups](backups.md#export-a-backup). These include the Home menu, Home wallpaper playback, taskbar, theme and tool layouts. Your documents, window titles, screenshots, project contents, notes, clipboard history, passwords, permissions and audio and display profiles stay out of the timeline. Use [Display Profiles](display-profiles.md) to remember the monitor setup itself.

For file transfers, you can restore the number of simultaneous copies, the speed limit and verification. History, notifications, recovery preferences, file paths and browser permissions stay out of checkpoints. Restoring settings never resumes a copy or grants browser access.

Choose **Delete Checkpoint** on a comparison to remove one point. **Clear Timeline** deletes all points for the profile and turns off automatic checkpoints. Both actions ask for confirmation. Neither cancels a scheduled restore.

If a new checkpoint arrives while you are deciding, Aster refreshes the history and leaves it intact. Review the updated list before confirming again.

The local file is `desktop-checkpoints.json` in your Aster configuration directory, normally `~/.config/aster-desktop/`. The scheduled restore and undo record live in `restore-plan.json`. Aster leaves an unreadable history file intact. Use **Retry** after checking the profile, [private file permissions](releases.md#private-settings-after-an-upgrade) and available space. Keep a separate exported backup before upgrading or replacing your computer.
