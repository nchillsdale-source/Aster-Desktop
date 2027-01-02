# Explain an Aster problem with Assistant

[Prepare a bug report](bug-report.md) · [Run a performance check](system-diagnostics.md) · [Troubleshoot an error in Agent Center](agents.md#troubleshoot-an-error)

For example, if moving a window briefly freezes the desktop, start a **10-second check** in **System Monitor → Diagnostics**. Reproduce the pause, wait for results, then choose **Explain Results**. You can remove process names and add a question such as “Which measurements line up with the pause, and what should I check next?”

## Choose the evidence

1. Open **Settings → System → Reports & Troubleshooting → Troubleshoot with Assistant**. You can also find the tool in **AI Tools**, the Command Palette or Assistant’s desktop actions.
2. Describe the symptom. Paste a small log excerpt or choose the readings you want Aster to collect. For an app warning, specify the process and the time range. The performance option uses the latest completed check. It never starts a new measurement.
3. Choose **Review Draft**. Read each line, remove details that could identify people or machines, then select **Review in Assistant**. You can also start here from **Report a Bug**. Screenshot attachments stay out of the text review.
4. Choose a local model. Edit the final question and evidence, then select **Ask Assistant**. You can stop a request, copy the reply or return to **Edit Evidence** to try another question. Each question stands on its own.

## What the model receives

Aster asks the Ollama service at `127.0.0.1:11434` for model names. This lookup sends no evidence. When you choose **Ask Assistant**, Aster checks the selected model again and sends one user message with the reviewed text and a fixed troubleshooting instruction. It omits regular chat history, the desktop guide, files and images. Responses are plain text. Aster never executes a proposed fix from this window.

Aster keeps the evidence window separate from chat history. Closing the window discards the review. The workspace’s Model Monitor can show timing and token statistics. Your Ollama server controls its own model routing and logs. Aster filters recognized cloud models. Use a local installation you trust before including private material. Clipboard managers and deliberate copies can outlive the window.

## When help is unavailable

- **Local AI is off**. Review **Settings → Projects & AI → Workspace & AI** for this workspace. You can still prepare a local report without a model. Save any edits you need before changing workspace permissions. The change clears open reviews and unsent reports.
- **No local models**. Start the local Ollama service and make sure it has an installed model. Use the refresh button beside the model list. Aster never installs or pulls a model here.
- **Message too long**. Remove unrelated lines. The evidence editor accepts up to 24 KiB for a request. The model’s context window may be smaller.
- **A missing reading**. Check the [limits of performance sampling](system-diagnostics.md#missing-readings-and-privacy). A high CPU sample alone cannot establish the cause of a pause. Compare measurements from another run before changing settings.
