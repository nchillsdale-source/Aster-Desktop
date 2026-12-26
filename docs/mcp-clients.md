# Connect a local MCP client to Aster

A local Model Context Protocol (MCP) client starts `aster-mcp` and communicates over standard input and output, or **stdio**. The helper connects to the running desktop through a private Unix socket. Aster offers no network endpoint or public URL.

**A local client can use a cloud model.** It may send prompts, tool descriptions, results or resources to its provider. Keep tool confirmations enabled. For offline use, check both the client and the model configuration.

## Prepare Aster

1. Sign in to the installed Aster session, or build from source with `scripts/build` and use `./run` for the Plasma window or `./run --nested` for the nested session.
2. Press **Ctrl+Alt+M** or open **Aster Settings → Projects & AI → Local MCP** in that desktop. Turn on **Enable Local MCP** and keep Aster running.
3. Use a local client running as the same user in the same Linux session. For the installed RPM, use `/usr/libexec/aster-desktop/aster-mcp`. For a checkout, run `test -x ./aster-mcp && realpath ./aster-mcp` in the source directory. Substitute that absolute path for `/path/to/Aster-Desktop/aster-mcp` throughout. Keep the quotes around paths with spaces.
4. Configure one entry named `aster` in your client. Let the client launch the process. For the Plasma window or dedicated Aster login pass no arguments. For a nested Aster session, pass `--nested` as a separate argument. Avoid adding a second entry if the client already has one.

**Access starts off each time the desktop starts.** Enabling MCP shares [status](#what-the-client-can-request) immediately. **Share Workspace Names** and **Allow Desktop Requests** each start off. The switches cover all workspaces in that running [profile](workspaces.md#profiles) and are independent of **External AI Clients**.

Aster checks the Linux user on both ends of its socket. Any process under your account that can reach the socket can use the enabled permissions. Aster cannot verify a particular client brand or model. The footer shows **Off**, **Read Only** or **Ask Each Time**. Changes apply immediately. **Ask Each Time** requires approval for desktop actions. Enabled status and name sharing remain readable without a prompt. Turn off **Enable Local MCP** or choose **Disconnect** to close the socket and reset these permissions. Remove the client entry to stop it launching the helper.

![Local MCP running with workspace sharing and desktop requests enabled in a test profile](media/local-mcp.png)

## ChatGPT desktop and Codex

Use a local Codex host. In versions of ChatGPT desktop with **Settings → MCP servers → Add server**, name the server `aster`, choose **STDIO** and use **Copy Path** from Aster for the command. Leave arguments empty for Plasma or the Aster login. Add `--nested` for the nested Aster session. Save and restart the server. A web-only client cannot launch this executable. [OpenAI’s MCP guide](https://learn.chatgpt.com/docs/extend/mcp)

For CLI setup, check for an existing registration before adding one from the Aster source directory.

```bash
codex mcp add aster -- "$PWD/aster-mcp"
codex mcp get aster
```

For a nested Aster session, append ` --nested` to the first command. To remove the entry, use `codex mcp remove aster` on the same host. Check the path again if you move Aster.

## JSON for local clients

For clients using an `mcpServers` map, choose **Copy JSON** in Aster and merge just the `aster` entry into the existing map. Preserve other settings and servers. This complete example works for an empty configuration file.

```json
{
  "mcpServers": {
    "aster": {
      "command": "/path/to/Aster-Desktop/aster-mcp",
      "args": []
    }
  }
}
```

For a nested Aster session, change the argument list to `"args": ["--nested"]`. Keep the executable path alone in `command`. The client-specific instructions below identify which file to edit.

## Claude Code

In the directory where you use Claude Code, register a private, project-specific entry. The `local` scope keeps it in your own Claude settings. Everything after `--` is the server command and its arguments. [Claude Code MCP guide](https://code.claude.com/docs/en/mcp)

```bash
claude mcp add --scope local --transport stdio aster -- "/path/to/Aster-Desktop/aster-mcp"
claude mcp get aster
```

For a nested Aster session, append ` --nested` to the first command. Open `/mcp` in Claude Code to check the connection and tools. To remove the entry from the same directory, run `claude mcp remove --scope local aster`.

## Claude Desktop on Linux

Use a desktop build that supports local MCP servers on the same Linux computer as Aster. Check [Claude Desktop platform requirements](https://support.claude.com/en/articles/10065433-install-claude-desktop) for your distribution.

1. Merge the JSON above into `~/.config/Claude/claude_desktop_config.json`. In versions with **Settings → Developer → Edit Config**, that control opens the configuration file. Quit Claude Desktop completely and reopen it. [MCP project's local Claude Desktop setup](https://modelcontextprotocol.io/docs/develop/connect-local-servers)
2. Check **Settings → Desktop app → Extensions → Manage → Local MCP servers** for status and logs. In chat, open **+ → Connectors** and look for Aster's tools. [Anthropic's local MCP instructions](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop)
3. To disconnect, delete just `mcpServers.aster` from the JSON and restart the app.

Cloud sessions using [Anthropic’s remote connectors](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp) cannot launch this local entry.

## Gemini CLI

Use this example with an existing, working Gemini CLI installation. Check the [Gemini CLI transition](https://geminicli.com/) and [Google’s account notice](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) for eligibility.

Run the following in a project you trust. The user scope stores the entry in `~/.gemini/settings.json` and makes it available across your projects. Omit the `--trust` flag to keep tool approval prompts. [Gemini CLI MCP setup and commands](https://geminicli.com/docs/tools/mcp-server/)

```bash
gemini mcp add --scope user --transport stdio aster "/path/to/Aster-Desktop/aster-mcp"
gemini mcp list
```

For a nested Aster session, use the JSON example with the nested argument in `~/.gemini/settings.json`. In Gemini CLI, run `/mcp` to inspect tools. Local servers can appear disconnected in untrusted folders. To remove this user entry, run `gemini mcp remove --scope user aster`.

**Gemini web and mobile** custom apps require an MCP server URL. The Aster launcher cannot be entered there. [Google's Gemini Apps connection requirements](https://support.google.com/gemini/answer/17209137)

## Google Antigravity IDE and CLI

The IDE and CLI share `~/.gemini/config/mcp_config.json` for all projects. To limit registration to a single workspace, merge the JSON example into `.agents/mcp_config.json` inside that trusted workspace instead. Keep machine-specific paths out of shared commits. Configure the server once per chosen scope. [Antigravity MCP configuration](https://antigravity.google/docs/mcp/)

### Antigravity IDE

In the agent side panel open **… → MCP Servers → Manage MCP Servers → View raw config**. Merge the JSON example, save and reopen the MCP manager. Verify that `aster` appears and offers tools. If needed, restart the IDE. To remove it, delete just the `aster` entry from the file you edited and reload. [Antigravity IDE setup](https://antigravity.google/docs/mcp/?tab=ide)

### Antigravity CLI

For the shared user configuration, use these commands if you have not already added the server in the IDE. [Antigravity CLI commands](https://antigravity.google/docs/mcp/?tab=cli)

```bash
agy mcp add --type stdio aster -- "/path/to/Aster-Desktop/aster-mcp"
agy mcp list
```

For a nested Aster session, append ` --nested` to the first command. Use `/mcp` in the CLI to check status, restart the server and inspect its tools. Run `agy mcp disable aster` to pause it or `agy mcp remove aster` to delete the shared user entry. For a workspace entry, remove it from that workspace's JSON file.

## Verify the desktop connection

- Request only `aster_status` to check the live desktop. The helper can list all 13 tools and serve the [bundled guide](aster-guide.md) at `aster://guide` even when the desktop is disconnected. This resource contains public instructions without the active workspace's permission flags. Restart the helper after upgrading so the client sees the current catalog.
- If the process fails to start, check the executable path, file permissions and JSON syntax. Update the path if you moved the source directory. A remote workspace or sandbox might lack access to the executable or the desktop socket.
- If tools appear but status fails, check that the intended desktop is open, Local MCP is enabled there and `--nested` matches the mode. Restart the client's server after a configuration change. Keep the private socket local.
- Some clients omit `XDG_RUNTIME_DIR` when they start a helper. Aster then checks only the current Linux user's private `/run/user/<uid>` directory. An explicitly supplied invalid directory fails the check. For a custom location, **Copy JSON** includes the verified outer runtime in the server's `env` field. Copy it again if that location changes.

For a custom runtime with Codex, register the server from a terminal in the **outer Plasma session**. The example below targets the nested Aster session. Omit `--nested` for the Plasma window.

```bash
codex mcp add aster --env "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" -- "$PWD/aster-mcp" --nested
```

## What the client can request

Call `tools/list` for the available arguments. Aster builds the page list from the same catalog used by Settings and the command palette. Discovery does not open a device, read local preferences or grant a permission.

| Tool | Permission and effect |
| --- | --- |
| `aster_status` | Returns mode, version, panel layout, Home or project, current workspace’s pending task count, bridge permissions and whether approval is pending. Name and ID require name sharing. |
| `aster_workspaces` | With **Share Workspace Names**, lists up to 100 non-archived names and IDs and marks the current one. No paths are sent, but a name can reveal a folder name. |
| `aster_open` | Opens a view by name. Examples include `agents`, `agent-activity`, `assistant`, `menu`, `notifications`, `calendar`, `guide`, `setup`, `model-monitor` and `handoff`. `lumen` opens the project folder or Home, `lumen-bin` opens Lumen’s Recycle Bin, `trash` opens the tray menu and `terminal` opens preferences. The client cannot inspect the view. |
| `aster_open_settings` | Opens a page by ID, including `ai-tools`, `help` (Help & Setup), `panel` (Taskbar & Dock), `lumen` (file thumbnails), `windows`, `effects` (Desktop Effects), `compatibility`, `updates`, `agent-activity`, `network` and `bluetooth`. You choose any changes in Settings. |
| `aster_set_panel` | Applies one setting across workspaces. Choose `dock`, `centered-dock`, `taskbar`, `autohide`, `covered`, `visible`, `top` or `bottom`. |
| `aster_set_wallpaper` | Chooses a built-in preset for the active workspace. Imported SVGs stay saved. The client cannot supply a file or URL. |
| `aster_add_widget` | Adds a `clock`, `monitor`, blank `note`, `agent-queue`, `git-overview` or `file-changes` widget. The last two require **Project Overview**. Git metadata refreshes manually. File changes watches local filenames. The client receives no widget content. |
| `aster_open_terminal` | Starts 1–6 interactive tabs in the active workspace or Home. Normal shell startup files run. The client cannot choose another folder, send commands or read output. |
| `aster_set_clock` | Selects `12h` or `24h` for the taskbar and calendar. |
| `aster_set_do_not_disturb` | Pauses banners and calendar sounds for this session when `enabled` is true. False resumes them. Messages stay in the inbox. |
| `aster_switch_workspace` | Requires name sharing and proposes switching to a non-archived workspace by ID. |
| `aster_prepare_task` | Requires **Local AI** in the current workspace. Proposes a Planner, Reviewer or Debugger prompt up to 8 KiB. Opens an editable Ollama draft and refuses to replace existing text or attachments. |
| `aster_prepare_calendar` | Opens a new event, alarm or task in Calendar. Only **Add** schedules it. The client cannot read, modify or delete existing entries. |

Only the first two tools can return live information without a local confirmation. All other tools require **Allow Desktop Requests**. Press **Ctrl+Alt+M** to review the one pending proposal. Check for sensitive information before showing a private view on screen. Choose **Approve Once** or **Decline** within **30 seconds**. Decline has initial focus. The MCP specification recommends giving users a chance to deny tool calls. [MCP tool interaction guidance](https://modelcontextprotocol.io/specification/2026-07-28/server/tools#user-interaction-model)

Switching workspaces, saving the active workspace’s access settings, canceling the request or disconnecting withdraws the proposal. Switching workspaces keeps the bridge enabled. If the reviewed folder is replaced, request a fresh review. With activity history enabled, **Agent Center → Activity** records the action label, time, source and outcome for the originating workspace during this session. The record omits paths, prompts and calendar details.

![A one-time request to change the taskbar to a Dock](media/mcp-approval.png)

### Open an AI tool

Use plain IDs as tool arguments. The [suggestion tags in local replies](usage.md#suggested-desktop-buttons) belong to a different interface.

| Goal | Tool | Arguments |
| --- | --- | --- |
| Show loaded models on the desktop | `aster_open` | `{"view":"model-monitor"}` |
| Show the current project's return note | `aster_open` | `{"view":"handoff"}` |
| Open AI Tools preferences | `aster_open_settings` | `{"page":"ai-tools"}` |
| Prepare a question for review | `aster_prepare_task` | `{"role":"Debugger","prompt":"What should I check if my build fails?"}` |

Approval opens the requested view or stages the supplied text. The client cannot read the [handoff note](workspaces.md#session-handoff), [model readings](usage.md#model-monitor), [project search results](agent-context.md#search-project-files) or terminal selection through these tools. Opening AI Tools grants no permissions. To include error output, [paste it into the local draft](agents.md#troubleshoot-an-error) yourself and review it before running the task.

### Prepare a calendar entry

For a trip from February 1 through February 28, pass these arguments to `aster_prepare_calendar` and review the result in Aster.

```json
{
  "kind": "event",
  "title": "Vacation",
  "date": "2032-02-01",
  "time": "08:45",
  "end_date": "2032-02-28",
  "end_time": "17:30",
  "color": "#51D8DD",
  "reminder_minutes": 30
}
```

Times use local 24-hour `HH:MM` on the wire. Aster displays your chosen clock format. For all-day events omit both times and the reminder. The final date is included. Omit `end_date` for a single-day event. Only events accept an end or a dot color.

An `alarm` needs a time and can include `sound` (default true). A `task` can omit its due time. Timed events and tasks accept a reminder 0–1440 minutes in advance. Events and alarms accept `repeat` values of `once`, `daily`, `weekdays` or `weekly`. All types accept a title of up to 120 characters and optional single-line notes of up to 600 characters.

You review and run a prepared AI task separately in [Agent Center](agents.md). MCP tools cannot run models, edit files, send commands, read chats or terminal output, or approve [project actions](agents.md#project-actions). To send a task from Aster to a client, see [client integrations](client-integrations.md).

## Compatibility checks

Earlier checks of the original six tools used temporary profiles and no external network. Claude Code 2.1.310 reported a connected stdio server in both display modes. The Codex app server bundled with ChatGPT (CLI 0.180.0-alpha.5.1) listed those tools and `aster://guide`, read status from live Plasma preview and nested sessions, received a denial for workspace names and lost status access as soon as MCP was switched off. The current packaged checks exercise discovery and the private socket. The isolated Wayland tests exercise approval controls.

The tests used no commercial credentials or remote prompts. The commercial desktop interfaces and Google clients remain unverified.
