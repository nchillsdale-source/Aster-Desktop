//! Freeze one frame for area selection. The canvas fits it without stretching.
//! Selection coordinates are native pixels, independent of GTK UI scaling.
use super::*;
use gdk::{keys::constants as key, prelude::GdkPixbufExt};
use glib::Propagation::{Proceed, Stop};

pub(super) struct Frozen {
    pub width: u32,
    pub height: u32,
    rgba: glib::Bytes,
}

pub(super) fn crop(frame: Frozen, (x, y, w, h): Bounds) -> frames::Frame {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * frame.width + x) * 4) as usize;
        pixels.extend_from_slice(&frame.rgba[start..start + (w * 4) as usize]);
    }
    frames::Frame {
        width: w,
        height: h,
        rgba: pixels,
    }
}

#[derive(Clone, Copy)]
struct Fit {
    x: f64,
    y: f64,
    scale: f64,
    width: u32,
    height: u32,
}

impl Fit {
    fn new((width, height): (u32, u32), w: i32, h: i32) -> Self {
        let scale = (w.max(1) as f64 / width as f64).min(h.max(1) as f64 / height as f64);
        Self {
            x: (w as f64 - scale * width as f64) / 2.,
            y: (h as f64 - scale * height as f64) / 2.,
            scale,
            width,
            height,
        }
    }

    fn point(self, x: f64, y: f64) -> (u32, u32) {
        let coord = |p: f64, origin: f64, limit: u32| {
            ((p - origin) / self.scale).round().clamp(0., limit as f64) as u32
        };
        (coord(x, self.x, self.width), coord(y, self.y, self.height))
    }

    fn rect(self, from: (f64, f64), to: (f64, f64)) -> Option<Bounds> {
        let (x0, y0) = self.point(from.0, from.1);
        let (x1, y1) = self.point(to.0, to.1);
        (x0 != x1 && y0 != y1).then_some((x0.min(x1), y0.min(y1), x0.abs_diff(x1), y0.abs_diff(y1)))
    }
}

fn nudge(
    rect: Option<Bounds>,
    size: (u32, u32),
    key: gdk::keys::Key,
    modifiers: gdk::ModifierType,
) -> Option<Bounds> {
    let (w, h) = size;
    let (mut x, mut y, mut width, mut height) =
        rect.unwrap_or((w / 4, h / 4, (w / 2).max(1), (h / 2).max(1)));
    if key == key::a && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
        return Some((0, 0, w, h));
    }
    let step = if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
        10
    } else {
        1
    };
    let (dx, dy) = match key {
        key::Left => (-step, 0),
        key::Right => (step, 0),
        key::Up => (0, -step),
        key::Down => (0, step),
        _ => return None,
    };
    if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
        width = width.saturating_add_signed(dx).clamp(1, w - x);
        height = height.saturating_add_signed(dy).clamp(1, h - y);
    } else {
        x = x.saturating_add_signed(dx).min(w - width);
        y = y.saturating_add_signed(dy).min(h - height);
    }
    Some((x, y, width, height))
}

struct SelectionArea {
    canvas: gtk::DrawingArea,
    size: (u32, u32),
    video: Option<recording::Options>,
    rect: Cell<Option<Bounds>>,
    hint: gtk::Label,
    bar: gtk::Box,
    pixels: gtk::Label,
    accepted: Cell<bool>,
}
impl SelectionArea {
    fn fit(&self) -> Fit {
        Fit::new(
            self.size,
            self.canvas.allocated_width(),
            self.canvas.allocated_height(),
        )
    }
    fn set(&self, rect: Option<Bounds>, dragging: bool) {
        self.rect.set(rect);
        self.bar.set_visible(rect.is_some() && !dragging);
        self.hint.set_visible(rect.is_none() && !dragging);
        if let Some((x, y, w, h)) = rect {
            let mut text = format!("{w} × {h} px");
            if let Some(video) = self.video {
                let (out_w, out_h) = video.dimensions(w, h);
                if (w, h) != (out_w, out_h) {
                    text = format!("{w} × {h} → {out_w} × {out_h} px");
                }
            }
            self.pixels.set_text(&text);
            self.pixels
                .set_tooltip_text(Some(&format!("X {x}   Y {y}")));
            ui::accessible_name(
                &self.canvas,
                &format!("{} · {text} · X {x}, Y {y}", tr("Select Area")),
            );
        } else {
            ui::accessible_name(&self.canvas, &self.hint.text());
        }
        self.canvas.queue_draw();
    }
    fn draw(&self, cr: &cairo::Context, surface: &cairo::Surface) {
        cr.set_source_rgb(0.04, 0.05, 0.08);
        let _ = cr.paint();
        let fit = self.fit();
        cr.translate(fit.x, fit.y);
        cr.scale(fit.scale, fit.scale);
        let full = || cr.rectangle(0., 0., fit.width as f64, fit.height as f64);
        full();
        cr.clip();
        if cr.set_source_surface(surface, 0., 0.).is_ok() {
            cr.source().set_extend(cairo::Extend::Pad);
            let _ = cr.paint();
        }
        full();
        let rect = || {
            if let Some((x, y, w, h)) = self.rect.get() {
                cr.rectangle(x as f64, y as f64, w as f64, h as f64);
            }
        };
        rect();
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        cr.set_source_rgba(0.03, 0.04, 0.08, 0.56);
        let _ = cr.fill();
        if self.rect.get().is_some() {
            rect();
            cr.set_line_width(4. / fit.scale);
            cr.set_source_rgba(0., 0., 0., 0.85);
            let _ = cr.stroke_preserve();
            cr.set_line_width(2. / fit.scale);
            cr.set_source_rgb(1., 0.71, 0.55);
            let _ = cr.stroke();
        }
    }
}

pub(super) fn choose(
    parent: &gtk::Window,
    frame: frames::Frame,
    mode: Mode,
    video: recording::Options,
    studio: recording::Studio,
    reply: impl FnOnce(Frozen, Option<Bounds>) + 'static,
) -> Result<gtk::Window, &'static str> {
    let (width, height) = (frame.width, frame.height);
    if !(1..=16_384).contains(&width)
        || !(1..=16_384).contains(&height)
        || width * height > 33_554_432
        || frame.rgba.len() != (width * height * 4) as usize
    {
        return Err("Could not display this screenshot.");
    }
    let still = Frozen {
        width,
        height,
        rgba: glib::Bytes::from_owned(frame.rgba),
    };
    let bitmap = gdk_pixbuf::Pixbuf::from_bytes(
        &still.rgba,
        gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        width as i32,
        height as i32,
        width as i32 * 4,
    );
    let surface = bitmap
        .create_surface(1, None::<&gdk::Window>)
        .ok_or("Could not display this screenshot.")?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_widget_name("capture-area");
    window.set_title(tr("Select Area"));
    window.set_decorated(false);
    window.set_modal(true);
    window.set_skip_taskbar_hint(true);
    window.set_transient_for(Some(parent));
    window.set_destroy_with_parent(true);
    let overlay = gtk::Overlay::new();
    let canvas = gtk::DrawingArea::new();
    canvas.set_widget_name("capture-area-canvas");
    canvas.set_can_focus(true);
    canvas.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK,
    );
    canvas.connect_realize(|widget| {
        if let Some(win) = widget.window() {
            win.set_cursor(gdk::Cursor::from_name(&win.display(), "crosshair").as_ref());
        }
    });
    overlay.add(&canvas);
    let instructions=tr("Drag to select an area. Use arrows to move, Shift+arrows to resize and Enter to accept. Esc goes back.");
    let hint = ui::paragraph(instructions, "capture-area-tip");
    hint.set_justify(gtk::Justification::Center);
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::Center);
    overlay.add_overlay(&hint);
    overlay.set_overlay_pass_through(&hint, true);
    let bar = ui::hbox(9);
    bar.set_widget_name("capture-area-tools");
    bar.style_context().add_class("capture-area-tip");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    bar.set_margin_bottom(20);
    let pixels = ui::label("", "capture-area-size");
    pixels.set_widget_name("capture-area-size");
    let reset = ui::icon_button("edit-undo-symbolic", tr("Clear Selection"));
    let back = ui::button(tr("Back"), "secondary");
    let accept = ui::button(
        tr(match mode {
            Mode::Video => studio::action(studio),
            Mode::Photo => "Review",
            Mode::Picture => "Float Area",
        }),
        "primary",
    );
    accept.set_widget_name("capture-use-area");
    bar.add(&pixels);
    bar.add(&reset);
    bar.add(&back);
    bar.add(&accept);
    overlay.add_overlay(&bar);
    window.add(&overlay);
    let view = Rc::new(SelectionArea {
        canvas,
        size: (width, height),
        video: (mode == Mode::Video).then_some(video),
        rect: Cell::default(),
        hint,
        bar,
        pixels,
        accepted: Cell::default(),
    });
    view.canvas.connect_draw(
        glib::clone!(@weak view => @default-return Proceed, move |_,cr|{
            view.draw(cr,&surface);
            Stop
        }),
    );
    let drag = gtk::GestureDrag::new(&view.canvas);
    let origin = Rc::new(Cell::new((0., 0.)));
    drag.connect_drag_begin(glib::clone!(@weak view,@strong origin => move |_,x,y|{
        origin.set((x,y));
        view.canvas.grab_focus();
        view.set(None,true);
    }));
    drag.connect_drag_update(glib::clone!(@weak view,@strong origin => move |_,dx,dy|{
        let (x,y)=origin.get();
        view.set(view.fit().rect((x,y),(x+dx,y+dy)),true);
    }));
    drag.connect_drag_end(glib::clone!(@weak view => move |_,dx,dy|{
        let (x,y)=origin.get();
        view.set(view.fit().rect((x,y),(x+dx,y+dy)),false);
    }));
    let gesture = Cell::new(Some(drag));
    view.canvas.connect_destroy(move |_| drop(gesture.take()));
    back.connect_clicked(glib::clone!(@weak window => move |_|window.close()));
    reset.connect_clicked(glib::clone!(@weak view => move |_|{
        view.set(None,false);
        view.canvas.grab_focus();
    }));
    accept.connect_clicked(glib::clone!(@weak view,@weak window => move |_|{
        if view.rect.get().is_some(){
            view.accepted.set(true);
            window.close();
        }
    }));
    window.connect_key_press_event(
        glib::clone!(@weak view,@weak accept => @default-return Proceed, move |window,event| {
            let code=event.keyval().to_lower();
            if code==key::Escape {
                window.close();
            } else if !view.canvas.is_focus(){return Proceed;}
            else if let Some(rect)=nudge(view.rect.get(),view.size,code,event.state()){
                view.set(Some(rect),false);
            } else if matches!(code,key::Return|key::KP_Enter) && view.rect.get().is_some(){
                accept.clicked();
            } else {return Proceed;}
            Stop
        }),
    );
    let completion = Cell::new(Some((still, reply)));
    window.connect_destroy(glib::clone!(@strong view => move |_| {
        if let Some((frame,reply))=completion.take(){
            let result=view.rect.get().filter(|_|view.accepted.get());
            // Don't map the next modal while GTK is still releasing the
            // old fullscreen surface and its seat grab.
            glib::idle_add_local_once(move ||reply(frame,result));
        }
    }));
    window.fullscreen();
    window.show_all();
    view.set(None, false);
    view.canvas.grab_focus();
    window.present();
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn area_letterbox_native_bounds_and_crop() {
        let fit = Fit::new((3440, 1440), 1720, 1000);
        assert_eq!(fit.rect((1720., 990.), (0., 50.)), Some((0, 0, 3440, 1440)));
        assert_eq!(
            fit.rect((15., 150.), (600., 400.)),
            Some((30, 20, 1170, 500))
        );
        assert_eq!(fit.rect((170., 0.), (420., 80.)), None);
        let f = Frozen {
            width: 4,
            height: 3,
            rgba: glib::Bytes::from_owned((0..48_u8).collect::<Vec<_>>()),
        };
        let small = crop(f, (1, 1, 2, 2));
        assert_eq!(small.rgba, (20..28).chain(36..44).collect::<Vec<_>>());
    }
    #[test]
    fn area_keyboard_stays_inside_source() {
        use gdk::ModifierType as M;
        let size = (3440, 1440);
        let all = nudge(None, size, key::a, M::CONTROL_MASK).unwrap();
        assert_eq!(all, (0, 0, 3440, 1440));
        let small = nudge(Some(all), size, key::Left, M::SHIFT_MASK | M::CONTROL_MASK).unwrap();
        assert_eq!(small, (0, 0, 3430, 1440));
        let moved = nudge(Some(small), size, key::Right, M::CONTROL_MASK).unwrap();
        assert_eq!(moved, (10, 0, 3430, 1440));
        assert_eq!(
            nudge(Some(moved), size, key::Right, M::SHIFT_MASK),
            Some(moved)
        );
    }
}
