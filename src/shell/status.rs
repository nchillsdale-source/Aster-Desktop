//! Access both pages from the same tray button. Opening System takes one
//! snapshot. Only viewing the inbox marks notification entries as read.
use super::*;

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
        let open = self
            .popup
            .borrow()
            .as_ref()
            .is_some_and(|p| matches!(p.page, Page::Status(_)));
        if open {
            self.close();
        } else {
            self.show(Page::Status(self.unread.get() > 0));
        }
    }

    pub(super) fn status(self: &Rc<Self>, inbox: bool) -> gtk::Widget {
        let root = ui::vbox(12);
        root.set_widget_name("aster-status");
        let usable = self.window.allocated_height() - self.taskbar().height() - 80;
        // Leave the fifth shortcut and the full Bluetooth label enough
        // space at 125% text size. The shell reserves the outer margins.
        let width = (self.window.allocated_width() - 76).clamp(455, 507);
        root.set_size_request(width, usable.clamp(300, 521));
        let tabs = ui::hbox(7);
        let group = ui::hbox(4);
        for (id, name, selected) in [
            ("device", "System", false),
            ("inbox", "Notifications", true),
        ] {
            let button = ui::button(name, "status-tab");
            button.set_widget_name(&format!("status-{id}"));
            if selected == inbox {
                button.style_context().add_class("selected");
                if inbox {
                    // The fallback GTK tab chain always starts at System.
                    // Preserve the actual active tab on a keyboard switch.
                    button.connect_map(glib::clone!(@weak group => move |b| {
                        glib::idle_add_local_once(glib::clone!(@weak b, @weak group => move || {
                            if b.is_mapped() && group.children().iter().any(|item| item.is_focus()) {
                                b.grab_focus();
                            }
                        }));
                    }));
                }
            }
            button.connect_clicked(glib::clone!(@weak self as shell => move |b| {
                if b.is_mapped() && selected!=inbox { shell.show(Page::Status(selected)); }
            }));
            button.connect_key_press_event(glib::clone!(@weak self as shell => @default-return glib::Propagation::Proceed, move |b,event| {
                if b.is_mapped() && plain(event) && matches!(event.keyval(), key::Left | key::Right) {
                    shell.show(Page::Status(!selected));
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }));
            group.add(&button);
        }
        tabs.pack_start(&group, true, true, 0);
        let close = ui::icon_button("window-close-symbolic", "Close system panel");
        close.connect_clicked(glib::clone!(@weak self as shell => move |_|shell.close()));
        tabs.add(&close);
        root.add(&tabs);
        root.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        if inbox {
            root.pack_start(&self.notifications.center(), true, true, 0);
        } else {
            // These are shortcuts, not switches. Opening the tray alone must
            // never enable a radio, scan for networks or alter live audio.
            let quick = ui::hbox(7);
            quick.set_homogeneous(true);
            quick.set_widget_name("status-links");
            for (id, label, icon) in [
                ("network", "Network", "aster-wifi"),
                ("bluetooth", "Bluetooth", "aster-bluetooth"),
                ("audio", "Sound", "aster-speaker"),
                ("power", "Power", "aster-battery"),
                ("portals", "Sharing", "aster-share"),
            ] {
                let button = gtk::Button::new();
                button.set_widget_name(&format!("status-{id}"));
                button.style_context().add_class("status-link");
                if let Some(info) = button.accessible() {
                    let full = if id == "portals" {
                        "Screen sharing"
                    } else {
                        label
                    };
                    info.set_name(&format!("{full} settings"));
                }
                let tile = ui::vbox(5);
                tile.set_halign(gtk::Align::Center);
                tile.add(&ui::icon(icon, 21));
                tile.add(&ui::label(label, "status-link-text"));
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
            root.add(&quick);
            let device = ui::scroll(&crate::tray::system::panel());
            root.pack_start(&device, true, true, 0);
        }
        root.upcast()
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
        if ms == 0 || self.has_popup() {
            return;
        }
        let block = ui::vbox(5);
        block.style_context().add_class("desktop-banner");
        block.set_widget_name("notification-banner");
        block.set_halign(gtk::Align::End);
        block.set_valign(gtk::Align::Start);
        block.set_margin_end(16);
        block.set_margin_top(
            16 + if self.taskbar().top() {
                self.taskbar().height()
            } else {
                0
            },
        );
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
        if let Some(hint) = self.hints.bubble.upgrade() {
            self.stage.reorder_overlay(&hint, -1);
        }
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
