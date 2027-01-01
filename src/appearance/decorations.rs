//! Aster draws the headers on its own tools and uses GTK's native title
//! controls in Lumen, its dialogs and the desktop preview. Never write to
//! GtkSettings or ask a third-party client to replace its decorations.
mod editor;
pub(super) use editor::Editor;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Side {
    Left,
    #[default]
    Right,
}

impl Side {
    pub(crate) fn layout(self, modal: bool) -> &'static str {
        match (self, modal) {
            (Self::Left, true) => "close:",
            (Self::Left, false) => "close,minimize,maximize:",
            (Self::Right, true) => ":close",
            (Self::Right, false) => ":minimize,maximize,close",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Style {
    #[default]
    Classic,
    Round,
    Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Decorations {
    pub height: u8,
    pub side: Side,
    pub style: Style,
    pub radius: u8,
}

impl Default for Decorations {
    fn default() -> Self {
        Self {
            height: 51,
            side: Side::Right,
            style: Style::Classic,
            radius: 12,
        }
    }
}

const MIN_HEIGHT: u8 = 42;
const MAX_HEIGHT: u8 = 64;
const MAX_RADIUS: u8 = 20;

impl Decorations {
    pub(crate) fn normalized(mut self) -> Self {
        self.height = self.height.clamp(MIN_HEIGHT, MAX_HEIGHT);
        self.radius = self.radius.min(MAX_RADIUS);
        self
    }

    pub(crate) fn apply(&self) {
        crate::ui::window::apply_decorations(self.normalized());
    }

    /// GTK adds the header's vertical padding and bottom rule to its
    /// minimum content height. Larger text or app controls may need more.
    /// The native shadow and the inner title have different border insets.
    pub(crate) fn css(&self) -> String {
        let value = self.normalized();
        let height = value.height - 5;
        // Breeze reserves 8 px above and below header buttons, which
        // otherwise forces even a 42 px title bar to be 53 px tall.
        // Keep 32 px for the buttons and 28 px for normal-sized tabs.
        let button_margin = ((height - 32) / 2).min(8);
        let tab_padding = ((height - 28) / 2).min(5);
        // Keep the Settings search field clear of the header's edges.
        // Text still sets a natural minimum at larger type sizes.
        let search_padding = ((height - 24) / 2).min(8);
        let radius = value.radius;
        let inner = radius.saturating_sub(1);
        let (start, end) = if value.side == Side::Left {
            (0, 6)
        } else {
            (6, 0)
        };
        let mut css = format!(
            "
            .window-header {{ min-height: {height}px; }}
            headerbar.window-header > button.icon-button,
            headerbar.window-header button.titlebutton,
            headerbar.window-header #lumen-new-tab {{
                margin-top: {button_margin}px; margin-bottom: {button_margin}px;
            }}
            headerbar.window-header .lumen-tabs {{
                padding-top: {tab_padding}px; padding-bottom: {tab_padding}px;
            }}
            .window-header .settings-find {{
                padding-top: {search_padding}px; padding-bottom: {search_padding}px;
            }}
            .aster-window .window-controls {{ margin-left: {start}px; margin-right: {end}px; }}
            /* GTK paints the body below the native header. Only the
               outer corners of the two adjoining fills are rounded. */
            .aster-decorated {{ border-radius: 0 0 {radius}px {radius}px; }}
            window.aster-native-tool,
            .aster-decorated decoration, window.aster-native-tool decoration,
            .surface.aster-window {{ border-radius: {radius}px; }}
            headerbar.window-header {{ border-radius: {radius}px {radius}px 0 0; }}
            .aster-window .window-header {{ border-radius: {inner}px {inner}px 0 0; }}
            .aster-decorated:not(.maximized) #lumen-operations,
            .aster-decorated:not(.maximized) #lumen-panes:last-child .lumen-footer {{
                border-radius: 0 0 {radius}px {radius}px;
            }}
            .aster-decorated #lumen-panes.split > box:first-child .lumen-footer {{ border-bottom-right-radius: 0; }}
            .aster-decorated #lumen-panes.split > box:last-child .lumen-footer {{ border-bottom-left-radius: 0; }}
            .aster-decorated.maximized, .aster-decorated.maximized decoration,
            .aster-decorated.maximized headerbar.window-header,
            window.aster-native-tool.maximized, window.aster-native-tool.maximized decoration,
            window.aster-native-tool.maximized .surface.aster-window,
            window.aster-native-tool.maximized .window-header {{ border-radius: 0; }}
            "
        );
        // Preserve GTK's own Minimize, Maximize/Restore and Close symbols.
        // A different color is never the only way to identify a button.
        if value.style != Style::Classic {
            css.push_str(
                "
                .window-header button.titlebutton {
                    min-width: 20px; min-height: 20px; padding: 6px;
                    border-radius: 99px; color: #f4f7ff;
                    background-color: #353e4e; box-shadow: inset 0 0 0 1px #8695ae;
                }
                .window-header button.titlebutton:hover { background-color: #495871; }
                .window-header button.titlebutton.close:hover { background-color: #ab413c; }
                .window-header button.titlebutton:focus { box-shadow: inset 0 0 0 2px #fff1b3; }
                ",
            );
        }
        if value.style == Style::Color {
            css.push_str(
                "
                .window-header button.titlebutton { color: #131a26; box-shadow: none; }
                .window-header button.titlebutton.minimize { background-color: #f5c56d; }
                .window-header button.titlebutton.maximize { background-color: #71d7b3; }
                .window-header button.titlebutton.close { background-color: #ff958e; }
                .window-header button.titlebutton.minimize:hover { background-color: #ffdc99; }
                .window-header button.titlebutton.maximize:hover { background-color: #9df3d5; }
                .window-header button.titlebutton.close:hover { background-color: #ffb9b4; }
                .window-header button.titlebutton:focus {
                    box-shadow: inset 0 0 0 2px #172139, 0 0 0 2px #fff1b3;
                }
                ",
            );
        }
        css
    }
}

#[cfg(test)]
mod tests;
