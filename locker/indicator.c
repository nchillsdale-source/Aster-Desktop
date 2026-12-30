// SPDX-License-Identifier: MIT
// Integrate the optional prompt with swaylock's single display loop.
#include <poll.h>
#include "loop.h"
#include "prompt.h"
#include "swaylock.h"

static int disconnected = -1;

static void prompt_in(int fd, short mask, void *data) {
	struct swaylock_state *state = data;
	prompt_receive();
	if (mask & (POLLHUP | POLLERR)) {
		// loop_poll is still traversing the descriptor list and poll array.
		// Removing this event here would free the active iterator.
		disconnected = fd;
	}
	if (state->run_display && state->auth_state == AUTH_STATE_VALIDATING) {
		damage_state(state);
	}
}

void indicator_watch_prompts(struct swaylock_state *state) {
	int fd = prompt_fd();
	if (fd >= 0) {
		loop_add_fd(state->eventloop, fd, POLLIN, prompt_in, state);
	}
}

void indicator_after_poll(struct swaylock_state *state) {
	if (disconnected >= 0) {
		loop_remove_fd(state->eventloop, disconnected);
		disconnected = -1;
	}
}

// Both measurement and drawing use the output scale. Leave the separate
// keyboard layout box at the normal size when it is the only text.
void indicator_set_font_size(cairo_t *cr, const struct swaylock_surface *surface,
		const char *text) {
	const struct swaylock_args *args = &surface->state->args;
	double radius = (double)args->radius * surface->scale;
	double size = args->font_size
		? (double)args->font_size * surface->scale : radius / 3;
	cairo_set_font_size(cr, size);
	if (text && radius > 0) {
		cairo_text_extents_t extents;
		cairo_text_extents(cr, text, &extents);
		double limit = 1.6 * radius;
		if (extents.width > limit) {
			cairo_set_font_size(cr, size * limit / extents.width);
		}
	}
}
