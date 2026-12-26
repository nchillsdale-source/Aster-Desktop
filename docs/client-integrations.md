# Sending a task from Aster to a client

Open **Agent Center → New Task** with **Ctrl+Alt+A**. To bring in a draft, use **Agent Task** in Assistant or press **Ctrl+Enter** in the command palette. Aster can send a fresh text-only task to a supported command-line client and display its Markdown reply. Your existing client conversations stay separate.

[Local MCP](mcp-clients.md) works in the other direction. A client asks Aster for a permitted action. Leave MCP off if you only want to send tasks. [Session Handoff](workspaces.md#session-handoff) is a separate local reminder for returning to a project. It never sends your note or task list to a client.

## Choose a destination

| Destination | What happens | Requirements |
| --- | --- | --- |
| Ollama | Optional project attachments, including [search excerpts](agent-context.md#search-project-files), and [action proposals](agents.md#ask-ollama-for-a-proposal). | [Local AI setup](usage.md#local-ai). |
| Codex CLI | A new ephemeral Codex App Server session on stdin and stdout. Aster checks the negotiated model, empty tool set and empty execution environments before a turn. | Native Linux `codex` with explicit tool isolation support. Tested with 0.180.0-alpha.5.1. Set `CODEX_API_KEY`. |
| Claude Code | One non-interactive request with tools and MCP disabled. The provider resolves the `sonnet` model alias. | Native Linux `claude` 2.x from 2.1.286 with the required print, safe mode and bare flags. Tested with 2.1.310. Set `ANTHROPIC_API_KEY`. |
| Gemini CLI | Run the exact supported release in a disposable profile with a deny-all tool policy. The model is `gemini-3.8-flash`. | The pinned ZIP below, Node.js 22.18 or newer and `/usr/bin/unzip`. Set `GEMINI_API_KEY`. |
| Antigravity | **Review Copy → Copy Prompt**. Paste the reviewed text into your chosen client. | The tested 1.6.4 CLI retained a built-in task tool in an isolated test. Direct sending stays disabled. |
| Other desktop apps | Use the same manual copy flow from an external destination. | The receiving app controls its own tools, retention, model and billing. |

## Prepare the workspace

In **Aster Settings → Projects & AI → Workspace & AI**, turn on **External AI Clients** and choose **Save Changes**. This starts off in each workspace, including Home. **Local AI** can stay off. In Agent Center, choose **Leave Proposal** if needed and remove all attachments before selecting an external destination. Aster remembers your explicit destination choice even with history off.

[Troubleshooting](agents.md#troubleshoot-an-error) and approved **Local MCP** task requests start as editable Ollama drafts even if you usually choose another client. **Switching the destination keeps the prompt text.** Remove any diagnostic output or private details you do not want to send or copy before reviewing an external task.

### Copy a prompt

Select an external destination, choose a role and enter your task. Select **Review Copy → Copy Prompt** to put the role instructions, task and public [Aster guide](aster-guide.md) on the clipboard. This works without a supported CLI or key. Copying adds no job and sends nothing. Clipboard managers may retain the text. Check the receiving app’s tools, permissions and costs before pasting.

## Set up a direct handoff

1. Install a trusted client and `/usr/bin/bwrap` with `--ro-bind-fd` and `--disable-userns` support. Linux user namespaces must be available. On Fedora, `sudo dnf install bubblewrap` installs the sandbox tool. The client must be owned by you or root without group or public write access.
2. Start the [desktop profile](workspaces.md#profiles) with only the relevant provider key in its environment. Use your secret manager. Keep keys out of prompts, launch arguments, desktop entries and settings. Aster uses no saved browser sign-in or subscription session. Keys apply to that running desktop. Save your work and restart it to change keys.
3. Select the destination in Agent Center. Aster checks the selected installation locally. Use **Check Client** to refresh. For Codex and Claude it searches absolute PATH entries and `~/.local/bin`, plus the bundled Codex location when available. An npm wrapper may lack a standalone executable.
4. Choose a role, enter one task up to **8 KiB** and click **Review Task**. Verify the destination, model, installation and complete text. Choose **Edit Task** to return or **Send to…** to approve one queued task. The provider may store the text and charge your account. Claude’s client-side budget check is advisory.
5. Read or copy the reply. The client has **180 seconds** and a **64 KiB** reply limit. **Stop Task** cancels queued work or stops the local client. It cannot recall a sent request or reverse charges. **Reuse Task** returns the prompt for a fresh review.

[![Aster shows the destination, cost warning, exact task and guide before sending through a disposable test client](media/client-review.png)](media/client-review.png)

## Optional Gemini bundle

Download the unmodified **gemini-cli-bundle.zip** from [Google's v0.74.0 release](https://github.com/google-gemini/gemini-cli/releases/tag/v0.74.0). From the folder containing the ZIP, use the following commands.

```bash
sudo dnf install nodejs unzip bubblewrap
sha256sum gemini-cli-bundle.zip
install -Dm600 gemini-cli-bundle.zip "${XDG_DATA_HOME:-$HOME/.local/share}/aster-desktop/clients/gemini-cli-bundle.zip"
```

The expected SHA-256 is `b4c6e1f7eec331d17c8b1dc96506953c35c7dc1af3e1b2ecb4d47f62ae2ba552`. Aster checks the exact bytes before extracting the headless components inside temporary storage. It checks the system Node runtime or the bundled runtime from an installed desktop client. Aster never downloads or upgrades the client for you.

Gemini expands file references even inside email addresses. Escape a literal at-sign as `\@` or select a different destination. Unescaped references are rejected before review. Provider model availability still depends on your account.

## What leaves the desktop

- The reviewed request includes the role instructions, task text and public guide. Aster does not append chats, files, search results, terminal buffers, clipboard contents, handoff notes, model readings, live permission flags or workspace paths. Anything already in the task text goes with it. The client adds its own protocol instructions and metadata.
- Aster checks the installation without network access or credentials. If it changes before execution, check the client and review again. A failed check never switches providers.
- The launcher keeps provider keys out of the ordinary environment inherited by apps and terminal tabs. An approved client gets one provider key, a temporary home and an empty working directory. Aster mounts neither your checkout nor the desktop socket. **The client has network access** with no provider-only restriction.
- External replies cannot trigger desktop actions. The [workspace history setting](workspaces.md#access-and-history) applies to finished external tasks, including prompts and results.

## Verification

A private Wayland test uses a disposable [client fixture](../tests/wayland/client.sh) for approval, cancellation, workspace changes and secret handling. Offline probes and simulated HTTP responses verify the supported clients' local behavior. These checks do not validate a paid account, remote model access or a real bill.

See the [Codex App Server reference](https://developers.openai.com/codex/app-server/), [Claude Code headless mode](https://code.claude.com/docs/en/headless), [Gemini policy engine](https://geminicli.com/docs/reference/policy-engine/) and [Antigravity agents](https://antigravity.google/docs/subagents/).
