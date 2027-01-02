//! Miniatures draw original landscape art plus the current logical window
//! positions. There is no capture, screenshot service or texture readback.
use super::*;
use crate::ui::preferences::rounded;
use model::Rect;
use std::f64::consts::TAU;

pub(super) fn build(view: &Rc<View>, desk: &Desk, description: &str) -> gtk::Overlay {
    let map = gtk::Overlay::new();
    let id = desk.id;
    map.set_widget_name(&format!("canvas-map-{}", cards::key(id)));
    map.set_height_request(view.shape.get().map_height);
    let base = gtk::Button::new();
    base.style_context().add_class("canvas-map");
    base.set_can_focus(false);
    if let Some(a) = base.accessible() {
        a.set_role(gtk::atk::Role::RedundantObject);
    }
    base.set_tooltip_text(Some(description));
    ui::accessible_name(&base, description);
    base.connect_clicked(glib::clone!(@weak view =>move|b|if b.is_mapped(){view.choose(id);}));
    let art = gtk::DrawingArea::new();
    art.set_has_window(false);
    if let Some(a) = art.accessible() {
        a.set_role(gtk::atk::Role::RedundantObject);
    }
    art.connect_draw(
        glib::clone!(@weak view => @default-return glib::Propagation::Proceed, move |area,cr|{
            let (w,h)=(area.allocated_width().into(),area.allocated_height().into());
            landscape(cr,id,w,h,&view.geometry.borrow().displays);
            glib::Propagation::Stop
        }),
    );
    base.add(&art);
    map.add(&base);

    // Destination mode gives the whole picture a single action. Native
    // window rows below the picture handle overlapping or tiny clients.
    if view.moving.get().is_some() {
        return map;
    }
    let mut markers = Vec::new();
    for (index, item) in top(desk).into_iter().rev() {
        let target = item.target;
        let marker = gtk::Button::new();
        marker.style_context().add_class("canvas-marker");
        if item.active {
            marker.style_context().add_class("active");
        }
        if item.minimized {
            marker.style_context().add_class("minimized");
        }
        let name = match target {
            Target::Window(id, _) => format!("canvas-marker-{id}"),
            Target::Tool(_) => format!("canvas-frame-{index}"),
        };
        marker.set_widget_name(&name);
        marker.set_can_focus(false);
        if let Some(a) = marker.accessible() {
            a.set_role(gtk::atk::Role::RedundantObject);
        }
        marker.add(&item.image(22));
        let description = item.description();
        marker.set_tooltip_text(Some(&description));
        ui::accessible_name(&marker, &description);
        marker.connect_clicked(
            glib::clone!(@weak view =>move |b|if b.is_mapped(){view.open(target);}),
        );
        if item.movable {
            view.bind_drag(&marker, target);
        }
        map.add_overlay(&marker);
        markers.push((marker.upcast::<gtk::Widget>(), target, index));
    }
    map.connect_get_child_position(
        glib::clone!(@weak view=> @default-return None, move|host,child|{
            let (_,target,index)=markers.iter().find(|(button,_,_)|button==child)?;
            let position=position(&view.geometry.borrow(),*target,*index);
            Some(position.marker(host.allocated_width(),host.allocated_height()))
        }),
    );
    map
}

fn top(desk: &Desk) -> Vec<(usize, &Item)> {
    let mut entries = desk.items.iter().enumerate().collect::<Vec<_>>();
    entries.sort_by_key(|(_, item)| (!item.active, item.minimized));
    entries.truncate(8);
    entries
}

fn position(geometry: &Geometry, target: Target, index: usize) -> Rect {
    match target {
        Target::Window(id, _) => geometry.clients.get(&id).copied(),
        Target::Tool(_) => None,
    }
    .unwrap_or_else(|| Rect::fallback(index))
}

pub(super) fn outlines(view: &View, id: Project) -> Vec<Rect> {
    let scene = view.scene.borrow();
    let geometry = view.geometry.borrow();
    let Some(at) = scene.desk(id) else {
        return vec![];
    };
    top(&scene.desks[at])
        .into_iter()
        .rev()
        .map(|(i, item)| position(&geometry, item.target, i))
        .collect()
}

pub(super) fn landscape(cr: &cairo::Context, id: Project, w: f64, h: f64, displays: &[Rect]) {
    if w < 1. || h < 1. {
        return;
    }
    let _ = cr.save();
    rounded(cr, 0., 0., w, h, 10.);
    cr.clip();
    // Five skies help spatial recognition without relying on color alone.
    let seed = id.unwrap_or(4) % 5;
    let (r, g, b) = match seed {
        0 => (0.98, 0.56, 0.39),
        1 => (0.38, 0.73, 0.76),
        2 => (0.70, 0.56, 0.92),
        3 => (0.88, 0.49, 0.67),
        _ => (0.46, 0.62, 0.90),
    };
    let sky = cairo::LinearGradient::new(0., 0., w * 0.08, h);
    sky.add_color_stop_rgb(0., 0.09, 0.14, 0.27);
    sky.add_color_stop_rgb(0.4, 0.15 + r * 0.38, 0.20 + g * 0.37, 0.32 + b * 0.37);
    sky.add_color_stop_rgb(0.78, r, g, b);
    let _ = cr.set_source(&sky);
    let _ = cr.paint();

    // A repeatable sky for each project. Position and size stay stable
    // through a zoom even when another desktop comes or goes.
    let mut phase = id.unwrap_or(846) as u32;
    let mut sample = || {
        phase = phase.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(phase) / f64::from(u32::MAX)
    };
    for _ in 0..34 {
        let x = sample();
        let y = sample() * 0.5;
        cr.set_source_rgba(1., 0.97, 0.88, 0.32 + sample() * 0.5);
        cr.arc(w * x, h * y, 0.42 + sample() * 0.65, 0., TAU);
        let _ = cr.fill();
    }
    let sun = [0.71, 0.25, 0.54, 0.82, 0.35][seed as usize];
    let radius = w.min(h) * 0.072;
    let (sx, sy) = (w * sun, h * (0.32 + sample() * 0.12));
    let glow = cairo::RadialGradient::new(sx, sy, radius, sx, sy, radius * 5.);
    glow.add_color_stop_rgba(0., 1., 0.8, 0.6, 0.42);
    glow.add_color_stop_rgba(0.4, 1., 0.77, 0.62, 0.12);
    glow.add_color_stop_rgba(1., 1., 0.77, 0.62, 0.);
    let _ = cr.set_source(&glow);
    let _ = cr.paint();
    cr.set_source_rgb(1., 0.94, 0.82);
    cr.arc(sx, sy, radius, 0., TAU);
    let _ = cr.fill();

    for (layer, y) in [0.53, 0.63, 0.74, 0.88].into_iter().enumerate() {
        let t = (layer as f64) * 0.035;
        cr.set_source_rgba(0.16 - t, 0.23 - t, 0.39 - t, 0.48 + t * 3.);
        cr.move_to(0., h);
        let phase = sample() * TAU;
        let mut roughness = 0.;
        for k in 0..=96 {
            let x = f64::from(k) / 96.;
            roughness = (roughness * 0.75) + (sample() - 0.5) * 0.04;
            let ridge =
                (x * 7. + phase).sin() * 0.075 + (x * 16. + phase).cos() * 0.045 + roughness;
            cr.line_to(w * x, h * (y + ridge));
        }
        cr.line_to(w, h);
        cr.close_path();
        let _ = cr.fill();
    }
    if displays.len() > 1 {
        cr.set_source_rgba(1., 1., 1., 0.6);
        cr.set_line_width(1.5);
        for &Rect(x, y, width, height) in displays {
            cr.rectangle(
                x * w + 1.,
                y * h + 1.,
                (width * w - 2.).max(1.),
                (height * h - 2.).max(1.),
            );
            let _ = cr.stroke();
        }
    }
    let _ = cr.restore();
}
