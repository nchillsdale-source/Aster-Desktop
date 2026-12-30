//! Validate the wire format before unpacking anything large. A GVariant
//! dictionary may contain arbitrary extra properties, nested values and
//! many resolutions of an icon. Keep only the chosen, panel-sized image.

use super::{artwork::Mark, ui};
use gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use glib::{Variant, VariantDict};
use gtk::prelude::*;

pub(super) const SIZE: i32 = 18;
const MAX_PROPERTIES: usize = 64;
const MAX_REPLY: usize = 4 * 1024 * 1024;

/// Neither a filesystem path nor an app-supplied theme search directory is
/// eligible. GTK resolves simple names only against the user's icon theme.
pub(super) fn icon_name(value: &str) -> Option<&str> {
    (!value.is_empty()
        && value.len() <= 128
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.+".contains(&c)))
    .then_some(value)
}

/// All labels use plain GTK text. Remove directional controls and collapse
/// whitespace so a client cannot disguise a row as several menu entries.
pub(super) fn plain(input: &str, limit: usize) -> String {
    let mut text = String::new();
    let mut space = false;
    for c in input.chars().take(limit) {
        if c.is_control() || c.is_whitespace() {
            space = !text.is_empty();
        } else if !matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        {
            if space {
                text.push(' ');
                space = false;
            }
            text.push(c);
        }
    }
    text
}

pub(super) fn properties(value: &Variant) -> Option<VariantDict> {
    if value.type_().as_str() != "a{sv}" || value.n_children() > MAX_PROPERTIES {
        return None;
    }
    for property in value.iter() {
        if property.child_value(0).size() > 96 {
            return None;
        }
    }
    Some(VariantDict::new(Some(value)))
}

pub(super) fn text(dict: &VariantDict, key: &str) -> Option<String> {
    let value = dict.lookup_value(key, None)?;
    let label = plain(value.str()?, 128);
    (!label.is_empty()).then_some(label)
}

fn tooltip(dict: &VariantDict) -> Option<(String, String)> {
    let tip = dict.lookup_value("ToolTip", None)?;
    if tip.type_().as_str() != "(sa(iiay)ss)" {
        return None;
    }
    let title = plain(tip.child_value(2).str()?, 96);
    // The subtitle permits a subset of HTML. It remains plain text here,
    // even if the application requests an image or an external link.
    let subtitle = tip.child_value(3);
    let mut body = String::new();
    let mut tag = false;
    for c in subtitle.str()?.chars().take(768) {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                body.push(' ');
            }
            _ if !tag => body.push(c),
            _ => {}
        }
    }
    Some((title, plain(&body, 192)))
}

struct Pixels {
    width: i32,
    height: i32,
    rgba: Vec<u8>,
}

/// SNI ARGB32 is in network byte order. Validate dimensions and byte count
/// before allocating. Prefer a source near the physical display size.
fn pixmap(value: &Variant, target: i32) -> Option<Pixels> {
    if value.type_().as_str() != "a(iiay)" || value.n_children() > 32 {
        return None;
    }
    let mut best = None;
    let mut score = i32::MAX;
    for image in value.iter() {
        let w = image.child_value(0).get::<i32>()?;
        let h = image.child_value(1).get::<i32>()?;
        if !(1..=512).contains(&w) || !(1..=512).contains(&h) {
            continue;
        }
        let data = image.child_value(2);
        let distance = (w.max(h) - target).abs();
        if distance < score && data.size() == (w * h * 4) as usize {
            best = Some((w, h, data));
            score = distance;
        }
    }
    let (width, height, bytes) = best?;
    let mut rgba = bytes.fixed_array::<u8>().ok()?.to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.rotate_left(1);
    }
    Some(Pixels {
        width,
        height,
        rgba,
    })
}

enum Icon {
    Name(String),
    Surface(cairo::Surface),
    Mark(Mark),
}

impl Icon {
    fn read(dict: &VariantDict, attention: bool, scale: i32) -> Option<Self> {
        let (name, pixels) = if attention {
            ("AttentionIconName", "AttentionIconPixmap")
        } else {
            ("IconName", "IconPixmap")
        };
        if let Some(name) = dict.lookup_value(name, None) {
            if let Some(name) = name.str().and_then(icon_name) {
                if ui::system_icons::lookup(name).is_some()
                    || gtk::IconTheme::default().is_some_and(|theme| theme.has_icon(name))
                {
                    return Some(Self::Name(name.to_owned()));
                }
            }
        }
        let scale = scale.clamp(1, 4);
        let target = SIZE * scale;
        let Pixels {
            width,
            height,
            rgba,
        } = pixmap(&dict.lookup_value(pixels, None)?, target)?;
        let source =
            Pixbuf::from_mut_slice(rgba, Colorspace::Rgb, true, 8, width, height, width * 4);
        let scaled = |n: i32| (n * target / width.max(height)).max(1);
        let icon = source.scale_simple(scaled(width), scaled(height), InterpType::Bilinear)?;
        icon.create_surface(scale, None::<&gdk::Window>)
            .map(Self::Surface)
    }
}

/// A label can be shortened for display. A persisted identity cannot be
/// shortened or normalized, since that would merge unrelated applications.
pub(super) fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && plain(value, 128) == value
}

pub(super) struct Info {
    pub id: Option<String>,
    pub title: String,
    pub tooltip: String,
    pub visible: bool,
    pub attention: bool,
    pub menu: Option<String>,
    pub menu_only: bool,
    icon: Icon,
}

impl Info {
    pub fn read(reply: &Variant, scale: i32) -> Option<Self> {
        if reply.size() > MAX_REPLY || reply.type_().as_str() != "(a{sv})" {
            return None;
        }
        let dict = properties(&reply.child_value(0))?;
        let status = text(&dict, "Status")?;
        let attention = status == "NeedsAttention";
        let (tip, body) = tooltip(&dict).unwrap_or_default();
        let title = text(&dict, "Title")
            .or_else(|| (!tip.is_empty()).then(|| tip.clone()))
            .or_else(|| text(&dict, "Id"))
            .unwrap_or_else(|| "Application".into());
        let mut tooltip = title.clone();
        for line in [tip, body] {
            if !line.is_empty() && line != title {
                tooltip.push('\n');
                tooltip.push_str(&line);
            }
        }
        let id = dict
            .lookup::<String>("Id")
            .ok()
            .flatten()
            .filter(|id| valid_id(id));
        let icon = if attention {
            Icon::read(&dict, true, scale)
        } else {
            None
        }
        .or_else(|| {
            let name = text(&dict, "IconName");
            let mark = Mark::identify(id.as_deref(), &title, name.as_deref())?;
            // Check that the built-in image decoded before replacing the
            // sender's fallback. Keep the mark for later display changes.
            mark.icon(scale)?;
            Some(Icon::Mark(mark))
        })
        .or_else(|| Icon::read(&dict, false, scale))
        .unwrap_or_else(|| Icon::Name("application-x-executable-symbolic".into()));
        let menu = dict.lookup_value("Menu", None).and_then(|v| {
            let path = v.str()?;
            (path.len() <= 512
                && path != "/NO_DBUSMENU"
                && path != "/"
                && Variant::is_object_path(path))
            .then(|| path.to_owned())
        });
        Some(Self {
            id,
            title,
            tooltip,
            attention,
            menu,
            icon,
            visible: status != "Passive",
            menu_only: dict
                .lookup::<bool>("ItemIsMenu")
                .ok()
                .flatten()
                .unwrap_or_default(),
        })
    }

    pub fn image(&self) -> gtk::Image {
        match &self.icon {
            Icon::Name(name) => ui::icon(name, SIZE),
            Icon::Surface(surface) => gtk::Image::from_surface(Some(surface)),
            Icon::Mark(mark) => mark.image(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn application_marks_preserve_wire_identity_and_menu() {
        for (id, title, tip, name, expected) in [
            ("chrome_status_icon_1", "", "ChatGPT", "", Mark::ChatGpt),
            ("steam", "Steam", "", "steam_tray", Mark::Steam),
            (
                "blueman",
                "Bluetooth",
                "",
                "blueman-disabled",
                Mark::Disabled,
            ),
            (
                "blueman",
                "Bluetooth",
                "",
                "blueman-active",
                Mark::Connected,
            ),
            ("blueman", "Bluetooth", "", "blueman-tray", Mark::Bluetooth),
        ] {
            let empty: Vec<(i32, i32, Vec<u8>)> = vec![];
            let dict = HashMap::from([
                ("Id", id.to_variant()),
                ("Title", title.to_variant()),
                ("Status", "Active".to_variant()),
                ("ToolTip", ("", empty, tip, "").to_variant()),
                ("IconName", name.to_variant()),
                ("Menu", "/app/menu".to_variant()),
                ("ItemIsMenu", true.to_variant()),
            ]);
            let info = Info::read(&(dict,).to_variant(), 2).unwrap();
            assert!(matches!(info.icon, Icon::Mark(mark) if mark == expected));
            assert_eq!(info.id.as_deref(), Some(id));
            assert_eq!(info.title, if title.is_empty() { tip } else { title });
            assert_eq!(info.menu.as_deref(), Some("/app/menu"));
            assert!(info.visible && info.menu_only && !info.attention);
        }
    }

    #[test]
    fn attention_precedes_app_art_and_unrelated_items_keep_their_icon() {
        let mut dict = HashMap::from([
            ("Id", "steam".to_variant()),
            ("Title", "Steam".to_variant()),
            ("Status", "NeedsAttention".to_variant()),
            ("IconName", "aster-computer".to_variant()),
            ("AttentionIconName", "aster-battery-low".to_variant()),
        ]);
        let alert = Info::read(&(dict.clone(),).to_variant(), 1).unwrap();
        assert!(alert.attention);
        assert!(matches!(alert.icon, Icon::Name(name) if name == "aster-battery-low"));
        dict.remove("AttentionIconName");
        let plain = Info::read(&(dict.clone(),).to_variant(), 1).unwrap();
        assert!(plain.attention && matches!(plain.icon, Icon::Mark(Mark::Steam)));
        dict.insert("Status", "Active".to_variant());
        dict.insert("Id", "chrome_status_icon_1".to_variant());
        dict.insert("Title", "Other".to_variant());
        let other = Info::read(&(dict,).to_variant(), 1).unwrap();
        assert!(matches!(other.icon, Icon::Name(name) if name == "aster-computer"));
    }

    #[test]
    fn indicator_keys_are_exact_or_ephemeral() {
        assert!(valid_id("org.example.Studio"));
        assert!(valid_id("Édition 漫画"));
        assert!(valid_id(&"n".repeat(128)));
        for key in [
            "",
            " demo",
            "demo ",
            "one  two",
            "one\ntwo",
            "a\u{202e}b",
            &"n".repeat(129),
        ] {
            assert!(!valid_id(key));
        }
    }

    #[test]
    fn exact_argb_dimensions_and_nearest_resolution() {
        let variants = vec![
            (i32::MAX, -5, vec![]),
            (2, 1, vec![0; 3]),
            (1, 1, vec![0; 4]),
            (2, 1, vec![127u8, 1, 2, 3, 255, 4, 5, 6]),
        ]
        .to_variant();
        let image = pixmap(&variants, 2).unwrap();
        assert_eq!(image.rgba, [1, 2, 3, 127, 4, 5, 6, 255]);
        for (w, h, n) in [(0, 1, 0), (513, 1, 2052), (20, 20, 4), (1, 1, 7)] {
            assert!(pixmap(&vec![(w, h, vec![0u8; n])].to_variant(), 18).is_none());
        }
        assert!(pixmap(&vec![(1, 1, vec![0u8; 4]); 33].to_variant(), 18).is_none());
    }

    #[test]
    fn names_and_properties_are_bounded_and_inert() {
        for name in [
            "",
            ".",
            "../app",
            "/tmp/icon",
            "file:///home/me",
            "a:b",
            "<b>",
        ] {
            assert!(icon_name(name).is_none());
        }
        assert_eq!(icon_name("a.B-3_symbolic"), Some("a.B-3_symbolic"));
        let empty: Vec<(i32, i32, Vec<u8>)> = vec![];
        let dict = HashMap::from([
            ("Title", "Edit\n\u{202e}menu".to_variant()),
            ("Status", "Passive".to_variant()),
            (
                "ToolTip",
                ("", empty, "", "<b>Safe</b> <img src='outside'/>").to_variant(),
            ),
            ("Menu", "../bad".to_variant()),
        ]);
        let info = Info::read(&(dict,).to_variant(), 1).unwrap();
        assert_eq!(info.tooltip, "Edit menu\nSafe");
        assert!(info.menu.is_none() && !info.visible);
        let too_many = (0..65)
            .map(|i| (i.to_string(), i.to_variant()))
            .collect::<HashMap<_, _>>();
        assert!(properties(&too_many.to_variant()).is_none());
    }
}
