//! A small reference strip in the timed Apply dialog. Ordinary GTK draws
//! SDR. Only a separately tagged Wayland surface can display the PQ levels.
//! The reference is a visual check, never a measurement of the panel.
mod client;

use super::{connector, picture::Picture, ui};
use crate::locale::tr;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

// ITU-R BT.2100-3, Table 4, inverse reference PQ EOTF. The client uses
// absolute luminance; the compositor and monitor apply output limits.
fn pq(nits: f64) -> f64 {
    let y = (nits / 10_000.).clamp(0., 1.).powf(2610. / 16384.);
    ((3424. / 4096. + 2413. / 128. * y) / (1. + 2392. / 128. * y)).powf(2523. / 32.)
}

/// First compare PQ white with the neighboring SDR white. The final two
/// patches bracket the peak clamp. Use only a small area, without flashes.
fn reference(p: Picture, width: i32, ten_bit: bool) -> Vec<u8> {
    let peak = f64::from(p.peak);
    let levels = [
        f64::from(p.paper_white),
        peak * 0.8,
        peak * 0.9,
        peak,
        peak * 1.1,
    ];
    let pixels = levels.map(|nits| {
        let code = pq(nits);
        if ten_bit {
            0xc0000000 | ((code * 1023.).round() as u32 * 0x00100401)
        } else {
            0xff000000 | ((code * 255.).round() as u32 * 0x00010101)
        }
    });
    (0..width)
        .flat_map(|x| {
            let pixel = if (x - width / 5).abs() < 2 {
                0
            } else {
                pixels[(x * 5 / width) as usize]
            };
            pixel.to_ne_bytes()
        })
        .collect()
}

fn same_monitor(dialog: &gtk::Window, expected: &str) -> bool {
    let Some(window) = dialog.window() else {
        return false;
    };
    let display = window.display();
    let Some(monitor) = display.monitor_at_window(&window) else {
        return false;
    };
    (0..display.n_monitors()).any(|i| {
        display.monitor(i).as_ref() == Some(&monitor) && connector(i).as_deref() == Some(expected)
    })
}

pub(super) fn strip(dialog: &gtk::Window, name: &str, p: Picture) -> gtk::Box {
    let body = ui::vbox(4);
    let chart = gtk::DrawingArea::new();
    chart.set_widget_name("display-hdr-chart");
    chart.set_height_request(22);
    ui::accessible_name(&chart, tr("White level reference"));
    body.add(&chart);
    let row = ui::hbox(0);
    row.set_homogeneous(true);
    let labels: [gtk::Label; 6] = std::array::from_fn(|_| {
        let label = ui::label("", "pref-help");
        label.set_xalign(0.5);
        row.add(&label);
        label
    });
    body.add(&row);
    let hint = ui::paragraph("", "pref-help");
    hint.set_widget_name("display-hdr-guidance");
    hint.set_max_width_chars(36);
    body.add(&hint);
    let active = Rc::new(Cell::new(false));
    chart.connect_draw(glib::clone!(@strong active => move |a, cr| {
        let w = a.allocated_width();
        let h = f64::from(a.allocated_height());
        // The HDR child covers only the last five cells. Keep its
        // background dark until the parent and child commit together.
        for (i, level) in [0.50, 0.65, 0.80, 0.90, 0.95, 1.0].into_iter().enumerate() {
            let level = if !active.get() { level } else if i == 0 { 1. } else { 0. };
            let left = i as i32 * w / 6;
            let right = (i as i32 + 1) * w / 6;
            cr.set_source_rgb(level, level, level);
            cr.rectangle(f64::from(left), 0., f64::from(right-left), h);
            let _ = cr.fill();
        }
        glib::Propagation::Stop
    }));
    let label_chart = Rc::new(glib::clone!(@weak chart, @weak hint => move |hdr: bool| {
        active.set(hdr);
        let values = if hdr {
            ["SDR", "PQ", "80%", "90%", "100%", if p.peak > 9090 { tr("Max") } else { "110%" }]
        } else {
            ["50%", "65%", "80%", "90%", "95%", "100%"]
        };
        for (label, text) in labels.iter().zip(values) {
            label.set_text(text);
        }
        let help = tr(if hdr {
            "Compare SDR and PQ white. The last two peak steps should look alike."
        } else {
            "SDR white steps only. Check desktop brightness on the selected display."
        });
        hint.set_text(help);
        if let Some(a) = chart.accessible() {
            a.set_description(help);
        }
        chart.queue_draw();
    }));
    label_chart(false);
    let connection = Rc::new(RefCell::new(None));
    chart.connect_unmap(glib::clone!(@strong connection => move |_| {
        // Destroy our child before GDK tears down its parent.
        connection.take();
    }));
    let name = name.to_owned();
    chart.connect_map(
        glib::clone!(@weak dialog, @strong label_chart => move |area| {
            let Some(protocol) = client::Protocol::open(&dialog) else { return };
            connection.replace(Some(protocol));
            let until = Instant::now() + Duration::from_secs(2);
            glib::timeout_add_local(Duration::from_millis(60), glib::clone!(
                @weak dialog, @weak area, @strong connection, @strong name, @strong label_chart
                => @default-return glib::ControlFlow::Break, move || {
                    use glib::ControlFlow::*;
                    use client::Progress::*;
                    let mut guard = connection.borrow_mut();
                    let Some(client) = guard.as_mut() else { return Break };
                    let target = same_monitor(&dialog, &name);
                    if target {
                        match client.poll(&dialog, &area, p) {
                            Ready => {
                                if !client.visible {
                                    client.visible = true;
                                    label_chart(true);
                                }
                                return Continue;
                            }
                            Waiting if Instant::now() < until => return Continue,
                            _ => {}
                        }
                    } else if !client.visible && Instant::now() < until {
                        return Continue;
                    }
                    guard.take();
                    label_chart(false);
                    Break
                }
            ));
        }),
    );
    body
}

#[test]
fn pq_reference_uses_absolute_light_and_retains_values_over_the_requested_peak() {
    assert!((pq(100.) - 0.50807842).abs() < 1e-6);
    assert!((pq(1000.) - 0.75182710).abs() < 1e-6);
    assert_eq!(pq(11000.), 1.);
    let p = Picture::default();
    for (ten_bit, max) in [(false, 255), (true, 1023)] {
        let bytes = reference(p, 200, ten_bit);
        assert_eq!(bytes.len(), 800);
        let row = bytes.as_chunks::<4>().0;
        let codes = [20, 60, 100, 140, 180].map(|x| u32::from_ne_bytes(row[x]) & max);
        assert!(codes.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(codes[3], if ten_bit { 769 } else { 192 });
    }
}
