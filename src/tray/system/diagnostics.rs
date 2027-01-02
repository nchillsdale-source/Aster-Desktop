//! On-demand checks for slow frames, shell pauses and high resource use.
pub(crate) mod evidence;
mod model;
mod record;
#[cfg(test)]
mod tests;

use super::{size, tr, ui};
use gtk::prelude::*;
use model::{Peak, Report, SECONDS};
use record::{shared, State};
use std::rc::Rc;

struct Page {
    run: gtk::Button,
    clear: gtk::Button,
    explain: Option<gtk::Button>,
    progress: gtk::ProgressBar,
    status: gtk::Label,
    results: gtk::Box,
}

pub(super) fn panel(shell: Option<&Rc<crate::shell::Shell>>) -> gtk::Widget {
    let body = ui::vbox(12);
    body.style_context().add_class("system-page");
    body.set_margin_end(6);
    body.set_widget_name("system-diagnostics");
    let heading = ui::hbox(8);
    let label = ui::paragraph(tr("Performance check"), "system-title");
    heading.pack_start(&label, true, true, 0);
    let clear = ui::button(tr("Clear"), "system-action");
    clear.set_widget_name("diagnostics-clear");
    clear.set_no_show_all(true);
    ui::accessible_name(&clear, tr("Clear performance results"));
    heading.add(&clear);
    let run = ui::button(tr("Start check"), "system-action");
    run.set_widget_name("diagnostics-run");
    heading.add(&run);
    body.add(&heading);

    let status = ui::paragraph("", "caption");
    status.set_widget_name("diagnostics-status");
    body.add(&status);
    let progress = gtk::ProgressBar::new();
    progress.set_no_show_all(true);
    ui::accessible_name(&progress, tr("Performance check"));
    body.add(&progress);
    let results = ui::vbox(11);
    results.set_widget_name("diagnostics-results");
    body.add(&results);
    let explain = shell.map(|shell| {
        let button = ui::button(tr("Explain Results"), "secondary");
        button.set_no_show_all(true);
        button.set_widget_name("diagnostics-explain");
        button.set_halign(gtk::Align::Start);
        button.set_tooltip_text(Some(tr("Review this performance check with Assistant")));
        let owner = Rc::downgrade(shell);
        button.connect_clicked(move |b| {
            if let Some(shell) = owner.upgrade().filter(|s| s.sensitive_action(b)) {
                if let Some(text) = evidence::performance_report() {
                    if let Err(error) = shell.review_evidence(text) {
                        shell.message(error);
                    }
                }
            }
        });
        body.add(&button);
        button
    });
    let page = Rc::new(Page {
        explain,
        run,
        clear,
        progress,
        status,
        results,
    });
    page.run.connect_clicked(|b| {
        if b.is_mapped() {
            shared().toggle();
        }
    });
    page.clear
        .connect_clicked(glib::clone!(@weak page => move |button| {
            if button.is_mapped() {
                page.run.grab_focus();
                shared().clear();
            }
        }));
    let scroll = ui::scroll(&body);
    scroll.set_widget_name("diagnostics-scroll");
    scroll.connect_map(glib::clone!(@strong page => move |_| shared().watch(&page, true)));
    scroll.connect_unmap(move |_| shared().watch(&page, false));
    scroll.upcast()
}

impl Page {
    fn progress(&self, elapsed: usize) {
        let elapsed = elapsed.min(SECONDS);
        self.progress.set_fraction(elapsed as f64 / SECONDS as f64);
        self.status.set_text(
            &tr("Checking… {n} s left. Switch to the app that feels slow.")
                .replace("{n}", &(SECONDS - elapsed).to_string()),
        );
    }

    fn update(&self, state: &State) {
        self.clear.set_visible(matches!(state, State::Done(_)));
        if let Some(explain) = &self.explain {
            explain.set_visible(matches!(state, State::Done(_)));
        }
        self.progress
            .set_visible(matches!(state, State::Running { .. }));
        for child in self.results.children() {
            self.results.remove(&child);
        }
        self.run.set_label(tr(match state {
            State::Ready => "Start check",
            State::Running { .. } => "Cancel",
            State::Interrupted | State::Done(_) => "Run again",
        }));
        match state {
            State::Ready => {
                self.status.set_text(tr("Start a 10-second check, then repeat the action that feels slow. You can close this panel and return for the results."));
                let hints = block(&self.results, "What this checks");
                for text in [
                    "Frame draws that take longer than one refresh cycle",
                    "Delays of 50 ms or more in the Aster interface",
                    "Your busiest processes and their memory use",
                ] {
                    hints.add(&ui::paragraph(tr(text), "system-key"));
                }
                self.results.add(&ui::paragraph(tr("Only the latest result stays in memory. Clear it here or sign out to remove it."), "caption"));
            }
            State::Running { elapsed, .. } => self.progress(*elapsed),
            State::Interrupted => self.status.set_text(tr(
                "Check interrupted. Start again when the desktop is active.",
            )),
            State::Done(report) => self.show_report(report),
        }
        self.results.show_all();
    }

    fn show_report(&self, r: &Report) {
        let summary = if r.frames.over_budget > 0 && r.delays.count > 0 {
            "Slow frame draws and interface delays detected."
        } else if r.frames.over_budget > 0 {
            "Some frames took longer to draw than one refresh cycle."
        } else if r.delays.count > 0 {
            "The Aster interface paused during this check."
        } else if r.intervals < SECONDS || r.frames.frames == 0 {
            "No interface delays detected. Frame data is incomplete."
        } else {
            "No slow draws or interface delays detected in 10 seconds."
        };
        self.status.set_text(tr(summary));
        let timing = block(&self.results, "Responsiveness");
        let d = &r.delays;
        timing.add(&ui::paragraph(
            &tr("Interface delays ≥ 50 ms · {n}  /  Longest delay · {ms} ms")
                .replace("{n}", &d.count.to_string())
                .replace("{ms}", &d.worst_ms.to_string()),
            "system-key",
        ));
        let f = &r.frames;
        if f.frames > 0 {
            timing.add(&ui::paragraph(
                &tr("Slow draws · {slow} of {all}  /  Longest draw · {ms} ms")
                    .replace("{slow}", &f.over_budget.to_string())
                    .replace("{all}", &f.frames.to_string())
                    .replace("{ms}", &format!("{:.1}", f.longest_us as f64 / 1000.)),
                "system-key",
            ));
            timing.add(&ui::paragraph(
                &tr("Adaptive Sync active on {n} sampled frames.")
                    .replace("{n}", &f.adaptive.to_string()),
                "caption",
            ));
        }
        let coverage = match (r.intervals, f.frames) {
            (0, _) => Some("Frame timings require an Aster login with display timing support."),
            (_, 0) => Some("No presented frames were sampled. Try again while moving a window."),
            (SECONDS, _) => None,
            _ => Some("Some frame samples were unavailable."),
        };
        if let Some(text) = coverage {
            timing.add(&ui::paragraph(tr(text), "caption"));
        }
        if let Some((tick, top)) = r.overlap() {
            let context = tr("At {start}–{end} s, {app} led CPU use at {cpu}%. This overlap alone cannot identify the cause.")
                .replace("{start}", &tick.to_string()).replace("{end}", &(tick+1).to_string())
                .replace("{cpu}", &top.value.to_string()).replace("{app}", &top.name);
            timing.add(&ui::paragraph(&context, "caption"));
        }
        if r.process_reads > 0 {
            ranking(&self.results, &r.cpu, true);
            ranking(&self.results, &r.memory, false);
            self.results.add(&ui::paragraph(tr("One core is 100% CPU. Resident memory can include shared pages. Open Tasks to inspect a process by PID."), "caption"));
        }
        if r.limited || r.process_reads < SECONDS + 1 {
            self.results.add(&ui::paragraph(
                tr("Some process readings were unavailable."),
                "caption",
            ));
        }
    }
}

fn block(parent: &gtk::Box, heading: &str) -> gtk::Box {
    let pane = ui::vbox(6);
    pane.style_context().add_class("system-block");
    pane.add(&ui::paragraph(tr(heading), "system-title"));
    parent.add(&pane);
    pane
}

fn ranking(parent: &gtk::Box, items: &[Peak], cpu: bool) {
    let rows = block(
        parent,
        if cpu {
            "Peak CPU by process"
        } else {
            "Peak resident memory"
        },
    );
    if items.is_empty() {
        rows.add(&ui::paragraph(tr("No measurable activity."), "caption"));
    }
    for item in items {
        let row = ui::hbox(8);
        let name = ui::short(
            &format!("{}  ·  PID {}", item.name, item.pid),
            "system-key",
            28,
        );
        row.pack_start(&name, true, true, 0);
        let text = if cpu {
            format!("{}%", item.value)
        } else {
            size(item.value)
        };
        row.add(&ui::label(&text, "system-cpu"));
        rows.add(&row);
    }
}
