//! Optional visual feedback for the existing focus transaction. A positive
//! KMS report, a matching hardware EGL device and a usable GL scene are all
//! required. No GL setup or compositor round trip on the shortcut path.
mod art;
mod display;
mod geometry;
mod view;

use super::*;
use crate::{
    accessibility,
    effects::{self, SwitchStyle},
    shell::settings::windows::{carousel_device, Device},
    ui::preferences::Observers,
};
use view::View;

#[derive(Default)]
pub(super) struct Carousel {
    status: Cell<Status>,
    generation: Cell<u64>,
    scene: RefCell<Option<Rc<View>>>,
    editors: Observers,
    editor: glib::WeakRef<gtk::Box>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
enum Status {
    #[default]
    Idle,
    Checking,
    Preview,
    SafeMode,
    Software,
    Unconfirmed,
    Failed,
    Ready,
}

impl Status {
    fn session(nested: bool, standalone: bool, recovery: bool, software: bool) -> Self {
        if recovery {
            Self::SafeMode
        } else if !nested || !standalone {
            Self::Preview
        } else if software {
            Self::Software
        } else {
            Self::Idle
        }
    }

    fn message(self) -> Option<&'static str> {
        Some(match self {
            Self::Idle | Self::Checking => "Classic is active while Aster checks 3D support.",
            Self::Preview => {
                "Classic is selected. 3D needs an Aster login with hardware acceleration."
            }
            Self::SafeMode => "Safe Mode uses Classic.",
            Self::Software => "Software rendering uses Classic. 3D needs hardware acceleration.",
            Self::Unconfirmed => {
                "Classic is active. Aster could not confirm desktop hardware acceleration."
            }
            Self::Failed => {
                "Classic is active. Aster could not start 3D on the desktop graphics device."
            }
            Self::Ready => return None,
        })
    }
}

fn software_requested(libgl: &str, gdk: &str, gallium: &str) -> bool {
    ["1", "true", "yes", "on"]
        .iter()
        .any(|s| libgl.eq_ignore_ascii_case(s))
        || gdk
            .split([':', ',', ' ', '\t', ';'])
            .any(|s| s.eq_ignore_ascii_case("disable"))
        || crate::svg::software_renderer(gallium)
}

impl Carousel {
    fn view(&self) -> Option<Rc<View>> {
        self.scene.borrow().clone()
    }

    pub(super) fn hide(&self) {
        if let Some(view) = self.view() {
            view.hide();
        }
    }
}

impl Shell {
    fn motion_blocker(&self) -> Option<&'static str> {
        if self.presenting() {
            Some("Presentation Mode uses Classic and hides window titles.")
        } else if accessibility::reduce_motion() {
            Some("Reduce Motion pauses 3D. Alt+Tab uses Classic.")
        } else if self.gaming_active() {
            Some("Gaming Mode pauses 3D. Alt+Tab uses Classic.")
        } else if !effects::preferences().enabled {
            Some("Turn on Desktop Effects to use the 3D carousel.")
        } else if effects::switching().alt_tab == SwitchStyle::Off {
            Some("Choose an Alt+Tab animation under Switching to use 3D.")
        } else {
            None
        }
    }

    pub(in crate::shell) fn carousel_blocker(&self) -> Option<&'static str> {
        self.motion_blocker()
            .or_else(|| self.overview.carousel.status.get().message())
    }

    pub(in crate::shell) fn carousel_available(&self) -> bool {
        self.carousel_blocker().is_none()
    }

    pub(in crate::shell) fn observe_carousel(&self, page: &gtk::Box, update: impl Fn() + 'static) {
        self.overview.carousel.editor.set(Some(page));
        self.overview.carousel.editors.observe(page, update);
        let owner = self.owner.clone();
        page.connect_map(move |_| {
            if let Some(shell) = owner.upgrade() {
                shell.check_carousel(true);
            }
        });
        let owner = self.owner.clone();
        page.connect_unmap(move |_| {
            if let Some(shell) = owner.upgrade() {
                // A user who chose Classic needs no resident GL switcher.
                if !effects::switcher().carousel
                    && matches!(
                        shell.overview.carousel.status.get(),
                        Status::Checking | Status::Ready
                    )
                {
                    shell.invalidate_carousel(Status::Idle);
                }
            }
        });
    }

    pub(super) fn bind_carousel(self: &Rc<Self>) {
        self.taskbar().windows().connect_switcher_dismissed(
            glib::clone!(@weak self as shell => move || { shell.dismiss_carousel(); }),
        );
        self.window
            .connect_destroy(glib::clone!(@weak self as shell => move |_| {
                shell.end_cycle();
                if let Some(scene) = shell.overview.carousel.scene.take() {
                    scene.detach();
                }
            }));
        let var = |key| std::env::var(key).unwrap_or_default();
        let status = Status::session(
            self.nested,
            crate::session::standalone(),
            crate::session::recovery(),
            software_requested(
                &var("LIBGL_ALWAYS_SOFTWARE"),
                &var("GDK_GL"),
                &var("GALLIUM_DRIVER"),
            ),
        );
        self.overview.carousel.status.set(status);
        if status != Status::Idle {
            return;
        }
        // Invalidate a result (including a pending reply) on output changes.
        // A hybrid laptop may switch to a different primary GPU on docking.
        if let Some(screen) = self.stage.screen() {
            screen.connect_monitors_changed(glib::clone!(@weak self as shell => move |_| {
                // Do not replay a selected title on the panel display if
                // its original output disappeared or moved during a turn.
                shell.dismiss_carousel();
                shell.invalidate_carousel(Status::Idle);
                shell.check_carousel(false);
            }));
        }
        accessibility::observe_motion(
            self.taskbar(),
            &self.window,
            glib::clone!(@weak self as shell => move |_| shell.refresh_carousel()),
        );
        glib::idle_add_local_once(glib::clone!(@weak self as shell => move || {
            shell.check_carousel(false);
        }));
    }

    /// Recheck a previously unavailable device when the user explicitly
    /// visits Desktop Effects. Never poll or retry on every Tab press.
    fn check_carousel(self: &Rc<Self>, settings: bool) {
        let carousel = &self.overview.carousel;
        if self.quitting.get()
            || self.motion_blocker().is_some()
            || (!settings
                && !effects::switcher().carousel
                && !carousel
                    .editor
                    .upgrade()
                    .is_some_and(|page| page.is_mapped()))
        {
            return;
        }
        match carousel.status.get() {
            Status::Idle => {}
            Status::Unconfirmed | Status::Failed if settings => {}
            _ => return,
        }
        let generation = carousel.generation.get();
        carousel.status.set(Status::Checking);
        carousel.editors.notify();
        carousel_device(glib::clone!(@weak self as shell => move |device| {
            let carousel = &shell.overview.carousel;
            if shell.quitting.get() || carousel.generation.get() != generation {
                return;
            }
            let status = match device {
                Device::Unknown => Status::Unconfirmed,
                Device::Software => Status::Software,
                Device::Drm(_) if shell.motion_blocker().is_some() => Status::Idle,
                Device::Drm(node) => {
                    if let Some(scene) = View::attach(&shell, &node) {
                        carousel.scene.replace(Some(scene));
                        Status::Ready
                    } else {
                        Status::Failed
                    }
                }
            };
            carousel.status.set(status);
            carousel.editors.notify();
        }));
    }

    pub(in crate::shell) fn refresh_carousel(&self) {
        if let Some(shell) = self.owner.upgrade() {
            if !shell.carousel_available() || !effects::switcher().carousel {
                shell.restore_classic();
            } else if let Some(view) = shell.overview.carousel.view().filter(|v| v.active()) {
                view.refresh_live(&shell);
            }
            shell.check_carousel(false);
            shell.overview.carousel.editors.notify();
        }
    }

    /// Defer hierarchy changes until GTK has finished drawing. A callback
    /// belonging to an old output must never tear down a new working view.
    fn carousel_failed(self: &Rc<Self>, view: &Rc<View>) {
        glib::idle_add_local_once(glib::clone!(@weak self as shell, @weak view => move || {
            if shell.overview.carousel.view().is_some_and(|current| Rc::ptr_eq(&current, &view)) {
                shell.invalidate_carousel(Status::Failed);
            }
        }));
    }

    fn invalidate_carousel(self: &Rc<Self>, status: Status) {
        let carousel = &self.overview.carousel;
        carousel
            .generation
            .set(carousel.generation.get().wrapping_add(1));
        carousel.status.set(status);
        self.restore_classic();
        if let Some(view) = carousel.scene.take() {
            view.detach();
        }
        carousel.editors.notify();
    }

    /// Preserve the existing immediate activation and timeout even when a
    /// live 3D frame fails. Do not reissue focus or advance the MRU ring.
    fn restore_classic(self: &Rc<Self>) {
        let Some(view) = self.overview.carousel.view().filter(|view| view.active()) else {
            return;
        };
        let reverse = view.reverse.get();
        view.hide();
        if let Some((id, index, count, title)) = self.carousel_selection() {
            self.classic_hint(id, index, count, reverse, &title);
        }
    }

    fn carousel_selection(&self) -> Option<(u32, usize, usize, String)> {
        let (id, index, count) = {
            let history = self.overview.history.borrow();
            let id = history.selected?;
            let index = history.ring.iter().position(|w| *w == id)?;
            (id, index, history.ring.len())
        };
        let title = self.taskbar().windows().title(id)?;
        Some((id, index, count, self.switcher_caption(&title)))
    }

    /// Some apps finalize their metadata on focus. Update it in place
    /// without spinning, restarting the timer or activating.
    pub(super) fn reconcile_carousel(&self) -> bool {
        let Some(view) = self.overview.carousel.view().filter(|view| view.active()) else {
            return true;
        };
        if !view.all_live(&self.taskbar().tasks().cycle_ids()) {
            return false;
        }
        let Some((_, index, count, title)) = self.carousel_selection() else {
            return false;
        };
        view.reconcile(self, index, count, &title)
    }

    pub(super) fn present_carousel(
        self: &Rc<Self>,
        active: Option<u32>,
        id: u32,
        index: usize,
        count: usize,
        reverse: bool,
        title: &str,
    ) -> bool {
        let carousel = &self.overview.carousel;
        if count < 2 || !effects::switcher().carousel || !self.carousel_available() {
            carousel.hide();
            return false;
        }
        let Some(view) = carousel.view() else {
            return false;
        };
        let cards = {
            let history = self.overview.history.borrow();
            if history.ring.get(index) != Some(&id) {
                return false;
            }
            geometry::neighborhood(&history.ring, index)
        };
        if !view.present(self, active, cards, index, reverse, title) {
            view.hide();
            return false;
        }
        true
    }

    /// Keep auto-hide and covered-window policies intact on other outputs.
    pub(crate) fn carousel_on_panel(&self) -> bool {
        self.overview
            .carousel
            .view()
            .is_some_and(|v| v.active() && v.on_panel())
    }

    /// Only a visible carousel accepts its compositor dismissal. A stale
    /// event must never close a different tool or the Classic indicator.
    pub(crate) fn dismiss_carousel(&self) -> bool {
        if !self.overview.carousel.view().is_some_and(|v| v.active()) {
            return false;
        }
        self.end_cycle();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_requires_layered_standalone_hardware_outside_recovery() {
        for bits in 0..16 {
            let on = |bit| bits & (1 << bit) != 0;
            let status = Status::session(on(0), on(1), on(2), on(3));
            assert_eq!(status == Status::Idle, bits == 3);
            // Even a valid session still requires the concrete GL proof.
            assert!(status.message().is_some());
        }
        assert!(Status::Ready.message().is_none());
        for request in ["1", "TRUE", "Yes", "on"] {
            assert!(software_requested(request, "", ""));
        }
        assert!(software_requested("", "gles,disable", ""));
        assert!(software_requested("", "", "llvmpipe"));
        assert!(!software_requested("0", "gles", ""));
    }
}
