# Lumen Transfer Manager

Press **Ctrl+J** in [Lumen](lumen.md), choose **F8 → Transfer Manager**, or use **Super+Shift+J** on the Aster desktop. **Files** shows work from all Lumen windows. **Browser** shows downloads from browsers you choose to connect.

Use **Ctrl+Tab** to switch pages, **Ctrl+1** for Files and **Ctrl+2** for Browser. The settings button opens **Settings → Apps & Tools → Transfer Manager**. Search Settings for **speed limit**, **verify**, **history**, **resume** or **browser downloads** to reach the relevant control.

## Copy or move files

Start a copy or move as usual. Paste into a folder, drag a selection, use the File Shelf, or send items to the other pane in Split View. Lumen checks the original selection and destination before adding the request. Confirm moves when prompted. Each request becomes one job, even if you selected several items. Local folders, external drives and mounted network shares work when the system exposes a local path with the required filesystem support.

**Mounted shares.** Copying from a Linux 9p share over virtio worked in testing, including resume. The tested driver could not rename a file without risking replacement. Lumen stopped copies to that share, kept the source intact and removed the unfinished copy. If you see this failure, choose a destination that supports atomic renames without replacement.

- **Pause** frees a slot for another transfer. **Resume** makes the job eligible to run again. Moves within one volume may finish immediately because they only change a name or location.
- Use the **up** and **down** buttons on queued or paused jobs to change their order. Running jobs keep their slots. If a button becomes unavailable at the end of the queue, keyboard focus moves to **Pause** or **Resume** on the same job.
- **Cancel transfer** stops that job at the next safe point. Completed items stay in place. A drive or server can take time to return from an active read or write.
- Expand **Locations** to check the paths. Each row shows bytes and, when the total is known, progress and estimated time remaining. The graph tracks recent copy speed. Reading, writing and speed limit hints reflect measured time. Folder copies start without a second walk to calculate their size, so their final byte count can remain unknown.
- Close the manager with **Ctrl+W** or **Escape**. The queue keeps running. Closing a Lumen window with active work brings you back to the operation or its review. Let cleanup finish before disconnecting a drive.

Aster’s taskbar receives aggregate progress. Completion and error notifications omit filenames. Skip and Cancel do not generate completion notifications.

## Resolve a name conflict

**Keep Both** adds a number to the new name. **Skip** leaves the incoming item in place. You can repeat either choice for the remaining conflicts in that request. **Choose Another Name** accepts a single filename in the chosen folder.

For regular files, **Compare File Contents** checks both files byte for byte. **Replace and Keep Previous** is available for distinct regular files when Lumen can reserve a backup name. Review the exact location in the confirmation. The previous file remains in that folder with a suffix such as `.previous`. A new occupant blocks publication. Replacement requires a separate decision for each file and never merges folders or follows a link.

On a move between volumes, Lumen checks the published copy and the original again before moving the original to Trash. If it cannot preserve or verify the original's metadata, it keeps the source and reports the result. Check **Details** in the originating Lumen window for individual errors.

## Set the pace and verification policy

| Control | Effect |
| --- | --- |
| Simultaneous transfers | Run one to four file jobs at once. The default is two. Paused jobs and jobs awaiting review do not consume a slot. |
| Speed limit in MiB/s | Share one limit across file copies in every Lumen window. Zero means unlimited. This setting covers payload writes, excluding comparison reads and browser downloads. |
| Verify new copies | Reread both files and compare every byte before publishing each new copy. This takes additional disk time. Jobs keep the policy they received when queued. |
| Allow interrupted copies to resume | Create private recovery records for eligible new copies. Existing interruptions stay available for review. |
| Notify when transfers finish | Send completion and error notifications for file transfers. |
| Keep file transfer history | Keep up to 50 recent results on this device, with a short display name, time, byte count and outcome. Turning this off clears the saved results. |

## Review interrupted copies

For a top-level regular file of at least 1 MiB, Lumen can keep an unfinished copy in a hidden `.lumen-…` folder on the destination. Its private recovery record contains the original paths and file identities. Ordinary cancellation removes a new copy's staging files. Unexpected interruption or disconnection can leave a checkpoint for review. Folder trees, links and filesystems that cannot provide private staging do not support this recovery.

If the destination runs out of space while writing a copy, **File Transfers** prompts you to free up space. The original file window still reports the failed operation. Check for a saved copy before you try again.

Reconnect the original drives. Open **Files → Interrupted Copies → Review Interrupted Copy**. Nothing resumes automatically. A sudden unplug can appear as **Transfer failed** in history if the drive reports a write error first. Check **Interrupted Copies** for a saved copy.

- **Resume Copy** checks the stored paths and identities, compares every saved byte, copies the remainder and verifies the full result. Recovery always keeps the source, including after an interrupted move. If a file changed, the drive has a different identity, or the destination name is now occupied, review the files before starting a fresh copy.
- If **The destination folder changed** appears, check that the original drive is mounted at the same location. A different drive at the same path cannot take over a saved copy. Retry after reconnecting the original drive.
- **Discard Partial File** asks for confirmation and removes only the identified partial file and its record.
- **Forget Record Only** removes the private record even if the drive is offline. The hidden unfinished file remains on the drive.

**Clear History** removes saved results independently of recovery records. It leaves actual files, interrupted copies and browser history untouched. If a private stage has changed or is too large to clean up safely, Lumen leaves unverified files alone and reports the cleanup issue in **Details**.

## Connect a browser

See [Browser downloads](downloads.md) for Firefox, Brave, Brave Origin, Google Chrome and Chromium. Sharing starts off. In **Transfer Manager** settings, turn on **Allow connected browsers to share downloads**, check your browser and select **Prepare extension**. Use **Copy address** and **Copy path** to load the extension. You can return to **Browser setup** to resume the steps. Approval happens in the browser.

Open **Browser** to see available controls for downloads shared by a connected browser. The browser owns these transfers, including their destination, speed and resume support. Web addresses and private downloads stay in the browser. Turning off sharing disconnects the feed without changing your files.
