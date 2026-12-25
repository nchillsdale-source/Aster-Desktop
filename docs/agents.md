# Agent Center

Click **Agents**, press **Ctrl+Alt+A** or run `./run --agents`. Each task uses only the context you choose and Aster’s built-in instructions. For a conversation, use [Assistant](usage.md#assistant) with **Ctrl+Shift+I**.

| Role | What to ask for |
| --- | --- |
| **Planner** | Break a goal into steps, dependencies and checks. |
| **Reviewer** | Look for defects, edge cases and missing tests in selected code. |
| **Debugger** | Explain a failure and suggest how to reproduce it. Include the error and expected behavior. |

## Choose a workspace

Press **Ctrl+Alt+W** to [open a project folder](workspaces.md). **Home** accepts text-only tasks. In a project, choose **Project overview** for an offline map of likely languages, build files and entry points. The scan uses filenames and metadata. It works with **Local AI** off.

New projects enable **Project overview** and **Local AI**. To attach source text, open the **Workspace permissions** gear in Agent Center, enable **File previews** and select **Save changes**. Permission changes clear attachments and pending reviews.

## Review a function

These screenshots show the real Agent Center with a sample Rust project and a simulated model reply.

1. Choose **New task → Reviewer** and select an installed model. If the list is empty, [check Ollama](usage.md#local-ai), then click **Refresh agent models**.
2. Describe the behavior to check. The example asks “Review `sum_even` for empty input and suggest a small regression test.”

![Reviewer selected with the sample task in the Iterator Lab workspace](media/agents.png)

3. Choose **Add context**, filter by filename or path and press **Enter** to preview the first match. Here the file is `src/lib.rs`. Check for secrets before choosing **Attach file**. To share only the directory map, use **Project overview → Attach overview**.
4. Select **Review task** to inspect the role instructions, prompt, relative filenames and attached text. Use **Edit task** to make changes. If a file changed since the preview, remove it and attach it again.

![Review before sending shows the exact request with the attached Rust function](media/agent-review.png)

5. Choose **Run task** to queue the reviewed copy. Select the task under **Recent tasks** to read or copy the result. Check suggested tests yourself. The agent cannot run commands or edit files.

![Simulated review suggests assertions for an empty slice and a slice of odd numbers](media/agent-result.png)

## Limits and task controls

- Prompts can use up to **8 KiB**. Attach up to **three items** totaling **32 KiB**, including the overview. Each file must be UTF-8 text up to **16 KiB**. For missing files, try **Rescan project** and check the [file and scan limits](agent-context.md).
- Agent Center runs one task at a time across all workspaces, with up to six running or queued. **Escape** closes the panel. Switching workspaces keeps tasks running. **Stop task** cancels a queued or running request. Quitting Aster ends pending work.
- Replies over **64 KiB** fail. Choose **Reuse task** to edit the prompt and ask for a shorter answer. Finish or clear any existing draft first. Attachments must be selected again.

## Privacy and history

Each request sends the reviewed copy and the [built-in Aster guide](aster-guide.md) with mode and permission flags to Ollama at `127.0.0.1:11434`. Press **F1** to inspect those instructions and use the back arrow to return. Aster excludes other tasks, chat and terminal output. A suggested desktop button acts only when clicked. Model routing and logging depend on the service.

Click **Session only** to change [history settings](workspaces.md#access-and-history). **Save AI history** starts off. Enabling it stores up to 12 finished tasks in `agent-history.json` and eight chat exchanges in `assistant-history.json`. These [workspace files](usage.md#files-and-limitations) are unencrypted. Task records include the prompt, result and attachment count. Raw attachments are excluded, but replies may quote them. **Remove this result** deletes one record. Turning saving off and clicking **Save changes** clears both stored histories.

**Ctrl+Alt+M** opens [Local MCP](mcp-clients.md). A client can prepare a draft with your approval. You still review and run it in Aster.
