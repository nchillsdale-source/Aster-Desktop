# Project workspaces

Choose **Projects** on the panel or press **Ctrl+Alt+W**. Select **Open folder** and paste a local path such as `~/Projects/training` or select **Browse…**.

Browse opens inside the panel. Select a folder and check the path below the list. **Choose folder** fills in the form. **Cancel** or **Escape** returns to your draft and keeps the name and path you typed. Enter an optional display name and select **Open workspace**. An empty folder is fine. Reopening a known folder restores its existing workspace.

![Aster's project browser with the embedding lab folder selected](media/project-folder.png)

Filter by project name or folder path and press **Enter** to select the first match. **Ctrl+Alt+Left** and **Ctrl+Alt+Right** cycle through open workspaces. **Home** keeps your original desktop. **Ctrl+Alt+A** opens Agent Center for the current workspace.

Each project keeps its own [widgets, notes and wallpaper](widgets.md), [Start menu, pins and favorites](launcher.md), [terminal tabs](terminal.md), chat and agent tasks. Switching keeps running shells and AI requests alive. Application windows remain visible across projects. All workspaces share the same user account and filesystem permissions.

![Project picker with a current workspace, other projects and archived folders](media/workspaces.png)

## Access and history

Use the gear beside a project and choose **Save changes**. Finish or stop outstanding AI requests before changing permissions.

| Setting | New project | What it allows |
| --- | --- | --- |
| Project overview | On | Inspect names, sizes and file types on request. |
| File previews | Off | Read a selected text file for review. Requires Project overview. See [Project context](agent-context.md). |
| Local AI | On | Send chat messages or reviewed agent requests to local Ollama. |
| Save AI history | Off | Keep up to 8 chat exchanges and 12 tasks in private, unencrypted JSON. |

Home has no project folder and disables the first two options. History includes prompts and replies. Aster excludes raw attachments, but answers may quote file contents. Turning history off and saving clears the stored copies.

![Workspace access settings for a sample project](media/workspace-settings.png)

## Archive and restore

The highlighted **Current** row shows your selection. An **Active** row or task count means work is still running. Close that project’s terminal tabs and finish or stop its AI requests to enable the archive button beside the gear.

Archiving removes the workspace from normal switching and releases its live session. Unsaved chats and task results are lost. Your folder, notes, wallpaper and saved settings remain available. If you archive the current workspace, Aster returns to Home. Select **Show archived** and **Restore** to return.

The workspace index lives in `workspaces.json` in the [Aster configuration directory](widgets.md#reuse-and-share). Project settings live under `projects/<id>/`. Renaming a workspace leaves its folder unchanged. If the folder is unavailable, reconnect it at its original location and try again.
