//! Draw the layout directly from the draft. Pointer events affect only this
//! drawing until release. The actual compositor sees no requests until Apply.
use super::*;
use std::{
    cell::Cell,
    f64::consts::{FRAC_PI_2, PI, TAU},
};

#[derive(Clone, Copy)]
struct Rect {
    index: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Snap the moved rectangle against its nearest neighbour. The free axis
/// remains draggable, with magnets at the top, centre and bottom. Reserve
/// at least a small strip for crossing with the mouse. The layout validator
/// still checks all other pairs, including non-adjacent displays.
fn snap(screens: &[Rect], moving: Rect, threshold: i32) -> (i32, i32) {
    let Rect { index, x, y, w, h } = moving;
    let align = |start: i32, len: i32, fixed: i32, size: i32| {
        let candidates = [fixed, fixed + (size - len) / 2, fixed + size - len];
        let best = *candidates
            .iter()
            .min_by_key(|&&n| start.abs_diff(n))
            .unwrap();
        if start.abs_diff(best) <= threshold as u32 {
            return best;
        }
        let overlap = 32.min(len).min(size);
        start.clamp(fixed + overlap - len, fixed + size - overlap)
    };
    let mut point = (x, y);
    let mut score = u64::MAX;
    for s in screens.iter().filter(|s| s.index != index) {
        let ax = align(x, w, s.x, s.w);
        let ay = align(y, h, s.y, s.h);
        for (nx, ny) in [
            (s.x - w, ay),
            (s.x + s.w, ay),
            (ax, s.y - h),
            (ax, s.y + s.h),
        ] {
            let distance = u64::from(x.abs_diff(nx)).pow(2) + u64::from(y.abs_diff(ny)).pow(2);
            if distance < score {
                point = (nx, ny);
                score = distance;
            }
        }
    }
    point
}

#[derive(Clone, Copy)]
struct Drag {
    screen: Rect,
    start: (f64, f64),
    scale: f64,
    position: (i32, i32),
}

impl Drag {
    fn update(mut self, screens: &[Rect], pointer: (f64, f64)) -> Self {
        let (dx, dy) = (pointer.0 - self.start.0, pointer.1 - self.start.1);
        if dx.hypot(dy) < 4.0 {
            self.position = (self.screen.x, self.screen.y);
        } else {
            let delta = |n: f64| (n / self.scale).round().clamp(-1_000_000., 1_000_000.) as i32;
            let mut r = self.screen;
            r.x += delta(dx);
            r.y += delta(dy);
            self.position = snap(screens, r, (8. / self.scale).round() as i32);
        }
        self
    }
}

struct Map {
    screens: Vec<Rect>,
    labels: Vec<String>,
    selected: usize,
    drag: Cell<Option<Drag>>,
}

impl Map {
    fn new(choices: &[Choice], labels: Vec<String>, selected: usize) -> Self {
        Self {
            screens: choices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.on)
                .map(|(index, v)| {
                    let (w, h) = v.logical();
                    Rect {
                        index,
                        x: v.x,
                        y: v.y,
                        w,
                        h,
                    }
                })
                .collect(),
            labels,
            selected,
            drag: Cell::new(None),
        }
    }

    /// Keyboard alternative to dragging. An arrow moves this display
    /// outside the corresponding edge of the remaining desktop. Shift
    /// nudges the free axis and reuses the pointer's edge constraints.
    fn key_position(&self, key: gdk::keys::Key, nudge: bool) -> Option<(i32, i32)> {
        use gdk::keys::constants as k;
        let mut moving = *self.screens.iter().find(|s| s.index == self.selected)?;
        let others = self.screens.iter().filter(|s| s.index != self.selected);
        if nudge {
            match key {
                k::Left => moving.x -= 8,
                k::Right => moving.x += 8,
                k::Up => moving.y -= 8,
                k::Down => moving.y += 8,
                _ => return None,
            }
            return Some(snap(&self.screens, moving, 0));
        }
        let s = match key {
            k::Left => others.min_by_key(|s| s.x),
            k::Right => others.max_by_key(|s| s.x + s.w),
            k::Up => others.min_by_key(|s| s.y),
            k::Down => others.max_by_key(|s| s.y + s.h),
            _ => return None,
        }?;
        Some(match key {
            k::Left => (s.x - moving.w, s.y),
            k::Right => (s.x + s.w, s.y),
            k::Up => (s.x, s.y - moving.h),
            _ => (s.x, s.y + s.h),
        })
    }

    /// Fit every screen at the same ratio. While moving a display retain
    /// the original fit so a change in bounds never shifts the drag origin.
    fn fit(&self, area: &gtk::DrawingArea) -> (f64, f64, f64) {
        let (w, h) = (
            f64::from(area.allocated_width()),
            f64::from(area.allocated_height()),
        );
        let x = self.screens.iter().map(|s| s.x).min().unwrap_or(0);
        let y = self.screens.iter().map(|s| s.y).min().unwrap_or(0);
        let width = f64::from(
            self.screens
                .iter()
                .map(|s| s.x + s.w - x)
                .max()
                .unwrap_or(1)
                .max(1),
        );
        let height = f64::from(
            self.screens
                .iter()
                .map(|s| s.y + s.h - y)
                .max()
                .unwrap_or(1)
                .max(1),
        );
        let scale = ((w - 42.) / width).min((h - 36.) / height).max(0.0001);
        (
            (w - width * scale) / 2. - f64::from(x) * scale,
            (h - height * scale) / 2. - f64::from(y) * scale,
            scale,
        )
    }

    fn press(&self, a: &gtk::DrawingArea, start: (f64, f64)) -> bool {
        let (x0, y0, scale) = self.fit(a);
        let x = ((start.0 - x0) / scale).floor() as i32;
        let y = ((start.1 - y0) / scale).floor() as i32;
        let Some(&screen) = self
            .screens
            .iter()
            .find(|s| x >= s.x && x < s.x + s.w && y >= s.y && y < s.y + s.h)
        else {
            return false;
        };
        self.drag.set(Some(Drag {
            screen,
            start,
            scale,
            position: (screen.x, screen.y),
        }));
        a.queue_draw();
        true
    }

    fn draw(&self, a: &gtk::DrawingArea, cr: &cairo::Context) {
        let width = a.allocated_width();
        let height = a.allocated_height();
        rounded(cr, 0., 0., f64::from(width), f64::from(height), 12.);
        cr.clip();
        cr.set_source_rgb(0.073, 0.082, 0.112);
        let _ = cr.paint();
        cr.set_source_rgba(0.81, 0.84, 0.94, 0.14);
        for y in (height / 2 % 18..height).step_by(18) {
            for x in (width / 2 % 18..width).step_by(18) {
                cr.rectangle(f64::from(x), f64::from(y), 1.4, 1.4);
            }
        }
        let _ = cr.fill();
        let (x0, y0, scale) = self.fit(a);
        let drag = self.drag.get();
        let selected = drag.map_or(self.selected, |d| d.screen.index);
        for s in &self.screens {
            let active = s.index == selected;
            let (x, y) = drag
                .filter(|d| d.screen.index == s.index)
                .map_or((s.x, s.y), |d| d.position);
            let (x, y) = (x0 + f64::from(x) * scale, y0 + f64::from(y) * scale);
            let (w, h) = (f64::from(s.w) * scale, f64::from(s.h) * scale);
            if w < 6. || h < 6. {
                continue;
            }
            rounded(cr, x + 2., y + 2., w - 4., h - 4., 7.);
            let gradient = cairo::LinearGradient::new(x, y, x + w, y + h);
            if active {
                gradient.add_color_stop_rgb(0., 0.37, 0.25, 0.23);
                gradient.add_color_stop_rgb(1., 0.18, 0.16, 0.20);
            } else {
                gradient.add_color_stop_rgb(0., 0.24, 0.27, 0.33);
                gradient.add_color_stop_rgb(1., 0.14, 0.16, 0.20);
            }
            let _ = cr.set_source(&gradient);
            let _ = cr.fill_preserve();
            if active {
                cr.set_source_rgb(1., 0.70, 0.55);
            } else {
                cr.set_source_rgb(0.50, 0.54, 0.62);
            }
            cr.set_line_width(if active { 2. } else { 1. });
            let _ = cr.stroke();

            let center = |title: &str, size: f64, offset: f64| {
                cr.set_font_size(size);
                if let Ok(extent) = cr.text_extents(title) {
                    if extent.width() > w - 12. {
                        return;
                    }
                    cr.move_to(
                        x + (w - extent.width()) / 2. - extent.x_bearing(),
                        y + (h - extent.height()) / 2. - extent.y_bearing() + offset,
                    );
                    let _ = cr.show_text(title);
                }
            };
            let detail = w >= 86. && h >= 72.;
            if h > 28. {
                // Both selected and unselected numbers must be readable.
                if !active {
                    cr.set_source_rgb(0.88, 0.91, 0.98);
                }
                cr.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                center(
                    &(s.index + 1).to_string(),
                    if detail { 27. } else { 15. },
                    if detail { -10. } else { 0. },
                );
            }
            if detail {
                cr.set_source_rgb(0.94, 0.94, 0.97);
                cr.select_font_face("Inter", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
                center(&self.labels[s.index], 12., 16.);
            }
        }
        if a.has_visible_focus() {
            rounded(
                cr,
                2.,
                2.,
                f64::from(width) - 4.,
                f64::from(height) - 4.,
                10.,
            );
            cr.set_source_rgb(1., 0.91, 0.76);
            cr.set_line_width(2.);
            let _ = cr.stroke();
        }
    }
}

fn rounded(c: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.).min(h / 2.);
    c.new_sub_path();
    c.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.);
    c.arc(x + w - r, y + h - r, r, 0., FRAC_PI_2);
    c.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    c.arc(x + r, y + r, r, PI, TAU - FRAC_PI_2);
    c.close_path();
}

/// A saved arrangement uses the editor's scale and numbering, without
/// installing any gesture, keyboard or live configuration callbacks.
pub(super) fn saved(
    choices: &[Choice],
    labels: Vec<String>,
    description: &str,
) -> gtk::DrawingArea {
    let widget = gtk::DrawingArea::new();
    widget.set_widget_name("display-profile-diagram");
    if let Some(a) = widget.accessible() {
        a.set_role(gtk::atk::Role::Image);
        a.set_name(tr("Saved display arrangement"));
        a.set_description(description);
    }
    let map = Map::new(choices, labels, usize::MAX);
    widget.set_height_request(if map.screens.len() > 2 { 142 } else { 104 });
    widget.connect_draw(move |area, context| {
        map.draw(area, context);
        glib::Propagation::Stop
    });
    widget
}

impl Page {
    pub(super) fn diagram(self: &Rc<Self>, d: &Draft) -> gtk::DrawingArea {
        let widget = gtk::DrawingArea::new();
        widget.set_widget_name("display-diagram");
        let hint = tr(
            "Use the arrow keys to move the selected display. Hold Shift to adjust its alignment.",
        );
        widget.set_tooltip_text(Some(hint));
        if let Some(a) = widget.accessible() {
            let output = &d.layout.outputs[d.selected];
            let current = d.choices[d.selected];
            a.set_name(&format!(
                "{} · {} · {} {}, {}",
                tr("Display arrangement"),
                output.name,
                tr("Position"),
                current.x,
                current.y
            ));
            a.set_description(hint);
        }
        let map = Rc::new(Map::new(
            &d.choices,
            d.layout.outputs.iter().map(|o| o.name.clone()).collect(),
            d.selected,
        ));
        widget.set_height_request(if map.screens.len() > 2 { 174 } else { 108 });
        widget.connect_draw(clone!(@strong map=>move |a,c|{
            map.draw(a,c);
            glib::Propagation::Stop
        }));
        if d.layout.outputs.len() < 2 {
            return widget;
        }
        widget.set_can_focus(map.screens.len() > 1 && d.choices[d.selected].on);
        widget.connect_key_press_event(clone!(@weak self as page, @strong map => @default-return glib::Propagation::Proceed, move |area, event| {
            let modifiers = event.state();
            if !area.is_mapped() || !area.is_sensitive() || map.drag.get().is_some()
                || modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::MOD1_MASK | gdk::ModifierType::SUPER_MASK)
            {
                return glib::Propagation::Proceed;
            }
            let Some(next) = map.key_position(event.keyval(), modifiers.contains(gdk::ModifierType::SHIFT_MASK)) else {
                return glib::Propagation::Proceed;
            };
            page.change(|d| {
                let value = &mut d.choices[d.selected];
                (value.x, value.y) = next;
                layout::normalize(&mut d.choices);
            });
            glib::Propagation::Stop
        }));
        widget.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        widget.connect_button_press_event(clone!(@strong map=>move |a,e|{
            (e.button()==1&&map.press(a,e.position())).into()
        }));
        widget.connect_motion_notify_event(clone!(@strong map=>move |a,e|{
            let Some(drag)=map.drag.get() else{return glib::Propagation::Proceed};
            map.drag.set(Some(drag.update(&map.screens,e.position())));
            a.queue_draw();
            glib::Propagation::Stop
        }));
        widget.connect_button_release_event(
            clone!(@weak self as page=>@default-return glib::Propagation::Proceed,move |a,e|{
                if !a.is_mapped() || e.button()!=1 {return glib::Propagation::Proceed}
                let Some(drag)=map.drag.take() else{return glib::Propagation::Proceed};
                page.change(|d|{
                    d.selected=drag.screen.index;
                    let new=drag.update(&map.screens,e.position()).position;
                    let v=&mut d.choices[d.selected];
                    if new!=(v.x,v.y) {
                        (v.x,v.y)=new;
                        layout::normalize(&mut d.choices);
                    }
                });
                glib::Propagation::Stop
            }),
        );
        widget
    }
}

#[test]
fn magnets_align_but_allow_offset() {
    let first = Rect {
        index: 0,
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    };
    let second = Rect {
        index: 1,
        x: 1920,
        y: 0,
        w: 1200,
        h: 800,
    };
    let snap_at = |x, y| snap(&[first, second], Rect { x, y, ..second }, 45);
    assert_eq!(snap_at(1913, 22), (1920, 0));
    assert_eq!(snap_at(1913, 140), (1920, 140));
    assert_eq!(snap_at(1913, 210), (1920, 210));
    assert_eq!(snap_at(-1240, 290), (-1200, 280));
    assert_eq!(snap_at(730, -810), (720, -800));
    assert_eq!(snap_at(14, 1100), (0, 1080));
}
