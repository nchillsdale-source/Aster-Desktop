//! The notification bell always opens the inbox. Inspecting hardware or
//! managing tasks never marks a notification read or depends on its count.
use super::*;
use crate::locale::tr;

impl Shell {
    pub(super) fn setup_status(self: &Rc<Self>) {
        self.notifications
            .connect_count(glib::clone!(@weak self as shell => move |count| {
                shell.unread.set(count);
                shell.taskbar().unread(count);
            }));
        self.notifications
            .connect_toast(glib::clone!(@weak self as shell => move |head,body,ms| {
                shell.banner(head,body,ms);
            }));
    }

    pub(crate) fn toggle_status(self: &Rc<Self>) {
        self.toggle(Page::Status(true));
    }

    pub(super) fn status(self: &Rc<Self>, inbox: bool) -> gtk::Widget {
        let root = ui::vbox(12);
        root.set_widget_name("aster-status");
        let usable = self.window.allocated_height() - self.taskbar().height() - 80;
        // Leave the fifth shortcut and the full Bluetooth label enough
        // space at 125% text size. The shell reserves the outer margins.
        let width = (self.window.allocated_width() - 76).clamp(1, 507);
        // The monitor keeps its tab pages stable. The inbox instead asks
        // for the current rows' height, so it can grow and shrink with
        // incoming and dismissed notifications. The popup anchor caps
        // both surfaces above the visible taskbar or raised Dock.
        root.set_size_request(width, if inbox { -1 } else { usable.clamp(1, 521) });
        let close = ui::icon_button(
            "window-close-symbolic",
            tr(if inbox {
                "Close Notifications"
            } else {
                "Close System Monitor"
            }),
        );
        close.connect_clicked(glib::clone!(@weak self as shell => move |_|shell.close()));
        if inbox {
            root.pack_start(&self.notifications.center(Some(&close)), true, true, 0);
        } else {
            // These are shortcuts, not switches. Opening the tray alone must
            // never enable a radio, scan for networks or alter live audio.
            let quick = ui::hbox(7);
            quick.set_homogeneous(true);
            quick.set_widget_name("status-links");
            for (id, label, icon, action) in [
                ("network", "Network", "aster-wifi", "Network Settings"),
                (
                    "bluetooth",
                    "Bluetooth",
                    "aster-bluetooth",
                    "Bluetooth Settings",
                ),
                ("audio", "Sound", "aster-speaker", "Sound Settings"),
                ("power", "Power", "aster-battery", "Power Settings"),
                (
                    "portals",
                    "Sharing",
                    "aster-share",
                    "Screen Sharing Settings",
                ),
            ] {
                let button = gtk::Button::new();
                button.set_widget_name(&format!("status-{id}"));
                button.style_context().add_class("status-link");
                ui::accessible_name(&button, tr(action));
                button.set_tooltip_text(Some(tr(action)));
                let tile = ui::vbox(5);
                tile.set_halign(gtk::Align::Center);
                tile.add(&ui::icon(icon, 21));
                tile.add(&ui::label(tr(label), "status-link-text"));
                button.add(&tile);
                button.connect_clicked(glib::clone!(@weak self as shell => move |b| {
                    if b.is_mapped() { shell.show_setting(id); }
                }));
                button.connect_key_press_event(glib::clone!(@weak quick => @default-return glib::Propagation::Proceed, move |b,event| {
                    if b.is_mapped() && plain(event) {
                        let items = quick.children();
                        let Some(at) = items.iter().position(|item| item.is_focus()) else {
                            return glib::Propagation::Proceed;
                        };
                        let next = match event.keyval() {
                            key::Right => (at+1) % items.len(),
                            key::Left => (at+items.len()-1) % items.len(),
                            key::Home => 0,
                            key::End => items.len()-1,
                            _ => return glib::Propagation::Proceed,
                        };
                        items[next].grab_focus();
                        return glib::Propagation::Stop;
                    }
                    glib::Propagation::Proceed
                }));
                quick.add(&button);
            }
            let monitor = crate::tray::system::monitor(self, Some((&quick, &close)));
            root.pack_start(&monitor, true, true, 0);
        }
        root.upcast()
    }

    /// Leave room for the full panel even while it is folded away. The
    /// banner should stay put as the user reveals a hidden Dock.
    pub(super) fn position_banner(block: &gtk::Box, top: bool, height: i32) {
        let inset = height + 16;
        block.set_valign(if top {
            gtk::Align::Start
        } else {
            gtk::Align::End
        });
        block.set_margin_top(if top { inset } else { 0 });
        block.set_margin_bottom(if top { 0 } else { inset });
    }

    /// User applications control this plain text. Keep it out of approval
    /// surfaces, don't accept input or focus, and never parse it as markup.
    pub(super) fn banner(&self, title: &str, text: &str, ms: u32) {
        if let Some(source) = self.banner_timeout.take() {
            source.remove();
        }
        if let Some(old) = self.banner.upgrade() {
            self.stage.remove(&old);
        }
        self.banner.set(None);
        if ms == 0 || self.presenting() || self.has_popup() {
            return;
        }
        let block = ui::vbox(5);
        block.style_context().add_class("desktop-banner");
        block.set_widget_name("notification-banner");
        block.set_halign(gtk::Align::End);
        block.set_margin_end(16);
        let panel = self.taskbar();
        Self::position_banner(&block, panel.top(), panel.height());
        let head = ui::short(title, "notification-heading", 39);
        head.set_single_line_mode(true);
        block.add(&head);
        if !text.is_empty() {
            let body = ui::paragraph(text, "notification-body");
            body.set_max_width_chars(41);
            body.set_lines(3);
            body.set_ellipsize(pango::EllipsizeMode::End);
            block.add(&body);
        }
        self.stage.add_overlay(&block);
        self.stage.set_overlay_pass_through(&block, true);
        self.raise_hint();
        block.show_all();
        if let Some(layers) = &self.layers {
            layers.show_hint();
        }
        self.banner.set(Some(&block));
        let timer = self.banner_timeout.clone();
        let id = glib::timeout_add_local_once(
            Duration::from_millis(ms.min(10_000) as u64),
            glib::clone!(@weak self.stage as stage, @weak block => move || {
                timer.take();
                if block.parent().is_some() {stage.remove(&block);}
            }),
        );
        self.banner_timeout.replace(Some(id));
    }
}

fn plain(event: &gdk::EventKey) -> bool {
    !event.state().intersects(
        Mod::CONTROL_MASK
            | Mod::MOD1_MASK
            | Mod::SHIFT_MASK
            | Mod::SUPER_MASK
            | Mod::META_MASK
            | Mod::MOD4_MASK,
    )
}
