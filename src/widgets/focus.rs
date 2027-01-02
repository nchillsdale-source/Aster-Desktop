//! A focus interval always stops at the boundary. The next interval
//! starts on request, so a sleeping laptop never "finishes" a series of
//! unattended breaks. Only actions and completion change the profile.
use super::{model::Card, Binding, Workspace};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
    time::Duration,
};

const MINUTE: u64 = 60_000;
const MAX_MINUTES: u8 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Durations {
    focus: u8,
    rest: u8,
}

impl Default for Durations {
    fn default() -> Self {
        Self { focus: 25, rest: 5 }
    }
}

impl Durations {
    fn interval(self, rest: bool) -> u64 {
        let minutes = if rest { self.rest } else { self.focus };
        u64::from(minutes.clamp(1, MAX_MINUTES)) * MINUTE
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Ready,
    Running {
        deadline: u64,
        total: u64,
    },
    Paused {
        remaining: u64,
        total: u64,
    },
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Session {
    rest: bool,
    mode: Mode,
}

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Reset,
    Next,
}

fn now_ms() -> u64 {
    glib::real_time().max(0) as u64 / 1000
}

impl Session {
    // Keep the length captured at Start, even if the user edits the
    // duration while the timer is paused. Reset picks up the new length.
    fn timing(self, durations: Durations, now: u64) -> (u64, u64) {
        let (remaining, total) = match self.mode {
            Mode::Ready => (durations.interval(self.rest), durations.interval(self.rest)),
            Mode::Running { deadline, total } => (deadline.saturating_sub(now), total),
            Mode::Paused { remaining, total } => (remaining, total),
        };
        let total = total.clamp(1, u64::from(MAX_MINUTES) * MINUTE);
        (remaining.min(total), total)
    }

    fn finished(&mut self, now: u64) -> bool {
        if matches!(self.mode, Mode::Running {deadline, ..} if deadline <= now) {
            self.rest = !self.rest;
            self.mode = Mode::Ready;
            return true;
        }
        false
    }

    fn act(&mut self, action: Action, durations: Durations, now: u64) {
        let (remaining, total) = self.timing(durations, now);
        self.mode = match action {
            Action::Reset => Mode::Ready,
            Action::Next => {
                self.rest = !self.rest;
                Mode::Ready
            }
            Action::Toggle => match self.mode {
                Mode::Running { .. } => Mode::Paused { remaining, total },
                _ => Mode::Running {
                    deadline: now.saturating_add(remaining),
                    total,
                },
            },
        };
    }

    fn toggle(self) -> &'static str {
        match self.mode {
            Mode::Ready => tr("Start"),
            Mode::Running { .. } => tr("Pause"),
            Mode::Paused { .. } => tr("Resume"),
        }
    }
}

pub(super) struct Timer {
    phase: gtk::Label,
    time: gtk::Label,
    dial: gtk::DrawingArea,
    fraction: Rc<Cell<f64>>,
    toggle: gtk::Button,
    reset: gtk::Button,
    next: gtk::Button,
}

impl Timer {
    /// Paint only the visible time. The deadline, not the number of GTK
    /// callbacks, determines elapsed time on resume or project switch.
    fn paint(&self, card: &Card, now: u64) -> Option<u64> {
        let session = card.timer;
        let (remaining, total) = session.timing(card.recipe.durations, now);
        let seconds = remaining.div_ceil(1000);
        let value = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        let phase = if session.rest {
            tr("Break")
        } else {
            tr("Focus")
        };
        if self.phase.text() != phase {
            self.phase.set_text(phase);
            let hint = if session.rest {
                tr("Switch to Focus")
            } else {
                tr("Switch to Break")
            };
            self.next.set_tooltip_text(Some(hint));
            ui::accessible_name(&self.next, hint);
        }
        if self.time.text() != value {
            self.time.set_text(&value);
        }
        if self.toggle.label().as_deref() != Some(session.toggle()) {
            self.toggle.set_label(session.toggle());
            self.reset.set_sensitive(session.mode != Mode::Ready);
        }
        let fraction = remaining as f64 / total as f64;
        if self.fraction.replace(fraction) != fraction {
            self.dial.queue_draw();
        }
        // Align updates with the next visible second rather than starting
        // another repeating source for every timer added to the board.
        matches!(session.mode, Mode::Running { .. })
            .then(|| (remaining.saturating_sub(1) % 1000) + 1)
    }
}

impl Workspace {
    /// One active source for the entire visible workspace, none while
    /// covered, unmapped, idle or paused. No system readings are sampled.
    pub(super) fn sync_timers(self: &Rc<Self>) {
        if let Some(source) = self.countdown.take() {
            source.remove();
        }
        if self.wall.covered.get() || !self.canvas.is_mapped() {
            return;
        }
        let now = now_ms();
        let mut delay = None::<u64>;
        let mut complete = None;
        for (card, view) in self
            .desktop
            .borrow_mut()
            .widgets
            .iter_mut()
            .zip(self.views.borrow().iter())
        {
            let Some(timer) = &view.timer else { continue };
            if card.timer.finished(now) {
                complete = Some(if card.timer.rest {
                    tr("Focus complete. Start a break when you're ready.")
                } else {
                    tr("Break complete. Ready to focus?")
                });
            }
            if let Some(ms) = timer.paint(card, now) {
                delay = Some(delay.map_or(ms, |other| other.min(ms)));
            }
        }
        if let Some(text) = complete {
            self.defer_save();
            (self.report)(text);
        }
        if let Some(delay) = delay {
            let source = glib::timeout_add_local_once(
                Duration::from_millis(delay.max(16)),
                glib::clone!(@weak self as board => move || {
                    board.countdown.take();
                    board.sync_timers();
                }),
            );
            self.countdown.set(Some(source));
        }
    }
}

pub(super) fn build(outer: &gtk::Box, card: &Card, binding: Binding) -> Timer {
    let row = ui::hbox(14);
    row.set_halign(gtk::Align::Center);
    row.set_valign(gtk::Align::Center);
    let fraction = Rc::new(Cell::new(1.));
    let dial = gtk::DrawingArea::new();
    dial.set_size_request(52, 52);
    dial.style_context().add_class("tint");
    dial.connect_draw(glib::clone!(@strong fraction => move |area,cr| {
        let x=f64::from(area.allocated_width())/2.;
        let y=f64::from(area.allocated_height())/2.;
        let r=x.min(y)-4.;
        let color=area.style_context().color(gtk::StateFlags::NORMAL);
        cr.set_line_width(5.);
        cr.set_line_cap(cairo::LineCap::Round);
        for (alpha, progress) in [(0.16, 1.), (1., fraction.get())] {
            cr.set_source_rgba(color.red(),color.green(),color.blue(),alpha);
            cr.arc(x,y,r,-FRAC_PI_2, TAU * progress - FRAC_PI_2);
            let _ = cr.stroke();
        }
        glib::Propagation::Stop
    }));
    row.add(&dial);
    let display = ui::vbox(0);
    let phase = ui::label("", "widget-summary");
    phase.set_widget_name("widget-focus-phase");
    let time = ui::label("", "widget-countdown");
    time.set_widget_name("widget-focus-time");
    if let Some(info) = time.accessible() {
        info.set_role(gtk::atk::Role::Timer);
    }
    display.add(&phase);
    display.add(&time);
    row.add(&display);
    outer.pack_start(&row, true, true, 0);

    let actions = ui::hbox(5);
    let toggle = ui::button("", "primary");
    toggle.set_widget_name("widget-focus-toggle");
    toggle.set_height_request(44);
    actions.pack_start(&toggle, true, true, 0);
    let reset = ui::icon_button("view-refresh-symbolic", tr("Reset"));
    reset.set_widget_name("widget-focus-reset");
    reset.set_size_request(44, 44);
    actions.add(&reset);
    let next = ui::icon_button("media-skip-forward-symbolic", tr("Switch to Break"));
    next.set_widget_name("widget-focus-next");
    next.set_size_request(44, 44);
    actions.add(&next);
    outer.add(&actions);
    for (control, action) in [
        (&toggle, Action::Toggle),
        (&reset, Action::Reset),
        (&next, Action::Next),
    ] {
        let binding = binding.clone();
        control.connect_clicked(move |button| {
            if !button.is_mapped() || !button.is_sensitive() || !binding.current() {
                return;
            }
            let Some(board) = binding.workspace.upgrade() else {
                return;
            };
            let now = now_ms();
            // Expiry wins a race with a queued Pause. Do not start the
            // next period until the new Start button has actually appeared.
            binding.update(|card| {
                if !matches!(card.timer.mode, Mode::Running {deadline,..} if deadline <= now) {
                    card.timer.act(action, card.recipe.durations, now);
                }
            });
            board.sync_timers();
        });
    }
    let timer = Timer {
        phase,
        time,
        dial,
        fraction,
        toggle,
        reset,
        next,
    };
    timer.paint(card, now_ms());
    timer
}

pub(super) struct Fields {
    focus: gtk::SpinButton,
    rest: gtk::SpinButton,
}

pub(super) fn fields(parent: &gtk::Box, durations: Durations) -> Fields {
    let field = |label: &str, id: &str, minutes: u8| {
        let row = ui::hbox(8);
        let control = gtk::SpinButton::with_range(1., f64::from(MAX_MINUTES), 1.);
        control.set_widget_name(id);
        control.set_numeric(true);
        control.set_alignment(0.5);
        control.set_value(f64::from(minutes.clamp(1, MAX_MINUTES)));
        control.set_width_chars(3);
        ui::accessible_name(&control, label);
        row.pack_start(&ui::paragraph(label, "widget-title"), true, true, 0);
        row.add(&control);
        parent.add(&row);
        control
    };
    let result = Fields {
        focus: field(tr("Focus Minutes"), "widget-focus-minutes", durations.focus),
        rest: field(tr("Break Minutes"), "widget-break-minutes", durations.rest),
    };
    parent.add(&ui::paragraph(
        tr("Choose 1 to 99 minutes. Changes apply after a reset or when the next interval starts."),
        "pref-help",
    ));
    result
}

impl Fields {
    pub(super) fn read(&self) -> Durations {
        self.focus.update();
        self.rest.update();
        Durations {
            focus: self.focus.value_as_int() as u8,
            rest: self.rest.value_as_int() as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_round_trips_with_exact_remaining_time_and_waits_between_phases() {
        let durations = Durations::default();
        let mut timer = Session::default();
        assert_eq!(timer.timing(durations, 100), (25 * MINUTE, 25 * MINUTE));
        timer.act(Action::Toggle, durations, 100);
        let bytes = serde_json::to_vec(&timer).unwrap();
        let mut timer: Session = serde_json::from_slice(&bytes).unwrap();
        let deadline = 100 + 25 * MINUTE;
        assert!(!timer.finished(deadline - 1));
        assert_eq!(timer.timing(durations, deadline - 1).0, 1);
        assert!(timer.finished(deadline));
        assert_eq!(timer.mode, Mode::Ready);
        assert!(timer.rest);
        assert!(!timer.finished(deadline + 10 * MINUTE));
        assert_eq!(
            timer.timing(durations, deadline + 10 * MINUTE).0,
            5 * MINUTE
        );
        timer.act(Action::Toggle, durations, deadline);
        assert!(timer.finished(deadline + 9 * MINUTE));
        assert!(!timer.rest);
        timer.act(Action::Next, durations, deadline + 9 * MINUTE);
        assert!(timer.rest);
    }

    #[test]
    fn pause_keeps_fractional_seconds_and_new_settings_wait_for_reset() {
        let mut timer = Session::default();
        let before = Durations::default();
        let after = Durations { focus: 1, rest: 2 };
        timer.act(Action::Toggle, before, 0);
        timer.act(Action::Toggle, before, 502);
        let held = 25 * MINUTE - 502;
        assert_eq!(timer.timing(after, 100 * MINUTE), (held, 25 * MINUTE));
        let now = 1000 * MINUTE;
        timer.act(Action::Toggle, after, now);
        assert!(!timer.finished(now + held - 1));
        timer.act(Action::Reset, after, now + held - 1);
        assert_eq!(timer.timing(after, now + held).0, MINUTE);
        assert_eq!(
            Durations {
                focus: 0,
                rest: 255
            }
            .interval(false),
            MINUTE
        );
        assert_eq!(
            Durations {
                focus: 0,
                rest: 255
            }
            .interval(true),
            u64::from(MAX_MINUTES) * MINUTE
        );
    }
}
