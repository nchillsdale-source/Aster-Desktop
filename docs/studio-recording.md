# Record sound and save instant replays in Aster Studio

[Choose a screen, area or window](portals.md#choose-what-to-capture) · [Video quality and scale](portals.md#record-a-video) · [Screenshots and text recognition](studio-images.md)

Press **Print Screen → Record Video** in an Aster login. The initial settings produce a silent WebM video. Opening Studio or changing a preference does not start a recording.

1. Choose **Screen**, **Area** or **Window**. Check the source name and output size.
2. Open **Audio & Replay**. Choose audio sources, hardware encoding or a replay length, then select **Use for This Capture**. **Cancel** or **Esc** leaves your choices unchanged.
3. Review the summary above the start button. For **Area**, choose **Select Area**, draw the rectangle and check its dimensions before starting. A delay begins after you accept the area.
4. Select the start button. The Taskbar or Dock shows **Starting…** while Studio prepares the encoder and any audio devices. Press **Print Screen** or use the panel button during startup to cancel without saving. Wait for the timer before beginning your demonstration. The panel identifies active audio and replay. Hover over the timer to check the encoder.
5. Press **Print Screen** again or select the stop button. A regular recording saves to **Videos → Screencasts**. A replay waits for your decision.

To keep these settings for future recordings, go to **Settings → Connections → Screen Sharing → Audio, Encoder & Replay**. You can still override them in the chooser. Use **Tab** or **Shift+Tab** to move between controls, **Space** to toggle a checkbox and the arrow keys to choose a replay length.

## Choose what people will hear

| Selection | Sound in the video |
| --- | --- |
| Neither | Silent video, with no audio stream |
| **Microphone** | The default input selected in **Sound** |
| **Desktop audio** | Everything playing through the default output, including other applications and notifications |
| Both | The two sources mixed into one stereo track |

**A window or area limits the picture only.** For example, recording one window with desktop audio can include a call playing through your speakers. Use headphones when combining the microphone and desktop audio to reduce echoes.

Studio selects the devices when you start. To use a different device, stop, change your default in **Sound** and start a new recording. If a selected device is unavailable or stops responding, Studio reports an error. It does not switch to another device or silently save a video without the requested sound. Check the input, output and mute controls before trying again.

## Save only the last few seconds

Choose **10 s**, **30 s** or **60 s** under **Instant Replay**, then start the replay. Only activity after you start is available. The timer shows how long replay has been running. Studio keeps up to **64 MiB** of recent encoded audio and video in memory. It creates no replay file while recording or waiting for your decision.

When you stop, check the buffered duration and audio selection. Choose **Save Replay** to write the clip to **Videos → Screencasts**. **Discard**, **Esc** and closing the review all release the clip. The saved interval can be shorter than requested because the recording just started, a large video filled the buffer or playback needs to start at the next complete keyframe. Start a new replay to buffer again.

If saving fails, keep the review window open. Studio keeps the replay in memory. Check available space and whether you can write to **Videos → Screencasts**, then choose **Retry Save**. You can still choose **Discard**.

Switching off **Allow Aster capture tools this session** ends capture and discards a pending replay. Losing the selected source or changing its size also discards the replay. For a regular recording, Studio tries to finalize the video already recorded when capture ends. Wait for the saved message before signing out.

When Aster locks your session, the compositor closes live screen streams. The Aster lock service also sends the shell a **best-effort** request to end capture and discard any pending replay. The shell also watches for lock notifications from the system login manager. If neither message reaches the shell, an unsaved review may remain open after you unlock. Choose **Discard** before locking if you need to make sure the pending clip is gone. Signing out closes Studio. Previously saved files stay in place.

## Choose an encoder

**Prefer hardware encoding** asks Studio to test the graphics driver with generated pixels at your selected output size. This check runs only after you confirm. Studio tries NVIDIA NVENC or VA-API where available.

| Encoder | Video file |
| --- | --- |
| Software VP8, the default | WebM |
| NVENC AV1 or VA-API VP9 or AV1 | WebM |
| NVENC or VA-API H.264 | MKV |

If no hardware encoder passes the check, Studio uses software VP8. It also uses VP8 for odd dimensions or sides shorter than 128 pixels to preserve the exact selected size. If hardware encoding fails during recording, turn it off and try again. Audio, hardware encoding and instant replay are unavailable in Safe Mode.

Recording requires FFmpeg with VP8. Audio also needs the Opus encoder, PipeWire's `pw-record` and WirePlumber's `wpctl`. If a replay cannot fit, try a smaller area, **50%** scale or **Smaller file** quality. For longer recordings, set **Instant Replay** to **Off**.

To shorten a saved video or make a silent animation, open **Trim or Export GIF** from Studio or Screen Sharing. The editor saves a separate copy.
