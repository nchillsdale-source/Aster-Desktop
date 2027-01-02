//! Aster uses explicit pixel typography. Scale only the trusted, bundled
//! font declarations, never dimensions, user text or an entire framebuffer.
//! Regular mode borrows the original stylesheet with no extra allocation.
//! The providers stay installed for the process lifetime, so changing a
//! preference neither recreates windows nor accumulates style providers.
use super::{Preferences, CURRENT};
use gtk::prelude::*;
use std::{borrow::Cow, cell::OnceCell};

// The shell also uses the image preview for reviewing a screenshot.
const LUMEN: &str = include_str!("../../assets/lumen.css");
const CONTRAST: &str = include_str!("../../assets/contrast.css");
const PREFS_BYTES: u64 = 64 * 1024;

struct Style {
    base: gtk::CssProvider,
    lumen: Option<gtk::CssProvider>,
    chrome: gtk::CssProvider,
    contrast: gtk::CssProvider,
    _appearance: Option<gio::FileMonitor>,
    _monitor: Option<gio::FileMonitor>,
}

thread_local! {
    static THEME: OnceCell<Style> = const { OnceCell::new() };
}

fn scale_css(css: &str, percent: u16) -> Cow<'_, str> {
    if percent == 100 {
        return Cow::Borrowed(css);
    }
    const KEY: &str = "font-size:";
    let mut result = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, after)) = rest.split_once(KEY) {
        result.push_str(before);
        result.push_str(KEY);
        let value = after.trim_start();
        let end = value.bytes().take_while(u8::is_ascii_digit).count();
        // The three large numerals on the decorative clock already fit
        // their tile. Leave them, relative sizes and point sizes alone.
        if let Ok(px @ 1..=48) = value[..end].parse::<u16>() {
            if value[end..].starts_with("px") {
                result.push(' ');
                result.push_str(&((px * percent + 50) / 100).to_string());
                rest = &value[end..];
                continue;
            }
        }
        rest = after;
    }
    result.push_str(rest);
    Cow::Owned(result)
}

/// Lumen is a different GApplication. Watch the one local settings file
/// while it is running. Re-read after an atomic rename rather than sending
/// personal settings on a bus or maintaining a polling timer.
fn watch_lumen() -> Option<gio::FileMonitor> {
    // Lumen can be the very first Aster process on this account. If even
    // the directory is missing, GLib would fall back to a slow retry loop
    // and could miss the first preference change before the watch starts.
    let dir = crate::config::directory();
    crate::config::ensure_directory(&dir).ok()?;
    let path = dir.join("accessibility.json");
    let file = gio::File::for_path(&path);
    let monitor = file
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .ok()?;
    monitor.connect_changed(move |_, _, _, _| {
        if let Ok(next) = crate::config::read_limited(&path, PREFS_BYTES) {
            if CURRENT.get() != next {
                let contrast = CURRENT.get().contrast;
                apply(next);
                if contrast != next.contrast {
                    crate::appearance::sync_compositor();
                }
            }
        }
    });
    Some(monitor)
}

pub(crate) fn install(lumen: bool) {
    THEME.with(|state| {
        state.get_or_init(|| {
            let screen = gdk::Screen::default().expect("GTK display");
            let provider = |priority| {
                let sheet = gtk::CssProvider::new();
                gtk::StyleContext::add_provider_for_screen(
                    &screen,
                    &sheet,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + priority,
                );
                sheet
            };
            let style = Style {
                base: provider(0),
                lumen: lumen.then(|| provider(1)),
                chrome: provider(2),
                contrast: provider(3),
                _appearance: crate::appearance::initialize(lumen),
                _monitor: if lumen { watch_lumen() } else { None },
            };
            let prefs = crate::config::load_for_limited(0, "accessibility", PREFS_BYTES);
            style.update(None, prefs);
            CURRENT.set(prefs);
            style
        });
    });
}

pub(super) fn apply(next: Preferences) {
    let previous = CURRENT.replace(next);
    THEME.with(|state| {
        if let Some(style) = state.get() {
            style.update(Some(previous), next);
        }
    });
}

pub(crate) fn restyle() {
    THEME.with(|state| {
        if let Some(style) = state.get() {
            style.update(None, CURRENT.get());
        }
    });
}

impl Style {
    fn update(&self, previous: Option<Preferences>, next: Preferences) {
        if previous.is_none_or(|p| p.size != next.size || p.contrast != next.contrast) {
            let scale = next.size.percent();
            let themed = crate::appearance::palette(crate::STYLE, next.contrast);
            self.base
                .load_from_data(scale_css(&themed, scale).as_bytes())
                .expect("bundled shell CSS must parse");
            if let Some(provider) = &self.lumen {
                let themed = crate::appearance::palette(LUMEN, next.contrast);
                provider
                    .load_from_data(scale_css(&themed, scale).as_bytes())
                    .expect("bundled Lumen CSS must parse");
            }
            self.chrome
                .load_from_data(crate::appearance::chrome(next.contrast).as_bytes())
                .expect("generated Aster styles must parse");
        }
        if previous.is_some_and(|p| p.contrast) != next.contrast {
            let css = if next.contrast { CONTRAST } else { "" };
            self.contrast
                .load_from_data(css.as_bytes())
                .expect("bundled contrast CSS must parse");
        }
        if previous.is_some_and(|p| p.reduce_motion) != next.reduce_motion {
            // GtkSettings is local to this process. Reset the override so
            // disabling this option respects a desktop's own animation policy.
            if let Some(gtk) = gtk::Settings::default() {
                if next.reduce_motion {
                    gtk.set_gtk_enable_animations(false);
                } else {
                    gtk.reset_property("gtk-enable-animations");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales_text_not_spacing_widgets_or_decorative_clocks() {
        let source="label {font-size:14px; padding: 12px} .hint{ font-size: 12px;} .clock{ font-size: 84px } .relative{font-size:1.2em}";
        assert!(matches!(scale_css(source, 100), Cow::Borrowed(_)));
        assert_eq!(scale_css(source,125),"label {font-size: 18px; padding: 12px} .hint{ font-size: 15px;} .clock{ font-size: 84px } .relative{font-size:1.2em}");
        for css in [crate::STYLE, LUMEN] {
            let replacement = scale_css(css, 110);
            assert_ne!(css, replacement);
            assert_eq!(
                css.matches("font-size").count(),
                replacement.matches("font-size").count()
            );
        }
    }
}
