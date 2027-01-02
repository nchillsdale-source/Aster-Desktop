# Aster Studio screenshots and offline text recognition

[Choose a screen, area or window](portals.md#choose-what-to-capture) · [Record a video](studio-recording.md) · [Screen Sharing](portals.md#settings-and-privacy) · [User guides](README.md)

Press **Print Screen** in an Aster login, choose **Screenshot** and select a source. For a receipt, error message or paragraph, try **Area** to keep the rest of the screen out of the review. Aster holds the screenshot in memory until you choose an action.

## Highlight or redact an area

| Goal | Steps |
| --- | --- |
| Call attention to a sentence | Choose **Highlight**, drag over the sentence, choose a color and select **Apply Highlight**. The original text stays readable. |
| Hide a private detail | Choose **Redact**, cover the entire detail with a little room around the edges, then choose **Apply Redaction**. Repeat for each area. |
| Check a result | Zoom with **+** and **−**. Press **0** to fit. Undo one change with **Ctrl+Z**. **Reset Edits** returns to the original screenshot. |
| Share a copy | After applying all edits, inspect every area. Choose **Copy** for a PNG on the clipboard or **Save As…** for a new PNG or JPEG. |

An outlined rectangle is a pending selection. Apply it before saving or copying. **Cancel** or **Esc** removes a pending selection. To use the keyboard, focus the image, then move with the arrow keys or resize with **Shift+arrows**. Hold **Ctrl** for ten-pixel steps. **Ctrl+A** selects the whole image. Use **Set Bounds…** to enter left, top, width and height in image pixels. Press **Enter** on the focused image to apply the selection.

**Redact** replaces the covered pixels with solid black before Aster encodes the image. The copy contains no editable layers, source metadata or undo history. Choose PNG for crisp edges. You can still undo a redaction inside the open editor. Earlier clipboard entries, files and images kept by other apps stay unchanged. Check the output before sharing, especially if text extends past a mask.

When you [add a screenshot to a bug report](bug-report.md#add-an-optional-screenshot), use the same **Redact** tools and choose **Use Image**. Aster flattens transparency on white and passes only the edited pixels to the report. Closing the review without accepting discards the proposed image. The original file is unchanged.

## Extract text on this device

1. Choose **Extract Text**. Aster starts with the whole edited image selected. Drag around one block or use **Set Bounds…** to narrow the selection.
2. Check **Text Language** and choose **Read Text**. Recognition includes applied edits, so covered words stay hidden. Close the dialog to cancel.
3. Compare the result with the image and correct any errors. Use **Copy Text** for the full edited result or select part and press **Ctrl+C**. Closing the result discards unsaved changes to the text.

Recognition runs locally. The isolated reader gets a grayscale copy of the selected pixels and system language data. It has no access to the network or your home directory. Aster never sends the text to Assistant or saves a transcript. Explicit copies can appear in clipboard history.

For clearer results, select a single paragraph, exclude surrounding graphics and choose the correct language. The reader accepts up to 16,777,216 pixels. If a selection is very large, split it into smaller blocks.

## Defaults and availability

Open **Settings → Connections → Screen Sharing → Screenshot Review** to choose **Highlight Color** and **Text Language**. The editor can override them for one screenshot. **Aster language** follows the interface. **English + Spanish** needs both language packs.

On Fedora 45, the optional OCR reader uses Python 3, Bubblewrap with user namespaces, the Tesseract 5 library and installed language data. The English packages are available with

```bash
sudo dnf install python3 bubblewrap tesseract-libs tesseract-langpack-eng
```

Add `tesseract-langpack-spa` for Spanish. Highlighting and redaction work without the recognition packages. Aster reports missing requirements locally and never downloads a model from the editor.
