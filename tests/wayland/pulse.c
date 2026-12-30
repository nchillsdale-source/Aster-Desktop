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

static void control_key(unsigned key)
{
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 1);
    tap(key);
    org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTCTRL, 0);
}

static void point(int x, int y)
{
    org_kde_kwin_fake_input_pointer_motion_absolute(input, wl_fixed_from_int(x), wl_fixed_from_int(y));
}

/* Native font metrics can shift Konsole's initial size. For the windows
 * fixture only, read the three adjacent titlebar targets detected in the
 * private scanout. Reject anything outside the expected titlebar strip. */
static void titlebar(int index)
{
    FILE *file = fopen("/case/fixture/runtime/konsole-controls", "r");
    if (!file)
        return;
    unsigned x[3], y;
    int fields = fscanf(file, "%u %u %u %u", x, x + 1, x + 2, &y);
    fclose(file);
    if (fields == 4 && y >= 8 && y <= 320 && x[0] >= 850 && x[2] < 1600 &&
        x[0] < x[1] && x[1] < x[2] &&
        x[1] - x[0] >= 20 && x[1] - x[0] <= 50 &&
        x[2] - x[1] >= 20 && x[2] - x[1] <= 50)
        point(index == 3 ? 800 : (int)x[index], (int)y);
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
    /* Lumen release fixture. The only typed search word is still zxqw. */
    case '!': control_key(KEY_L); break; /* Edit location */
    case '#': control_key(KEY_T); break; /* New tab */
    case '$': control_key(KEY_W); break; /* Close tab or window */
    case '%': control_key(KEY_F); break; /* Filter */
    case '&': control_key(KEY_2); break; /* Icons */
    case '(': control_key(KEY_1); break; /* Details */
    case ')': control_key(KEY_H); break; /* Hidden files */
    case '?': /* Focus the Places divider, including when Places is hidden. */
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTSHIFT, 1);
        tap(KEY_F9);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTSHIFT, 0);
        break;
    case '+': tap(KEY_RIGHT); break;
    case '-': tap(KEY_LEFT); break;
    case '>':
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 1);
        tap(KEY_E);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 0);
        break;
    case '<': project_shortcut(KEY_E); break;
    case '^': project_shortcut(KEY_N); break; /* Notification center */
    case '~': point(1074, 445); break; /* Do Not Disturb checkbox */
    case '@': /* Gaming Mode */
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 1);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTSHIFT, 1);
        tap(KEY_G);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTSHIFT, 0);
        org_kde_kwin_fake_input_keyboard_key(input, KEY_LEFTMETA, 0);
        break;
    case '*': tap(KEY_G); tap(KEY_P); tap(KEY_U); break; /* Find Graphics in Settings */
    case '|': point(3408, 1410); break; /* End the nested 3440 × 1440 GPU fixture */
    case 'W': project_shortcut(KEY_W); break; /* Workspace chooser */
    case 'O': point(1022, 182); break; /* Open folder */
    case 'w': point(1153, 270); break; /* Browse */
    case 'S': point(716, 325); break; /* First folder in the private home */
    case 'y': point(1022, 182); break; /* Choose folder */
    case 'G': project_shortcut(KEY_A); break; /* Agent Center */
    case 'Z': project_shortcut(KEY_M); break; /* Local MCP */
    case 'E': point(1162, 255); break; /* Local MCP on/off switch */
    case 'X': point(1140, 521); break; /* Local MCP Copy JSON */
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
    /* Measure button centers on the GTK side to accommodate font and
     * icon theme differences. Only the isolated bottom strip is eligible. */
    case '[':
    case ']': {
        FILE *pair = fopen("/case/fixture/runtime/drag-icons", "r");
        unsigned a, b;
        if (pair) {
            if (fscanf(pair, "%u %u", &a, &b) == 2 && a < 1600 && b < 1600)
                point(test == '[' ? (int)a : (int)b, 970);
            fclose(pair);
        }
        break;
    }
    case '0': point(800, 500); break;
    /* Fixtures can locate a rendered control on the private virtual seat.
     * The GPU seat defaults to an ultrawide output. */
    case ':': {
        FILE *position = fopen("/case/fixture/runtime/aster-window-point", "r");
        unsigned x, y;
        if (position) {
            const char *gpu = getenv("ASTER_TEST_GPU");
            const int wide = gpu && !strcmp(gpu, "1") && !getenv("ASTER_TEST_SIZE");
            if (fscanf(position, "%u %u", &x, &y) == 2 &&
                x < (wide ? 3440u : 1600u) && y < (wide ? 1440u : 1000u))
                point((int)x, (int)y);
            fclose(position);
        }
        break;
    }
    case '1': point(800, 999); break;
    case '2': point(800, 970); break;
    case '3': point(40, 999); break;
    case '4': point(800, 0); break;
    case '5': point(800, 30); break;
    case '6': point(1560, 970); break;
    case '7': point(1568, 970); break;
    case '9': titlebar(0); break; /* Minimize */
    case 'Q': titlebar(1); break; /* Maximize or restore */
    case 'z': titlebar(2); break; /* Close */
    case '=': titlebar(3); break; /* Activate through the centered title */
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
    case 'D': point(1068, 460); break;
    case 'F': point(194, 460); break;
    case 'R': {
        static int x = 194;
        x += 22;
        if (x > 1074) x = 216;
        point(x, 460);
        break;
    }
    /* Expose the area below the window in short, vertical steps too. */
    case 'V': point(1328, 910); break;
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
    /* An attached drawer puts its title below the shell. On the private
     * 1600 × 1000 Breeze fixture, the gear opens its form below that row. */
    case 'o': point(1363, 445); break;
    case 'f': point(1400, 543); break;
    case 'd': tap(KEY_DOWN); break;
    case 'j': point(1404, 581); break;
    case 'l': point(1400, 617); break;
    case 'k': point(1363, 854); break;
    case 'c': point(1506, 970); break; /* clock */
    case 'i': point(1357, 970); break; /* Recycle Bin, left of System Monitor */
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
    case 'g': point(989, 346); break; /* Grid in Start preferences */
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
