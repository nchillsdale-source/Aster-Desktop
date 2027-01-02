// SPDX-License-Identifier: MIT
// Exercise the real decision and conversation handlers with in-memory
// messages. The linker discards both entry points and all system access.
#define main unused_locker_main
#include "main.c"
#undef main
#include "pam.c"

static bool reply;
static unsigned wipes;

bool read_comm_reply(bool *result) {
	*result = reply;
	return true;
}

void render(struct swaylock_surface *value) {
	assert(false);
}

void schedule_auth_idle(struct swaylock_state *value) {
	assert(value == &state);
}

void clear_buffer(char *buf, size_t size) {
	memset(buf, 0, size);
	++wipes;
}

static void decision(void) {
	state.surfaces.prev = state.surfaces.next = &state.surfaces;
	assert(!may_unlock());
	state.locked = true;
	// An interrupted event loop is never an authorization decision.
	assert(!state.run_display && !may_unlock());
	state.run_display = true;
	state.auth_state = AUTH_STATE_VALIDATING;
	comm_in(-1, POLLIN, NULL);
	assert(!may_unlock() && state.run_display && state.failed_attempts == 1);
	state.auth_state = AUTH_STATE_VALIDATING;
	reply = true;
	comm_in(-1, POLLIN, NULL);
	assert(may_unlock() && !state.run_display);
	state.locked = false;
	assert(!may_unlock());
}

static void conversation(void) {
	struct conv_state input = { .password = "fixture" };
	const struct pam_message info = { PAM_TEXT_INFO, "status" };
	const struct pam_message ask = { PAM_PROMPT_ECHO_OFF, "input" };
	const struct pam_message other = { -1, "unknown" };
	const struct pam_message *messages[] = { &info, &ask, &ask };
	struct pam_response *answers = NULL;
	assert(handle_conversation(0, messages, &answers, &input) != PAM_SUCCESS);
	assert(handle_conversation(3, messages, &answers, &input) != PAM_SUCCESS);
	assert(!answers && wipes == 1 && !input.password);
	messages[0] = &other;
	assert(handle_conversation(1, messages, &answers, &input) != PAM_SUCCESS);
	assert(!answers);
	messages[0] = &info;
	input.password = "fixture";
	assert(handle_conversation(2, messages, &answers, &input) == PAM_SUCCESS);
	assert(answers && !answers[0].resp && !input.password);
	assert(strcmp(answers[1].resp, "fixture") == 0);
	clear_buffer(answers[1].resp, strlen(answers[1].resp));
	free(answers[1].resp);
	free(answers);
}

int main(void) {
	decision();
	conversation();
	puts("Lock authorization and conversation ownership checks passed.");
	return 0;
}
