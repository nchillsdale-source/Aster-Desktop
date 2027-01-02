//! A drag is a draft only. Every operation has a keyboard equivalent
//! through the region picker and labelled numeric fields.
use super::super::{action, entry, workspace_label};
use super::*;
use crate::ui::{self, preferences as pref};
use gtk::{gdk, prelude::*};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
enum Drag {
    Draw([i32; 2]),
    Move([i32; 2], Region),
    Resize(Region),
}

fn restrict(mut r: Region, changed: usize) -> Region {
    for axis in 0..2 {
        r[axis] = r[axis].clamp(0, UNIT - MIN_ZONE);
        r[axis + 2] = r[axis + 2].clamp(MIN_ZONE, UNIT);
        if axis == changed {
            r[axis + 2] = r[axis + 2].min(UNIT - r[axis]);
        } else {
            r[axis] = r[axis].min(UNIT - r[axis + 2]);
        }
    }
    r
}

impl Drag {
    fn rect(self, [x, y]: [i32; 2]) -> Region {
        match self {
            Self::Draw([a, b]) => restrict([x.min(a), y.min(b), (x - a).abs(), (y - b).abs()], 4),
            Self::Move([a, b], [u, v, w, h]) => restrict([u + x - a, v + y - b, w, h], 4),
            Self::Resize([u, v, _, _]) => restrict(
                [
                    u,
                    v,
                    (x - u).clamp(MIN_ZONE, UNIT - u),
                    (y - v).clamp(MIN_ZONE, UNIT - v),
                ],
                4,
            ),
        }
    }
}

pub(super) struct Editor {
    pub(super) scope: Scope,
    source: gtk::Label,
    prefs: RefCell<Profiles>,
    draft: RefCell<Vec<Region>>,
    current: Cell<usize>,
    busy: Cell<bool>,
    enabled: gtk::CheckButton,
    layout: gtk::ComboBoxText,
    title: gtk::Entry,
    canvas: gtk::DrawingArea,
    picker: gtk::ComboBoxText,
    fields: [gtk::SpinButton; 4],
    add: gtk::Button,
    remove: gtk::Button,
    reset: gtk::Button,
    delete: gtk::Button,
    confirm: Cell<bool>,
    save: gtk::Button,
    status: gtk::Label,
    drag: Cell<Option<Drag>>,
}

fn combo(name: &str, label: &'static str) -> gtk::ComboBoxText {
    let c = gtk::ComboBoxText::new();
    c.set_widget_name(name);
    c.set_hexpand(true);
    if let Some(a) = c.accessible() {
        a.set_name(tr(label));
    }
    for cell in c.cells() {
        if let Ok(text) = cell.downcast::<gtk::CellRendererText>() {
            text.set_ellipsize(gtk::pango::EllipsizeMode::End);
            text.set_max_width_chars(24);
        }
    }
    c
}

impl Editor {
    pub(super) fn editing(&self) -> bool {
        *self.draft.borrow() != self.prefs.borrow().current()
    }

    pub(super) fn message(&self, msg: &'static str) {
        self.status.set_text(tr(msg));
        self.status.set_visible(!msg.is_empty());
    }

    fn disarm(&self) {
        self.confirm.set(false);
        self.delete.set_label(tr("Delete Layout"));
    }

    fn reload(&self) {
        let (prefs, inherited) = Profiles::read(self.scope.project);
        self.open(prefs, inherited);
    }

    fn show_source(&self, inherited: bool) {
        self.source.set_text(tr(if inherited {
            "Using Home’s zones. Editing or cycling layouts saves a copy for this workspace."
        } else {
            "Changes to these zones apply only to this workspace."
        }));
    }

    pub(super) fn open(&self, prefs: Profiles, inherited: bool) {
        self.show_source(inherited);
        self.busy.set(true);
        self.disarm();
        self.drag.set(None);
        self.enabled.set_active(prefs.enabled);
        // Rebuilding a mapped GTK combo clears keyboard focus. Keep the
        // model intact when stepping through existing layouts.
        let previous = self.prefs.borrow();
        if self
            .layout
            .model()
            .is_none_or(|m| m.iter_n_children(None) as usize != prefs.count())
            || previous.count() != prefs.count()
            || (0..prefs.count()).any(|i| previous.name(i) != prefs.name(i))
        {
            self.layout.remove_all();
            for i in 0..prefs.count() {
                self.layout
                    .append_text(&crate::windows::caption(prefs.name(i)));
            }
        }
        drop(previous);
        self.layout.set_active(Some(prefs.active as u32));
        self.title.set_text(if prefs.active >= PRESETS.len() {
            prefs.name(prefs.active)
        } else {
            ""
        });
        self.draft.replace(prefs.current().to_vec());
        self.prefs.replace(prefs);
        self.current.set(0);
        self.busy.set(false);
        self.refresh();
    }

    fn refresh(&self) {
        self.busy.set(true);
        let regions = self.draft.borrow();
        let i = self.current.get().min(regions.len().saturating_sub(1));
        self.current.set(i);
        if self
            .picker
            .model()
            .is_none_or(|m| m.iter_n_children(None) as usize != regions.len())
        {
            self.picker.remove_all();
            for index in 0..regions.len() {
                self.picker
                    .append_text(&format!("{} {}", tr("Zone"), index + 1));
            }
        }
        self.picker.set_sensitive(!regions.is_empty());
        self.picker
            .set_active((!regions.is_empty()).then_some(i as u32));
        for (j, field) in self.fields.iter().enumerate() {
            field.set_sensitive(!regions.is_empty());
            if let Some(rect) = regions.get(i) {
                field.set_value(f64::from(rect[j]) / 100.);
            }
        }
        let dirty = self.editing();
        self.layout.set_sensitive(!dirty);
        self.delete
            .set_sensitive(!dirty && self.prefs.borrow().active >= PRESETS.len());
        self.reset.set_sensitive(dirty);
        self.remove.set_sensitive(!regions.is_empty());
        self.add.set_sensitive(regions.len() < MAX_ZONES);
        self.save.set_sensitive(!regions.is_empty());
        self.canvas.queue_draw();
        self.busy.set(false);
    }

    fn change(&self) {
        self.disarm();
        self.refresh();
        self.message(if self.editing() {
            "Save or reset your edits before switching layouts."
        } else {
            ""
        });
    }

    fn persist(&self, next: Profiles) {
        if let Err(msg) = next.persist(&self.scope) {
            self.message(msg);
            self.busy.set(true);
            self.enabled.set_active(self.prefs.borrow().enabled);
            self.layout
                .set_active(Some(self.prefs.borrow().active as u32));
            self.busy.set(false);
            return;
        }
        self.open(next, false);
        self.message("Layout saved.");
    }

    fn commit(&self) {
        let mut next = self.prefs.borrow().clone();
        if let Err(msg) = next.save_named(&self.title.text(), &self.draft.borrow()) {
            self.message(msg);
            if !valid_id(&self.title.text()) {
                self.title.grab_focus();
            }
            return;
        }
        self.persist(next);
    }

    fn draw(&self, cr: &gtk::cairo::Context, w: f64, h: f64) {
        cr.set_source_rgb(0.055, 0.067, 0.095);
        let _ = cr.paint();
        let unit = f64::from(UNIT);
        let zones = self.draft.borrow();
        let mut badges = Vec::new();
        for (i, &[x, y, width, height]) in zones.iter().enumerate() {
            let (x, y) = (f64::from(x) * w / unit, f64::from(y) * h / unit);
            let (ww, hh) = (f64::from(width) * w / unit, f64::from(height) * h / unit);
            let selected = i == self.current.get();
            let edge = (ww.min(hh) / 4.).min(4.);
            let radius = (ww.min(hh) / 5.).min(8.);
            pref::rounded(
                cr,
                x + edge,
                y + edge,
                ww - 2. * edge,
                hh - 2. * edge,
                radius,
            );
            if selected {
                cr.set_source_rgba(0.33, 0.218, 0.183, 0.94);
            } else {
                cr.set_source_rgba(0.115, 0.152, 0.21, 0.9);
            }
            let _ = cr.fill_preserve();
            if selected {
                cr.set_source_rgb(1., 0.725, 0.555);
            } else {
                cr.set_source_rgb(0.63, 0.72, 0.84);
            }
            cr.set_line_width(if selected { 2.5 } else { 1.2 });
            let _ = cr.stroke();
            if selected {
                let side = (ww.min(hh) * 0.32).min(10.);
                cr.rectangle(x + ww - side - edge, y + hh - side - edge, side, side);
                let _ = cr.fill();
            }
            if ww >= 22. && hh >= 23. {
                // Draw the numbers last. Prefer the centre, then the
                // corners if a later zone covers the centre point.
                let dx = (ww * 0.5).min(20.);
                let dy = (hh * 0.5).min(20.);
                let candidates = [
                    (x + ww / 2., y + hh / 2.),
                    (x + dx, y + dy),
                    (x + ww - dx, y + dy),
                    (x + dx, y + hh - dy),
                    (x + ww - dx, y + hh - dy),
                ];
                let point = candidates
                    .iter()
                    .copied()
                    .find(|(cx, cy)| {
                        zones[i + 1..].iter().all(|&[left, top, width, height]| {
                            *cx + 13. < f64::from(left) * w / unit
                                || *cx - 13. > f64::from(left + width) * w / unit
                                || *cy + 13. < f64::from(top) * h / unit
                                || *cy - 13. > f64::from(top + height) * h / unit
                        })
                    })
                    .unwrap_or(candidates[1]);
                badges.push((i, selected, point));
            }
        }
        cr.set_font_size(15.);
        for (i, selected, (x, y)) in badges {
            if selected {
                cr.set_source_rgb(1., 0.725, 0.555);
            } else {
                cr.set_source_rgb(0.18, 0.235, 0.32);
            }
            cr.arc(x, y, 11., 0., std::f64::consts::TAU);
            let _ = cr.fill();
            let number = (i + 1).to_string();
            if let Ok(extent) = cr.text_extents(&number) {
                cr.move_to(
                    x - extent.width() / 2. - extent.x_bearing(),
                    y - extent.height() / 2. - extent.y_bearing(),
                );
                if selected {
                    cr.set_source_rgb(0.12, 0.08, 0.055);
                } else {
                    cr.set_source_rgb(1., 0.976, 0.95);
                }
                let _ = cr.show_text(&number);
            }
        }
    }

    fn point(&self, (x, y): (f64, f64)) -> [i32; 2] {
        let axis = |p: f64, size: i32| {
            (p * 100. / f64::from(size.max(1))).round().clamp(0., 100.) as i32 * 100
        };
        [
            axis(x, self.canvas.allocated_width()),
            axis(y, self.canvas.allocated_height()),
        ]
    }

    fn press(&self, point: [i32; 2], draw: bool) {
        let mut zones = self.draft.borrow_mut();
        let [x, y] = point;
        let hit = zones
            .iter()
            .rposition(|&[u, v, w, h]| u <= x && x <= u + w && v <= y && y <= v + h);
        if let Some(i) = hit.filter(|_| !draw) {
            self.current.set(i);
            let r = zones[i];
            let near_corner = (r[0] + r[2] - x) * self.canvas.allocated_width() <= UNIT * 18
                && (r[1] + r[3] - y) * self.canvas.allocated_height() <= UNIT * 18;
            self.drag.set(Some(if near_corner {
                Drag::Resize(r)
            } else {
                Drag::Move(point, r)
            }));
        } else if zones.len() < MAX_ZONES {
            self.current.set(zones.len());
            self.drag.set(Some(Drag::Draw(point)));
            zones.push(Drag::Draw(point).rect(point));
        }
        drop(zones);
        self.change();
    }

    fn bind(self: &Rc<Self>) {
        self.enabled
            .connect_toggled(glib::clone!(@weak self as e => move |c| {
                if e.busy.get() {return}
                let mut next = e.prefs.borrow().clone();
                next.enabled = c.is_active();
                if let Err(msg) = next.persist(&e.scope) {
                    e.busy.set(true);
                    c.set_active(!next.enabled);
                    e.busy.set(false);
                    e.message(msg);
                } else {
                    e.prefs.replace(next);
                    e.show_source(false);
                }
            }));
        self.layout
            .connect_changed(glib::clone!(@weak self as e => move |layout| {
                if e.busy.get() {return}
                let Some(i) = layout.active() else {return};
                let mut next=e.prefs.borrow().clone();
                if (i as usize)<next.count() && next.active != i as usize && !e.editing() {
                    next.active = i as usize;
                    e.persist(next);
                }
            }));
        self.picker
            .connect_changed(glib::clone!(@weak self as e => move |c| {
                if !e.busy.get() {
                    if let Some(i)=c.active() {
                        if e.current.replace(i as usize)!=i as usize {e.refresh()}
                    }
                }
            }));
        self.add
            .connect_clicked(glib::clone!(@weak self as e => move |_| {
                let mut zones=e.draft.borrow_mut();
                if zones.len()>=MAX_ZONES {return}
                let i=zones.len();
                e.current.set(i);
                let p=300+400*(i as i32);
                zones.push([p,p,4000,4000]);
                drop(zones);
                e.change();
                e.fields[0].grab_focus();
            }));
        self.remove
            .connect_clicked(glib::clone!(@weak self as e => move |_| {
                let mut zones=e.draft.borrow_mut();
                let i=e.current.get();
                if i<zones.len() {zones.remove(i);}
                drop(zones);
                e.change();
                if !e.remove.is_sensitive() {e.add.grab_focus();}
            }));
        self.reset
            .connect_clicked(glib::clone!(@weak self as e => move |_| {
                e.reload();
                e.layout.grab_focus();
                e.message("");
            }));
        self.delete
            .connect_clicked(glib::clone!(@weak self as e => move |b| {
                let mut p=e.prefs.borrow().clone();
                if p.active<PRESETS.len() {return}
                if !e.confirm.replace(true) {
                    b.set_label(tr("Confirm Delete"));
                    e.message("Select Confirm Delete to remove this custom layout.");
                    return
                }
                p.custom.remove(p.active-PRESETS.len());
                p.active=0;
                e.persist(p);
                e.layout.grab_focus();
            }));
        self.save
            .connect_clicked(glib::clone!(@weak self as e => move |_| e.commit()));
        self.title
            .connect_activate(glib::clone!(@weak self as e => move |_| e.commit()));
        for (i, f) in self.fields.iter().enumerate() {
            f.connect_value_changed(glib::clone!(@weak self as e => move |button| {
                if e.busy.get() {return}
                let mut zones=e.draft.borrow_mut();
                let Some(r)=zones.get_mut(e.current.get()) else {return};
                r[i]=(button.value()*100.).round() as i32;
                *r=restrict(*r,i);
                drop(zones);
                e.change();
            }));
        }
        self.canvas.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK,
        );
        self.canvas.connect_draw(
            glib::clone!(@weak self as e => @default-return glib::Propagation::Proceed, move |a,c| {
                e.draw(c,f64::from(a.allocated_width()),f64::from(a.allocated_height()));
                glib::Propagation::Stop
            }),
        );
        self.canvas.connect_button_press_event(
            glib::clone!(@weak self as e => @default-return glib::Propagation::Proceed,move |_,ev| {
                if ev.button()!=1 {return glib::Propagation::Proceed}
                e.press(e.point(ev.position()),ev.state().contains(gdk::ModifierType::SHIFT_MASK));
                glib::Propagation::Stop
            }),
        );
        self.canvas.connect_motion_notify_event(
            glib::clone!(@weak self as e => @default-return glib::Propagation::Proceed,move |_,ev| {
                if let Some(drag)=e.drag.get() {
                    if let Some(r)=e.draft.borrow_mut().get_mut(e.current.get()) {
                        *r=drag.rect(e.point(ev.position()));
                    }
                    e.canvas.queue_draw();
                }
                glib::Propagation::Stop
            }),
        );
        self.canvas.connect_button_release_event(
            glib::clone!(@weak self as e => @default-return glib::Propagation::Proceed,move |_,ev| {
                if ev.button()==1 && e.drag.take().is_some(){e.change();}
                glib::Propagation::Stop
            }),
        );
    }
}

pub(in crate::shell::settings) fn panel(shell: &Rc<Shell>) -> gtk::Widget {
    let page = ui::vbox(12);
    let (enabled,_)=crate::shell::settings::toggle("zones-enabled", "Use Custom Snap Zones",
        "Hold Shift while dragging a window. Super+Alt+1 through 9 moves it to a zone. Super+Alt+Z switches layouts.");
    let controls = pref::group("");
    let scope = Scope::new(shell);
    controls.add(&workspace_label(shell));
    let source = ui::paragraph("", "pref-help");
    source.set_widget_name("zones-source");
    if scope.project != 0 {
        controls.add(&source);
    }
    controls.add(&enabled);
    let field_labels = ["Left (%)", "Top (%)", "Width (%)", "Height (%)"];
    let e = Rc::new(Editor {
        scope,
        source,
        prefs: RefCell::default(),
        draft: RefCell::default(),
        current: Cell::new(0),
        busy: Cell::new(false),
        enabled,
        layout: combo("zones-layout", "Active layout"),
        title: entry("Layout name", "zones-name", 40),
        canvas: gtk::DrawingArea::new(),
        picker: combo("zones-picker", "Selected zone"),
        fields: std::array::from_fn(|i| {
            let f = gtk::SpinButton::with_range(
                if i < 2 { 0. } else { 5. },
                if i < 2 { 95. } else { 100. },
                1.,
            );
            f.set_digits(2);
            f.set_numeric(true);
            f.set_width_chars(6);
            f.set_widget_name(["zone-x", "zone-y", "zone-w", "zone-h"][i]);
            if let Some(a) = f.accessible() {
                a.set_name(tr(field_labels[i]));
            }
            f
        }),
        add: action("Add Zone", "zones-add", "secondary"),
        remove: action("Remove Zone", "zones-remove", "secondary"),
        reset: action("Reset Edits", "zones-reset", "secondary"),
        delete: action("Delete Layout", "zones-delete", "secondary"),
        confirm: Cell::new(false),
        save: action("Save Layout", "zones-save", "primary"),
        status: ui::paragraph("", "pref-help"),
        drag: Cell::new(None),
    });
    let bar = ui::hbox(6);
    bar.pack_start(&e.layout, true, true, 0);
    bar.add(&e.delete);
    controls.add(&bar);
    page.add(&controls);
    let card = pref::group(tr("Zone Editor"));
    card.add(&ui::paragraph(tr("Drag to move a zone or resize it from the lower-right corner. Shift-drag here to draw a new zone. Later zones take priority."),"pref-help"));
    e.canvas.set_widget_name("zones-preview");
    e.canvas.set_size_request(180, 176);
    if let Some(a) = e.canvas.accessible() {
        a.set_name(tr("Zone layout preview"));
        a.set_description(tr("Select a zone below to edit its position and size."));
    }
    card.add(&e.canvas);
    let row = ui::hbox(6);
    row.pack_start(&e.picker, true, true, 0);
    row.add(&e.add);
    row.add(&e.remove);
    card.add(&row);
    let grid = gtk::Grid::new();
    grid.set_column_homogeneous(true);
    grid.set_column_spacing(12);
    grid.set_row_spacing(6);
    for (i, field) in e.fields.iter().enumerate() {
        let item = ui::vbox(3);
        let label = ui::label(tr(field_labels[i]), "pref-help");
        label.set_mnemonic_widget(Some(field));
        item.add(&label);
        item.add(field);
        grid.attach(&item, i as i32 % 2, i as i32 / 2, 1, 1);
    }
    card.add(&grid);
    card.add(&ui::paragraph(
        tr("Use a new name to save a copy. Built-in layouts stay available."),
        "pref-help",
    ));
    card.add(&e.title);
    let buttons = ui::hbox(6);
    buttons.pack_start(&e.reset, true, true, 0);
    buttons.pack_start(&e.save, true, true, 0);
    card.add(&buttons);
    e.status.set_widget_name("zones-status");
    e.status.set_no_show_all(true);
    if let Some(a) = e.status.accessible() {
        a.set_role(gtk::atk::Role::Statusbar);
    }
    card.add(&e.status);
    page.add(&card);
    e.reload();
    e.bind();
    EDITOR.with_borrow_mut(|active| *active = Rc::downgrade(&e));
    page.connect_map(move |_| {
        if e.scope.current() && !e.editing() {
            e.reload();
        }
    });
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_zone_drag_handles_reverse_edges_and_constrained_sizes() {
        assert_eq!(
            Drag::Draw([7500, 9000]).rect([1200, 1100]),
            [1200, 1100, 6300, 7900]
        );
        assert_eq!(
            Drag::Move([400, 500], [0, 0, 2500, 5000]).rect([10000, 10000]),
            [7500, 5000, 2500, 5000]
        );
        assert_eq!(
            Drag::Resize([5000, 4000, 1000, 1000]).rect([0, 0]),
            [5000, 4000, 500, 500]
        );
        for x in 0..=100 {
            assert!(valid_zones(&[
                Drag::Draw([10000, 10000]).rect([x * 100, 10000])
            ]));
        }
    }
}
