//! The feature has no timers or directory monitor until the user opts in.
//! Watch the parent because preferences are replaced via atomic rename.
//! Collect a burst of related changes once, after the last write.
use super::{timeline, Shell};
use crate::config;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[derive(Default)]
pub(in crate::shell) struct Watch {
    monitor: RefCell<Option<gio::FileMonitor>>,
    timer: RefCell<Option<glib::SourceId>>,
    generation: Cell<u64>,
    busy: Cell<bool>,
    again: Cell<bool>,
    pub(super) failed: Cell<bool>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.get_mut().take() {
            timer.remove();
        }
        if let Some(monitor) = self.monitor.get_mut().take() {
            monitor.cancel();
        }
    }
}

impl Shell {
    pub(in crate::shell) fn bind_timeline(self: &Rc<Self>) {
        if crate::session::recovery() {
            return;
        }
        let root = config::directory();
        let generation = self.timeline.generation.get();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let enabled = gio::spawn_blocking(move || timeline::History::enabled(&root)).await;
            if let Some(shell) = weak
                .upgrade()
                .filter(|s| s.timeline.generation.get() == generation)
            {
                if matches!(enabled, Ok(Ok(true))) {
                    shell.watch_timeline(true);
                }
            }
        });
    }

    pub(super) fn watch_timeline(self: &Rc<Self>, enabled: bool) {
        let watch = &self.timeline;
        watch.generation.set(watch.generation.get().wrapping_add(1));
        if !enabled || crate::session::recovery() {
            if let Some(monitor) = watch.monitor.take() {
                monitor.cancel();
            }
            if let Some(timer) = watch.timer.take() {
                timer.remove();
            }
            watch.again.set(false);
            watch.failed.set(false);
            return;
        }
        if watch.monitor.borrow().is_some() {
            return;
        }
        let dir = gio::File::for_path(config::directory());
        let Ok(monitor) =
            dir.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            watch.failed.set(true);
            return;
        };
        monitor.connect_changed(
            glib::clone!(@weak self as shell => move |_,source,target,_| {
                let selected=std::iter::once(source).chain(target).any(|path| path.basename()
                    .and_then(|name| name.to_str().map(timeline::watches)).unwrap_or(false));
                if selected {shell.timeline_changed();}
            }),
        );
        watch.monitor.replace(Some(monitor));
        self.timeline_changed();
    }

    fn timeline_changed(self: &Rc<Self>) {
        if let Some(id) = self.timeline.timer.take() {
            id.remove();
        }
        let id = glib::timeout_add_local_once(
            Duration::from_millis(1500),
            glib::clone!(@weak self as shell=>move||{
                shell.timeline.timer.take();
                if shell.timeline.monitor.borrow().is_none(){return;}
                if shell.timeline.busy.replace(true){
                    shell.timeline.again.set(true);
                    return;
                }
                let root=config::directory();
                let weak=Rc::downgrade(&shell);
                glib::MainContext::default().spawn_local(async move {
                    let result=gio::spawn_blocking(move||timeline::History::automatic_check(&root)).await;
                    if let Some(shell)=weak.upgrade(){
                        shell.timeline.busy.set(false);
                        if shell.timeline.monitor.borrow().is_none(){return;}
                        shell.timeline.failed.set(!matches!(result, Ok(Ok(_))));
                        if shell.timeline.again.replace(false) { shell.timeline_changed(); }
                    }
                });
            }),
        );
        self.timeline.timer.replace(Some(id));
    }
}
