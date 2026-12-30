// SPDX-License-Identifier: MIT
#pragma once

#include <cairo/cairo.h>
#include <stdbool.h>

// Only these three public display states ever cross the prompt channel.
enum prompt { PROMPT_NONE, PROMPT_TOUCH, PROMPT_SWIPE };
enum prompt prompt_match(const char *message);

void prompt_open(void);
void prompt_child(void);
void prompt_parent(void);
void prompt_send(enum prompt hint);
void prompt_error(const char *message);
bool prompt_spanish(void);
int prompt_fd(void);
void prompt_receive(void);
bool prompt_visible(void);
void prompt_draw(cairo_t *cr, double x, double y, double radius);

// Display-loop integration, separate from the one-way pipe and PAM child.
struct swaylock_state;
struct swaylock_surface;
void indicator_watch_prompts(struct swaylock_state *state);
void indicator_after_poll(struct swaylock_state *state);
void indicator_set_font_size(cairo_t *cr, const struct swaylock_surface *surface,
		const char *text);
