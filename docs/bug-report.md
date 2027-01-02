# Report a Bug

[Ask Assistant about a problem](troubleshooting.md) · [Measure a slowdown](system-diagnostics.md) · [Edit a screenshot](studio-images.md)

Press **Ctrl+Alt+B** in Aster or open **Settings → System → Reports & Troubleshooting → Report a Bug**. The sidebar calls this page **Reports**. Opening the tool leaves your logs, screen and clipboard alone. You can prepare and edit a report offline.

## Build a useful draft

1. Describe what happened, how to repeat it and what you expected. Include details a developer can test, such as “After I unplug the second display, a maximized window stays half offscreen until I restore it.” You can paste plain text, including a short error message. Leaving the description empty gives you a template.
2. Select only the evidence you need. For a display problem, start with **Aster build and session** and **Displays and graphics**. For an app error, choose **Application warnings and errors**, type the exact process name and select a short time range.
3. Choose **Review Draft** to read those sources once. **Cancel** stops collection and returns you to the form. For another set of sources, choose **Start Over** on the review page and confirm **Discard Draft**.
4. Edit the report directly. Select a passage and choose **Redact Selection** to replace it with `[…]`. **Hide Private Lines** checks the current text again. Read through every line before copying or sharing it.

Aster filters collected evidence for common secrets, addresses and personal paths. **Hide likely private lines in my text** applies the same filter to your description and pasted text by default. Filtering can remove a whole line and can miss sensitive details. Check names, locations, private filenames and anything you add after the first review.

Use **Tab** and **Shift+Tab** to move through the form, **Space** to change a checkbox and **Shift** with the arrow keys to select text. The description accepts 16,384 characters and the editable review accepts 65,536. The handoff limits below use UTF-8 bytes. The review shows the byte count.

## Choose the evidence

| Source | Included when available |
| --- | --- |
| Aster build and session | Aster and GTK versions, session type, operating system, kernel and architecture |
| Displays and graphics | Logical display sizes, refresh rates, GTK scale factors, graphics drivers and PCI vendor and model IDs. On a verified Aster connection, a matching output also shows the physical mode, fractional scale and, where available, HDR peak and SDR white or the SDR profile type. Aster omits monitor names and ICC filenames. |
| Hardware readings | Memory use, load averages, CPU temperature, GPU model, activity, video memory and temperature |
| Latest performance check | A summary of the most recent completed [System Monitor check](system-diagnostics.md), including process names. This choice never starts a new test. |
| Application warnings and errors | Journal warnings and more serious messages for one process. Use the short Linux process name, such as `aster-desktop`, up to 15 ASCII characters. |
| Compositor events | Journal messages through informational priority from the Aster compositor or session supervisor |

Log requests cover your account on the current boot and the last **5**, **15** or **30** minutes. Aster requests up to 12 messages per selected source, shortens long lines and omits the journal envelope. A negative time shows how long before collection the message occurred. Lower priority numbers indicate more serious messages. Some apps write elsewhere and some logins restrict journal access. If no useful messages appear, paste a short relevant excerpt yourself.

Under **Reports & Troubleshooting**, choose whether new drafts preselect display or hardware data and set the default log interval. These preferences stay on this device. Log access, process names and screenshots are never saved as defaults.

## Add an optional screenshot

Use **Add Screenshot** to pick one existing, single-frame PNG. If you need an image first, capture just the relevant area in [Aster Studio](studio-images.md) and save your PNG. Review requires FFmpeg and Bubblewrap. The input limits are 64 MiB, 24 megapixels and 16,384 pixels per side.

Crop away unrelated content. Use **Redact** over private areas and apply each change. You can set precise bounds with the keyboard. A highlight leaves text readable. Choose **Use Image** to attach the reviewed pixels. Aster keeps the original file unchanged, flattens transparency and creates a fresh PNG without the original metadata or editing history. Closing the editor without choosing **Use Image** discards the edit.

## Share only what you choose

- **Copy Text** puts the current text on the clipboard. **Open GitHub Issue** opens the [new issue page](https://github.com/nchillsdale-source/Aster-Desktop/issues/new) without adding the report to the address. Paste the text, add a concise title and check what will be public. If you want to include an image, return to Aster, choose **Copy Image** and paste that separately. Each copy replaces the previous clipboard contents. Submit the issue yourself on GitHub.
- **Draft for Codex** opens a separate [Agent Center](agents.md) task for your review. It accepts up to 8 KiB and requires **External AI**. Finish or clear an existing draft first. The final Codex request includes the task role and public Aster guide. Review the complete request before sending. Clearing or submitting the draft restores your previous destination unless you selected another one.
- **Review in Assistant** opens a separate [local troubleshooting review](troubleshooting.md). It accepts up to 24 KiB and requires **Local AI**. Choose **Ask Assistant** there to send the edited text to your local service.

Both options transfer only your reviewed report text to the next window. Neither includes the attached image. Check **Settings → Projects & AI → Workspace & AI** for permissions. Copying remains available with AI disabled. Changing workspace permissions clears the draft and its image. Save any edits you need first. Renaming the workspace keeps the draft.

Aster keeps this report in memory. Closing it or changing workspaces clears the report and cancels pending collection. Aster’s lock action also clears unsent report handoffs. For a third-party locker, this depends on receiving a lock notification. Removing an attachment or discarding a report cannot retract copies, separate drafts or published issues. Clipboard managers and receiving applications can retain anything you deliberately copy.
