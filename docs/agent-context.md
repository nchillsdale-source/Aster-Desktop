# Project context and local actions

Use **Project Overview** on a local project folder to see likely languages, build files, entry points and a short directory map. Aster looks at names, sizes and file types. The overview reads no file contents, runs no project code and makes no model or network request. Language counts are based on source extensions. A “build file” label marks a language inferred from a manifest alone. An entry point is a suggestion based on a conventional filename.

**Attach Overview** includes those names in an [Ollama task](agents.md#review-a-function). Check them for sensitive details. The optional [Git overview widget](widgets.md#git-overview) uses the same permission for a separate read of limited Git metadata.

## Choosing a file

Choose a relative path in the file picker to read its preview. Check the exact text, including any private details, before approving it for a model request. The overview and file preview are separate actions. A file might have changed since the overview.

- A preview contains one complete UTF-8 text file of at most **16 KiB** (16,384 bytes). Aster refuses oversized files, binary control characters and invalid UTF-8. It never silently shortens a preview.
- The picker lists at most **128** candidates. It prioritizes build files, likely entry points and introductory documents, then sorts the selected paths alphabetically. Filtering in **Add Context** checks paths only. A listed file can still fail the content checks when opened.
- Hidden names, common generated and dependency folders, unknown file types, unsafe names and likely credential filenames are skipped. The preview also checks for common credential patterns. These are heuristics. They can miss secrets or reject harmless source code. Aster does not interpret Git ignore rules.
- **Attach File** keeps a snapshot for the task. The queue sends the copy you reviewed even if the file later changes. To use a newer version, remove the attachment, preview the file again and reattach it.

Aster opens the selected file once for review and reads through that file handle. A replacement with the same name cannot redirect the read to a different file. The contents can still change while a file is open. If a preview no longer matches what you expect, rescan and review it again. [Reviewed edits](#reviewed-file-edits) accept LF and CRLF line endings and reject a lone carriage return.

## Search Project Files

Use this when you know a symbol or message but need its location. Search reads eligible files in the current project on demand. It works with **Local AI** off and uses no index, shell command or model request.

1. Open **Aster Settings → Projects & AI → Workspace & AI**. Enable **Project Overview**, **File Previews** and **Search Project Files**. The last two start off. If you plan to attach an excerpt, enable **Local AI** too. Check [what changing access clears](workspaces.md#access-and-history) before choosing **Save Changes**.
2. Press **Ctrl+Alt+A**. For attachments, select **Ollama** in **New Task**. Choose **Project Overview → Search Files** and enter literal text on one line, for example `sum_even`, up to **128 characters**. Select **Match Case** if needed. Press **Enter** or **Search** to start. **Cancel**, editing the query or changing **Match Case** stops the current search.
3. Choose a result such as `src/lib.rs:14`. Each matching line gets one result. The preview marks that line with `>` and shows up to two lines on either side. Use **Back to Results** to compare locations.
4. To share those lines, inspect them for secrets, then choose **Attach Excerpt**. The path, line reference and numbered text count as one [task attachment](agents.md#limits-and-task-controls). You still choose **Review Task → Run Task** to send it.

Search uses the latest overview’s candidate list. It checks up to **128 files**, each up to **16 KiB**, and shows up to **40 matching lines**. It skips unreadable files and files that fail the preview checks or contain certain invisible characters or standalone carriage returns. Check the searched and skipped counts. For partial results, narrow the query or open a smaller project folder if the [scan hit a limit](#scan-limits). **Rescan Project** picks up new files.

Aster rechecks the folder and file when you open a result and again when attaching it. If the file changed, search again. If the folder changed, return to **Project Overview** and rescan. Leaving search discards the query and results. An attached excerpt stays a snapshot until you remove it or clear the draft.

## Reviewed file edits

In [Project actions](agents.md#project-actions), choose **Edit File**. Use the folder button to list candidates or enter an eligible relative path such as `src/lib.rs`. Use **Load File** before editing, or enter the entire replacement. For a new file, the parent folder must already exist. Check the path, byte counts, line endings and diff before **Apply Once**.

- Both versions must pass the **16 KiB** limit and text checks above. Edits and checks also reject certain invisible characters and standalone carriage returns. Use LF or CRLF.
- Aster can replace an ordinary writable file you own. It preserves the owner, group and permission bits. It refuses special permission bits, access control lists, extended attributes other than a matching SELinux label, or a filesystem that cannot perform the required atomic rename. New files start with mode `0600`.
- If the file changed, save your draft elsewhere. **Clear** resets both the edit and check forms. Choose the path again and select **Load File**. If Aster reports a recovery file, inspect the named file beside the target before continuing.
- **Review Undo → Undo Once** restores the previous text or removes a file Aster created. [Activity](agents.md#activity-and-undo) keeps one undo copy per file for up to four files in this workspace. Editing the same file replaces its previous copy. Editing a fifth file drops the oldest copy.
- Aster checks the active workspace, project root, parent directory, file identity, contents and permissions before undo. If a check fails, inspect the current file in an editor. A successful undo consumes its copy. Changing workspace permissions, clearing or disabling copies, archiving the workspace or quitting Aster discards the remaining copies.

## Sandboxed checks

Choose **Run Checks** and list **1–12** distinct files, one relative path per line. Each file can contain up to **16 KiB**. **Review** shows the command, arguments and complete inputs. **Run Once** rechecks them and gives the tool read-only copies in `/project`. If a file changed, review again.

| Check | What to include |
| --- | --- |
| Count lines, words and bytes | Any eligible text files. Uses `wc`. |
| Validate JSON | One complete document per `.json` file. Empty input and multiple documents fail. Uses `jq`. |
| Check Rust formatting | `.rs` files and any modules they reference. `rustfmt` checks Rust 2021 formatting without writing changes. |
| Run Python unit tests | A top-level `test*.py` module such as `test_sum.py` and its local imports. Python runs `unittest` discovery with the standard library. **This executes the selected code.** Only run tests you trust. Check how many tests ran. |

Checks require Linux user namespaces, `/usr/bin/bwrap` and the selected system tool in `/usr/bin`. Python also requires `libseccomp.so.2`. The sandbox has temporary space, system libraries and the reviewed copies. It has no network access or access to your home directory or live checkout. Only these four checks are available.

Limits are **10 seconds** elapsed, **5 seconds** of CPU time, **256 MiB** of address space and **32 KiB** of combined output. Choose **Stop Check** to cancel. Return to **Project Actions** in the original workspace for results.

## Scan limits

The scan visits up to **64 folders** including the project root. It examines up to **512 entries per folder** and **4,096 entries overall**, counting skipped entries too. Relative paths can contain at most five components and 240 UTF-8 bytes. A partial-scan notice means a limit was reached or a folder could not be read. Choosing a smaller project subfolder can help.

The report stays below 4 KiB. It shows up to eight languages, six build files, six possible entry points and 18 folder rows with up to five names per row. An ellipsis indicates omitted names. Each folder's bounded sample is sorted. On very large projects the filesystem's enumeration order can affect which entries fit.

## Local filesystem requirements

Use a direct folder path on Linux with `openat2` support and `/proc/self/fd` available. The workspace picker resolves the project folder when you add it. The scanner rejects symbolic links in the saved path or its descendants, nested mounts, multiply linked files and special files. Aster pins each candidate before reading it. If a safe path cannot be opened, the operation fails without retrying through a less restrictive path.

Cancellation is checked between filesystem operations. A slow or remote filesystem can still delay a pending read. Use a local checkout for predictable performance.
