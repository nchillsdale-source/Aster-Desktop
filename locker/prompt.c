// SPDX-License-Identifier: MIT
// Presentation only. Never send a conversation string, reader name, enrolled
// finger, credential or authentication result over the display channel.
#define _GNU_SOURCE
#include "prompt.h"
#include <errno.h>
#include <fcntl.h>
#include <libintl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

// pam_fprintd sends a PAM_TEXT_INFO instruction on VerifyFingerSelected.
// Recognize either the generic instruction or its one reader-name slot.
// Never use a catalog string as a printf format. Unknown messages stay quiet.
static bool matches(const char *message, const char *key, bool named) {
	const char *pattern = dgettext("fprintd", key);
	if (!named) {
		return strcmp(message, pattern) == 0;
	}
	const char *slot = strstr(pattern, "%s");
	if (!slot) {
		return false;
	}
	size_t prefix = slot - pattern, suffix = strlen(slot + 2);
	size_t len = strlen(message);
	return len > prefix + suffix && strncmp(message, pattern, prefix) == 0 &&
		strcmp(message + len - suffix, slot + 2) == 0;
}

enum prompt prompt_match(const char *message) {
	if (!message || !*message || strpbrk(message, "\r\n")) {
		return PROMPT_NONE;
	}
	static const char *const fingers[] = {
		"finger", "left thumb", "right thumb", "left index finger",
		"right index finger", "left middle finger", "right middle finger",
		"left ring finger", "right ring finger", "left little finger",
		"right little finger", NULL
	};
	for (size_t i = 0; fingers[i]; ++i) {
		for (int named = 0; named <= 1; ++named) {
			const char *reader = named ? "%s" : "the fingerprint reader";
			char key[96];
			snprintf(key, sizeof(key), "Place your %s on %s", fingers[i], reader);
			if (matches(message, key, named)) {
				return PROMPT_TOUCH;
			}
			snprintf(key, sizeof(key), "Swipe your %s across %s", fingers[i], reader);
			if (matches(message, key, named)) {
				return PROMPT_SWIPE;
			}
		}
	}
	return PROMPT_NONE;
}

// Independent of swaylock's request and response pipes. The optional
// indicator must neither block PAM nor participate in deciding the result.
static int channel[2] = {-1, -1};
static enum prompt current;

void prompt_open(void) {
	if (pipe2(channel, O_CLOEXEC | O_NONBLOCK) == -1) {
		channel[0] = channel[1] = -1;
	}
}

void prompt_child(void) {
	if (channel[0] >= 0) {
		close(channel[0]);
		channel[0] = -1;
	}
}

void prompt_parent(void) {
	if (channel[1] >= 0) {
		close(channel[1]);
		channel[1] = -1;
	}
}

int prompt_fd(void) {
	return channel[0];
}

void prompt_send(enum prompt hint) {
	if (channel[1] < 0 || current == hint) {
		return;
	}
	int saved = errno;
	unsigned char value = hint;
	ssize_t n;
	do {
		n = write(channel[1], &value, 1);
	} while (n < 0 && errno == EINTR);
	if (n == 1) {
		current = hint;
	}
	errno = saved;
}

// Retry advice is an error-style message even while the same scan remains
// active. Only keep an existing prompt alive for that small set of messages.
// Never make the icon appear from an error alone.
void prompt_error(const char *message) {
	if (current == PROMPT_NONE) {
		return;
	}
	// The helper and the Fedora fprintd module keep the C message locale.
	// All nonterminal VerifyResult instructions in 1.94.5 end in " again".
	if (message) {
		const char *const advice[] = {
			"Swipe ", "Your finger ", "Remove your finger, ",
			"Place your finger ", "Finger scan ", NULL
		};
		size_t len = strlen(message);
		for (size_t i = 0; advice[i]; ++i) {
			if (len > 6 && strcmp(message + len - 6, " again") == 0 &&
					strncmp(message, advice[i], strlen(advice[i])) == 0) {
				return;
			}
		}
	}
	prompt_send(PROMPT_NONE);
}

void prompt_receive(void) {
	unsigned char buf[64];
	for (;;) {
		ssize_t n = read(channel[0], buf, sizeof(buf));
		if (n < 0 && errno == EINTR) {
			continue;
		}
		if (n <= 0) {
			if (n == 0 || errno != EAGAIN) {
				current = PROMPT_NONE;
			}
			return;
		}
		unsigned char last = buf[n - 1];
		current = last <= PROMPT_SWIPE ? last : PROMPT_NONE;
	}
}

bool prompt_visible(void) {
	return current != PROMPT_NONE;
}

bool prompt_spanish(void) {
	const char *language = getenv("ASTER_LOCK_LANG");
	return language && strcmp(language, "es") == 0;
}

void prompt_draw(cairo_t *cr, double x, double y, double radius) {
	bool es = prompt_spanish();
	const char *label = current == PROMPT_SWIPE
		? (es ? "Desliza" : "Swipe finger") : (es ? "Pon el dedo" : "Touch sensor");

	cairo_save(cr);
	cairo_translate(cr, x, y);
	cairo_scale(cr, radius / 66, radius / 66);
	cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
	cairo_set_line_width(cr, 3.4);
	// Open ridges leave a visible break at small sizes and high DPI.
	cairo_move_to(cr, -17, -30);
	cairo_curve_to(cr, -8, -38, 8, -38, 17, -30);
	cairo_move_to(cr, -23, -11);
	cairo_curve_to(cr, -21, -34, 17, -36, 22, -14);
	cairo_curve_to(cr, 23, -9, 21, -4, 25, 0);
	cairo_move_to(cr, -23, -4);
	cairo_curve_to(cr, -23, 0, -22, 4, -20, 7);
	cairo_move_to(cr, -12, 10);
	cairo_curve_to(cr, -16, 3, -18, -9, -14, -15);
	cairo_curve_to(cr, -7, -26, 14, -23, 15, -10);
	cairo_curve_to(cr, 15, -4, 16, 2, 21, 5);
	cairo_move_to(cr, -4, 11);
	cairo_curve_to(cr, -9, 3, -11, -7, -7, -11);
	cairo_curve_to(cr, -3, -16, 7, -15, 8, -8);
	cairo_curve_to(cr, 8, 0, 10, 5, 15, 8);
	cairo_move_to(cr, 0, -7);
	cairo_curve_to(cr, 0, 2, 3, 8, 7, 11);
	cairo_stroke(cr);

	cairo_text_extents_t extents;
	cairo_set_font_size(cr, 16);
	cairo_text_extents(cr, label, &extents);
	if (extents.width > 96) {
		cairo_set_font_size(cr, 16 * 96 / extents.width);
		cairo_text_extents(cr, label, &extents);
	}
	cairo_move_to(cr, -extents.width / 2 - extents.x_bearing, 34);
	cairo_show_text(cr, label);
	cairo_new_path(cr);
	cairo_restore(cr);
}
