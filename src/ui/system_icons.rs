//! Aster draws small system controls from a fixed list of original SVGs.
//! The desktop, tray and preference panes share one cache per GTK thread.
//! External app icons still use the theme. A client can name a known symbol
//! but cannot supply a path, document, URI, or custom theme directory.
use gtk::prelude::*;
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy)]
pub(crate) struct Artwork {
    id: &'static str,
    svg: &'static str,
    fallback: &'static str,
}

macro_rules! catalog {
    ($($name:literal => $fallback:literal,)+) => {
        fn artwork(id: &str) -> Option<Artwork> {
            match id {
                $($name => Some(Artwork {
                    id: $name,
                    svg: include_str!(concat!("../../assets/system-icons/", $name, ".svg")),
                    fallback: $fallback,
                }),)+
                _ => None,
            }
        }
        #[cfg(test)]
        const NAMES: &[&str] = &[$($name,)+];
    };
}

catalog! {
    "backspace" => "edit-clear-symbolic",
    "cube-root" => "accessories-calculator-symbolic",
    "calculator" => "accessories-calculator-symbolic",
    "checklist" => "view-list-symbolic",
    "focus-timer" => "alarm-symbolic",
    "unit-converter" => "object-flip-horizontal-symbolic",
    "user-guide" => "help-browser-symbolic",
    "ai-tools" => "preferences-other-symbolic",
    "effects" => "preferences-desktop-display-symbolic",
    "model-monitor" => "utilities-system-monitor-symbolic",
    "gaming" => "input-gaming-symbolic",
    "handoff" => "document-edit-symbolic",
    "troubleshoot" => "utilities-terminal-symbolic",
    "ac" => "ac-adapter-symbolic",
    "accessibility" => "preferences-desktop-accessibility-symbolic",
    "agent-activity" => "document-open-recent-symbolic",
    "apps" => "view-app-grid-symbolic",
    "compatibility" => "preferences-other-symbolic",
    "battery" => "battery-good-symbolic",
    "battery-charging" => "battery-good-charging-symbolic",
    "battery-full" => "battery-full-charged-symbolic",
    "battery-half" => "battery-medium-symbolic",
    "battery-low" => "battery-empty-symbolic",
    "bin" => "user-trash-symbolic",
    "bin-full" => "user-trash-full-symbolic",
    "bluetooth" => "bluetooth-active-symbolic",
    "bluetooth-off" => "bluetooth-disabled-symbolic",
    "bridge" => "network-workgroup-symbolic",
    "brightness" => "display-brightness-symbolic",
    "calendar" => "x-office-calendar-symbolic",
    "camera" => "camera-photo-symbolic",
    "capture" => "camera-photo-symbolic",
    "clipboard" => "edit-paste-symbolic",
    "computer" => "computer-symbolic",
    "devices" => "computer-symbolic",
    "display-settings" => "preferences-desktop-display-symbolic",
    "time-machine" => "document-open-recent-symbolic",
    "presentation" => "view-fullscreen-symbolic",
    "display-profiles" => "preferences-desktop-display-symbolic",
    "displays" => "video-display-symbolic",
    "dnd" => "notifications-disabled-symbolic",
    "eject" => "media-eject-symbolic",
    "ethernet" => "network-wired-symbolic",
    "files" => "system-file-manager-symbolic",
    "file-search" => "edit-find-symbolic",
    "graphics" => "video-display-symbolic",
    "headphones" => "audio-headphones-symbolic",
    "home" => "go-home-symbolic",
    "input" => "input-keyboard-symbolic",
    "keyboard" => "input-keyboard-symbolic",
    "keys" => "input-keyboard-symbolic",
    "language" => "preferences-desktop-locale-symbolic",
    "lock" => "system-lock-screen-symbolic",
    "logout" => "system-log-out-symbolic",
    "microphone" => "audio-input-microphone-symbolic",
    "microphone-muted" => "microphone-sensitivity-muted-symbolic",
    "mixer" => "multimedia-volume-control-symbolic",
    "mouse" => "input-mouse-symbolic",
    "network" => "network-workgroup-symbolic",
    "network-offline" => "network-offline-symbolic",
    "notifications" => "preferences-system-notifications-symbolic",
    "canvas" => "view-grid-symbolic",
    "transfers" => "folder-download-symbolic",
    "overview" => "view-grid-symbolic",
    "power" => "system-shutdown-symbolic",
    "privacy" => "security-high-symbolic",
    "profile" => "power-profile-balanced-symbolic",
    "project-apps" => "application-x-executable-symbolic",
    "projects" => "folder-symbolic",
    "restart" => "system-reboot-symbolic",
    "restore" => "document-revert-symbolic",
    "settings" => "preferences-system-symbolic",
    "share" => "video-display-symbolic",
    "sleep" => "weather-clear-night-symbolic",
    "speaker" => "audio-volume-high-symbolic",
    "speaker-low" => "audio-volume-low-symbolic",
    "speaker-medium" => "audio-volume-medium-symbolic",
    "speaker-muted" => "audio-volume-muted-symbolic",
    "start" => "view-app-grid-symbolic",
    "startup" => "system-run-symbolic",
    "startup-insights" => "utilities-system-monitor-symbolic",
    "taskbar" => "preferences-desktop-display-symbolic",
    "terminal" => "utilities-terminal-symbolic",
    "theme" => "applications-graphics-symbolic",
    "tools" => "applications-utilities-symbolic",
    "unread" => "preferences-system-notifications-symbolic",
    "volume" => "drive-harddisk-symbolic",
    "wallpaper" => "preferences-desktop-wallpaper-symbolic",
    "updates" => "software-update-available-symbolic",
    "windows" => "view-grid-symbolic",
    "snap-zones" => "view-grid-symbolic",
    "window-tools" => "view-restore-symbolic",
    "widgets" => "view-grid-symbolic",
    "wifi" => "network-wireless-symbolic",
    "wifi-good" => "network-wireless-signal-good-symbolic",
    "wifi-lock" => "network-wireless-encrypted-symbolic",
    "wifi-low" => "network-wireless-signal-ok-symbolic",
    "wifi-none" => "network-wireless-signal-none-symbolic",
    "wifi-off" => "network-wireless-offline-symbolic",
    "zoom-text" => "preferences-desktop-font-symbolic",
}

/// Explicit aliases for freedesktop status names and NetworkManager's tray
/// applet. Do not infer status by substring — many app IDs include "wifi".
pub(crate) fn lookup(name: &str) -> Option<Artwork> {
    // The application mark uses a larger grid and gradients. Keeping it
    // separate lets the small control icons retain a restricted SVG subset.
    if name == "aster-logo" {
        return Some(Artwork {
            id: "aster-logo",
            svg: include_str!("../../assets/aster.svg"),
            fallback: "user-desktop-symbolic",
        });
    }
    if let Some(id) = name.strip_prefix("aster-") {
        return artwork(id);
    }
    artwork(match name.strip_suffix("-symbolic").unwrap_or(name) {
        "ac-adapter" => "ac",
        "preferences-desktop-accessibility" => "accessibility",
        "battery" | "battery-good" => "battery",
        "battery-full" | "battery-full-charged" => "battery-full",
        "battery-charging"
        | "battery-good-charging"
        | "battery-full-charging"
        | "battery-low-charging"
        | "battery-caution-charging"
        | "battery-empty-charging" => "battery-charging",
        "battery-half" | "battery-medium" => "battery-half",
        "battery-low" | "battery-empty" | "battery-caution" => "battery-low",
        "bluetooth"
        | "bluetooth-active"
        | "bluetooth-enabled"
        | "bluetooth-paired"
        | "bluetooth-connected"
        | "bluetooth-acquiring"
        | "bluetooth-applet" => "bluetooth",
        "bluetooth-disabled" | "bluetooth-inactive" => "bluetooth-off",
        "display-brightness" => "brightness",
        "camera-photo" => "camera",
        "edit-paste" => "clipboard",
        "computer" => "computer",
        "video-display" => "displays",
        "network-wired" | "network-wired-connected" | "nm-device-wired" => "ethernet",
        "audio-headphones" | "audio-headset" => "headphones",
        "input-keyboard" => "keyboard",
        "input-mouse" => "mouse",
        "preferences-desktop-locale" => "language",
        "system-lock-screen" => "lock",
        "system-log-out" => "logout",
        "audio-input-microphone"
        | "microphone-sensitivity-high"
        | "microphone-sensitivity-medium"
        | "microphone-sensitivity-low" => "microphone",
        "microphone-sensitivity-muted" => "microphone-muted",
        "multimedia-volume-control" => "mixer",
        "network-workgroup" => "network",
        "network-offline"
        | "network-wired-disconnected"
        | "network-wired-no-route"
        | "nm-no-connection"
        | "nm-no-connection-vpn" => "network-offline",
        "preferences-system-notifications" => "notifications",
        "system-shutdown" => "power",
        "power-profile-balanced" | "power-profile-performance" | "power-profile-power-saver" => {
            "profile"
        }
        "system-reboot" => "restart",
        "document-revert" => "restore",
        "preferences-system" => "settings",
        "audio-volume-high" | "audio-volume-overamplified" => "speaker",
        "audio-volume-medium" => "speaker-medium",
        "audio-volume-low" => "speaker-low",
        "audio-volume-muted" | "audio-volume-muted-blocking" => "speaker-muted",
        "preferences-desktop-wallpaper" => "wallpaper",
        "network-wireless"
        | "network-wireless-connected"
        | "network-wireless-signal-excellent"
        | "nm-device-wireless"
        | "nm-signal-100" => "wifi",
        "network-wireless-encrypted" => "wifi-lock",
        "network-wireless-signal-ok"
        | "network-wireless-signal-weak"
        | "nm-signal-50"
        | "nm-signal-25" => "wifi-low",
        "network-wireless-signal-none"
        | "network-wireless-acquiring"
        | "nm-signal-00"
        | "nm-signal-0" => "wifi-none",
        "network-wireless-signal-good" | "nm-signal-75" => "wifi-good",
        "network-wireless-offline" | "network-wireless-disabled" | "network-wireless-no-route" => {
            "wifi-off"
        }
        _ => return None,
    })
}

/// An uninstalled source tree has no desktop-file icon lookup. Only these
/// two public IDs map to embedded assets. Never interpret app IDs as paths.
pub(crate) fn application_icon(id: &str) -> Option<gio::Icon> {
    let bytes: &'static [u8] = match id {
        crate::SHELL_ID => include_bytes!("../../assets/aster.svg"),
        crate::lumen::APP_ID => include_bytes!("../../assets/lumen.svg"),
        _ => return None,
    };
    Some(gio::BytesIcon::new(&glib::Bytes::from_static(bytes)).upcast())
}

type Key = (&'static str, i32, i32);

#[derive(Default)]
struct Cache {
    images: HashMap<Key, cairo::ImageSurface>,
    pixels: usize,
}
thread_local! { static CACHE: RefCell<Cache> = RefCell::default(); }

impl Artwork {
    /// Render at the actual backing scale, keeping layout coordinates in
    /// logical pixels. Even continuous dock resizing is bounded to 2 MiB of
    /// cached ARGB data. GTK holds its own reference for visible controls.
    pub(crate) fn surface(self, size: i32, scale: i32) -> Option<cairo::ImageSurface> {
        if !(1..=128).contains(&size) {
            return None;
        }
        let scale = scale.clamp(1, 4);
        let key = (self.id, size, scale);
        CACHE.with(|cache| {
            if let Some(surface) = cache.borrow().images.get(&key) {
                return Some(surface.clone());
            }
            let width = size * scale;
            let surface = crate::svg::icon(self.svg, width)?;
            surface.set_device_scale(scale.into(), scale.into());
            let pixels = (width * width) as usize;
            let mut cache = cache.borrow_mut();
            if cache.pixels + pixels > 512 * 1024 || cache.images.len() >= 256 {
                cache.images.clear();
                cache.pixels = 0;
            }
            cache.pixels += pixels;
            cache.images.insert(key, surface.clone());
            Some(surface)
        })
    }

    pub(crate) fn image(self, size: i32) -> gtk::Image {
        let image = gtk::Image::new();
        let redraw = move |image: &gtk::Image| {
            if let Some(surface) = self.surface(size, image.scale_factor()) {
                image.set_from_surface(Some(&surface));
            } else {
                image.set_from_icon_name(Some(self.fallback), gtk::IconSize::Button);
                image.set_pixel_size(size);
            }
        };
        redraw(&image);
        image.connect_scale_factor_notify(redraw);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_system_names_only() {
        for (name, expected) in [
            ("nm-no-connection", "network-offline"),
            ("nm-signal-75", "wifi-good"),
            ("network-wireless-disabled-symbolic", "wifi-off"),
            ("aster-wifi-lock", "wifi-lock"),
            ("audio-volume-muted-symbolic", "speaker-muted"),
        ] {
            assert_eq!(lookup(name).unwrap().id, expected);
        }
        for other in [
            "../wifi",
            "aster-../power",
            "org.some.wifi",
            "file:///icon.svg",
            "wifi",
        ] {
            assert!(lookup(other).is_none());
        }
    }

    #[test]
    fn every_control_has_distinct_visible_vector_artwork() {
        let mut files = std::collections::HashSet::new();
        for id in NAMES {
            let glyph = artwork(id).unwrap();
            assert!(files.insert(glyph.svg), "duplicate SVG for {id}");
            let xml = roxmltree::Document::parse(glyph.svg).unwrap();
            assert_eq!(xml.root_element().attribute("viewBox"), Some("0 0 24 24"));
            assert!(xml
                .descendants()
                .filter(|n| n.is_element())
                .all(|n| matches!(n.tag_name().name(), "svg" | "path" | "circle" | "rect")));
        }
    }

    #[test]
    #[ignore = "requires librsvg, available in the private Wayland test session"]
    fn system_icon_rendering() {
        let mark = lookup("aster-logo").unwrap();
        for size in [16, 20, 24, 32, 48, 64, 128] {
            let image = mark.surface(size, 1).expect("Aster flower");
            assert_eq!((image.width(), image.height()), (size, size));
        }
        for id in NAMES {
            let glyph = artwork(id).unwrap();
            for (size, scale) in [(16, 1), (18, 2), (24, 3), (32, 4)] {
                let image = glyph
                    .surface(size, scale)
                    .unwrap_or_else(|| panic!("render {id}"));
                assert_eq!(image.width(), size * scale);
                assert_eq!(image.device_scale(), (scale.into(), scale.into()));
                image
                    .with_data(|bytes| {
                        assert!(bytes.iter().any(|&x| x != 0), "empty {id}");
                    })
                    .unwrap();
            }
        }
        CACHE.with(|c| assert!(c.borrow().pixels <= 512 * 1024));
    }
}
