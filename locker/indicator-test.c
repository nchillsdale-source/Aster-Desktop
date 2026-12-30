// SPDX-License-Identifier: MIT
// Run the real keyboard state machine with fake timers, transport and events.
// No display connection, PAM, scanner, passwords or wall-clock waits.
#include <assert.h>
#include <poll.h>
#include <stdio.h>
#include <sys/types.h>
#include "comm.h"
#include "loop.h"
#include "prompt.h"
#include "swaylock.h"

struct loop_timer {
	void (*callback)(void *);
	void *data;
	bool removed;
};
static struct loop_timer timer;
static unsigned requests, redraws;
static bool transport_ok = true;

struct loop_timer *loop_add_timer(struct loop *loop, int ms,
		void (*callback)(void *), void *data) {
	assert(ms == 3000);
	timer = (struct loop_timer){ .callback = callback, .data = data };
	return &timer;
}

bool loop_remove_timer(struct loop *loop, struct loop_timer *event) {
	assert(event == &timer && !event->removed);
	event->removed = true;
	return true;
}

bool write_comm_request(struct swaylock_password *pw) {
	assert(pw->len == 0);
	++requests;
	return transport_ok;
}

void damage_state(struct swaylock_state *state) {
	++redraws;
}

static void retry_before_timeout(void) {
	struct swaylock_state state = { .auth_state = AUTH_STATE_INVALID };
	schedule_auth_idle(&state);
	state.args.ignore_empty = true;
	swaylock_handle_key(&state, XKB_KEY_Return, 0);
	assert(!requests && !timer.removed && state.auth_idle_timer == &timer);

	state.args.ignore_empty = false;
	swaylock_handle_key(&state, XKB_KEY_Return, 0);
	if (!timer.removed) {
		timer.callback(timer.data); // simulate the old timeout expiring
	}
	assert(state.auth_state == AUTH_STATE_VALIDATING && !state.auth_idle_timer);
	swaylock_handle_key(&state, XKB_KEY_KP_Enter, 0);
	assert(requests == 1); // no overlapping attempts

	state.auth_state = AUTH_STATE_INVALID;
	schedule_auth_idle(&state);
	transport_ok = false;
	swaylock_handle_key(&state, XKB_KEY_Return, 0);
	assert(requests == 2 && state.auth_state == AUTH_STATE_INVALID);
	assert(!timer.removed && state.auth_idle_timer == &timer);
	timer.callback(timer.data);
	assert(state.auth_state == AUTH_STATE_IDLE && !state.auth_idle_timer);
}

static void (*receive_event)(int, short, void *);
static void *event_data;
static unsigned reads, removals;
static bool dispatching;

int prompt_fd(void) {
	return 7;
}

void prompt_receive(void) {
	++reads;
}

void loop_add_fd(struct loop *loop, int fd, short mask,
		void (*callback)(int, short, void *), void *data) {
	assert(fd == prompt_fd() && mask == POLLIN);
	receive_event = callback;
	event_data = data;
}

bool loop_remove_fd(struct loop *loop, int fd) {
	assert(!dispatching && fd == prompt_fd());
	++removals;
	return true;
}

static void disconnect(short mask) {
	struct swaylock_state state = {
		.auth_state = AUTH_STATE_VALIDATING,
		.run_display = true,
	};
	reads = removals = redraws = 0;
	indicator_watch_prompts(&state);
	assert(receive_event && event_data == &state);
	dispatching = true;
	receive_event(prompt_fd(), POLLIN, event_data);
	dispatching = false;
	indicator_after_poll(&state);
	assert(reads == 1 && redraws == 1 && !removals);

	// Simulate a successful reply followed by a hangup in the same poll.
	state.run_display = false;
	dispatching = true;
	receive_event(prompt_fd(), mask, event_data);
	dispatching = false;
	assert(reads == 2 && redraws == 1 && !removals);
	indicator_after_poll(&state);
	indicator_after_poll(&state);
	assert(removals == 1 && !state.run_display);
}

static void scaled_text(void) {
	cairo_surface_t *image = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
	cairo_t *cr = cairo_create(image);
	cairo_select_font_face(cr, "monospace", CAIRO_FONT_SLANT_NORMAL,
		CAIRO_FONT_WEIGHT_NORMAL);
	struct swaylock_state state = { .args = { .radius = 66, .font_size = 16 } };
	struct swaylock_surface output = { .state = &state };
	for (int scale = 1; scale <= 3; ++scale) {
		output.scale = scale;
		cairo_matrix_t font;
		indicator_set_font_size(cr, &output, "Wrong");
		cairo_get_font_matrix(cr, &font);
		assert(font.yy == 16 * scale);
		indicator_set_font_size(cr, &output, "Verificando");
		cairo_text_extents_t bounds;
		cairo_text_extents(cr, "Verificando", &bounds);
		assert(bounds.width > 0 && bounds.width < 120 * scale);
		indicator_set_font_size(cr, &output, NULL);
		cairo_get_font_matrix(cr, &font);
		assert(font.yy == 16 * scale);
		state.args.font_size = 28;
		indicator_set_font_size(cr, &output, "Verificando");
		cairo_text_extents(cr, "Verificando", &bounds);
		assert(bounds.width > 0 && bounds.width < 120 * scale);
		state.args.font_size = 16;
	}
	assert(cairo_status(cr) == CAIRO_STATUS_SUCCESS);
	cairo_destroy(cr);
	cairo_surface_destroy(image);
}

int main(void) {
	retry_before_timeout();
	disconnect(POLLIN | POLLHUP);
	disconnect(POLLERR);
	scaled_text();
	puts("Indicator retry, disconnect and display scale tests passed.");
}
