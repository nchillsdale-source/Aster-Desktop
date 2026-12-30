//! The drawing is supplementary. GTK labels and the focusable plot expose
//! the selected reading, its actual timestamp, average, peak and units.
use super::{
    model::{Metric, Point, Series, Window},
    size, tr, ui,
};
use glib::{clone, Propagation};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::SystemTime,
};

pub(super) struct Chart {
    pub root: gtk::Box,
    pub metric: Metric,
    title: gtk::Label,
    current: gtk::Label,
    graph: gtk::Box,
    area: gtk::DrawingArea,
    upper: gtk::Label,
    lower: gtk::Label,
    times: gtk::Label,
    stats: gtk::Label,
    series: RefCell<Series>,
    interval: RefCell<String>,
    selected: Cell<Option<SystemTime>>,
}

fn clock(at: SystemTime) -> String {
    let stamp = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    glib::DateTime::from_unix_local(stamp.as_secs() as i64)
        .and_then(|date| date.format("%H:%M:%S"))
        .map_or_else(|_| "—".into(), |s| s.into())
}

impl Chart {
    pub fn new(metric: Metric) -> Rc<Self> {
        let root = ui::vbox(5);
        root.style_context().add_class("history-card");
        let heading = ui::hbox(6);
        let title = ui::paragraph("", "system-title");
        let current = ui::label("", "history-value");
        heading.pack_start(&title, true, true, 0);
        heading.add(&current);
        root.add(&heading);

        let graph = ui::vbox(3);
        let row = ui::hbox(5);
        let axis = ui::vbox(0);
        let upper = ui::label("", "caption");
        let lower = ui::label("", "caption");
        upper.set_xalign(1.);
        lower.set_xalign(1.);
        axis.pack_start(&upper, false, false, 0);
        axis.pack_end(&lower, false, false, 0);
        row.add(&axis);
        let area = gtk::DrawingArea::new();
        area.set_widget_name(match metric {
            Metric::Cpu => "history-cpu",
            Metric::Ram => "history-memory",
            Metric::CpuTemp => "history-cpu-temp",
            Metric::Gpu => "history-gpu",
            Metric::Vram => "history-vram",
            Metric::GpuTemp => "history-gpu-temp",
        });
        area.set_height_request(76);
        area.set_can_focus(true);
        area.add_events(
            gdk::EventMask::POINTER_MOTION_MASK
                | gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::LEAVE_NOTIFY_MASK,
        );
        let help = tr("Inspect readings with the pointer or arrow keys. Home selects the first reading. End returns to the latest.");
        area.set_tooltip_text(Some(help));
        if let Some(a) = area.accessible() {
            a.set_description(help);
        }
        row.pack_start(&area, true, true, 0);
        graph.add(&row);
        let footer = ui::hbox(6);
        let times = ui::paragraph("", "caption");
        let stats = ui::paragraph("", "caption");
        stats.set_xalign(1.);
        footer.pack_start(&times, true, true, 0);
        footer.pack_end(&stats, true, true, 0);
        graph.add(&footer);
        graph.show_all();
        graph.set_no_show_all(true);
        root.add(&graph);
        let chart = Rc::new(Self {
            root,
            metric,
            title,
            current,
            graph,
            area,
            upper,
            lower,
            times,
            stats,
            series: RefCell::default(),
            interval: RefCell::default(),
            selected: Cell::default(),
        });
        chart.connect();
        chart
    }

    fn connect(self: &Rc<Self>) {
        self.area.connect_draw(
            clone!(@weak self as chart => @default-return Propagation::Proceed, move |area, cr| {
                chart.draw(area, cr);
                Propagation::Proceed
            }),
        );
        self.area.connect_key_press_event(clone!(@weak self as chart => @default-return Propagation::Proceed, move |_, event| {
            use gdk::{keys::constants as key, ModifierType as M};
            if event.state().intersects(M::CONTROL_MASK | M::MOD1_MASK | M::SHIFT_MASK | M::SUPER_MASK) {
                return Propagation::Proceed;
            }
            let index = {
                let series = chart.series.borrow();
                let Some(last) = series.points.len().checked_sub(1) else { return Propagation::Proceed };
                let old = chart.selection(&series).unwrap_or(last);
                match event.keyval() {
                    key::Left => Some(old.saturating_sub(1)),
                    key::Right => Some((old + 1).min(last)),
                    key::Home => Some(0),
                    key::End => None,
                    _ => return Propagation::Proceed,
                }
            };
            chart.select(index);
            Propagation::Stop
        }));
        self.area.connect_motion_notify_event(
            clone!(@weak self as chart => @default-return Propagation::Proceed, move |_, event| {
                chart.inspect(event.position().0);
                Propagation::Proceed
            }),
        );
        self.area.connect_button_press_event(
            clone!(@weak self as chart => @default-return Propagation::Proceed, move |area, event| {
                if event.button() != 1 {return Propagation::Proceed;}
                area.grab_focus();
                chart.inspect(event.position().0);
                Propagation::Stop
            }),
        );
        self.area.connect_leave_notify_event(
            clone!(@weak self as chart => @default-return Propagation::Proceed, move |_, _| {
                chart.select(None);
                Propagation::Proceed
            }),
        );
        self.area.connect_focus_out_event(
            clone!(@weak self as chart => @default-return Propagation::Proceed, move |_, _| {
                chart.select(None);
                Propagation::Proceed
            }),
        );
    }

    fn inspect(&self, x: f64) {
        let width = (self.area.allocated_width() - 12).max(1);
        let index = self.series.borrow().closest((x - 6.) / f64::from(width));
        self.select(index);
    }

    fn select(&self, index: Option<usize>) {
        let time = index.map(|i| self.series.borrow().points[i].at);
        if self.selected.replace(time) != time {
            self.describe();
        }
    }

    fn selection(&self, series: &Series) -> Option<usize> {
        let time = self.selected.get()?;
        series.points.binary_search_by_key(&time, |p| p.at).ok()
    }

    fn label(&self, number: f64) -> String {
        if self.metric.temperature() {
            format!("{number:.0} °C")
        } else {
            format!("{number:.0}%")
        }
    }

    pub fn update(&self, window: &Window<'_>, slot: &str, sensor: Option<&str>) {
        let name = match self.metric {
            Metric::Cpu => "CPU usage",
            Metric::Ram => "Memory",
            Metric::CpuTemp => match sensor {
                Some("Tctl") => "CPU temperature (Tctl)",
                Some("Package") => "CPU temperature (package)",
                Some("Die") => "CPU temperature (die)",
                Some("Hottest core") => "CPU temperature (hottest core)",
                _ => "CPU temperature",
            },
            Metric::Gpu => "GPU usage",
            Metric::Vram => "GPU Memory",
            Metric::GpuTemp => "GPU temperature",
        };
        self.title.set_text(tr(name));
        if self.metric == Metric::CpuTemp {
            self.title
                .set_tooltip_text((sensor == Some("Tctl")).then(|| {
                    tr("CPU fan control temperature (Tctl), which may include an offset")
                }));
        }
        let series = window.series(self.metric, slot, sensor);
        let points = &series.points;
        self.graph.set_visible(!points.is_empty());
        if !points.is_empty() {
            let (lo, hi) = series.bounds();
            self.upper.set_text(&self.label(hi));
            self.lower.set_text(&self.label(lo));
            let sum: f64 = points.iter().map(|p| p.value.number).sum();
            let max = points
                .iter()
                .map(|p| p.value.number)
                .fold(f64::NEG_INFINITY, f64::max);
            self.stats.set_text(
                &tr("Avg {avg} · Peak {max}")
                    .replace("{avg}", &self.label(sum / points.len() as f64))
                    .replace("{max}", &self.label(max)),
            );
        } else {
            self.stats.set_text("");
        }
        self.interval
            .replace(format!("{} – {}", clock(window.start), clock(window.end)));
        self.series.replace(series);
        self.describe();
    }

    fn describe(&self) {
        let series = self.series.borrow();
        let inspection = self.selection(&series);
        let point = match inspection {
            Some(i) => Some(&series.points[i]),
            None if series.latest => series.points.last(),
            None => None,
        };
        let value = point.map_or_else(
            || tr("Unavailable").to_owned(),
            |p| {
                let percent = self.label(p.value.number);
                match p.value.used {
                    Some(bytes) => format!("{} · {percent}", size(bytes)),
                    None => percent,
                }
            },
        );
        let timestamp = match point.filter(|_| inspection.is_some()) {
            Some(p) => tr("Reading at {time}").replace("{time}", &clock(p.at)),
            None => self.interval.borrow().clone(),
        };
        drop(series);
        self.current.set_text(&value);
        self.times.set_text(&timestamp);
        ui::accessible_name(
            &self.area,
            &format!(
                "{}, {value}, {timestamp}, {}",
                self.title.text(),
                self.stats.text()
            ),
        );
        self.area.queue_draw();
    }

    fn draw(&self, area: &gtk::DrawingArea, cr: &cairo::Context) {
        let series = self.series.borrow();
        let (width, height) = (
            area.allocated_width() as f64,
            area.allocated_height() as f64,
        );
        if width <= 12. || height <= 12. {
            return;
        }
        let (w, h) = (width - 12., height - 12.);
        let (lo, hi) = series.bounds();
        let xy = |p: &Point| (6. + p.x * w, 6. + (hi - p.value.number) * h / (hi - lo));
        cr.set_line_width(1.);
        cr.set_source_rgba(0.85, 0.89, 1., 0.23);
        for i in 0..=4 {
            let x = 6. + w * f64::from(i) / 4.;
            cr.move_to(x, 6.);
            cr.line_to(x, h + 6.);
        }
        for i in 0..=2 {
            let y = 6. + h * f64::from(i) / 2.;
            cr.move_to(6., y);
            cr.line_to(w + 6., y);
        }
        let _ = cr.stroke();
        let (r, g, b) = match self.metric {
            Metric::Cpu => (1., 0.72, 0.56),
            Metric::Ram => (0.63, 0.79, 1.),
            Metric::CpuTemp => (1., 0.62, 0.74),
            Metric::Gpu => (0.56, 0.87, 0.78),
            Metric::Vram => (0.78, 0.68, 1.),
            Metric::GpuTemp => (1., 0.84, 0.52),
        };
        // Close and fill each continuous run independently. A single
        // point is a real reading, never stretch it across empty time.
        cr.set_line_width(2.);
        cr.set_line_join(cairo::LineJoin::Round);
        for run in series.points.chunk_by(|_, next| next.continuous) {
            let (start, y) = xy(&run[0]);
            let (end, _) = xy(run.last().unwrap());
            if run.len() > 1 {
                for fill in [true, false] {
                    cr.move_to(start, y);
                    for p in &run[1..] {
                        let (x, y) = xy(p);
                        cr.line_to(x, y);
                    }
                    if fill {
                        cr.line_to(end, h + 6.);
                        cr.line_to(start, h + 6.);
                        cr.close_path();
                        cr.set_source_rgba(r, g, b, 0.14);
                        let _ = cr.fill();
                    } else {
                        cr.set_source_rgb(r, g, b);
                        let _ = cr.stroke();
                    }
                }
            } else {
                cr.set_source_rgb(r, g, b);
                cr.arc(start, y, 2.8, 0., std::f64::consts::TAU);
                let _ = cr.fill();
            }
        }
        let selected = self.selection(&series);
        if let Some(index) =
            selected.or_else(|| series.points.len().checked_sub(1).filter(|_| series.latest))
        {
            let (x, y) = xy(&series.points[index]);
            if selected.is_some() {
                cr.set_source_rgba(1., 1., 1., 0.78);
                cr.move_to(x, 6.);
                cr.line_to(x, h + 6.);
                let _ = cr.stroke();
            }
            cr.set_source_rgb(r, g, b);
            cr.arc(x, y, 3.5, 0., std::f64::consts::TAU);
            let _ = cr.fill_preserve();
            cr.set_line_width(1.3);
            cr.set_source_rgb(1., 1., 1.);
            let _ = cr.stroke();
        }
        if area.has_focus() {
            cr.set_line_width(2.);
            cr.set_source_rgb(1., 0.84, 0.65);
            cr.rectangle(1., 1., width - 2., height - 2.);
            let _ = cr.stroke();
        }
    }
}
