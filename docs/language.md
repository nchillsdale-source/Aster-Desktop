# Language and time

Open **Aster Settings → Input & Access → Language & Time**. You can also press **Ctrl+F** in Settings and search for **language** or **idioma**. Choose **English** or **Español**. Each choice is saved to the current Aster profile across workspaces.

In Spanish, choose **Ajustes de Aster → Entrada y acceso → Idioma y hora** to switch back. The two language names stay visible in their own languages.

## What changes

- **Language** updates the example, clock widgets, panel labels and taskbar date immediately. Reopen Settings, Start and Calendar for the new labels. Restart Aster to refresh persistent tooltips and accessibility hints.
- **Date Order** controls the arrangement of the month and day in calendar and clock labels. Choose **ISO** for numeric dates such as `2028-02-29`. Month headings keep their names.
- **Week Starts** sets the leftmost calendar column, including in the date picker. **Auto** uses Sunday and month first for English, Monday and day first for Spanish. Explicit choices survive language changes.
- **Clock** shares the 12-hour or 24-hour choice with **Taskbar & Dock**. It applies to the taskbar, [calendar editors and agenda](calendar.md#choose-12-hour-or-24-hour-time), and notification timestamps. Individual clock widgets keep their own hour setting.

Enter dates as `YYYY-MM-DD`. For an evening time, use `6:45 PM` (`6:45 p. m.` in Spanish) or `18:45` according to the selected clock. The week layout never changes repeat days or reminder times. Aster continues to use the computer’s local time zone.

## Translation coverage

Spanish covers Settings navigation, catalog search, Start, Quick Launcher controls, panel labels, calendar controls and the session menu. Settings and the [Command Palette](launcher.md#command-palette) match English and translated page names. In Quick Launcher, **Ajustes de Aster** and **Aster Settings** both open Settings.

These examples show how to find common controls in either language.

| English | Español |
| --- | --- |
| System → Help & Setup | Sistema → Ayuda e inicio |
| Quick Setup | Configuración inicial |
| Aster User Guide | Guía de usuario de Aster |
| Desktop Menu | Menú del escritorio |
| Desktop Effects | Efectos de escritorio |
| Apps & Tools → Lumen → File Views | Apps y herramientas → Lumen → Vistas de archivos |
| Projects & AI → AI Tools | Proyectos e IA → Herramientas de IA |
| Model Monitor | Monitor de modelos |
| Session Handoff | Reanudar sesión |

Try `ayuda` or `guía` in **Quick Launcher** to open the [offline guide](aster-guide.md). The guide controls follow the selected language. The article text and local AI instructions are in English, so use English terms or a shortcut like `F12` in the guide search.

Some detailed tools, messages and third-party controls remain in English or use their own language. Project names, application names, notes, commands and stored appointments keep their original text. These choices leave the computer’s language, time zone and other apps unchanged.

## Implementation and checks

Aster gets [local time from GLib](https://docs.gtk.org/glib/ctor.DateTime.new_now_local.html) and uses its [weekday numbering](https://docs.gtk.org/glib/method.DateTime.get_day_of_week.html) for scheduling. [GLib date formats](https://docs.gtk.org/glib/method.DateTime.format.html) can depend on the process locale. Aster keeps its own short list of interface strings and month, day and period names, informed by [Unicode CLDR’s Spanish data](https://unicode.org/cldr/charts/48/summary/es.html). Switching language works even when a Spanish system locale is unavailable.

Run `scripts/test-wayland language_and_time` or `scripts/test-wayland --nested language_and_time` to exercise the selectors, translated search and the calendar in a disposable profile.
