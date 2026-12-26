# Keyboard layouts

Open **Aster Settings → Input & access → Keyboard layouts**. In the Plasma window and nested Aster preview you can search the installed catalog. Both previews leave keyboard configuration to the surrounding desktop. Sign in to an Aster session to apply a keymap for that login.

## Add a second layout

1. Search under **Available layouts** by language, code or variant. Try `de` for German or `us dvorak` for an English variant. Use the arrows beside the results count to see more.
2. Click **Add**. Keep one to four entries. You can add different variants of the same language. Use the arrows beside a selected layout to change its order. The first is the starting layout at login.
3. With at least two entries, select **Switch layouts**. The default is both Shift keys together. Alternatives depend on the installed XKB rules and can include **Alt+Shift**, **Ctrl+Shift** and **Super+Space**. Choose a combination that does not conflict with other shortcuts.
4. Choose **Apply layouts**. **Reset draft** discards unsaved changes. Removing a row also remains a draft until you apply it.
5. Verify the result with harmless text in the search field. With US and German selected, type Y and Z, press both Shift keys together, then try the same keys. Their positions should swap. Check the active layout before entering a password.

**Selected layouts** distinguishes the initial **Suggested** keymap from **Saved** settings and a **Draft**. The count shows how many of the four slots are in use. **Refresh** reloads the installed catalog and saved configuration. Apply or reset a draft first. Leaving the page discards unapplied edits.

To restore a single layout, remove the other entries and apply. Keep a familiar entry until you have tested the replacement. Aster never changes the display manager’s keyboard or Plasma’s settings.

## Live updates

Aster validates each proposed keymap with the system’s **libxkbcommon** and keyboard definitions. Layout and variant positions stay aligned, including an empty variant for a standard layout. For example, the layouts `us,de,fr` and variants `,neo,` select the Neo variant for German only. [XKB rule names](https://xkbcommon.org/doc/current/structxkb__rule__names.html) and [keymap compilation](https://xkbcommon.org/doc/current/group__keymap.html)

The Aster compositor watches its own configuration directory and updates the keyboard on each seat. This path does not require a separate settings daemon. Aster briefly listens for a Wayland keymap change through GDK during Apply. It observes a map change without monitoring key presses. If the page reports that a live update was unconfirmed, first try the shortcut. Sign out and back into Aster if the previous keymap remains active. [COSMIC configuration watcher](https://github.com/pop-os/libcosmic/blob/master/cosmic-config/src/calloop.rs), [compositor update handler](https://github.com/pop-os/cosmic-comp/blob/master/src/config/mod.rs) and [GDK keymap signal](https://docs.gtk.org/gdk3/signal.Keymap.keys-changed.html)

## Files and troubleshooting

- The catalog comes from `/usr/share/X11/xkb/rules/evdev.lst`, usually supplied by `xkeyboard-config`. Saving also needs `libxkbcommon.so.0`. These are local operations.
- Aster saves the compositor’s [native XkbConfig](https://github.com/pop-os/cosmic-comp/blob/master/cosmic-comp-config/src/lib.rs) under `$XDG_CONFIG_HOME/aster-desktop/compositor/cosmic/com.system76.CosmicComp/v1/xkb_config`. The default base is `~/.config`. All Aster projects in that login share these settings.
- The editor preserves supported model, repeat and unrelated option settings such as Compose. It refuses unsupported custom layouts, unfamiliar configuration syntax and unrecognized group switches. It also refuses stale saves, symlinks inside the compositor directory and configuration values larger than 16 KiB. Reopen Keyboard layouts after editing the file externally.
- If a shortcut conflicts with an application, select a different combination and apply again. Aster stores the group switch in XKB so the compositor can handle it while other apps have focus.

## Verification

```sh
./dev cargo test --locked --bin aster-desktop layouts::
scripts/test-wayland keyboard_layout_controls
scripts/test-wayland --nested keyboard_layout_controls
```

The private Wayland tests check read-only previews, then put the editor in a disposable fixture to exercise draft edits, real XKB compilation and file replacement. Testing a live seat requires an independent Aster login. The US and German check above works in a disposable guest.
