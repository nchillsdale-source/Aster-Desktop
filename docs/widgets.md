# Creating Aster widgets

The canvas is reserved for widgets. Right-click open space or choose **Widgets** on the panel. **Ctrl+Shift+W** opens the library when a terminal tab does not have focus.

## Project workspaces

**Home** keeps the desktop you used in Phase 1. Each new project starts with a clock, a system monitor and a blank quick note. You can arrange cards, lock their positions and choose a different wallpaper in each project. For example, keep a training checklist in one project and a release checklist in another.

Switching projects saves pending note text and cancels an unfinished drag. If a save fails, fix the reported storage problem and switch again. Aster keeps the edited desktop in memory for the retry.

Each project remembers its imported SVG, fit, pause state and playback settings. Switching stops the previous animation. An SVG starts from the beginning when you return. If you leave during an import, Aster discards the unfinished import.

## Make a monitor in a few clicks

1. Choose **Create widget** and name it **Local resources**.
2. Replace the sample text with the lines below. You can type the fields or use the buttons beneath the text editor.

   ```text
   CPU {cpu}  ·  RAM {ram}
   Root disk {disk} used
   ```

3. Choose **Medium** and **Mint**, then check **Save a reusable template**.
4. Select **Add widget**. Drag the title to move the widget. Right-click the title or use **…** to edit it later.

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

- Choose **Clock**, **System monitor** or **Quick note** in the library for a ready-made widget. Drag the clock face or a card title to move it. Right-click the clock face to change its size or time format.
- Type directly into a quick note. Aster saves changes after a short typing pause and flushes pending text on exit. Note content is local, unencrypted text.
- During a drag only the selected widget moves. On release Aster looks for nearby open space. It keeps neighboring edges flush when necessary. On an overcrowded canvas widgets can overlap. Open **Widgets** and use **On this desktop** to edit or remove a covered item.
- Resizing the desktop temporarily adjusts colliding cards. Their saved anchors stay intact, so widening the window restores the original arrangement. **Lock positions** disables manual dragging. It still allows temporary fitting and inline note edits.
- Choose **Change wallpaper** for Dusk, Night, Plain, the moving Northlight scene or an imported SVG. [Wallpaper and motion](wallpapers.md)

## Reuse and share

The template library is shared across Home and all projects in the same Aster profile. Select **Add** next to a saved template to create an independent copy on the current desktop. Later edits to that instance do not change the saved template. Removing a template leaves installed copies in place. Text you include in a reusable template is visible in every project’s library.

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
| Plasma window | `~/.config/aster-desktop/` |
| Nested COSMIC via `./run --cosmic` | `~/.config/aster-desktop/nested/aster-desktop/` |

If `XDG_CONFIG_HOME` is set, it replaces `~/.config`. Creating a reusable template through the interface creates the appropriate directory and library. To share one recipe, copy just its JSON object into a new array. Check the text for private material first. Your separate `desktop.json` file includes live notes and personal layout settings.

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

`src/widgets/model.rs` defines the saved data. A desktop card combines the recipe with a `spot`. The default anchors are `clock`, `monitor` and `note`. A dragged card uses a `free` object with `x` and `y` fractions from 0 to 1. Each fraction refers to available travel after subtracting the card's dimensions, so a right-aligned card stays on the right when possible.

`src/widgets/layout.rs` calculates display coordinates independently from those saved anchors. It probes the edges of nearby cards, tries both placement orders and falls back to compact rows or columns. It uses logical pixels and makes no display-server calls. Very crowded or irregular arrangements can still overlap.

`src/widgets/data.rs` owns the shared samples and the field list. `src/widgets/views.rs` draws the widgets. `src/widgets/editor.rs` builds the library and editor. When adding a field, update its expansion and sampling requirements, add a test and include an example here.

Run the model and layout checks with `./dev cargo test --bin aster-desktop widgets::`. Run `scripts/test-wayland widgets::` or `scripts/test-wayland --cosmic widgets::` to check native layout and project switching. The isolated tests retain old editor controls, force a write failure, import two SVGs and return to each project after deleting the original source files.
