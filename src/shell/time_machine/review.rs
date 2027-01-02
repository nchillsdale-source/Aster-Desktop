//! Restoring windows is a live compositor operation. Restoring settings
//! waits for the exclusive startup transaction and has a separate button.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

impl Page {
    pub(super) fn compare(
        self: &Rc<Self>,
        point: Point,
        earlier: Option<Vec<timeline::Change>>,
        index: usize,
    ) {
        if !self.start() {
            return;
        }
        self.message(tr("Comparing saved preferences…"), false);
        let root = config::directory();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || Review::read(&root, point))
                .await
                .unwrap_or_else(|_| Err(FAILED.into()));
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.finish();
            if page.attached().is_none() {
                return;
            }
            match result {
                Ok(review) => page.review(review, earlier, index),
                Err(e) => page.message(tr(&e), true),
            }
        });
    }

    fn back(self: &Rc<Self>, index: usize) -> gtk::Button {
        let back = action("timeline-back", "Back to Timeline", false);
        ui::picker::bind_cancel(&back);
        back.connect_clicked(glib::clone!(@weak self as page=>move |b|{
            if b.is_mapped() {
                page.return_index.set(Some(index));
                page.update(Edit::Open,"",None);
            }
        }));
        back
    }

    fn review(
        self: &Rc<Self>,
        review: Review,
        earlier: Option<Vec<timeline::Change>>,
        index: usize,
    ) {
        self.reset();
        self.message("", false);
        let head = row();
        let back = self.back(index);
        head.add(&back);
        let heading = ui::vbox(2);
        heading.add(&ui::paragraph(&title(&review.point), "pref-title"));
        heading.add(&note(&stamp(&review.point)));
        head.pack_start(&heading, true, true, 0);
        self.body.add(&head);
        if let Some(changes) = earlier.filter(|c| !c.is_empty()) {
            let previous = gtk::Expander::new(None);
            previous.set_label_widget(Some(&ui::paragraph(
                tr("Changes since the previous checkpoint"),
                "pref-caption",
            )));
            previous.set_widget_name("timeline-earlier");
            previous.set_height_request(44);
            ui::accessible_name(&previous, tr("Changes since the previous checkpoint"));
            let list = ui::vbox(5);
            for c in changes {
                list.add(&note(&format!(
                    "{} · {}   {}",
                    tr(c.group),
                    c.label(),
                    c.values()
                )));
            }
            previous.add(&list);
            self.body.add(&previous);
        }

        if let Some(positions) = &review.point.arrangement {
            self.arrangement(positions);
        }
        let point = review.point.clone();
        let details = group(tr("Saved settings"));
        if review.changes.is_empty() {
            details.add(&note("These settings match the current profile."));
        } else {
            details.add(&note("Current value → checkpoint value. Select individual settings to restore on the next start. Other settings keep their latest values."));
            if review.blocked {
                details.add(&note("Open Backup & Restore to check the recovery plan."));
            }
        }
        self.body.add(&details);
        if !review.changes.is_empty() {
            self.choices(review, &details);
        }
        let remove = action("timeline-delete", "Delete Checkpoint…", false);
        remove.connect_clicked(glib::clone!(@weak self as page =>move |b|if b.is_mapped(){page.remove(Some(point.clone()),&[])}));
        self.body.add(&remove);
        self.body.show_all();
        focus(&back);
    }

    fn choices(self: &Rc<Self>, review: Review, details: &gtk::Box) {
        let blocked = review.blocked;
        let total = review.changes.len();
        let all = action("timeline-select", "Select All Changes", false);
        all.set_sensitive(!blocked);
        let count_label = ui::paragraph(&count(0), "pref-value");
        count_label.set_widget_name("timeline-count");
        let line = row();
        line.add(&all);
        line.pack_start(&count_label, true, true, 0);
        details.add(&line);
        let submit = action("timeline-restore", "Restore on Next Start", true);
        submit.set_sensitive(false);
        let selected = Rc::new(std::cell::RefCell::new(BTreeSet::new()));
        let mut boxes = Vec::new();
        let mut previous = "";
        let mut part = ui::vbox(0);
        for change in &review.changes {
            if previous != change.group {
                previous = change.group;
                part = group(tr(change.group));
                self.body.add(&part);
            }
            let id = change.id.clone();
            let title = change.label();
            let values = change.values();
            let button = gtk::CheckButton::new();
            button.set_widget_name(&format!("timeline-field-{id}"));
            button.style_context().add_class("pref-check");
            button.set_height_request(44);
            button.set_sensitive(!blocked);
            let label = ui::vbox(2);
            label.add(&ui::paragraph(&title, "pref-caption"));
            label.add(&note(&values));
            button.add(&label);
            ui::accessible_name(
                &button,
                &format!("{} · {title} · {values}", tr(change.group)),
            );
            button.connect_toggled(
                glib::clone!(@strong selected,@weak submit,@weak all,@weak count_label=>move |c|{
                    let n={
                        let mut keys=selected.borrow_mut();
                        if c.is_active(){keys.insert(id.clone());}else{keys.remove(&id);}
                        keys.len()
                    };
                    count_label.set_text(&count(n));
                    submit.set_sensitive(n>0 && !blocked);
                    let text=tr(if n==total {"Clear Selection"}else{"Select All Changes"});
                    all.set_label(text);
                    ui::accessible_name(&all,text);
                }),
            );
            part.add(&button);
            boxes.push(button.downgrade());
        }
        all.connect_clicked(glib::clone!(@strong selected=>move|b|{
            if !b.is_mapped() || !b.is_sensitive(){return;}
            let value=selected.borrow().len()!=total;
            for button in &boxes{
                if let Some(button)=button.upgrade(){button.set_active(value);}
            }
        }));
        let review = Rc::new(review);
        submit.connect_clicked(glib::clone!(@weak self as page=>move |b|{
            if !b.is_mapped() || !b.is_sensitive() || page.current().is_none(){return;}
            let chosen=selected.borrow().clone();
            page.schedule(review.clone(),chosen);
        }));
        self.body.add(&submit);
        self.body.add(&note("You can cancel before signing out. After a restore, use Review Undo in Backup & Restore."));
    }

    fn schedule(self: &Rc<Self>, review: Rc<Review>, keys: BTreeSet<String>) {
        if !self.start() {
            return;
        }
        let root = config::directory();
        let weak = Rc::downgrade(self);
        // Read and compare in the worker. Only the active page may submit
        // the final, small plan, serialized with Backup & Restore on GTK.
        let review = (*review).clone();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || review.prepare(&root, keys))
                .await
                .unwrap_or_else(|_| Err(FAILED.into()));
            let Some(this) = weak.upgrade() else {
                return;
            };
            this.finish();
            if this.current().is_none() {
                this.message(
                    tr("Restore interrupted. Review your selection and try again."),
                    true,
                );
                return;
            }
            match result.and_then(|plan| plan.schedule(&config::directory())) {
                Ok(()) => this.update(
                    Edit::Open,
                    "Restore scheduled. Reopen Aster to apply the selected settings.",
                    Some("pending"),
                ),
                Err(reason) => {
                    this.message(tr(&reason), true);
                    focus_notice(&this.note);
                }
            }
        });
    }

    fn arrangement(self: &Rc<Self>, arrangement: &Arrangement) {
        let card = group(tr("Window positions"));
        self.body.add(&card);
        if self.project != arrangement.project {
            card.add(&note(
                "Switch to the original workspace to review and restore windows.",
            ));
            return;
        }
        let mut outputs = BTreeMap::<&str, Vec<&crate::shell::Slot>>::new();
        for slot in &arrangement.slots {
            outputs.entry(&slot.key.output).or_default().push(slot);
        }
        for (output, slots) in outputs {
            let row = row();
            let labels = ui::vbox(3);
            labels.add(&ui::paragraph(
                &crate::text::external_label(output, 160),
                "pref-caption",
            ));
            let diagram = gtk::DrawingArea::new();
            diagram.set_size_request(144, 90);
            diagram.set_halign(gtk::Align::Start);
            diagram.set_valign(gtk::Align::Start);
            let mut rects = vec![];
            for slot in slots {
                let name = crate::text::external_label(&slot.key.app, 160);
                let [x, y, w, h] = slot.rect.map(|n| (n + 50) / 100);
                labels.add(&note(&format!(
                    "{name} · {}  {}% × {}%  ·  {}% / {}%",
                    slot.key.ordinal + 1,
                    w,
                    h,
                    x,
                    y
                )));
                rects.push(slot.rect);
            }
            // Mirror each app's size and position above in text. A diagram
            // is a fixed illustration and never contains a live thumbnail.
            ui::accessible_name(&diagram, tr("Saved window layout"));
            diagram.connect_draw(move |area, cr| {
                let w = area.allocated_width() as f64;
                let h = area.allocated_height() as f64;
                cr.set_source_rgb(0.065, 0.08, 0.11);
                cr.rectangle(0., 0., w, h);
                let _ = cr.fill();
                cr.set_line_width(1.6);
                for rect in &rects {
                    let [x, y, a, b] = rect.map(|n| f64::from(n) / 10_000.);
                    cr.rectangle(
                        3. + x * (w - 6.),
                        3. + y * (h - 6.),
                        (a * (w - 6.)).max(2.),
                        (b * (h - 6.)).max(2.),
                    );
                    cr.set_source_rgba(0.5, 0.82, 1., 0.17);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgb(1., 0.78, 0.60);
                    let _ = cr.stroke();
                }
                glib::Propagation::Proceed
            });
            row.add(&diagram);
            row.pack_start(&labels, true, true, 0);
            card.add(&row);
        }
        card.add(&note("Width × height and left / top are percentages of the usable display. Only matching open windows on the same display will move."));
        let apply = action("timeline-arrange", "Restore Windows Now", false);
        apply.set_sensitive(windows::can_arrange());
        let status = status("timeline-arrange-status");
        let slots = arrangement.slots.clone();
        apply.connect_clicked(glib::clone!(@weak self as page,@weak status=>move |button|{
            if !button.is_mapped() || !button.is_sensitive() || !page.start(){return;}
            let n=slots.len();
            status.set_text(tr("Waiting for the window manager…"));
            status.show();
            windows::arrange(slots.clone(),glib::clone!(@weak page,@weak status=>move|moved|{
                page.finish();
                if page.attached().is_none(){return;}
                let text=match moved{
                    Some(0)=>tr("No matching windows are open on this display.").to_owned(),
                    Some(m)=>format!("{} · {m} / {n}. {}",tr("Windows restored"),tr("Press Super+Ctrl+Z to undo.")),
                    None=>tr("Window management is unavailable. Try Refresh.").to_owned()
                };
                status.set_text(&text);
                focus_notice(&status);
            }));
        }));
        card.add(&apply);
        card.add(&status);
    }

    pub(super) fn remove(self: &Rc<Self>, point: Option<Point>, ids: &[String]) {
        if self.current().is_none() {
            return;
        }
        self.reset();
        self.message("", false);
        let card = group(tr(if point.is_some() {
            "Delete this checkpoint?"
        } else {
            "Clear the entire timeline?"
        }));
        if let Some(p) = &point {
            card.add(&note(&format!("{} · {}", title(p), stamp(p))));
        }
        card.add(&note(if point.is_some(){"Current settings and scheduled restores stay unchanged."}else{
            "Delete all manual and automatic checkpoints for this profile and turn off automatic checkpoints. Scheduled restores stay unchanged."
        }));
        let cancel = action("timeline-keep", "Cancel", false);
        ui::picker::bind_cancel(&cancel);
        cancel.connect_clicked(
            glib::clone!(@weak self as page => move |_|page.update(Edit::Open,"",Some("first"))),
        );
        let ok = action(
            "timeline-confirm-delete",
            if point.is_some() {
                "Delete Checkpoint"
            } else {
                "Clear Timeline"
            },
            false,
        );
        let ids = ids.to_vec();
        ok.connect_clicked(glib::clone!(@weak self as page=>move|b|{
            if b.is_mapped() && b.is_sensitive() && page.current().is_some(){
                if let Some(p)=&point {
                    page.update(Edit::Delete(Box::new(p.clone())),"Checkpoint deleted.",Some("name"));
                }else{
                    page.update(Edit::Clear(ids.clone()),"Timeline cleared.",Some("name"));
                }
            }
        }));
        let actions = row();
        actions.add(&cancel);
        actions.add(&ok);
        card.add(&actions);
        self.body.add(&card);
        self.body.show_all();
        focus(&cancel);
    }
}

fn focus_notice(label: &gtk::Label) {
    label.set_can_focus(true);
    focus(label);
}
