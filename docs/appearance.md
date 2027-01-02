# Theme Studio

Press **Ctrl+Alt+S → Desktop → Theme Studio**. You can also search Settings for **Lumen glass**, **accent** or **window decorations**. The sample shows your draft as you edit. **Apply** updates Aster and open Lumen windows across your profile. **Revert** returns the editor to the applied design. To return to the original appearance, select **Aster** and choose **Apply**.

[![Theme Studio with a live preview above the base color, accent and saved design controls](media/theme-studio.png)](media/theme-studio.png)

## Make a theme

1. Under **Themes**, try **Glacier** for a blue glass surface or **Carbon** for dark, nearly square windows. The other presets are **Aster**, **Orchid**, **Evergreen** and **Café**.
2. Choose a base color. Pick an accent swatch or type a six-digit hexadecimal color such as `#6be0b5`. Aster can lighten dark accents on screen for readability. It keeps the original value in the editor and exported file.
3. Under **Glass**, enable glass effects and adjust **Transparency**, **Background blur**, **Reflection** and **Shadow**. Set blur to zero to keep the tint and reflections. The panel has its own opacity under [Taskbar & Dock](taskbar.md).
4. Under **Windows**, choose **Left** or **Right** for the window buttons. Try **Classic**, **Round** or **Color**. Set a title bar height from 42 to 64 pixels and a corner radius from 0 to 20 pixels. A large font or a tall control can increase the minimum height.
5. Return to **Themes**, enter a name under **My themes** and choose **Save** if you want to keep a copy. **Save** adds the design to the list without changing your desktop. Choose **Apply** when ready. You can apply a design without naming it.

Use **Tab** and **Shift+Tab** to move between controls, arrow keys to adjust sliders and **Space** to select a focused button. You can visit another Settings page and return to your draft in the same window. Apply it or save a copy before closing Settings.

## Keep and share designs

You can keep 32 named themes. Use up to 40 letters, numbers, spaces, hyphens, underscores, parentheses or periods. A name must contain a letter or number. Built-in names are reserved. If a saved name matches, **Replace** asks for confirmation. Select a saved theme to see **Delete**. Removing its copy leaves the current desktop and the preview intact.

**Export** writes a new `.aster-theme.json` file in the selected folder. Change the name or destination if a file already exists. **Import** opens the file as a preview. You can edit it, apply it or save it under a new name. Each file contains colors, glass and window decoration values and a name. Wallpaper artwork, monitor assignments, accessibility settings, program code and personal paths stay out of the file. Aster rejects unsupported versions, invalid values, unrecognized fields and files larger than 16 KiB.

The [backup tool](backups.md) can transfer the applied design and the [switching settings](windows.md#desktop-effects) separately. Use **Export** to share an individual saved design.

## How the controls interact

- Aster and Lumen draw their own headers. Browser and game windows can use their own controls. Aster leaves the host desktop's theme unchanged.
- With glass enabled, native Aster title bars and dialogs use the same transparency as their contents. A drag temporarily changes the opacity of the whole window.
- **Apply** updates all five [Lumen](lumen.md) layouts, including both sides of Split View, Places and Preview. File names, icons, selected items and document previews stay sharp. Set **Transparency** to zero for a solid background.
- During a normal Aster login, Qt apps such as Dolphin can use the installed KDE theme plugin. Aster respects saved palettes and explicit Qt theme choices. With no saved colors or custom configuration search path, it supplies Breeze Dark when available. This temporary default disappears at sign-out. Apps with their own appearance controls can still choose a different theme.
- Background blur needs compositor support. The standalone window preview shows tint, reflections and shadows. In an Aster session, the compositor blurs the requested area behind translucent surfaces. Text and icons stay sharp. **Gaming Mode** suspends the blur.
- **High Contrast** overrides theme colors and glass while preserving your choices. **Reduce Motion** pauses the animations under **Desktop Effects → Switching**. **Off** for Alt+Tab keeps a static indicator. Focus changes immediately with every style.
- [Wallpapers](wallpapers.md) belong to each project workspace. Set **Wallpaper for** to a specific display to give it its own scene. **Use default** returns that display to the workspace choice.

[![Theme Studio and Lumen’s Gallery view side by side, with a translucent background behind the files](media/lumen-glass.png)](media/lumen-glass.png)

## If a window looks different

| Symptom | Check |
| --- | --- |
| Aster shows a tint with no background blur | Try a nested desktop or an Aster login. Check **Glass → Background blur**, [Gaming Mode](gaming.md) and **High Contrast**. |
| A window becomes more transparent only while moving | Check [Desktop Effects](windows.md#desktop-effects) for drag opacity. The title and content move together. |
| The Dock looks different from the taskbar | Each layout saves its own [opacity, size and labels](taskbar.md#two-starting-layouts). Switch to the layout you want to change first. |
| Dolphin or another Qt app stays light | Check the app’s color scheme and saved KDE colors. Close all its windows and reopen it in an Aster login. An explicit theme takes precedence. |
| The second screen is still | Select that display under [Wallpaper for](wallpapers.md#choose-a-display) and choose an animated scene. Also check Reduce Motion and Gaming Mode. |
