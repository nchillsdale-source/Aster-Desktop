# Connect a local MCP client to Aster

Aster supports the Model Context Protocol (MCP) over standard input and output, or **stdio**. A client on your Linux computer starts `aster-mcp` and communicates with it through pipes. The launcher talks to the active Aster desktop over a private Unix socket for your Linux user. There is no HTTP or SSE endpoint, public URL, tunnel or remote connection mode.

**Local transport does not guarantee local inference.** A client may send prompts, tool descriptions, results or resources to its model provider. Check its model and data policies before connecting. If information must stay on this computer, use a client and model configured for offline processing. Keep tool confirmations enabled.

## Prepare Aster

1. In the Aster source directory, run `scripts/build`. Start the desktop with `./run` for the Plasma window or `./run --cosmic` for the nested session.
2. In that desktop press **Ctrl+Alt+M** or open **Agent Center → Local MCP**, then enable local MCP. Keep Aster running.
3. Use a local client running as the same user in the same Linux session. In the Aster source directory, run `test -x ./aster-mcp && realpath ./aster-mcp`. Substitute that absolute path for `/path/to/Aster-Desktop/aster-mcp` throughout. Keep the quotes around paths with spaces.
4. Configure one entry named `aster` in your client. Let the client launch the process. For the Plasma window pass no arguments. For COSMIC pass `--nested` as a separate argument. Avoid adding a second entry if the client already has one.

**Access starts read-only.** MCP cannot read files or terminal output. Desktop controls require a separate permission in Aster. Every navigation or change also needs approval from a person at the desktop. To withdraw access, turn off **Enable local MCP** in the target desktop and remove the client entry.

![Local MCP settings in the Plasma preview, initially off](media/local-mcp.png)

## ChatGPT desktop and Codex

Use a local Codex host on the same Linux machine. In ChatGPT desktop, open **Settings → MCP servers → Add server**. Name the server `aster`, choose **STDIO** and use **Copy path** from Aster for the command. Leave arguments empty for Plasma or add `--nested` for COSMIC. Save the entry and choose **Restart**. The desktop app, CLI and IDE extension share the same host’s registrations. ChatGPT web uses a separate remote plugin system and cannot start this local executable. [OpenAI’s MCP guide](https://learn.chatgpt.com/docs/extend/mcp)

If you prefer the CLI, run these commands from the Aster source directory **instead of** adding a duplicate entry in the app.

```bash
codex mcp add aster -- "$PWD/aster-mcp"
codex mcp get aster
```

For COSMIC append ` --nested` to the first command. To remove the entry, use `codex mcp remove aster` on the same host. Check the path again if you move Aster.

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

For COSMIC change the argument list to `"args": ["--nested"]`. Keep the executable path alone in `command`. The client-specific instructions below identify which file to edit.

## Claude Code

In the directory where you use Claude Code, register a private, project-specific entry. The `local` scope keeps it in your own Claude settings. Everything after `--` is the server command and its arguments. [Claude Code MCP guide](https://code.claude.com/docs/en/mcp)

```bash
claude mcp add --scope local --transport stdio aster -- "/path/to/Aster-Desktop/aster-mcp"
claude mcp get aster
```

For COSMIC append ` --nested` to the first command. Open `/mcp` in Claude Code to check the connection and tools. To remove the entry from the same directory, run `claude mcp remove --scope local aster`.

## Claude Desktop on Linux

Anthropic lists its Linux beta for Ubuntu 22.04 LTS or later and Debian 12 or later on x64 and arm64. Fedora is outside that published list. The desktop app must run on the Aster host. [Claude Desktop installation and platform requirements](https://support.claude.com/en/articles/10065433-install-claude-desktop)

1. Merge the JSON above into `~/.config/Claude/claude_desktop_config.json`. In versions with **Settings → Developer → Edit Config**, that control opens the configuration file. Quit Claude Desktop completely and reopen it. [MCP project's local Claude Desktop setup](https://modelcontextprotocol.io/docs/develop/connect-local-servers)
2. Check **Settings → Desktop app → Extensions → Manage → Local MCP servers** for status and logs. In chat, open **+ → Connectors** and look for Aster's tools. [Anthropic's local MCP instructions](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop)
3. To disconnect, delete just `mcpServers.aster` from the JSON and restart the app.

**Claude on the web and cloud Cowork sessions** cannot launch this local entry. Claude's custom remote connector connects from Anthropic's infrastructure and requires a different transport. [Anthropic's connector architecture](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp)

## Gemini CLI

Google is replacing Gemini CLI with Antigravity. Consumer Google sign-in for the legacy CLI ended on June 18, 2026. These instructions apply if you already have a working Gemini CLI installation and eligible access. [Gemini CLI transition](https://geminicli.com/) and [Google's account notice](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals)

Run the following in a project you trust. The user scope stores the entry in `~/.gemini/settings.json` and makes it available across your projects. Omit the `--trust` flag to keep tool approval prompts. [Gemini CLI MCP setup and commands](https://geminicli.com/docs/tools/mcp-server/)

```bash
gemini mcp add --scope user --transport stdio aster "/path/to/Aster-Desktop/aster-mcp"
gemini mcp list
```

For COSMIC use the JSON example with the nested argument in `~/.gemini/settings.json`. In Gemini CLI, run `/mcp` to inspect tools. Local servers can appear disconnected in untrusted folders. To remove this user entry, run `gemini mcp remove --scope user aster`.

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

For COSMIC append ` --nested` to the first command. Use `/mcp` in the CLI to check status, restart the server and inspect its tools. Run `agy mcp disable aster` to pause it or `agy mcp remove aster` to delete the shared user entry. For a workspace entry, remove it from that workspace's JSON file.

## Verify the desktop connection

- First check the client's server list for `aster` and the read-only tool `aster_status`. Listing tools confirms discovery. To check the live desktop, request only `aster_status` and review its result. A resource-capable client can also open `aster://guide` for the Aster operating guide.
- If the process fails to start, check the executable path, file permissions and JSON syntax. Update the path if you moved the source directory. A remote workspace or sandbox might lack access to the executable or the desktop socket.
- If tools appear but status fails, check that the intended desktop is open, Local MCP is enabled there and `--nested` matches the mode. Restart the client's server after a configuration change. Keep the private socket local.
- Some clients omit `XDG_RUNTIME_DIR` when they start a helper. Aster then checks only the current Linux user's private `/run/user/<uid>` directory. An explicitly supplied invalid directory fails the check. For a custom location, **Copy JSON** includes the verified outer runtime in the server's `env` field. Copy it again if that location changes.

For a custom runtime with Codex, register the server from a terminal in the **outer Plasma session**. The example below targets nested COSMIC. Omit `--nested` for the Plasma window.

```bash
codex mcp add aster --env "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" -- "$PWD/aster-mcp" --nested
```

## What the client can request

| Tool | Permission and effect |
| --- | --- |
| `aster_status` | Returns mode, version, panel layout, active project type, task count and granted permissions. Names and IDs require name sharing. |
| `aster_workspaces` | With **Share workspace names**, lists up to 100 available workspaces without paths. |
| `aster_open` | Proposes opening a particular Aster panel. The client cannot inspect the panel. |
| `aster_set_panel` | Proposes one layout, edge or visibility change. |
| `aster_switch_workspace` | Requires name sharing and proposes switching to an existing workspace by ID. |
| `aster_prepare_task` | Proposes an editable draft with a role and prompt. It cannot overwrite an existing draft or run a model. Review and run it separately in Agent Center. |

The last four tools require **Allow desktop requests**. Review a proposal with **Ctrl+Alt+M**. Aster accepts one pending proposal at a time. **Decline** has initial focus. The request expires after 30 seconds, and a workspace switch, client cancellation, disconnection or revocation withdraws it. Changing an option or approving a request never grants future approvals.

![A one-time request to change the taskbar to a Dock](media/mcp-approval.png)

Only enable access when you trust the local processes running under your account. Aster checks the Linux user on both ends of the private socket. It cannot authenticate a client's brand or a particular model. The guide and tool descriptions are bundled with the executable and available offline even when the desktop is disconnected.

The local bridge lets clients request Aster actions. For the separate, planned direction from the widget to a client, see [client integrations](client-integrations.md).

## Compatibility checks

Tests used temporary profiles and no external network. Claude Code 2.1.310 reported a connected stdio server in both display modes. The Codex app server bundled with ChatGPT (CLI 0.180.0-alpha.5.1) listed all six tools and `aster://guide`, read status from live Plasma preview and nested COSMIC sessions, received a denial for workspace names and lost status access as soon as MCP was switched off. The packaged checks also exercise the private socket and approval controls.

The tests used no commercial credentials or remote prompts. The commercial desktop interfaces and Google clients remain unverified.
