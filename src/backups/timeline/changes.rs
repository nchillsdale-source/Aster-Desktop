//! Produce one choice per setting. Only static labels pass through the
//! translation table, and only typed schema values reach the comparison.
use super::super::{
    schema::{Snapshot, VIEW_MODES},
    selection,
};
use crate::locale::tr;
use serde_json::Value;

#[derive(Clone, Debug)]
pub(crate) struct Change {
    pub id: String,
    pub group: &'static str,
    title: String,
    scope: Option<&'static str>,
    before: Value,
    after: Value,
}

impl Change {
    pub fn label(&self) -> String {
        let title = tr(&self.title);
        self.scope
            .map_or_else(|| title.into(), |scope| format!("{} · {title}", tr(scope)))
    }
    pub fn values(&self) -> String {
        let value = |v: &Value| format_value(v, &self.id);
        format!("{}  →  {}", value(&self.before), value(&self.after))
    }
}

fn format_value(v: &Value, id: &str) -> String {
    match v {
        Value::Null => tr("Default").into(),
        Value::Bool(selected) => {
            let (off, on) = match id {
                "taskbar:dock" => ("Taskbar", "Dock"),
                "taskbar:top" => ("Bottom", "Top"),
                "launcher:search_bottom" => ("Top", "Bottom"),
                "taskbar:hours24" => ("12-Hour", "24-Hour"),
                "launcher:grid" => ("List", "Grid"),
                "launcher:compact" => ("Roomy", "Compact"),
                "launcher:keep_open" => ("Close Menu", "Stay Open"),
                "alt-tab:carousel" => ("Classic", "3D Carousel"),
                _ => ("Off", "On"),
            };
            tr(if *selected { on } else { off }).into()
        }
        Value::Array(a) if a.len() == 2 => format!("{}, {}", a[0], a[1]),
        Value::Array(a) if a.len() == 3 => format!(
            "#{:02X}{:02X}{:02X}",
            a[0].as_u64().unwrap_or_default(),
            a[1].as_u64().unwrap_or_default(),
            a[2].as_u64().unwrap_or_default()
        ),
        Value::String(text) => choice(id, text),
        Value::Number(n) => quantity(id, n),
        _ => v.to_string(),
    }
}

// The same stored word can describe different controls. In particular,
// "maximized" is a hide policy here, not the state of a saved window.
fn choice(id: &str, value: &str) -> String {
    let name = match (id, value) {
        ("taskbar:visibility", "always") => "Always Visible",
        ("taskbar:visibility", "auto") => "Auto-Hide",
        ("taskbar:visibility", "dodge") => "Hide When Covered",
        ("taskbar:visibility", "dodge_active") => "Hide for the Active Window",
        ("taskbar:visibility", "maximized") => "Hide When Maximized",
        (_, "slide_fade") => "Slide and Fade",
        ("accessibility:size", "standard") => "100%",
        ("accessibility:size", "large") => "110%",
        ("accessibility:size", "larger") => "125%",
        ("launcher:group_by", "category") => "Categories",
        ("launcher:group_by", "initial") => "A–Z",
        ("language:date", "month_first") => "Month First",
        ("language:date", "day_first") => "Day First",
        ("language:date", "iso") => "ISO",
        _ => return tr(&readable(value)).into(),
    };
    tr(name).into()
}

fn quantity(id: &str, value: &serde_json::Number) -> String {
    let pixels = id
        .strip_prefix("lumen-views:profiles/")
        .and_then(|s| s.strip_suffix("/size"))
        .and_then(|s| s.parse().ok())
        .and_then(|layout| {
            crate::lumen::view_icon_pixels(layout, usize::try_from(value.as_u64()?).ok()?)
        });
    if let Some(px) = pixels {
        return format!("{px} px");
    }
    let unit = match id {
        "wallpaper:playback.fps" if value.as_u64() == Some(0) => return tr("Sync").into(),
        "wallpaper:playback.fps" => " fps",
        "terminal-appearance:font_size" => " pt",
        "lumen-transfers:limit_mib" if value.as_u64() == Some(0) => {
            return tr("Unlimited speed").into();
        }
        "lumen-transfers:limit_mib" => " MiB/s",
        "canvas:zoom"
        | "desktop-effects:strength"
        | "desktop-effects:damping"
        | "mouse:smoothing"
        | "mouse:scroll_speed"
        | "appearance:current/glass/reflection"
        | "appearance:current/glass/shadow"
        | "appearance:current/glass/transparency"
        | "taskbar:dock_style.wave_size" => "%",
        _ if id.ends_with("_ms") => " ms",
        _ if id.starts_with("terminal:") || id.ends_with("opacity") => "%",
        _ if id.starts_with("taskbar:")
            || id.starts_with("appearance:current/decorations/")
            || id.ends_with("-window:width")
            || id.ends_with("-window:height") =>
        {
            " px"
        }
        _ => "",
    };
    format!("{value}{unit}")
}

fn readable(name: &str) -> String {
    let value = name.replace(['_', '-'], " ");
    let mut letters = value.chars();
    match letters.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

fn label(file: &str, key: &str, part: &str) -> (Option<&'static str>, String) {
    let (scope, field) = if !part.is_empty() {
        if file == "lumen-views" {
            let (index, field) = part[1..].split_once('/').unwrap();
            let mode = match VIEW_MODES[index.parse::<usize>().unwrap()] {
                "details" => "Details",
                "icons" => "Icons",
                "compact" => "Compact",
                "tiles" => "Tiles",
                _ => "Gallery",
            };
            (Some(mode), field)
        } else {
            (None, part)
        }
    } else {
        let scope = match file {
            "lumen-transfers" => Some("Transfer Manager"),
            "canvas" => Some("Aster Canvas"),
            "agents-window" => Some("Agent Center"),
            "settings-window" => Some("Aster Settings"),
            "projects-window" => Some("Project Workspaces"),
            "access-window" => Some("Workspace & AI"),
            "guide-window" => Some("Aster User Guide"),
            "mcp-window" => Some("Local MCP"),
            "assistant-window" => Some("Assistant"),
            "taskbar-window" => Some("Taskbar & Dock"),
            "widgets-window" => Some("Widgets"),
            "start-window" => Some("Start Menu"),
            _ => None,
        };
        match key.split_once('.') {
            Some(("bar_style", name)) => (Some("Taskbar"), name),
            Some(("dock_style", name)) => (Some("Dock"), name),
            Some((_, name)) => (scope, name),
            None => (scope, key),
        }
    };
    let title = match field {
        "concurrency" if file == "lumen-transfers" => "Simultaneous transfers",
        "limit_mib" if file == "lumen-transfers" => "Transfer speed limit",
        "verify" if file == "lumen-transfers" => "Verify new copies",
        "zoom" if file == "canvas" => "Starting zoom",
        "titles" if file == "canvas" => "Show window titles",
        "minimized" if file == "canvas" => "Include minimized windows",
        "motion" if file == "canvas" => "Animate Canvas zoom",
        "/tone" => "Base color",
        "/accent" | "accent" => "Accent color",
        "/glass/enabled" => "Enable glass effects",
        "/glass/transparency" => "Transparency",
        "/glass/reflection" => "Reflection",
        "/glass/shadow" => "Shadow",
        "/glass/blur" => "Background blur",
        "/decorations/style" => "Button style",
        "/decorations/side" => "Button position",
        "/decorations/radius" => "Corner radius",
        "/decorations/height" => "Title bar height",
        "hours24" => "24-Hour Clock",
        "hide_ms" => "Hide delay",
        "reveal_ms" => "Reveal delay",
        "duration_ms" => "Duration",
        "dock" | "mode" => "Layout",
        "top" => "Screen Edge",
        "keyboard" => "Keyboard Shortcuts",
        "search" => "Search Apps",
        "files" => "Lumen Files",
        "trash" => "Recycle Bin",
        "status" => "Notifications",
        "system" => "System Monitor",
        "session" => "Session & Power",
        "tray_settings" => "Settings Icon",
        "group" => "Group App Windows",
        "labels" => "Show Labels",
        "gap" => "Screen Gap",
        "height" if file == "taskbar" => "Bar Height",
        "spacing" if file == "taskbar" => "Icon Spacing",
        "animate" => "Slide Animation (legacy)",
        "fit" => "Wallpaper Fit",
        "fps" => "Frame Rate",
        "smooth" => "Smooth Motion Between Frames",
        "wave" => "Dock Wave",
        "wave_size" => "Wave size",
        "contrast" => "High Contrast",
        "size" if file == "accessibility" => "Text Size",
        "size" => "Icon Size",
        "speed" => "Pointer speed",
        "smoothing" => "Mouse Smoothing",
        "acceleration" => "Pointer Acceleration",
        "swap_buttons" => "Swap Left and Right Buttons",
        "natural_scroll" => "Reverse Scrolling",
        "enabled" => "Enable Desktop Effects",
        "opacity" if file == "desktop-effects" => "Drag Opacity",
        "wobble" => "Wobbly Windows",
        "expanded" => "Maximized",
        "snapped" => "Snap position",
        "week" => "First day of the week",
        "language" => "Display Language",
        "date" if file == "language" => "Date format",
        "date" => "Show Date",
        "reduce_motion" => "Reduce Motion",
        "align" => "Alignment",
        "show_layout" => "Show keyboard layout",
        "alt_tab" => "Alt+Tab",
        "carousel" if file == "alt-tab" => "Alt+Tab switcher",
        "open_favorites" => "Open favorites first",
        "group_by" => "Group by",
        "hit_area" => "Reveal area",
        "zoom" => "Magnification",
        "indicators" => "Show App Icons",
        "grid" => "Grid view",
        "compact" => "Spacing",
        "search_bottom" => "Search Field",
        "keep_open" => "After Launch",
        _ => return (scope, readable(field)),
    };
    (scope, title.to_owned())
}

pub(in crate::backups) fn compare(before: &Snapshot, after: &Snapshot) -> Vec<Change> {
    let mut result = Vec::new();
    let fields = selection::fields(after);
    for group in after.groups() {
        for field in fields.iter().filter(|f| group.files().contains(&f.file)) {
            // An older history entry can predate a new settings group.
            if !before.settings.contains_key(field.file) {
                continue;
            }
            let left = field.value(before);
            let right = field.value(after);
            if left != right {
                let (scope, title) = label(field.file, field.key, &field.part);
                result.push(Change {
                    id: field.id(),
                    group: group.label().0,
                    title,
                    scope,
                    before: left,
                    after: right,
                });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comparison_choices_match_their_settings_pages() {
        for (value, name) in [
            ("always", "Always Visible"),
            ("auto", "Auto-Hide"),
            ("dodge", "Hide When Covered"),
            ("dodge_active", "Hide for the Active Window"),
            ("maximized", "Hide When Maximized"),
        ] {
            assert_eq!(choice("taskbar:visibility", value), name);
        }
        for (value, name) in [("standard", "100%"), ("large", "110%"), ("larger", "125%")] {
            assert_eq!(choice("accessibility:size", value), name);
        }
        assert_eq!(format_value(&json!(true), "taskbar:top"), "Top");
        assert_eq!(format_value(&json!(false), "alt-tab:carousel"), "Classic");
        assert_eq!(
            format_value(&json!(true), "alt-tab:carousel"),
            "3D Carousel"
        );
        assert_eq!(format_value(&Value::Null, "alt-tab:carousel"), "Default");
        assert_eq!(
            format_value(&json!(true), "launcher:search_bottom"),
            "Bottom"
        );
        assert_eq!(format_value(&json!(false), "launcher:grid"), "List");
        assert_eq!(format_value(&Value::Null, "accessibility:size"), "Default");
    }

    #[test]
    fn comparison_units_follow_the_control_and_lumen_layout() {
        for (id, number, expected) in [
            ("wallpaper:playback.fps", 0, "Sync"),
            ("wallpaper:playback.fps", 30, "30 fps"),
            ("terminal:height", 45, "45%"),
            ("terminal-appearance:font_size", 16, "16 pt"),
            ("taskbar:hide_ms", 400, "400 ms"),
            ("taskbar:dock_style.font_size", 16, "16 px"),
            ("settings-window:height", 480, "480 px"),
            ("appearance:current/glass/reflection", 30, "30%"),
            ("mouse:smoothing", 10, "10%"),
            ("mouse:speed", -15, "-15"),
            ("canvas:zoom", 150, "150%"),
            ("switching-effects:duration_ms", 200, "200 ms"),
            ("lumen-transfers:concurrency", 4, "4"),
            ("lumen-transfers:limit_mib", 0, "Unlimited speed"),
            ("lumen-transfers:limit_mib", 20, "20 MiB/s"),
            ("lumen-views:profiles/0/size", 1, "22 px"),
            ("lumen-views:profiles/1/size", 1, "48 px"),
            ("lumen-views:profiles/4/size", 1, "64 px"),
        ] {
            assert_eq!(format_value(&json!(number), id), expected, "{id}");
        }
        assert_eq!(crate::lumen::view_icon_pixels(5, 1), None);
        assert_eq!(crate::lumen::view_icon_pixels(0, 4), None);
    }
}
