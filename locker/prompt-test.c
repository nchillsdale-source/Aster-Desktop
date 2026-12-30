// SPDX-License-Identifier: MIT
// Headless presentation test. No PAM, display, D-Bus, scanner or credentials.
#define _POSIX_C_SOURCE 200809L
#include "prompt.h"
#include <assert.h>
#include <fcntl.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/select.h>
#include <sys/wait.h>
#include <unistd.h>

static void frame(cairo_t *cr, int x, int y, const char *language) {
	assert(setenv("ASTER_LOCK_LANG", language, 1) == 0);
	cairo_arc(cr, x, y, 66, 0, 2 * acos(-1));
	cairo_set_source_rgb(cr, 0.114, 0.129, 0.169);
	cairo_fill_preserve(cr);
	cairo_set_line_width(cr, 5);
	cairo_set_source_rgb(cr, 1.0, 0.718, 0.557);
	cairo_stroke(cr);
	cairo_set_source_rgb(cr, 0.957, 0.961, 0.984);
	prompt_draw(cr, x, y, 66);
	assert(cairo_status(cr) == CAIRO_STATUS_SUCCESS);
}

int main(int argc, char **argv) {
	assert(!prompt_visible());
	assert(prompt_match(NULL) == PROMPT_NONE);
	assert(prompt_match("Verification timed out") == PROMPT_NONE);
	assert(prompt_match("Failed to match fingerprint") == PROMPT_NONE);
	assert(prompt_match("Password:") == PROMPT_NONE);
	assert(prompt_match("Place your finger on ") == PROMPT_NONE);
	assert(prompt_match("Place your token on the fingerprint reader") == PROMPT_NONE);
	assert(prompt_match("Place your finger on the reader\nPassword:") == PROMPT_NONE);
	assert(prompt_match("Place your finger on the fingerprint reader") == PROMPT_TOUCH);
	assert(prompt_match("Place your left thumb on Reader 1") == PROMPT_TOUCH);
	assert(prompt_match("Swipe your right little finger across Reader 2") == PROMPT_SWIPE);
	assert(prompt_match("Swipe your finger across the fingerprint reader") == PROMPT_SWIPE);

	prompt_open();
	assert(prompt_fd() >= 0);
	assert(fcntl(prompt_fd(), F_GETFD) & FD_CLOEXEC);
	assert(fcntl(prompt_fd(), F_GETFL) & O_NONBLOCK);
	int sync[2];
	assert(pipe(sync) == 0);
	pid_t child = fork();
	assert(child >= 0);
	if (child == 0) {
		prompt_child();
		assert(prompt_fd() == -1);
		close(sync[1]);
		char go;
		prompt_error("Swipe your finger again");
		assert(!prompt_visible());
		prompt_send(PROMPT_TOUCH);
		prompt_error("Place your finger on the reader again");
		assert(prompt_visible());
		assert(read(sync[0], &go, 1) == 1);
		prompt_send(PROMPT_SWIPE);
		prompt_error("Swipe was too short, try again");
		assert(prompt_visible());
		assert(read(sync[0], &go, 1) == 1);
		prompt_error("Failed to match fingerprint");
		assert(!prompt_visible());
		assert(read(sync[0], &go, 1) == 1);
		prompt_send(PROMPT_TOUCH);
		_exit(EXIT_SUCCESS);
	}

	prompt_parent();
	close(sync[0]);
	cairo_surface_t *surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 320, 320);
	cairo_t *cr = cairo_create(surface);
	for (int i = 0; i < 3; ++i) {
		fd_set ready;
		FD_ZERO(&ready);
		FD_SET(prompt_fd(), &ready);
		struct timeval timeout = { .tv_sec = 2 };
		assert(select(prompt_fd() + 1, &ready, NULL, NULL, &timeout) == 1);
		prompt_receive();
		assert(prompt_visible() == (i < 2));
		if (i < 2) {
			frame(cr, 80, 80 + i * 160, "en");
			frame(cr, 240, 80 + i * 160, "es");
		}
		assert(write(sync[1], ".", 1) == 1);
	}
	int status;
	assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
	prompt_receive(); // queued prompt followed by EOF must clear the hint
	assert(!prompt_visible());
	if (argc > 1) {
		assert(cairo_surface_write_to_png(surface, argv[1]) == CAIRO_STATUS_SUCCESS);
	}
	cairo_destroy(cr);
	cairo_surface_destroy(surface);
	printf("Fingerprint prompt and presentation tests passed.\n");
}
