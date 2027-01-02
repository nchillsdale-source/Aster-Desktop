//! In a Plasma window all controls live in a single GTK overlay. Under
//! COSMIC the same widgets occupy separate wallpaper, panel and popup
//! surfaces. Their positions are always in output-local logical pixels.
use super::*;
use crate::nested::Layers;

impl Shell {
    pub(super) fn layout(self: &Rc<Self>) {
        let panel = Panel::new(self, &self.launcher);
        let _ = self.panel.set(panel.clone());
        self.watch_hints(&panel.root);
        self.watch_preview_windows();
        self.stage.add_overlay(&self.terminal.widget());
        if let Some(layers) = &self.layers {
            self.window.add(&self.board.canvas);
            let base = ui::vbox(0);
            base.style_context().add_class("layer-stage");
            self.stage.add(&base);
            layers.controls.add(&self.stage);
            // Map content separately so a later focus repair can show just
            // the layer window, preserving hidden fields and drawer state.
            self.stage.show_all();
            layers.track_shadow(&self.stage, &self.terminal.widget());
            let holder = gtk::Overlay::new();
            holder.add(&panel.root);
            panel.attach_wave(&holder);
            layers.panel.add(&holder);
            if crate::session::standalone() {
                layers.watch_outputs(&self.window, &self.board);
            }
            layers.panel.show_all();
            // A monitor rebind can replace the Wayland surface without a
            // size change. The replacement starts accepting clicks everywhere.
            layers
                .controls
                .connect_map(glib::clone!(@weak self as shell => move |_| shell.input_regions()));
            layers.controls.connect_size_allocate(
                glib::clone!(@weak self as shell => move |_,_|shell.input_regions()),
            );
        } else {
            let root = gtk::Overlay::new();
            self.protect_transition_input();
            root.style_context().add_class("aster");
            root.add(&self.stage);
            self.stage.add(&self.board.canvas);
            root.add_overlay(&panel.root);
            panel.attach_wave(&root);
            self.window.add(&root);
        }
        let drawer = self.terminal.widget();
        drawer.connect_visible_notify(glib::clone!(@weak self as shell => move |_| {
            shell.update_overlays();
            shell.taskbar().refresh();
        }));
        drawer.connect_size_allocate(glib::clone!(@weak self as shell => move |_,_| {
            shell.input_regions();
            shell.taskbar().refresh();
        }));
        if let Some(layers) = &self.layers {
            layers.controls.connect_is_active_notify(
                glib::clone!(@weak self as shell => move |win| {
                    if win.is_active() && !shell.menu_open() {
                        if let Some(layers)=&shell.layers {
                            layers.release_keyboard();
                        }
                    }
                    shell.taskbar().refresh();
                }),
            );
        }
        self.controls().connect_set_focus(
            glib::clone!(@weak self as shell => move |host, target| {
                // Preview tools share a GtkWindow. A late model reply or a
                // search completion may call grab_focus on a rebuilt field
                // behind the user's editor. Remember it for that tool's next
                // activation, without redirecting the user's keystrokes.
                // Pointer activation promotes the tool during capture first.
                if !shell.nested {
                    if let Some(widget) = target {
                        if let Some(covered) = shell.background.borrow().iter()
                            .find(|p| widget.is_ancestor(&p.layer)) {
                            covered.focus.set(Some(widget));
                            host.stop_signal_emission_by_name("set-focus");
                            return;
                        }
                    }
                }
                shell.taskbar().refresh();
            }),
        );
        self.controls().connect_focus(
            glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed,
                move |window, direction| shell.tool_focus(window, direction)),
        );
        self.panel_geometry(&panel);
        panel.refresh();
    }

    /// Framed tools share a GtkWindow with the terminal and, in preview
    /// mode, the desktop and taskbar. Let GTK handle keys inside each
    /// control first. When traversal reaches the window, wrap Tab within
    /// the current tool just as a separate application window would.
    fn tool_focus(&self, window: &gtk::Window, direction: gtk::DirectionType) -> glib::Propagation {
        use gtk::DirectionType::{TabBackward, TabForward};
        if !matches!(direction, TabForward | TabBackward) {
            return glib::Propagation::Proceed;
        }
        let Some(surface) = self
            .popup
            .borrow()
            .as_ref()
            .filter(|popup| popup.page.frame().is_some())
            .map(|popup| popup.surface.clone())
        else {
            return glib::Propagation::Proceed;
        };
        // A file picker, device prompt or other overlay can have its
        // own focus above this tool. Never pull it back into the frame.
        if !window
            .focused_widget()
            .is_some_and(|w| w.is_ancestor(&surface))
        {
            return glib::Propagation::Proceed;
        }
        if !surface.child_focus(direction) {
            window.set_focus(gtk::Widget::NONE);
            surface.child_focus(direction);
        }
        glib::Propagation::Stop
    }

    pub(super) fn controls(&self) -> &gtk::Window {
        self.layers
            .as_ref()
            .map_or(&self.window, |layers| &layers.controls)
    }

    /// Panel and drawer coordinates both start at the top-left of the
    /// usable desktop. Its persistent canvas excludes GTK's native title
    /// and shadow, and spans the whole output even when the COSMIC controls
    /// surface is hidden.
    pub(crate) fn desktop_area(&self) -> &gtk::Overlay {
        &self.board.canvas
    }

    pub(super) fn taskbar(&self) -> &Rc<Panel> {
        self.panel
            .get()
            .expect("the panel is attached before input handlers")
    }

    pub fn has_popup(&self) -> bool {
        self.popup
            .borrow()
            .as_ref()
            .is_some_and(|p| p.host.as_ref().is_none_or(|w| w.is_active()))
    }

    pub fn panel_geometry(&self, panel: &Panel) {
        let reserved = panel.reserve();
        let (top, bottom) = if panel.top() {
            (reserved, 0)
        } else {
            (0, reserved)
        };
        // Keep widget positions stable while a panel slides away. A hidden
        // panel should never make the clock jump or hide a card's drag area
        // when it returns. App windows can still use the entire output.
        let full = panel.height();
        if let Some(banner) = self.banner.upgrade() {
            Self::position_banner(&banner, panel.top(), full);
        }
        self.board.set_insets(
            if panel.top() { full } else { 0 },
            if panel.top() { 0 } else { full },
        );
        if let Some(popup) = self.popup.borrow().as_ref() {
            if popup.anchor_x.get().is_some() {
                // A button can move without resizing the popup's own layer.
                // Reposition once after GTK has allocated the panel children.
                let x = panel.anchor_x(popup.page);
                if x.is_some() && popup.anchor_x.replace(x) != x {
                    glib::idle_add_local_once(
                        glib::clone!(@weak popup.layer as layer => move || layer.queue_resize()),
                    );
                }
            } else if matches!(popup.page, Page::Desktop(..))
                || popup.page.frame().is_some()
                || matches!(popup.page, Page::Palette | Page::Overview | Page::Canvas)
            {
                // This runs from GTK's size-allocate signal. Invalidating the
                // same layout unconditionally would schedule a new frame
                // forever and leave drawing permanently one frame behind.
                let inset = (panel.top(), panel.height());
                if popup.panel_inset.replace(inset) != inset {
                    glib::idle_add_local_once(
                        glib::clone!(@weak popup.layer as layer => move || layer.queue_resize()),
                    );
                }
            } else {
                self.place_popup(&popup.surface, popup.page);
            }
        }
        self.terminal.set_insets(top, bottom);
        if let Some(layers) = &self.layers {
            layers.reserve(panel.top(), reserved);
            let w = &panel.root;
            // GTK retains the largest requested window size by default.
            // Shrink with the edge target. Wave's transparent margin gives
            // the icons room to paint without reserving or claiming input.
            let layer_height =
                |w: &gtk::EventBox| w.allocated_height() + w.margin_top() + w.margin_bottom();
            if layers.panel.is_mapped() && layers.panel.allocated_height() != layer_height(w) {
                glib::idle_add_local_once(
                    glib::clone!(@weak layers.panel as surface, @weak w => move || {
                        if surface.is_mapped() && surface.allocated_height() != layer_height(&w) {
                            surface.resize(surface.allocated_width(),layer_height(&w).max(1));
                        }
                    }),
                );
            }
            if let Some((x, y)) = w.translate_coordinates(&layers.panel, 0, 0) {
                Layers::input(
                    &layers.panel,
                    Some((x, y, w.allocated_width(), w.allocated_height())),
                );
            }
            self.input_regions();
        }
        for popup in self.background.borrow().iter().filter(|p| p.host.is_none()) {
            if popup.panel_inset.replace((panel.top(), full)) != (panel.top(), full) {
                popup.layer.queue_resize();
            }
        }
    }

    pub fn terminal_rect(&self) -> Option<(i32, i32, i32, i32)> {
        if !self.terminal.is_visible() {
            return None;
        }
        let widget = self.terminal.widget();
        let (x, y) = widget.translate_coordinates(&self.stage, 0, 0)?;
        Some((x, y, widget.allocated_width(), widget.allocated_height()))
    }

    pub fn terminal_focused(&self) -> bool {
        self.terminal.focused() && self.controls().is_active()
    }

    fn input_regions(&self) {
        let (Some(layers), Some(panel)) = (&self.layers, self.panel.get()) else {
            return;
        };
        if !layers.controls.is_mapped() {
            return;
        }
        let rect = if self.menu_open() {
            let width = layers.controls.allocated_width();
            let height = layers.controls.allocated_height();
            let reserve = panel.height();
            let y = if panel.top() { reserve } else { 0 };
            Some((0, y, width, height - reserve))
        } else {
            self.terminal_rect()
        };
        // An idle layer, hint or notification must let every click through.
        Layers::input(&layers.controls, rect);
    }

    pub(super) fn update_overlays(&self) {
        if let Some(layers) = &self.layers {
            let popup = self.menu_open();
            // Read the drawer's own requested visibility. gtk_widget_is_visible
            // also checks ancestors and would deadlock the first show while
            // this very layer is still hidden.
            layers.overlay(popup || self.terminal.widget().get_visible(), popup);
            self.input_regions();
        }
    }

    /// Anchor button popups, including the calendar, to the actual control
    /// that opened them. GTK measures the contents again when font scale,
    /// month names, screen dimensions or Start layout change.
    pub(super) fn anchor_popup(&self, layer: &gtk::Overlay, page: Page) {
        let panel = Rc::downgrade(self.taskbar());
        layer.connect_get_child_position(move |host, child| {
            let panel = panel.upgrade()?;
            let center = panel.anchor_x(page)?;
            const GAP: i32 = 12;
            let w = host.allocated_width();
            let h = host.allocated_height();
            // Before the first layer configure GTK may give us a 1×1
            // placeholder. Never ask the calendar to fit inside its border.
            let (min_width, ideal_width) = child.preferred_width();
            let width = ideal_width.min((w - 2 * GAP).max(min_width));
            let inset = panel.height() + GAP;
            let (min_height, ideal_height) = child.preferred_height_for_width(width);
            let height = ideal_height.min((h - inset - GAP).max(min_height));
            // Center over the button unless this would cross the screen
            // edge. Keep the same gap both above and below the panel.
            let x = (center - width / 2).clamp(GAP, (w - GAP - width).max(GAP));
            let y = if panel.top() {
                inset
            } else {
                (h - inset - height).max(GAP)
            };
            Some(gdk::Rectangle::new(x, y, width, height))
        });
    }

    /// Keep quick command search in the usable center, clear of the panel.
    pub(super) fn fit_center(&self, layer: &gtk::Overlay, size: (i32, i32)) {
        let panel = Rc::downgrade(self.taskbar());
        layer.connect_get_child_position(move |host, _| {
            let bar = panel.upgrade()?;
            let width = host.allocated_width();
            let height = host.allocated_height() - bar.height();
            // The first layer-shell configure can be a 1×1 placeholder.
            // Leave the child at its natural size until the real allocation.
            if width < 100 || height < 100 {
                return None;
            }
            let w = size.0.min((width - 24).max(1));
            let h = size.1.min((height - 24).max(1));
            let y = (height - h) / 2 + if bar.top() { bar.height() } else { 0 };
            Some(gdk::Rectangle::new((width - w) / 2, y, w, h))
        });
    }

    pub(super) fn place_popup(&self, surface: &gtk::Box, page: Page) {
        use gtk::Align::{Center, End, Start};
        let bar = self.taskbar();
        let vertical = if bar.top() { Start } else { End };
        let (x, y) = match page {
            Page::Quick | Page::Power | Page::Quit | Page::Widgets(_) | Page::Taskbar => {
                (Center, Center)
            }
            Page::Menu | Page::MenuSettings => (Start, vertical),
            _ => (End, vertical),
        };
        surface.set_halign(x);
        surface.set_valign(y);
        // Center Quick Launcher in the whole screen. Other panels fit in the
        // usable space so controls remain reachable in a compact window.
        let inset = if matches!(page, Page::Quick | Page::Quit) {
            0
        } else {
            bar.height()
        };
        surface.set_margin_top(12 + if bar.top() { inset } else { 0 });
        surface.set_margin_bottom(12 + if bar.top() { 0 } else { inset });
    }
}
