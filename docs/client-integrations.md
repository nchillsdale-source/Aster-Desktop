# Sending work from Aster to an AI client

**Proposal for a later phase.** Today [Local MCP](mcp-clients.md) lets a client call Aster. The AI widget cannot type into another app, steer its open chat or send tasks through that connection. An approval in Aster authorizes one desktop action. It grants no permission to send project data to a provider.

## Proposed first handoff

Start with a text-only question in a new, short-lived Codex session. The same Rust application could start a local child process on demand, read its response and stop it without installing a background service. The target is a separate task on the user's chosen client. Continuation of a specific GUI conversation would need a documented interface and a separate decision.

1. Choose a client in the current workspace. Detect an installed executable, show its exact path and version, and explain whether the selected model can contact a provider. Keep the current local Ollama route as the default.
2. Review the prompt, optional attachments and destination. Nothing is attached automatically. The user must approve any handoff. A local pipe only limits the connection to the client. In a fully offline workspace, refuse providers that cannot run without the network.
3. Start a fresh process in an empty temporary working directory, using an argument list and a pipe for the prompt. Never interpolate a prompt into a shell command. Confirm that the client can disable tool execution, implicit workspace access, other MCP servers, project instructions and hooks. If those restrictions cannot be enforced, keep the integration unavailable for this mode.
4. Return bounded, inert Markdown in the originating workspace. Show **Stop**, timeout and clear error states. A failed call must never silently switch providers, retry a paid request or submit a partially reviewed draft.
5. Add read-only project access only after the text-only path passes tests. Require separate consent for each wider permission. Never let an external agent approve its own requests through Aster.

## Client-specific options

| Target | Interface to evaluate | First acceptance check |
| --- | --- | --- |
| ChatGPT desktop users with Codex | Start with a short-lived `codex exec` job. Its CLI can read standard input and stream JSON events. Consider the local app server over stdio later for interactive sessions. [Non-interactive mode](https://learn.chatgpt.com/docs/non-interactive-mode) · [App server](https://learn.chatgpt.com/docs/app-server) | Receive the final answer and handle a cancelled job. Verify an explicitly restricted run cannot edit files, load another project or grant tools through the shared host. |
| Claude | Evaluate Claude Code's non-interactive `claude -p` and JSON output. Use the Agent SDK only if one-shot operation cannot enforce the required restrictions. [Claude Code programmatic usage](https://code.claude.com/docs/en/headless) | Check sign-in status without collecting credentials. Test tool denial, spending limits and session persistence before enabling it. |
| Google Antigravity | Test `agy acp`, a local Agent Client Protocol subprocess over stdio. An ACP client handles prompts, streamed responses and permission requests. [Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/) | Start a new isolated session, decline all tool and file requests, cancel cleanly and leave the IDE untouched. |
| Gemini CLI | For existing eligible installations, assess non-interactive prompts and structured output. Prioritize Antigravity for new integrations because Google is transitioning CLI users. [Headless mode](https://geminicli.com/docs/cli/headless/) · [Gemini CLI transition](https://geminicli.com/) | Detect unsupported versions and sign-in types before a handoff. Give a clear explanation without attempting a different client. |

The order after Codex depends on which installed clients can meet the permission and privacy checks. The planned adapters must work without simulating key presses, scraping another window, opening a network listener, copying login tokens or requiring a user to enable remote MCP.

## Test plan

Use disposable clients with a private home and no network first. Check rejection, an empty response, invalid output, project switches, cancellation and a second simultaneous task. Confirm the optional history setting controls each workspace independently. Then verify the installed client's local transport with a throwaway configuration. Run an actual provider request only after explicit opt-in for that client and its data policy.
