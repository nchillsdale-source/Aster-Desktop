//! Aster's tray rendition of a few known applications. The SNI identity,
//! menu, tooltip, attention image and activation target remain the sender's.
//! Artwork is compiled in. Never load a client-supplied path here.
use super::data::SIZE;
use cairo::{Context, Filter, Format, ImageSurface, LineCap};
use gtk::prelude::*;
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(super) enum Mark {
    ChatGpt,
    Steam,
    Bluetooth,
    Connected,
    Disabled,
}

impl Mark {
    pub fn identify(id: Option<&str>, title: &str, name: Option<&str>) -> Option<Self> {
        let id = id.unwrap_or_default().to_ascii_lowercase();
        let icon = name.unwrap_or_default().trim_end_matches("-symbolic");
        // Several Chromium-based apps publish *the same* generic ID. Only
        // match a numbered Chromium item with the exact title or tooltip.
        let chromium = id
            .strip_prefix("chrome_status_icon_")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        match id.as_str() {
            "blueman" | "blueman-tray" | "org.blueman" => Some(match icon {
                "blueman-disabled" | "bluetooth-disabled" | "bluetooth-off" => Self::Disabled,
                "blueman-active" | "bluetooth-active" | "bluetooth-connected" => Self::Connected,
                "" | "blueman" | "blueman-tray" | "bluetooth" => Self::Bluetooth,
                _ => return None, // Preserve an unfamiliar status supplied by a plug-in.
            }),
            "steam" | "steam_tray" | "steam-tray" | "com.valvesoftware.steam" => Some(Self::Steam),
            "chatgpt" | "com.openai.chatgpt" => Some(Self::ChatGpt),
            _ if title.eq_ignore_ascii_case("ChatGPT") && (chromium || icon == "chatgpt") => {
                Some(Self::ChatGpt)
            }
            _ if title.eq_ignore_ascii_case("Steam")
                && (chromium
                    || matches!(
                        icon,
                        "steam" | "steam_tray" | "steam-tray" | "com.valvesoftware.Steam"
                    )) =>
            {
                Some(Self::Steam)
            }
            _ => None,
        }
    }

    /// The app may stay quiet while its panel moves between screens.
    /// Redraw the actual widget without needing a new D-Bus property change.
    pub fn image(self) -> gtk::Image {
        let image = gtk::Image::new();
        let redraw = move |image: &gtk::Image| {
            if let Some(surface) = self.icon(image.scale_factor()) {
                image.set_from_surface(Some(&surface));
            }
        };
        redraw(&image);
        image.connect_scale_factor_notify(redraw);
        image
    }

    pub fn icon(self, scale: i32) -> Option<cairo::Surface> {
        // At most five fixed marks × four GTK scales. No application data
        // or repeated pixmap allocations survive an update of the tooltip.
        thread_local! {
            static CACHE: RefCell<HashMap<(Mark, i32), cairo::Surface>> = RefCell::default();
        }
        let key = (self, scale.clamp(1, 4));
        CACHE.with_borrow_mut(|cache| {
            if let Some(surface) = cache.get(&key) {
                return Some(surface.clone());
            }
            let image = self.draw(key.1)?;
            let surface = image.as_ref().clone();
            cache.insert(key, surface.clone());
            Some(surface)
        })
    }

    fn draw(self, scale: i32) -> Option<ImageSurface> {
        let mut png: &[u8] = match self {
            Self::ChatGpt => include_bytes!("../../assets/tray-icons/chatgpt.png"),
            Self::Steam => include_bytes!("../../assets/tray-icons/steam.png"),
            _ => include_bytes!("../../assets/tray-icons/blueman.png"),
        };
        let source = ImageSurface::create_from_png(&mut png).ok()?;
        let target = ImageSurface::create(Format::ARgb32, SIZE * scale, SIZE * scale).ok()?;
        target.set_device_scale(scale.into(), scale.into());
        let cr = Context::new(&target).ok()?;
        cr.save().ok()?;
        cr.scale(
            f64::from(SIZE) / f64::from(source.width()),
            f64::from(SIZE) / f64::from(source.height()),
        );
        cr.set_source_surface(&source, 0., 0.).ok()?;
        cr.source().set_filter(Filter::Best);
        cr.paint_with_alpha(if self == Self::Disabled { 0.72 } else { 1.0 })
            .ok()?;
        cr.restore().ok()?;
        // A dash and a dot remain distinct when color cues are unavailable.
        if matches!(self, Self::Connected | Self::Disabled) {
            cr.arc(14.5, 14.5, 3.25, 0., std::f64::consts::TAU);
            cr.set_source_rgb(0.08, 0.09, 0.13);
            cr.fill_preserve().ok()?;
            if self == Self::Connected {
                cr.set_source_rgb(0.55, 0.89, 0.77);
                cr.new_path();
                cr.arc(14.5, 14.5, 2.15, 0., std::f64::consts::TAU);
                cr.fill().ok()?;
            } else {
                cr.set_line_width(1.3);
                cr.set_source_rgb(1., 0.71, 0.54);
                cr.stroke().ok()?;
                cr.set_line_cap(LineCap::Round);
                cr.move_to(13., 14.5);
                cr.line_to(16., 14.5);
                cr.stroke().ok()?;
            }
        }
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_identifiers_preserve_unrelated_apps_and_unknown_states() {
        for (id, title, icon, expected) in [
            ("chrome_status_icon_1", "ChatGPT", "", Some(Mark::ChatGpt)),
            ("chrome_status_icon_1", "My browser", "", None),
            ("chrome_status_icon_", "ChatGPT", "", None),
            ("other", "ChatGPT Plus", "chatgpt", None),
            ("com.valvesoftware.Steam", "Steam", "", Some(Mark::Steam)),
            ("steam", "", "steam_tray", Some(Mark::Steam)),
            ("steam-assistant", "Steam Tools", "steam", None),
            ("blueman", "", "blueman-disabled", Some(Mark::Disabled)),
            (
                "blueman",
                "",
                "blueman-active-symbolic",
                Some(Mark::Connected),
            ),
            ("blueman", "", "blueman-tray", Some(Mark::Bluetooth)),
            ("blueman", "", "blueman-transferring", None),
        ] {
            assert_eq!(Mark::identify(Some(id), title, Some(icon)), expected);
        }
    }

    #[test]
    fn cache_tracks_device_scale_in_both_directions() {
        for (scale, expected) in [(1, 1), (2, 2), (1, 1), (8, 4), (0, 1)] {
            let icon = Mark::Steam.icon(scale).unwrap();
            let factor = f64::from(expected);
            assert_eq!(icon.device_scale(), (factor, factor));
            let image = ImageSurface::try_from(icon).unwrap();
            assert_eq!(image.width(), SIZE * expected);
            assert_eq!(image.height(), SIZE * expected);
        }
    }

    #[test]
    fn tray_assets_are_transparent_at_every_scale_and_states_differ() {
        for scale in 1..=4 {
            let mut variants = std::collections::HashSet::new();
            for mark in [
                Mark::ChatGpt,
                Mark::Steam,
                Mark::Bluetooth,
                Mark::Disabled,
                Mark::Connected,
            ] {
                let mut image = mark.draw(scale).unwrap();
                assert_eq!(image.width(), SIZE * scale);
                assert_eq!(image.height(), SIZE * scale);
                let data = image.data().unwrap();
                let alpha = data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|px| u32::from_ne_bytes(*px) >> 24);
                assert_eq!(alpha.clone().next(), Some(0));
                assert!(alpha.filter(|a| *a > 96).count() > 25 * scale as usize * scale as usize);
                assert!(variants.insert(data.to_vec()));
            }
        }
    }
}
