/*
 * KWin rejects stale clipboard serials. Programmatically emitting a GTK
 * button's clicked signal doesn't update the serial. Give the test window
 * a real modifier press and release inside the private virtual compositor.
 *
 * Only the fixed regression cases below are supported. Bind the exact outer
 * test socket, even when the test child runs under a nested COSMIC session.
 */
#include <linux/input-event-codes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wayland-client.h>
#include "fake-input.h"

static struct org_kde_kwin_fake_input *input;

static void on_global(void *data, struct wl_registry *registry, uint32_t name,
                      const char *interface, uint32_t version)
{
    (void)data;
    if (version >= 4 && !strcmp(interface, "org_kde_kwin_fake_input")) {
        input = wl_registry_bind(registry, name, &org_kde_kwin_fake_input_interface, 4);
    }
}

static void on_remove(void *data, struct wl_registry *registry, uint32_t name)
{
    (void)data;
    (void)registry;
    (void)name;
}

static void tap(unsigned key)
{
    org_kde_kwin_fake_input_keyboard_key(input, key, 1);
    org_kde_kwin_fake_input_keyboard_key(input, key, 0);
}

/* A chord remains one fixed scenario, so every modifier is released
 * before the next fixture step can arrive. */
static void project_shortcut(unsigned key)
{
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 1);
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTALT, 1);
    tap(key);
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTALT, 0);
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 0);
}

static void point(int x, int y)
{
    org_kde_kwin_fake_input_pointer_motion_absolute(input, wl_fixed_from_int(x), wl_fixed_from_int(y));
}

/* Exercise the packaged launcher on the 1600 x 1000 virtual output. There
 * is no programmable keyboard or pointer interface and the fixture only
 * runs in the private namespace. Typed words are fixed fixture labels. */
static void scenario(int test)
{
    switch (test) {
    case 'a':
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 1);
        tap(KEY_A);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 0);
        break;
    case 'p':
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 1);
        tap(KEY_SPACE);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 0);
        break;
    case 't': tap(KEY_F12); break;
    case 'e': tap(KEY_ESC); break;
    case 'q': tap(KEY_Z); tap(KEY_X); tap(KEY_Q); tap(KEY_W); break;
    case 'r': tap(KEY_ENTER); break;
    case 'W': project_shortcut(KEY_W); break; /* Workspace chooser */
    case 'O': point(992, 251); break; /* Open folder */
    case 'w': point(1052, 326); break; /* Browse */
    case 'S': point(716, 349); break; /* First folder in the private home */
    case 'y': point(1123, 218); break; /* Choose folder */
    case 'G': project_shortcut(KEY_A); break; /* Agent Center */
    case 'Z': project_shortcut(KEY_M); break; /* Local MCP */
    case 'E': point(1080, 315); break; /* Local MCP on/off switch */
    case 'X': point(1054, 378); break; /* Local MCP Copy JSON */
    case 'P': project_shortcut(KEY_LEFT); break;
    case 'N': project_shortcut(KEY_RIGHT); break;
    case 'H': tap(KEY_H); tap(KEY_O); tap(KEY_M); tap(KEY_E); break;
    case 'Y': /* Read back a draft from the private session clipboard. */
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 1);
        tap(KEY_A);
        tap(KEY_C);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 0);
        break;
    /* Panel, Dock and native input pass-through on the virtual output. */
    case '0': point(800, 500); break;
    case '1': point(800, 999); break;
    case '2': point(800, 970); break;
    case '3': point(40, 999); break;
    case '4': point(800, 0); break;
    case '5': point(800, 30); break;
    case '6': point(1560, 970); break;
    case '7': point(1568, 970); break;
    case '8':
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTALT, 1);
        tap(KEY_F4);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTALT, 0);
        break;
    /* Assistant is initially 520 px wide on the right. */
    case 'A': point(1079, 920); break;
    case 'B': point(775, 798); break;
    case 'C': point(790, 782); break;
    /* Sweep the assistant across the desktop, then expose progressively
     * wider strips of wallpaper. Separate pulses allow a frame per move. */
    case 'D': point(1074, 460); break;
    case 'F': point(194, 460); break;
    case 'R': {
        static int x = 194;
        x += 22;
        if (x > 1074) x = 216;
        point(x, 460);
        break;
    }
    /* Expose the area below the window in short, vertical steps too. */
    case 'V': point(1328, 905); break;
    case 'U': {
        static int y = 905;
        y -= 12;
        if (y < 485) y = 893;
        point(1328, y);
        break;
    }
    /* An independent client requests a native bottom-right resize. */
    case 'I': point(1110, 600); break;
    case 'T': {
        static int n = 0;
        n = n % 20 + 1;
        point(1110 - 32 * n, 600 - 12 * n);
        break;
    }
    /* The drawer's native GTK settings popover extends below its PTY. */
    case 'o': point(1363, 23); break;
    case 'f': point(850, 373); break;
    case 'd': tap(KEY_DOWN); break;
    case 'j': point(794, 409); break;
    case 'l': point(861, 445); break;
    case 'k': point(800, 644); break;
    case 'c': point(1506, 970); break; /* clock */
    case 'i': point(1393, 970); break; /* clipboard */
    case 'h': point(125, 100); break;
    case 'm': point(350, 360); break;
    case 'b': org_kde_kwin_fake_input_button(input, BTN_LEFT, 1); break;
    case 'u': org_kde_kwin_fake_input_button(input, BTN_LEFT, 0); break;
    case 'n': point(1340, 300); break;
    case 'v': point(50, 970); break;
    case 's':
        org_kde_kwin_fake_input_button(input, BTN_RIGHT, 1);
        org_kde_kwin_fake_input_button(input, BTN_RIGHT, 0);
        break;
    case 'g': point(405, 630); break;
    /* Dock test on the private 1600 x 1000 output. Start the drag
     * inside the first button, cross its threshold, then land on pin 2. */
    case 'J': point(40, 970); break;
    case 'K': point(58, 970); break;
    case 'L': point(95, 970); break;
    case 'M': point(40, 30); break; /* first pin on a top-aligned bar */
    case 'x':
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 1);
        tap(KEY_D);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 0);
        break;
    case '\n': tap(KEY_LEFTSHIFT); break;
    }
}

int main(void)
{
    const char *runtime = getenv("XDG_RUNTIME_DIR");
    const char *test = getenv("ASTER_PRIVATE_TRAY_TEST");
    if (!runtime || strcmp(runtime, "/case/fixture/runtime") ||
        !test || strcmp(test, "1")) {
        return 1;
    }
    struct wl_display *display = wl_display_connect("wayland-aster");
    if (!display) {
        return 2;
    }
    static const struct wl_registry_listener listener = {on_global, on_remove};
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !input) {
        return 3;
    }
    org_kde_kwin_fake_input_authenticate(input, "Aster test", "Isolated clipboard test");
    if (wl_display_roundtrip(display) < 0) {
        return 4;
    }
    /* Stay connected for the life of the private session. Each byte on
     * the fixture's FIFO requests a fixed, isolated regression step. */
    int step;
    while ((step = getchar()) != EOF) {
        scenario(step);
        if (wl_display_roundtrip(display) < 0) {
            return 5;
        }
    }
    wl_display_disconnect(display);
    return 0;
}
