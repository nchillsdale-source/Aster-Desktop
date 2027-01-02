//! Two-dimensional, input-transparent zoom. Use the same vector scene as
//! the map. Never copy a client, the desktop or any window title.
use super::*;
use crate::{
    effects::{self, SwitchStyle},
    ui::preferences::rounded,
};

#[derive(Default)]
pub(super) struct Flight {
    layer: glib::WeakRef<gtk::DrawingArea>,
    entering: Cell<bool>,
}

impl Flight {
    pub(super) fn cancel(&self) {
        self.entering.set(false);
        if let Some(layer) = self.layer.upgrade() {
            self.layer.set(None);
            if let Some(parent) = layer
                .parent()
                .and_then(|widget| widget.downcast::<gtk::Overlay>().ok())
            {
                parent.remove(&layer);
            }
        }
    }

    pub(super) fn entering(&self) -> bool {
        self.entering.get()
    }
}

impl View {
    pub(super) fn appear(self: &Rc<Self>) {
        let Some(shell) = self.host() else {
            return;
        };
        if !self.flight.entering() {
            self.animate(shell.project().id, false);
        }
    }

    pub(super) fn enter(self: &Rc<Self>, id: u64) {
        if self.flight.entering() {
            return;
        }
        if self.animate(id, true).is_none() {
            self.switch(id);
        }
    }

    fn motion(&self) -> Option<u16> {
        if !self.options.motion {
            return None;
        }
        let shell = self.host()?;
        let effect = effects::effective_switching(shell.gaming_active());
        (effect.workspace != SwitchStyle::Off).then_some(effect.duration_ms.min(155))
    }

    fn finish(self: &Rc<Self>, id: u64, layer: &gtk::DrawingArea) {
        if self.flight.layer.upgrade().as_ref() != Some(layer) {
            return;
        }
        let enter = self.flight.entering();
        self.flight.cancel();
        if enter {
            self.switch(id);
        }
    }

    fn animate(self: &Rc<Self>, id: u64, enter: bool) -> Option<()> {
        let duration = self.motion()?;
        let root = self.root.upgrade()?;
        let map = self
            .cards
            .borrow()
            .iter()
            .find(|c| c.id == Some(id))?
            .map
            .clone();
        let (x, y) = map.translate_coordinates(&root, 0, 0)?;
        let (w, h) = (map.allocated_width(), map.allocated_height());
        if w < 2 || h < 2 || y + h < 0 || y > root.allocated_height() {
            return None;
        }
        self.flight.cancel();
        let layer = gtk::DrawingArea::new();
        layer.set_widget_name("canvas-zoom-effect");
        layer.set_has_window(false);
        if let Some(a) = layer.accessible() {
            a.set_role(gtk::atk::Role::RedundantObject);
        }
        let windows = map::outlines(self, Some(id));
        let monitors = self.geometry.borrow().displays.clone();
        let step = Rc::new(Cell::new(if enter { 0. } else { 1. }));
        layer.connect_draw(glib::clone!(@strong step=>move|area,cr|{
            let t=step.get();
            let width=f64::from(w)+t*f64::from(area.allocated_width()-w);
            let height=f64::from(h)+t*f64::from(area.allocated_height()-h);
            let _=cr.save();
            cr.translate((1.-t)*f64::from(x),(1.-t)*f64::from(y));
            map::landscape(cr,Some(id),width,height,&monitors);
            for position in &windows{
                let r=position.marker(width as i32,height as i32);
                let (x,y,w,h)=(r.x().into(),r.y().into(),r.width().into(),r.height().into());
                rounded(cr,x,y,w,h,10.);
                cr.set_source_rgba(0.07,0.12,0.22,0.63);
                let _=cr.fill_preserve();
                cr.set_source_rgba(0.86,0.92,1.,0.85);
                cr.set_line_width(1.7);
                let _=cr.stroke();
            }
            let _=cr.restore();
            glib::Propagation::Stop
        }));
        root.add_overlay(&layer);
        root.set_overlay_pass_through(&layer, true);
        self.flight.layer.set(Some(&layer));
        self.flight.entering.set(enter);
        layer.show();

        let start = glib::monotonic_time();
        layer.add_tick_callback(glib::clone!(@weak self as view=>@default-return glib::ControlFlow::Break,move|area,clock|{
            let t=((clock.frame_time()-start).max(0) as f64)/(1000.*f64::from(duration));
            if t>=1. || view.motion().is_none(){
                view.finish(id,area);
                return glib::ControlFlow::Break;
            }
            let amount=if enter{effects::ease(t)}else{1.-effects::ease(t)};
            step.set(amount);
            if !enter{area.set_opacity((1.-t*t).clamp(0.,1.));}
            area.queue_draw();
            glib::ControlFlow::Continue
        }));
        // A hidden view may run out of frame ticks. An unmap or a newer
        // command invalidates this layer, so a timer can never revive it.
        glib::timeout_add_local_once(
            Duration::from_millis(u64::from(duration) + 50),
            glib::clone!(@weak self as view,@weak layer=>move||view.finish(id,&layer)),
        );
        Some(())
    }
}
