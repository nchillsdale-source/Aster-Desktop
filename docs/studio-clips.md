# Trim a recording or export a GIF

[Record a video](studio-recording.md) · [Screenshot tools](studio-images.md) · [Settings](settings.md)

Open **Settings → Connections → Screen Sharing → Trim or Export GIF**. In an Aster login, you can also press **Print Screen** and choose **Trim or Export GIF**. This opens a file picker. It never starts a screen recording.

1. Choose a local **WebM**, **MKV**, **MP4** or **MOV** file. Aster starts in **Videos → Screencasts**. Use **Ctrl+L** to enter a path, or **Ctrl+O** in the editor to choose another file.
2. Move the preview slider and choose **Start here**. Move it again and choose **End here**. The colored strip shows the selected interval. To enter an exact boundary, type a time in seconds, such as `8.250`, in the Start or End box. The preview shows a still frame. Use the reset button beside the slider to return to the full range.
3. Select the format. For a WebM with sound, check **Keep original audio**. Uncheck it to silence the copy. GIFs always omit audio.
4. Check the duration and choose **Export Copy**. Wait for the saved path. Aster creates a new file in **Videos → Clips**, appending a number if needed. It leaves the original untouched.

| Format | Choose it for | Limits |
| --- | --- | --- |
| WebM | A video clip with optional sound | 15 minutes. VP8 video and optional Opus audio from the first audio track. |
| GIF | A short looping demonstration | 30 seconds. 12 frames per second, up to 800 pixels on the longest side. |

Select at least a tenth of a second. The end boundary is exclusive. The frame rate and audio samples can shift the actual duration slightly. **Cancel** or **Esc** during export stops the writer. The editor only publishes a complete, verified copy. Check the result before sharing. Trimming does not cover private details within the selected frames or remove voices from a retained audio track.

## When a file will not open

- Use a regular file with a readable duration and a video stream. Symbolic links and devices are rejected. If the source changed during editing, choose the finished recording again.
- Aster uses FFmpeg, ffprobe and Bubblewrap with user namespaces. Available codecs depend on the installed FFmpeg build. An unsupported source, a very large frame or a system without isolated readers may prevent preview or export.
- If the preview has no frame at the very end, move the slider back slightly. If the export reaches its time or size limit, try a shorter range and check free space in **Videos**.
