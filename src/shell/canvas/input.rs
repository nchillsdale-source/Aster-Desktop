//! Pointer, keyboard and drag actions all go through these ownership
//! checks. Never act on a label, list slot or old project assignment.
use super::*;

impl View {
    pub(super) fn bind(self: &Rc<Self>) {
        self.minus.connect_clicked(
            glib::clone!(@weak self as view =>move|_|view.zoom(view.scale.get()-20)),
        );
        self.reset
            .connect_clicked(glib::clone!(@weak self as view =>move|_|view.zoom(100)));
        self.plus.connect_clicked(
            glib::clone!(@weak self as view =>move|_|view.zoom(view.scale.get()+20)),
        );
        self.cancel
            .connect_clicked(glib::clone!(@weak self as view =>move|_|view.cancel_move()));
        self.previous
            .connect_clicked(glib::clone!(@weak self as view =>move|_|view.page(false)));
        self.next
            .connect_clicked(glib::clone!(@weak self as view =>move|_|view.page(true)));
        self.bind_wheel(&self.scroll);
        self.scroll
            .connect_size_allocate(glib::clone!(@weak self as view=>move|_,_|{
                if view.layout()!=view.shape.get(){
                    glib::idle_add_local_once(glib::clone!(@weak view=>move||view.resize()));
                }
            }));
    }

    pub(super) fn bind_wheel(self: &Rc<Self>, scroll: &gtk::ScrolledWindow) {
        let wheel = Cell::new(0.);
        scroll.connect_scroll_event(glib::clone!(@weak self as view => @default-return glib::Propagation::Proceed,move |_,e|{
            if !e.state().contains(Mod::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            let amount=match e.direction(){
                gdk::ScrollDirection::Up=>1.,
                gdk::ScrollDirection::Down=>-1.,
                _=>wheel.get()-e.delta().1.clamp(-1.,1.),
            };
            if amount.abs()>=1. {
                wheel.set(0.);
                view.zoom(view.scale.get()+if amount>0.{20}else{-20});
            }else{wheel.set(amount);}
            glib::Propagation::Stop
        }));
    }

    pub(super) fn focused(&self) -> Option<Focus> {
        for card in self.cards.borrow().iter() {
            if card.head.is_focus() {
                return Some(Focus::Desk(card.id));
            }
            for row in &card.rows {
                if row.open.is_focus() {
                    return Some(Focus::Row(row.target, false));
                }
                if row.move_to.as_ref().is_some_and(|b| b.is_focus()) {
                    return Some(Focus::Row(row.target, true));
                }
            }
        }
        None
    }

    pub(super) fn focus(&self, want: Focus) {
        let button = {
            let cards = self.cards.borrow();
            let target = cards.iter().find_map(|card| match want {
                Focus::Desk(id) => (id == card.id).then_some(&card.head),
                Focus::Row(target, action) => {
                    card.rows.iter().find(|r| r.target == target).map(|row| {
                        if action {
                            row.move_to.as_ref().unwrap_or(&row.open)
                        } else {
                            &row.open
                        }
                    })
                }
            });
            target
                .filter(|b| b.is_sensitive())
                .or_else(|| {
                    cards
                        .iter()
                        .find(|card| card.head.is_sensitive())
                        .map(|card| &card.head)
                })
                .cloned()
        };
        if let Some(button) = button {
            button.grab_focus();
        } else {
            self.reset.grab_focus();
        }
    }

    fn zoom(self: &Rc<Self>, level: i32) {
        let next = level.clamp(MIN, MAX);
        if self.host().is_none() || self.scale.replace(next) == next {
            return;
        }
        let focus = self.focused();
        self.shape.set(self.layout());
        self.render(focus);
        // Keep the last zoom command reachable when a limit is hit.
        if focus.is_none() && (next == MIN || next == MAX) {
            self.reset.grab_focus();
        }
    }

    fn page(self: &Rc<Self>, forward: bool) {
        let start = self.offset.get();
        let size = self.shape.get().capacity();
        let at = if forward {
            start + size
        } else {
            start.saturating_sub(size)
        };
        self.select(at);
    }

    fn select(self: &Rc<Self>, index: usize) {
        let end = self.scene.borrow().desks.len().saturating_sub(1);
        let index = index.min(end);
        let Some(id) = self.scene.borrow().desks.get(index).map(|d| d.id) else {
            return;
        };
        let focus = Focus::Desk(id);
        if (self.offset.get()..self.offset.get() + self.shape.get().capacity()).contains(&index) {
            self.focus(focus);
        } else {
            self.render(Some(focus));
        }
    }

    pub(super) fn key(self: &Rc<Self>, event: &gdk::EventKey) -> bool {
        let state = event.state();
        let k = event.keyval().to_lower();
        if self.host().is_none()
            || state.intersects(Mod::MOD1_MASK | Mod::MOD4_MASK | Mod::SUPER_MASK | Mod::META_MASK)
        {
            return false;
        }
        if state.contains(Mod::CONTROL_MASK) {
            match k {
                key::plus | key::equal | key::KP_Add => self.zoom(self.scale.get() + 20),
                key::minus | key::KP_Subtract => self.zoom(self.scale.get() - 20),
                key::_0 | key::KP_0 => self.zoom(100),
                key::m if !state.contains(Mod::SHIFT_MASK) => {
                    if let Some(Focus::Row(target, _)) = self.focused() {
                        self.begin_move(target);
                    } else if self.moving.get().is_none() {
                        self.status(tr("Focus a window, then press Ctrl+M."));
                    }
                }
                _ => return false,
            }
            return true;
        }
        if state.contains(Mod::SHIFT_MASK) {
            return false;
        }
        let focus = self.focused();
        match k {
            key::Escape if self.moving.get().is_some() => self.cancel_move(),
            key::Page_Up => self.page(false),
            key::Page_Down => self.page(true),
            key::Home => self.select(0),
            key::End => self.select(usize::MAX),
            key::Return | key::KP_Enter | key::space => match focus {
                Some(Focus::Desk(id)) => self.choose(id),
                Some(Focus::Row(target, true)) => self.begin_move(target),
                Some(Focus::Row(target, false)) => self.open(target),
                None => return false,
            },
            key::Up | key::Down | key::Left | key::Right => {
                let Some(Focus::Desk(id)) = focus else {
                    return false;
                };
                let Some(n) = self.scene.borrow().desk(id) else {
                    return false;
                };
                let columns = self.shape.get().columns;
                self.select(match k {
                    key::Up => n.saturating_sub(columns),
                    key::Down => n + columns,
                    key::Left => n.saturating_sub(1),
                    _ => n + 1,
                });
            }
            _ => return false,
        }
        true
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag_source
            .upgrade()
            .is_some_and(|b| b.is_mapped() && b.style_context().has_class("task-moving"))
    }

    pub(super) fn bind_drag(self: &Rc<Self>, button: &gtk::Button, target: Target) {
        let Target::Window(_, from) = target else {
            return;
        };
        ui::reorder::bind(
            button,
            self.drag_epoch.clone(),
            glib::clone!(@weak self as view,@weak button=>@default-return Vec::new(),move||{
                view.drag_source.set(Some(&button));
                let cards=view.cards.borrow();
                cards.iter().filter(|c|c.id!=from)
                    .map(|c|(c.id,c.root.clone().upcast())).collect()
            }),
            glib::clone!(@weak self as view=>move|to|view.assign(target,to)),
        );
    }

    fn live(&self, shell: &Shell, target: Target) -> bool {
        self.scene.borrow().revision == shell.workspace_revision.get()
            && match target {
                Target::Window(id, from) => shell.taskbar().tasks().matches_window(id, from),
                Target::Tool(page) => {
                    shell
                        .background
                        .borrow()
                        .iter()
                        .any(|p| p.host.is_none() && p.page == page)
                        || shell.minimized.borrow().iter().any(|p| p.page == page)
                }
            }
    }

    fn stale(self: &Rc<Self>) {
        self.cancel_move();
        self.status(tr("This window changed. Select it again."));
        self.queue(true);
    }

    pub(super) fn begin_move(self: &Rc<Self>, target: Target) {
        let Some(shell) = self.host() else {
            return;
        };
        let Target::Window(_, from) = target else {
            return;
        };
        if !self.live(&shell, target) {
            self.stale();
            return;
        }
        if !self.scene.borrow().find(target).is_some_and(|w| w.movable) {
            return;
        }
        // Prefer a different card on this page. A one-card layout can
        // still reach every destination through the pager or arrows.
        let next = self
            .cards
            .borrow()
            .iter()
            .find(|c| c.id != from)
            .map(|c| c.id)
            .or_else(|| {
                self.scene
                    .borrow()
                    .desks
                    .iter()
                    .find(|d| d.id != from)
                    .map(|d| d.id)
            })
            .unwrap_or(from);
        self.moving.set(Some(target));
        self.render(Some(Focus::Desk(next)));
    }

    fn cancel_move(self: &Rc<Self>) {
        if let Some(target) = self.moving.take() {
            self.render(Some(Focus::Row(target, true)));
        }
    }

    fn assign(self: &Rc<Self>, target: Target, to: Project) {
        let Some(shell) = self.host() else {
            return;
        };
        let Target::Window(id, from) = target else {
            return;
        };
        if to == from {
            self.cancel_move();
            return;
        }
        let allowed = {
            let scene = self.scene.borrow();
            scene.desk(to).is_some() && scene.find(target).is_some_and(|w| w.movable)
        };
        if !allowed || !self.live(&shell, target) || !shell.taskbar().tasks().assign(id, to) {
            self.stale();
            return;
        }
        self.moving.set(None);
        let scene = Scene::capture(&shell, self.options);
        let label = scene
            .desk(to)
            .map(|n| scene.desks[n].label.clone())
            .unwrap_or_default();
        self.scene.replace(scene);
        self.render(Some(Focus::Row(Target::Window(id, to), false)));
        self.status(&format!("{} · {label}", tr("Window moved")));
    }

    pub(super) fn choose(self: &Rc<Self>, id: Project) {
        if let Some(target) = self.moving.get() {
            self.assign(target, id);
        } else if let Some(id) = id {
            self.enter(id);
        } else {
            let first = self
                .scene
                .borrow()
                .desks
                .iter()
                .find(|d| d.id.is_none())
                .and_then(|d| d.items.first())
                .map(|w| w.target);
            if let Some(target) = first {
                self.focus(Focus::Row(target, false));
            } else {
                self.status(tr("Drop a window here to share it across projects."));
            }
        }
    }

    pub(super) fn switch(self: &Rc<Self>, id: u64) {
        let Some(shell) = self.host() else {
            return;
        };
        if shell.workspace_revision.get() != self.scene.borrow().revision
            || self.scene.borrow().desk(Some(id)).is_none()
        {
            self.queue(true);
            self.status(tr("Workspaces changed. Choose a desktop again."));
            return;
        }
        if let Err(error) = shell.switch_workspace(id) {
            shell.message(&error);
        } else {
            shell.close_page(Page::Canvas);
        }
    }

    pub(super) fn open(self: &Rc<Self>, target: Target) {
        let Some(shell) = self.host() else {
            return;
        };
        if self.moving.get().is_some() {
            return;
        }
        if !self.live(&shell, target) {
            self.stale();
            return;
        }
        match target {
            Target::Tool(page) => shell.show(page),
            Target::Window(id, from) => {
                if let Some(project) = from.filter(|p| *p != shell.project().id) {
                    if let Err(error) = shell.switch_workspace(project) {
                        shell.message(&error);
                        return;
                    }
                }
                if shell.taskbar().tasks().matches_window(id, from) {
                    shell.yield_to_application();
                    shell.taskbar().windows().activate(id);
                }
            }
        }
    }
}
