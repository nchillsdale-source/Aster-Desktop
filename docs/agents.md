# Agent Center

Press **Ctrl+Alt+A**, click **Agents** or run `./run --agents`. Check the workspace name at the top before you begin. Choose **New Task** for a single model request or [Project actions](#project-actions) to review a file edit or run a check. For an ongoing conversation, open [Assistant](usage.md#assistant) with **Ctrl+Shift+I**.

| Role | What to ask for |
| --- | --- |
| **Planner** | Break a goal into steps, dependencies and checks. |
| **Reviewer** | Look for defects, edge cases and missing tests in selected code. |
| **Debugger** | Explain a failure and suggest how to reproduce it. Include the error and expected behavior. |

## Select a destination

Choose **Ollama** to include reviewed project attachments. For a text-only request to a separate client, enable **External AI Clients** in that workspace. You can [send a fresh task or copy a prompt](client-integrations.md) to paste yourself. Aster remembers the destination you select for each workspace.

To bring in a draft, select **Agent Task** in Assistant or press **Ctrl+Enter** on a search in the **Ctrl+Shift+P** command palette. Only the draft text moves over. Check the destination before sending.

## Choose a workspace

Press **Ctrl+Alt+W** to [open a project folder](workspaces.md). **Home** accepts text-only tasks. In a project, choose **Project Overview** for an offline map of likely languages, build files and entry points. The scan uses filenames and metadata. It works with **Local AI** off.

New projects enable **Project Overview** and **Local AI**. To attach source text, open the **Workspace Permissions** gear in Agent Center and enable **File Previews**. If you want to find a symbol across files, also turn on **Search Project Files**. Select **Save Changes** before preparing attachments or edits. Changing access clears them.

To resume a project, open [Session Handoff](workspaces.md#session-handoff) in the command palette. It lists unfinished work without sending a request. Use **Agent Center** there to return to the current project's tasks.

## Troubleshoot an error

For a private explanation of system readings or selected logs, try [Troubleshoot with Assistant](troubleshooting.md). For a reproducible issue, press **Ctrl+Alt+B** to [prepare a report](bug-report.md). **Draft for Codex** puts the reviewed text alone in a new Debugger draft, up to 8 KiB. It requires External AI and does not overwrite a task or attach the screenshot. Review the client, permissions and exact request before sending.
You can bring an error from a browser, an editor, a system dialog or any other app that lets you copy text. Enable **Local AI** in this workspace and finish or clear any existing task draft first. No file permission is needed.

1. Copy the error. In an Aster login or nested desktop, press **Ctrl+Alt+J** while working in an app inside that desktop. From an app outside Aster, focus the Aster preview first or run `./run --troubleshoot` from the source directory for the regular preview.
2. In **Paste or Edit the Error**, press **Ctrl+V** after **Error output**. Describe what you tried and what you expected. Remove passwords, keys, private paths and unrelated lines. The instructions and your text share the **8 KiB** prompt limit.
3. Check the **Debugger** role, **Ollama** destination and model, then choose **Review Task → Run Task**. Treat suggested fixes as advice. Aster does not execute them.

The shortcut opens an editable local draft without reading the other app, the clipboard or logs. **Aster Settings → Projects & AI → AI Tools → Troubleshoot an Error** and **Troubleshoot Terminal** in the command palette open the same draft. To prefill it directly from an Aster shell, use the [drawer’s selection shortcut](terminal.md#troubleshoot-terminal) instead.

## Review a function

These earlier screenshots show a sample Rust project and a simulated model reply. Use **Project Actions** for changes with a separate local review.

1. Choose **New Task → Reviewer** and select an installed model. If the list is empty, [check Ollama](usage.md#local-ai), then click **Refresh Agent Models**.
2. Describe the behavior to check. The example asks “Review `sum_even` for empty input and suggest a small regression test.”

![Reviewer selected with the sample task in the Iterator Lab workspace](media/agents.png)

3. Choose **Add Context**, filter by filename or path and press **Enter** to preview the first match. Here the file is `src/lib.rs`. Check for secrets before choosing **Attach File**. For a smaller sample, [search for `sum_even`](agent-context.md#search-project-files) and choose **Attach Excerpt**. To share only the directory map, use **Project Overview → Attach Overview**.
4. Select **Review Task** to inspect the role instructions, prompt, relative filenames and attached text. Use **Edit Task** to make changes. If a file changed since the preview, remove it and attach it again.

![Review before sending shows the exact request with the attached Rust function](media/agent-review.png)

5. Choose **Run Task** to queue the reviewed copy. Select the task under **Recent Tasks** to read or copy the result. The reply cannot edit files or run tests by itself.

![Simulated review suggests assertions for an empty slice and a slice of odd numbers](media/agent-result.png)

## Project actions

Open **Agent Center → Project Actions** or find **Project Actions** in the command palette. Enable **Project Overview**, **File Previews** and the permission for the action you want in **Workspace Permissions**. Choose **Save Changes**. Both workflows work without a model.

| Permission | Steps |
| --- | --- |
| **Reviewed File Edits** | Choose **Edit File**, enter a relative path and use **Load File** for an existing file. Edit the complete text, choose **Review**, inspect the diff and select **Apply Once**. [Edit and undo limits](agent-context.md#reviewed-file-edits) |
| **Sandboxed Commands** | Choose **Run Checks**, select a check and enter one relative path per line. Choose **Review** and inspect every input and argument before **Run Once**. [Available checks and limits](agent-context.md#sandboxed-checks) |

**Reject** returns to the draft. Closing or minimizing Agent Center discards an unapproved project action review. Choose **Review Undo** here for the latest edit, or choose a specific file in [Activity](#activity-and-undo).

### Ask Ollama for a proposal

With **Local AI** enabled, start from an empty action form and task draft. Select **Ask Ollama**, describe the change or check, attach any context yourself and choose **Review Task → Run Task**. Aster excludes the open editor. For example, attach `src/lib.rs` and ask for a regression test in that file.

**Inspect Proposal** opens a supported reply as an editable draft. Verify the path and contents, then review and approve the action separately. A replacement can omit existing code, so check every deletion in the diff. **Leave Proposal** returns to a regular task.

## Activity and undo

Open **Agent Center → Activity** or search the command palette for **Review Agent Activity**. The view belongs to the current workspace. If you approved a workspace switch, look in the workspace you left.

- **In progress** lets you cancel a queued task, stop a running model task or interrupt a sandboxed check. A file write already in progress must finish. Stopping a request cannot recall data already sent to a model.
- **Undo File Changes** lists the files with an undo copy. Choose **Review Undo**, read the proposed change and select **Undo Once** to restore the previous text. For a file Aster created, undo removes that file. Aster rechecks the file before showing the review and again before applying it. [See the file safeguards](agent-context.md#reviewed-file-edits).
- **Approved Actions** shows the source, action, approval time and outcome of Agent Center tasks, project actions and approved desktop requests from Assistant or Local MCP. Prompts, replies, filenames, command arguments and output stay out of this list. A completed request to open a window or prepare a draft says only that Aster handled that request. The activity view cannot reverse commands or desktop requests.

Choose **Activity Settings** or open **Aster Settings → Projects & AI → Agent Activity**. Both options start on. Aster saves these two choices per workspace. The records and copies stay in memory until cleared, archived or Aster closes.

| Setting | What it retains | How to erase it |
| --- | --- | --- |
| **Remember Approvals** | Up to 32 approvals, newest first | **Clear history… → Clear History** |
| **Keep Undo Copies** | The latest edit for each of up to four files, including the relative path and both text versions when replacing a file | **Clear copies… → Clear Copies** |

Turning off either option clears its existing data. Clearing history leaves undo copies, saved conversations and running work alone. Clearing copies leaves your project files intact. An edit approved before you cleared the copies cannot add one back when it finishes.

## Limits and task controls

- Prompts can use up to **8 KiB**. Attach up to **three items** totaling **32 KiB**, including the overview, files and excerpts. Each file must be UTF-8 text up to **16 KiB**. For missing files, try **Rescan Project** and check the [file and scan limits](agent-context.md).
- One model task runs at a time across workspaces and clients. One approved project action can run alongside it. Agent Center accepts up to **six** running or queued items in total.
- **Escape** closes the panel. Switching workspaces keeps approved work running in its original workspace. **Stop Task** cancels a model task. **Stop Check** interrupts a sandboxed check. Wait for an edit to finish before quitting.
- The [Ollama context](usage.md#local-model-context) starts at 8K tokens. The guide, task, attachments and answer share it. Try a shorter sample or a larger context if the input does not fit.
- Task replies over **64 KiB** fail. **Reuse Task** copies the prompt into a regular task. Finish or clear your current task first, then reattach any files.

## Privacy and history

An Ollama task sends the reviewed copy and the [quick reference](assistant-reference.md) at 8K or [full guide](aster-guide.md) at other sizes, with desktop mode, workspace type and permission flags to `127.0.0.1:11434`. Press **F1 → AI Instructions** to inspect the local instructions and [available buttons](usage.md#suggested-desktop-buttons). Aster adds no other task, chat, terminal buffer or handoff note. **Any error text in the prompt goes with the task.** Check the service’s routing and logging before sharing private code.

Click **Session Only** or **History saved locally** for [history settings](workspaces.md#access-and-history). Saved prompts include troubleshooting text. Raw attachments stay out of history, but replies can quote them. **Remove This Result** deletes one task record. Proposal tasks, action drafts, check output and undo data stay out of saved AI history. Applied edits remain in your project.

**Ctrl+Alt+M** opens [Local MCP](mcp-clients.md). A client can prepare a draft with your approval. You still review and run it in Aster.
