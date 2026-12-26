//! A device service can ask a *different process* to display a password or
//! pairing window. An exclusive layer would draw over an ordinary toplevel
//! and take its keyboard. Let the compositor present the new client normally.
//! We never infer that a window is trustworthy, focus it by title, simulate
//! input or see the answer. In particular, client app IDs are not credentials.
use super::*;
use std::time::Instant;

pub(super) struct Watch {
    original: Vec<u32>,
    pending_window: Option<u32>,
    return_area: Option<gtk::EventBox>,
    expires: Instant,
}

impl Watch {
    /// Ignore focus/title changes to apps that were already on screen. Once
    /// a new client appears, only follow its lifetime. A second unrelated app
    /// should not keep Settings underneath indefinitely after the first exits.
    fn update(&mut self, now: Instant, visible: &[u32]) -> bool {
        if let Some(id) = self.pending_window {
            return visible.contains(&id);
        }
        if now < self.expires {
            self.pending_window = visible
                .iter()
                .find(|id| !self.original.contains(id))
                .copied();
            true
        } else {
            false
        }
    }
}

impl Shell {
    pub(super) fn bind_device_prompts(self: &Rc<Self>) {
        if self.nested {
            self.taskbar().windows().connect_tasks_changed(
                glib::clone!(@weak self as shell => move || {
                    shell.check_device_prompt();
                }),
            );
        }
    }

    pub(crate) fn begin_device_change(&self) {
        if !self.nested {
            return;
        }
        self.end_device_change();
        self.device_prompt.replace(Some(Watch {
            original: self.taskbar().windows().unminimized_ids(),
            pending_window: None,
            return_area: None,
            // Match the device worker's maximum lifetime.
            expires: Instant::now() + Duration::from_secs(50),
        }));
    }

    pub(crate) fn device_reply(&self, awaiting_activation: bool) {
        let mut slot = self.device_prompt.borrow_mut();
        let Some(watch) = slot.as_mut() else { return };
        if awaiting_activation {
            // NetworkManager can return before asking the secret agent.
            // Only an unresolved activation gets a short grace period.
            watch.expires = Instant::now() + Duration::from_secs(5);
        } else if watch.pending_window.is_none() {
            // A completed operation must not make a subsequent unrelated
            // window look like a dialog. An existing prompt can still need
            // the keyboard until it closes, even after its service replied.
            *slot = None;
        }
    }

    fn check_device_prompt(self: &Rc<Self>) {
        let Some(layers) = &self.layers else { return };
        let mut slot = self.device_prompt.borrow_mut();
        let Some(watch) = slot.as_mut() else { return };
        let active = watch.update(Instant::now(), &self.taskbar().windows().unminimized_ids());
        let pending = watch.pending_window;
        // GTK can reenter a signal while a surface is restacked.
        drop(slot);
        if !active {
            self.end_device_change();
        } else if let Some(id) = pending.filter(|_| !layers.is_behind_clients()) {
            // Wayland cannot tell us whether this really is a prompt. A
            // user can explicitly return to Settings with one click on its
            // exposed surface. Consume that click before any underlying
            // control (or a desktop widget) can act on it. Normal clients
            // remain above this layer and receive their own input directly.
            let area = gtk::EventBox::new();
            area.set_widget_name("device-return");
            area.set_visible_window(false);
            area.connect_button_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Stop, move |_, _| {
                shell.end_device_change();
                glib::Propagation::Stop
            }));
            if let Some(watch) = self.device_prompt.borrow_mut().as_mut() {
                watch.return_area = Some(area.clone());
            }
            self.stage.add_overlay(&area);
            area.show();
            layers.behind_clients(true);
            // COSMIC can already mark the dialog active while the old layer
            // still has the keyboard. Reassert only the compositor's own
            // selection, after its window event and our layer change flush.
            glib::idle_add_local_once(glib::clone!(@weak self as shell => move || {
                let current = shell.device_prompt.borrow().as_ref().and_then(|w| w.pending_window);
                let windows = shell.taskbar().windows();
                if current == Some(id) && windows.active_id() == Some(id) {
                    windows.activate(id);
                }
            }));
        }
    }

    pub(crate) fn end_device_change(&self) {
        if let Some(area) = self
            .device_prompt
            .take()
            .and_then(|watch| watch.return_area)
        {
            self.stage.remove(&area);
            if let Some(layers) = &self.layers {
                layers.behind_clients(false);
                self.update_overlays();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_new_window_during_the_request_can_hold_settings_back() {
        let now = Instant::now();
        let late = now + Duration::from_secs(60);
        let mut watch = Watch {
            original: vec![17, 23],
            pending_window: None,
            return_area: None,
            expires: now + Duration::from_secs(5),
        };
        assert!(watch.update(now, &[23, 17]));
        assert_eq!(watch.pending_window, None);
        assert!(watch.update(now, &[23, 30]));
        assert_eq!(watch.pending_window, Some(30));
        assert!(watch.update(late, &[17, 30, 31]));
        assert!(!watch.update(late, &[17, 31]));
        watch.pending_window = None;
        assert!(!watch.update(late, &[45]));
        assert_eq!(watch.pending_window, None);
    }
}
