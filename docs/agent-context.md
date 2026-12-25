# Project context

Use **Project overview** on a local project folder to see likely languages, build files, entry points and a short directory map. Aster looks at names, sizes and file types. The overview reads no file contents, runs no project code and makes no model or network request. Language counts are based on source extensions. A “build file” label marks a language inferred from a manifest alone. An entry point is a suggestion based on a conventional filename.

## Choosing a file

Choose a relative path in the file picker to read its preview. Check the exact text, including any private details, before approving it for a model request. The overview and file preview are separate actions. A file might have changed since the overview.

- A preview contains one complete UTF-8 text file of at most **16 KiB** (16,384 bytes). Aster refuses oversized files, binary control characters and invalid UTF-8. It never silently shortens a preview.
- The picker lists at most **128** candidates. It prioritizes build files, likely entry points and introductory documents, then sorts the selected paths alphabetically. Content checks happen only when previewing, so a listed file can still be refused.
- Hidden names, common generated and dependency folders, unknown file types, unsafe names and likely credential filenames are skipped. The preview also checks for common credential patterns. These are heuristics. They can miss secrets or reject harmless source code. Aster does not interpret Git ignore rules.

## Scan limits

The scan visits up to **64 folders** including the project root. It examines up to **512 entries per folder** and **4,096 entries overall**, counting skipped entries too. Relative paths can contain at most five components and 240 UTF-8 bytes. A partial-scan notice means a limit was reached or a folder could not be read. Choosing a smaller project subfolder can help.

The report stays below 4 KiB. It shows up to eight languages, six build files, six possible entry points and 18 folder rows with up to five names per row. An ellipsis indicates omitted names. Each folder's bounded sample is sorted. On very large projects the filesystem's enumeration order can affect which entries fit.

## Local filesystem requirements

Use a direct folder path on Linux with `openat2` support and `/proc/self/fd` available. The workspace picker resolves the project folder when you add it. The scanner rejects symbolic links in the saved path or its descendants, nested mounts, multiply linked files and special files. Aster pins each candidate before reading it. If a safe path cannot be opened, the operation fails without retrying through a less restrictive path.

Cancellation is checked between filesystem operations. A slow or remote filesystem can still delay a pending read. Use a local checkout for predictable performance.
