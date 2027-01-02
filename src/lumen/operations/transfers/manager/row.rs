use super::super::Action;
use super::{button, icon, queue, text, Job, State};
use crate::{locale::tr, lumen::model::display, ui};
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc, sync::atomic::Ordering::Relaxed};

pub(super) struct Row {
    pub widget: gtk::Box,
    pub job: Rc<Job>,
    status: gtk::Label,
    detail: gtk::Label,
    progress: gtk::ProgressBar,
    chart: gtk::DrawingArea,
    locations: gtk::Expander,
    last_payload: Cell<u64>,
    pause: gtk::Button,
    stop: gtk::Button,
    up: gtk::Button,
    down: gtk::Button,
}

fn location(parent: &gtk::Box, caption: &str, path: &std::path::Path) {
    parent.add(&ui::paragraph(tr(caption), "transfer-detail"));
    let value = ui::paragraph(&display(path), "transfer-path");
    value.set_selectable(true);
    parent.add(&value);
}

impl Row {
    pub fn new(job: &Rc<Job>) -> Self {
        let widget = ui::vbox(8);
        widget.style_context().add_class("transfer-card");
        let title = job.request.name();
        widget.add(&ui::paragraph(&title, "transfer-name"));
        let status = ui::paragraph("", "transfer-state");
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        widget.add(&status);
        let progress = gtk::ProgressBar::new();
        progress.set_widget_name("lumen-transfer-progress");
        ui::accessible_name(&progress, &format!("{} · {title}", tr("Transferred")));
        widget.add(&progress);
        let detail = ui::paragraph("", "transfer-detail");
        widget.add(&detail);
        let chart = chart(job);
        widget.add(&chart);

        let locations = gtk::Expander::new(Some(tr("Locations")));
        locations.set_widget_name("lumen-transfer-locations");
        ui::accessible_name(&locations, &format!("{} · {title}", tr("Locations")));
        let paths = ui::vbox(6);
        paths.set_border_width(8);
        let incoming = if job.request.count > 1 {
            "First source"
        } else {
            "Source"
        };
        let target = if job.request.count > 1 {
            "Destination folder"
        } else {
            "Requested destination"
        };
        location(&paths, incoming, &job.request.source);
        location(
            &paths,
            target,
            if job.request.count > 1 {
                job.request.target.parent().unwrap_or(&job.request.target)
            } else {
                &job.request.target
            },
        );
        locations.add(&paths);
        widget.add(&locations);

        let actions = ui::hbox(6);
        let pause = button("lumen-transfer-pause", "Pause");
        pause.connect_clicked(glib::clone!(@weak job=>move |_|{
            if job.state.get()==State::Waiting{
                if let Some(dialog)=job.prompt(){dialog.present();}
            }else{job.toggle();}
        }));
        let stop = icon(
            "lumen-transfer-cancel",
            "process-stop-symbolic",
            "Cancel transfer",
        );
        let up = icon(
            "lumen-transfer-up",
            "go-up-symbolic",
            "Move earlier in queue",
        );
        let down = icon(
            "lumen-transfer-down",
            "go-down-symbolic",
            "Move later in queue",
        );
        for (control, label) in [
            (&up, "Move earlier in queue"),
            (&down, "Move later in queue"),
            (&stop, "Cancel transfer"),
        ] {
            ui::accessible_name(control, &format!("{} · {title}", tr(label)));
        }
        stop.connect_clicked(glib::clone!(@weak job=>move |_|job.cancel()));
        up.connect_clicked(glib::clone!(@weak job=>move |_|queue().reorder(&job,true)));
        down.connect_clicked(glib::clone!(@weak job=>move |_|queue().reorder(&job,false)));
        actions.pack_start(&pause, true, true, 0);
        actions.add(&up);
        actions.add(&down);
        actions.add(&stop);
        widget.add(&actions);
        Self {
            widget,
            job: job.clone(),
            status,
            detail,
            progress,
            chart,
            locations,
            last_payload: Cell::default(),
            pause,
            stop,
            up,
            down,
        }
    }

    pub fn focus(&self) {
        if self.pause.is_sensitive() {
            self.pause.grab_focus();
        } else {
            self.locations.grab_focus();
        }
    }

    pub fn update_progress(&self) {
        let job = &self.job;
        // A worker can finish an in-flight block just after it was parked.
        // Publish those bytes exactly once without redrawing idle graphs.
        if !matches!(job.state.get(), State::Queued | State::Paused)
            || job.bytes.load(Relaxed) != self.last_payload.get()
        {
            self.update();
        }
    }

    pub fn update(&self) {
        let job = &self.job;
        let state = job.state.get();
        let verifying = job.flow.checking.load(Relaxed);
        let retiring = job.flow.retiring.load(Relaxed);
        let phase = match state {
            _ if retiring => "Finishing move",
            State::Waiting if job.prompt().is_none() => "Waiting for another review",
            State::Queued => "Queued",
            State::Waiting => "Needs review",
            State::Stopping => "Stopping…",
            State::Paused => "Paused",
            State::Running if verifying => "Verifying",
            State::Running if job.request.action == Action::Move => "Moving",
            State::Running => "Copying",
        };
        let mut status = tr(phase).to_owned();
        if job.request.count > 1 {
            status.push_str(&format!(
                "  ·  {} / {}",
                job.current.get(),
                job.request.count
            ));
        }
        if job.flow.unrecorded.load(Relaxed) {
            status.push_str("  ·  ");
            status.push_str(tr("Resume unavailable on this drive"));
        }
        text(&self.status, &status);
        let payload = job.bytes.load(Relaxed);
        self.last_payload.set(payload);
        let known = job.total().filter(|n| *n > 0);
        self.progress.set_visible(known.is_some());
        let mut stats = Vec::new();
        if let Some(total) = known {
            let fraction = payload as f64 / total as f64;
            if self.progress.fraction() != fraction {
                self.progress.set_fraction(fraction);
            }
            stats.push(format!(
                "{:.0}%  ·  {} / {}",
                fraction * 100.,
                glib::format_size(payload),
                glib::format_size(total)
            ));
        } else if payload > 0 {
            stats.push(glib::format_size(payload).to_string());
        }
        let speed = job.speed.borrow();
        if state == State::Running {
            if verifying {
                stats.push(format!(
                    "{} {}",
                    tr("Verified"),
                    glib::format_size(job.flow.checked.load(Relaxed))
                ));
            } else {
                if speed.rate > 0. {
                    stats.push(format!("{}/s", glib::format_size(speed.rate as u64)));
                    if let Some(eta) =
                        known.and_then(|total| speed.eta(total.saturating_sub(payload)))
                    {
                        stats.push(format!("{} {eta}", tr("Remaining")));
                    }
                }
                if !speed.hint().is_empty() {
                    stats.push(speed.hint().to_owned());
                }
            }
        }
        if job.flow.verify != queue().prefs.get().verify {
            stats.push(
                tr(if job.flow.verify {
                    "Verification on"
                } else {
                    "Verification off"
                })
                .to_owned(),
            );
        }
        text(&self.detail, &stats.join("  ·  "));
        self.detail.set_visible(!stats.is_empty());
        let charting = !speed.recent.is_empty();
        self.chart.set_visible(charting);
        if charting {
            let peak = speed.recent.iter().copied().fold(0., f64::max);
            let title = format!("{} {}/s", tr("Peak speed"), glib::format_size(peak as u64));
            if self.chart.tooltip_text().as_deref() != Some(title.as_str()) {
                self.chart.set_tooltip_text(Some(&title));
                if let Some(info) = self.chart.accessible() {
                    info.set_description(&title);
                }
            }
            self.chart.queue_draw();
        }
        let pause = tr(match state {
            State::Paused => "Resume",
            State::Waiting => "Review…",
            _ => "Pause",
        });
        if self.pause.label().as_deref() != Some(pause) || self.pause.tooltip_text().is_none() {
            self.pause.set_label(pause);
            super::wrap_button(&self.pause);
            let action = format!("{pause} · {}", job.request.name());
            ui::accessible_name(&self.pause, &action);
            self.pause.set_tooltip_text(Some(&action));
        }
        let had_focus = [&self.pause, &self.up, &self.down, &self.stop]
            .into_iter()
            .find(|b| b.is_focus());
        self.pause.set_sensitive(
            !retiring
                && state != State::Stopping
                && (state != State::Waiting || job.prompt().is_some()),
        );
        self.stop.set_sensitive(state != State::Stopping);
        let can_move = matches!(state, State::Queued | State::Paused);
        let queue = queue();
        for (button, up) in [(&self.up, true), (&self.down, false)] {
            button.set_visible(can_move);
            button.set_sensitive(can_move && queue.neighbor(job, up).is_some());
        }
        if had_focus.is_some_and(|button| !button.is_visible() || !button.is_sensitive()) {
            self.focus();
        }
    }
}

fn chart(job: &Rc<Job>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_height_request(52);
    area.style_context().add_class("transfer-speed");
    if let Some(info) = area.accessible() {
        info.set_role(gtk::atk::Role::Image);
        info.set_name(tr("Transfer speed over the last 45 seconds"));
    }
    area.connect_draw(
        glib::clone!(@weak job=>@default-return glib::Propagation::Proceed,move |area,cr|{
            let speed=job.speed.borrow();
            let series=&speed.recent;
            let peak=series.iter().copied().fold(1.,f64::max);
            let width=f64::from(area.allocated_width()).max(1.);
            let height=f64::from(area.allocated_height()).max(1.);
            cr.set_source_rgba(0.75,0.81,0.93,0.20);
            cr.set_line_width(1.);
            for n in 1..=3{
                let y=(height/4.*f64::from(n)).floor()+0.5;
                cr.move_to(0.,y);cr.line_to(width,y);
            }
            let _=cr.stroke();
            let span=series.len().saturating_sub(1);
            let spacing=(width-6.)/span.max(8) as f64;
            let start=3.;
            let right=start+spacing*span as f64;
            cr.set_line_width(2.5);
            cr.set_source_rgb(1.,0.72,0.55);
            let mut end=0.;
            for (i,sample) in series.iter().enumerate(){
                end=height-4.-sample/peak*(height-8.);
                cr.line_to(start+i as f64*spacing,end);
            }
            let _=cr.stroke_preserve();
            cr.line_to(right,height);cr.line_to(start,height);cr.close_path();
            cr.set_source_rgba(1.,0.72,0.55,0.15);
            let _=cr.fill();
            cr.arc(right,end,3.,0.,std::f64::consts::TAU);
            cr.set_source_rgb(1.,0.72,0.55);
            let _=cr.fill();
            glib::Propagation::Proceed
        }),
    );
    area
}
