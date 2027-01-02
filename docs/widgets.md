# Creating Aster widgets

The desktop canvas holds widgets only. Keep app shortcuts on the [taskbar or Dock](launcher.md#taskbar-and-dock). Right-click empty wallpaper and choose **Widgets**, use the panel’s Widgets button or open **Aster Settings → Desktop → Widgets**. You can keep this window open while arranging cards. Clicking the desktop leaves it in place.

With the desktop focused, press **Menu** or **Shift+F10** for the [desktop menu](usage.md#first-launch-and-help). Use the arrows to select **Widgets** and press **Enter**. **Ctrl+Shift+W** opens the library directly in Aster. In a terminal tab it closes that tab.

## Project workspaces

**Home** has its own desktop. Each new [project](workspaces.md) starts with a clock, a system monitor and a blank quick note. Arrange cards, lock their positions and choose a different wallpaper in each project.

Switching projects saves pending widget edits and cancels an unfinished drag. If a save fails, fix the reported storage problem and switch again. Aster keeps the edited desktop in memory for the retry.

## Desktop tools

Open **Aster Settings → Desktop → Widgets** and select a tool from the [widget gallery](media/widgets-gallery.png) to add it to the current desktop. You can add more than one copy. Use **…** on the card or **On This Desktop → Edit** to change its name, size and accent. Each copy keeps its own data in the workspace profile. Removing a card also removes its saved data.

[See all four tools on one desktop](media/widget-tools.png)

### Checklist

Type a task and press **Enter** or click **+**. New tasks appear at the top. Click a task or tab to its checkbox and press **Space** to mark it complete. The count updates without moving the row. Use **×** to remove a task. The undo arrow restores the last removal until the desktop is rebuilt.

Each list remembers up to 100 tasks of 180 characters each, their checkmarks and the unfinished text in **New Task**. A checklist is a personal list. Adding an item here never starts an agent.

### Focus Timer

Press **Start** for 25 minutes of focus. Use **Pause** and **Resume** as needed. At the end of the interval the timer offers a five-minute break. Press **Start** when you want it to begin. The circular arrow resets the current interval and the skip button switches between focus and break.

To change the defaults, open the card’s **…** menu and set **Focus Minutes** and **Break Minutes** to values from 1 to 99. A running or paused interval keeps its original length until reset. Time keeps passing during sleep and workspace switches. When the desktop is visible again, an expired timer offers the next interval and waits for you.

A visible timer keeps counting down during **Gaming Mode**. A fullscreen game hides the timer and suspends its screen updates until you return.

### Calculator

| Standard keypad | Scientific keypad with **2nd** selected |
| --- | --- |
| [![Calculator with numbers, percentage, square root, memory and answer keys](media/calculator-basic.png)](media/calculator-basic.png) | [![Calculator showing twice pi and buttons for inverse trigonometry, powers and cube root](media/calculator-scientific.png)](media/calculator-scientific.png) |

Type an expression in the display or use the keypad. Press **Enter** or **=** to save the result. **Escape** or **AC** clears the current calculation. **Ans** reuses the previous answer. Use a dot or comma for decimals and omit thousands separators. Click the copy button or press **Ctrl+C** in the display with no text selected to copy the result. With text selected, **Ctrl+C** copies the selection.

- Try `200+10%` to add ten percent and get `220`, or `(3+4)*5` to get `35`.
- After **Enter**, type an operator to keep calculating with the full result, or a digit to start fresh. For example, enter `1/3`, press **Enter**, then type `*3` and press **Enter** to get `1`.
- Choose **ƒx** for scientific functions, then **2nd** for alternatives such as inverse trigonometry. **DEG** and **RAD** switch between degrees and radians. In degrees, `sin(30)` gives `0.5`.
- **M+** adds the result to memory, **M−** subtracts it, **MR** recalls it and **MC** clears it.
- **MR**, **Ans** and history insert a complete number at the cursor. If you enter `3` and recall `7`, the display shows `3×7`. To replace a number, select it first.
- The history button opens the last 20 completed calculations. Select a row to reuse its result. Angle calculations show which mode you used. **Clear History** also clears **Ans**. Stored memory is separate.

Each calculator saves its history, last answer, memory, keypad mode and angle setting in the current workspace. The unfinished expression stays in memory while you resize the card. It is left out of saved templates and calculation history. The display shows up to 15 significant digits for non-integer results.

For very large or small numbers, type `1.2e-6` for 0.0000012. A calculation can contain up to 256 characters. **Outside number range** means a number is too large or too small to represent. **Undefined** can mean a function has no real answer for your input. For example, check the angle mode if a tangent is undefined.

### Unit Converter

Choose length, mass, temperature, speed, US liquid volume, data size or duration. Enter a number in the upper field and select the source and target units. The result updates as you type. For example, `25` °C gives `77` °F. The double arrow swaps the units and keeps your input. **Copy Result** copies the displayed number.

Use a dot or comma as the decimal separator and omit thousands separators. The card remembers the last pair of units and the last valid quantity. For data sizes, decimal **GB** and binary **GiB** are separate choices.

## Live development widgets

Choose a development card in the gallery to add it immediately. Each desktop supports one of each kind. To remove one, use **On This Desktop → Edit → Remove**. Development cards are excluded from reusable templates.

- **Agent Queue** shows the current workspace name and the numbers of running and queued tasks. Choose **Agent Center** to inspect them. This works on Home too. The card receives no prompts or replies. For loaded models and memory, open [Model Monitor](usage.md#model-monitor) in the command palette.
- **File Changes** and **Live Git** appear when you open a project folder with **Project Overview** enabled. Check **Aster Settings → Projects & AI → Workspace & AI → Project Overview** and choose **Save Changes** if needed. Neither card needs file previews, [project content search](agent-context.md#search-project-files) or model access.

Both watches use filesystem events while their cards are visible. They stop on removal, a workspace switch or loss of permission. Returning to the project starts a fresh watch. Events are combined during bursts. Neither card runs project commands or sends information to a model.

### File changes

The three most recent eligible paths appear as **Created**, **Saved** or **Renamed**. Aster watches direct files in the project root and in `src/`, `app/`, `lib/` and `tests/` immediately under it. For example, saving `src/main.rs` can appear, while editing `src/ui/window.rs` is outside this scope.

This memory-only feed reads filenames and metadata. It uses the [project overview filters](agent-context.md), skipping hidden paths, likely credentials, unrecognized types and links. It does not follow Git ignore rules. Some editors replace a file on save, so the event label can vary. The feed omits deletions and can combine several edits. **Clear** discards the rows and starts a fresh watch. **Retry** reconnects after a watch error.

### Git overview

**Live Git** adds a Git overview card with **Live** enabled. Turn it off and use the refresh arrow for manual snapshots. An Assistant-approved Git overview starts with a single read and leaves **Live** off. You can change that on the card.

The card shows the branch or detached HEAD, the first ten commit digits when available and active operations such as a merge or rebase. It expects a local `.git/` directory, accepts loose refs and can read a complete `packed-refs` file up to 16 KiB. A larger pack can leave the commit unavailable. It ignores worktree pointers, never invokes Git or hooks and does not calculate diffs or count changed files.

## Make a monitor in a few clicks

1. Choose **Create Widget** and name it **Local resources**.
2. Replace the sample text with the lines below. You can type the fields or use the buttons beneath the text editor.

   ```text
   CPU {cpu}  ·  RAM {ram}
   Root disk {disk} used
   ```

3. Choose **Medium** and **Mint**, then check **Save a Reusable Template**.
4. Select **Add Widget**. Drag the title to move the widget. Right-click the title or use **…** to edit it later.

While the board is visible, CPU and RAM update about every three seconds and disk space updates about once a minute. Clock and date fields update with the panel clock. Aster checks only the readings your widgets use. The first CPU percentage needs two samples. A dash means the value is still loading or unavailable.

### Live text fields

| Field | Display |
| --- | --- |
| `{time}` | Local time in 24-hour format |
| `{date}` | Local date with abbreviated month and year |
| `{day}` | Full local weekday name |
| `{cpu}` | CPU usage since the last sample |
| `{ram}` | Used RAM, calculated from Linux's available memory |
| `{disk}` | Used capacity of the root filesystem, refreshed about once a minute |

Fields are case-sensitive and may be repeated. They expand only in the body of a custom widget. Unknown fields, markup and shell expressions display as plain text. Aster does not execute widget text or send it to an AI provider.

## Align widgets

Open **Aster Settings → Desktop → Widgets → Widget Placement** or search Settings for **snap to grid**. Turn on **Snap to Grid** and choose [**Grid Spacing**](media/widget-grid.png). Try 8 px for a small adjustment, 16 or 24 px for a row of cards, or 32, 48 or 64 px for wider steps. The preview updates as you choose.

Drag a title or clock face to see the guide dots. You can also press **Tab** to focus it and move with the **arrow keys**. **Enter** opens the editor. Aster aligns new and moved widgets, keeping them inside the desktop. If there is no free grid point, it can use an open gap between cards.

Each workspace remembers its choice. Snapping starts off, with 16 px selected. Changing the spacing leaves existing widgets in place. Turn off **Lock Positions** before moving widgets.

## Arrange and edit

- Choose **Clock**, **System Monitor** or **Quick Note** in the library for a ready-made widget. Drag the clock face or a card title to move it. Right-click the clock face to change its size or time format.
- Type directly into a quick note. Aster saves changes after a short typing pause and flushes pending text on exit. Note content is local, unencrypted text.
- During a drag only the selected widget moves. On release Aster looks for nearby open space. It keeps neighboring edges flush when necessary. On an overcrowded canvas widgets can overlap. Open **Widgets** and use **On This Desktop** to edit or remove a covered item.
- Resizing the desktop or increasing text size temporarily adjusts colliding cards. Their saved positions stay intact, so restoring the original size restores the arrangement. **Lock Positions** disables manual dragging. It still allows temporary fitting and inline note edits.
- Choose **Change Wallpaper** or right-click the desktop and choose **Wallpaper** for a still, an animated scene or your own SVG. Each workspace remembers its artwork, fit, frame rate, smoothing and pause state. Switching stops playback and cancels unfinished imports. The timeline starts at zero on return. [Wallpaper and motion](wallpapers.md)

## Reuse and share

The template library is shared across Home and all projects in the same Aster profile. The editor’s **Save a Reusable Template** checkbox is available for custom text widgets. Select **Add** beside a template to make an independent copy. Editing that copy leaves the template intact. Removing a template leaves installed copies in place. Check for private text before sharing.

The template library is a JSON array in `templates.json`. [The example library](../examples/templates.json) contains a resource display, a clock, an experiment checklist and a prefilled note. A single-widget library looks like this.

```json
[
  {
    "kind": "custom",
    "title": "Local resources",
    "text": "CPU {cpu}  ·  RAM {ram}\nRoot disk {disk} used",
    "tint": "mint",
    "size": "medium"
  }
]
```

| Mode | Default configuration directory |
| --- | --- |
| Plasma window or dedicated Aster login | `~/.config/aster-desktop/` |
| Nested Aster via `./run --nested` | `~/.config/aster-desktop/nested/aster-desktop/` |

If `XDG_CONFIG_HOME` is set, it replaces `~/.config`. Saving a template creates the directory and library. To share one recipe, copy only its JSON object into a new array. Your separate `desktop.json` contains personal data in plain text, including notes, tasks, converter input, calculator history and layout settings. Keep that file private.

Home keeps `desktop.json`, `wallpaper.json` and the imported `wallpaper.svg` directly in the configuration directory. Other projects use the same filenames under `projects/<id>/`, where `<id>` is the numeric key from `workspaces.json`. These files stay in Aster’s configuration directory when you rename a project. The project’s source folder stays untouched.

To import a library, close the widget picker. If `templates.json` is absent, copy the example file there. If you already have templates, back up your file, then append the desired objects inside its existing array with commas between objects. Reopen **Widgets** and choose **Add** beside the new template. Validate edited JSON with `jq empty templates.json` from the configuration directory.

### Template format

The library can hold up to 256 templates in a file of at most 2 MiB. Each template can contain up to 64 KiB of UTF-8 text, including line breaks and tabs. Avoid hidden formatting and control characters. The editor leaves an unreadable or oversized library intact. You can still save a widget on the desktop by clearing **Save a Reusable Template**. These limits apply to the library only. Existing notes on your desktop keep their contents.

| Key | Supported values |
| --- | --- |
| `kind` | `custom`, `note`, `clock`, `monitor`, `checklist`, `focus_timer`, `calculator` or `converter` |
| `title` | A descriptive name. The editor accepts up to 52 characters. Clock names appear in the library. |
| `text` | A custom widget's text or a note's initial contents. Use `\n` for a line break. |
| `size` | `small`, `medium` or `large` |
| `tint` | `peach`, `sky`, `mint` or `lilac` for the title icon |
| `twenty_four_hour` | `true` or `false` for a clock, defaulting to `false` |
| `durations` | Optional focus timer lengths in minutes, such as `{"focus": 25, "rest": 5}` |

Custom widgets show up to two, three or five lines respectively, including wrapped lines. Quick notes scroll. A template contains no position. Aster selects a position independently for each copy.

## Maintenance

In [the widget source](../src/widgets/), `model.rs` defines recipes and positions, `layout.rs` fits cards and `data.rs` expands fields. The live cards use `activity.rs`, `changes.rs`, `git.rs` and the event watcher in `watch.rs`. The desktop tools live in `checklist.rs`, `focus.rs`, `converter.rs` and `calculator.rs`.

Run `./dev cargo test --locked --bin aster-desktop widgets::` for unit checks. Use `scripts/test-wayland widgets::` for the [private Wayland tests](tray.md#wayland-test-harness) or `scripts/test-wayland --nested live_development` to exercise events, project switching and permission changes.
