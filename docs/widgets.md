# Creating Aster widgets

The desktop canvas holds widgets only. Keep app shortcuts on the [taskbar or Dock](launcher.md#taskbar-and-dock). Right-click empty wallpaper and choose **Widgets**, use the panel’s Widgets button or open **Aster Settings → Desktop → Widgets**. You can keep this window open while arranging cards. Clicking the desktop leaves it in place.

With the desktop focused, press **Menu** or **Shift+F10** for the [desktop menu](usage.md#first-launch-and-help). Use the arrows to select **Widgets** and press **Enter**. **Ctrl+Shift+W** opens the library directly in Aster. In a terminal tab it closes that tab.

## Project workspaces

**Home** has its own desktop. Each new [project](workspaces.md) starts with a clock, a system monitor and a blank quick note. Arrange cards, lock their positions and choose a different wallpaper in each project.

Switching projects saves pending note text and cancels an unfinished drag. If a save fails, fix the reported storage problem and switch again. Aster keeps the edited desktop in memory for the retry.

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

Aster samples active monitors and dynamic text roughly every three seconds while the board is visible. The first CPU percentage needs two samples. A dash means the value is still loading or unavailable.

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

## Arrange and edit

- Choose **Clock**, **System Monitor** or **Quick Note** in the library for a ready-made widget. Drag the clock face or a card title to move it. Right-click the clock face to change its size or time format.
- Type directly into a quick note. Aster saves changes after a short typing pause and flushes pending text on exit. Note content is local, unencrypted text.
- During a drag only the selected widget moves. On release Aster looks for nearby open space. It keeps neighboring edges flush when necessary. On an overcrowded canvas widgets can overlap. Open **Widgets** and use **On This Desktop** to edit or remove a covered item.
- Resizing the desktop temporarily adjusts colliding cards. Their saved anchors stay intact, so widening the window restores the original arrangement. **Lock Positions** disables manual dragging. It still allows temporary fitting and inline note edits.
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

If `XDG_CONFIG_HOME` is set, it replaces `~/.config`. Saving a template creates the directory and library. To share one recipe, copy only its JSON object into a new array. Your separate `desktop.json` includes live notes and personal layout settings.

Home keeps `desktop.json`, `wallpaper.json` and the imported `wallpaper.svg` directly in the configuration directory. Other projects use the same filenames under `projects/<id>/`, where `<id>` is the numeric key from `workspaces.json`. These files stay in Aster’s configuration directory when you rename a project. The project’s source folder stays untouched.

To import a library, close the widget picker. If `templates.json` is absent, copy the example file there. If you already have templates, back up your file, then append the desired objects inside its existing array with commas between objects. Reopen **Widgets** and choose **Add** beside the new template. Validate edited JSON with `jq empty templates.json` from the configuration directory.

### Template format

| Key | Supported values |
| --- | --- |
| `kind` | `custom`, `note`, `clock` or `monitor` |
| `title` | A descriptive name. The editor accepts up to 52 characters. Clock names appear in the library. |
| `text` | A custom widget's text or a note's initial contents. Use `\n` for a line break. |
| `size` | `small`, `medium` or `large` |
| `tint` | `peach`, `sky`, `mint` or `lilac` for the title icon |
| `twenty_four_hour` | `true` or `false` for a clock, defaulting to `false` |

Custom widgets show up to two, three or five lines respectively, including wrapped lines. Quick notes scroll. A template contains no position. Aster selects a position independently for each copy.

## Maintenance

In [the widget source](../src/widgets/), `model.rs` defines recipes and positions, `layout.rs` fits cards and `data.rs` expands fields. The live cards use `activity.rs`, `changes.rs`, `git.rs` and the event watcher in `watch.rs`.

Run `./dev cargo test --locked --bin aster-desktop widgets::` for unit checks. Use `scripts/test-wayland widgets::` for the [private Wayland tests](tray.md#wayland-test-harness) or `scripts/test-wayland --nested live_development` to exercise events, project switching and permission changes.
